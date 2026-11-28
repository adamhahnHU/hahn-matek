//! The dual-tier router (ADR-009).
//!
//! `complete(req)`:
//! 1. tier = `req.task.tier()`; candidates = configured primary (+ the tier's second-vendor model when
//!    `allow_fallback` and its key exists; `budget_mode` puts that model first);
//! 2. per candidate: image-bearing request to a text-only model → skipped *before any network call*
//!    (`ModelLacksVision`); missing key → skipped (`KeyMissing`);
//! 3. adapter call; with a schema the answer is parsed + validated locally, one repair retry with the validation errors
//!    appended, then `BadResponse`;
//! 4. `Server`/`Timeout`/`Quota`/`Offline` → next candidate; other errors stop the chain.
//!
//! The reported error is the first real (network) failure in candidate order; a vision skip is only reported when no
//! other candidate produced a better answer or error.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use crate::adapters::{self, Call, RawAnswer};
use crate::prompts::REPAIR_INSTRUCTION;
use crate::schema::{extract_json, validate};
use crate::secrets::SecretStore;
use crate::settings::{AiSettings, ConnectionResult, TierConfig};
use crate::{AiError, AiRequest, AiResponse, Part, ProviderKind, Thinking, Tier, Usage, vision_capable};

/// Max characters of the invalid answer echoed back in the repair request.
const REPAIR_ECHO_CHARS: usize = 6_000;

struct Inner {
    settings: AiSettings,
    secrets: Arc<dyn SecretStore>,
    /// `None` only if the TLS backend failed to initialize; every call then reports `Offline`.
    http: Option<reqwest::Client>,
    /// OpenAI-compatible base URLs that answered 400 to `response_format: json_schema`.
    json_schema_rejected: Mutex<HashSet<String>>,
}

/// Cheap to clone (shared state behind an `Arc`); `Send + Sync`.
#[derive(Clone)]
pub struct Router {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Router {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Router")
            .field("settings", &self.inner.settings)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
struct Candidate {
    config: TierConfig,
    is_fallback: bool,
}

impl Router {
    pub fn new(settings: AiSettings, secrets: Arc<dyn SecretStore>) -> Self {
        Self::with_client(settings, secrets, reqwest::Client::builder().build().ok())
    }

    fn with_client(
        settings: AiSettings,
        secrets: Arc<dyn SecretStore>,
        http: Option<reqwest::Client>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                settings,
                secrets,
                http,
                json_schema_rejected: Mutex::new(HashSet::new()),
            }),
        }
    }

    /// A router with new settings that shares the secret store and HTTP connection pool (call after
    /// `save_ai_settings`).
    pub fn with_settings(&self, settings: AiSettings) -> Self {
        Self::with_client(settings, self.inner.secrets.clone(), self.inner.http.clone())
    }

    pub fn settings(&self) -> &AiSettings {
        &self.inner.settings
    }

    pub fn secrets(&self) -> &Arc<dyn SecretStore> {
        &self.inner.secrets
    }

    fn candidates(&self, tier: Tier) -> Vec<Candidate> {
        let s = &self.inner.settings;
        let primary = Candidate {
            config: s.tier(tier).clone(),
            is_fallback: false,
        };
        let fallback = s
            .effective_fallback(tier)
            .filter(|f| self.inner.secrets.has_key(f.provider))
            .map(|config| Candidate {
                config,
                is_fallback: true,
            });
        match fallback {
            Some(f) if s.budget_mode && s.allow_fallback => vec![f, primary],
            Some(f) if s.budget_mode => vec![f],
            Some(f) if s.allow_fallback => vec![primary, f],
            _ => vec![primary],
        }
    }

    pub async fn complete(&self, req: AiRequest) -> Result<AiResponse, AiError> {
        let thinking = req.effective_thinking();
        let has_images = req.has_images();
        let mut first_err: Option<AiError> = None;
        let mut vision_skip = false;
        for cand in self.candidates(req.task.tier()) {
            let cfg = &cand.config;
            if has_images && !vision_capable(cfg.provider, &cfg.model) {
                vision_skip = true;
                continue;
            }
            let key = match self.inner.secrets.get(cfg.provider) {
                Ok(Some(k)) => k,
                _ => {
                    first_err.get_or_insert(AiError::KeyMissing);
                    continue;
                }
            };
            match self.call_validated(cfg, &key, &req, thinking).await {
                Ok((json, raw)) => {
                    return Ok(AiResponse {
                        json,
                        text: raw.text,
                        model: cfg.model.clone(),
                        provider: cfg.provider,
                        usage: raw.usage,
                        used_fallback: cand.is_fallback,
                    });
                }
                Err(e) => {
                    let failover = e.allows_failover();
                    first_err.get_or_insert(e);
                    if !failover {
                        break;
                    }
                }
            }
        }
        Err(first_err.unwrap_or(if vision_skip {
            AiError::ModelLacksVision
        } else {
            AiError::KeyMissing
        }))
    }

    /// One candidate: adapter call + local schema validation with a single repair retry.
    async fn call_validated(
        &self,
        cfg: &TierConfig,
        key: &str,
        req: &AiRequest,
        thinking: Thinking,
    ) -> Result<(Option<Value>, RawAnswer), AiError> {
        let raw = self
            .dispatch(cfg, key, &req.system, &req.parts, req.schema.as_ref(), thinking)
            .await?;
        let Some(schema) = req.schema.as_ref() else {
            return Ok((None, raw));
        };
        let errors = match check(schema, &raw.text) {
            Ok(v) => return Ok((Some(v), raw)),
            Err(errors) => errors,
        };
        let mut parts = req.parts.clone();
        parts.push(Part::Text(repair_text(&raw.text, &errors)));
        let second = self
            .dispatch(cfg, key, &req.system, &parts, Some(schema), thinking)
            .await?;
        let usage = Usage {
            input_tokens: raw.usage.input_tokens + second.usage.input_tokens,
            output_tokens: raw.usage.output_tokens + second.usage.output_tokens,
        };
        match check(schema, &second.text) {
            Ok(v) => Ok((
                Some(v),
                RawAnswer {
                    text: second.text,
                    usage,
                },
            )),
            Err(_) => Err(AiError::BadResponse),
        }
    }

    async fn dispatch(
        &self,
        cfg: &TierConfig,
        key: &str,
        system: &str,
        parts: &[Part],
        schema: Option<&Value>,
        thinking: Thinking,
    ) -> Result<RawAnswer, AiError> {
        let http = self.inner.http.as_ref().ok_or(AiError::Offline)?;
        let call = Call {
            base_url: &cfg.base_url,
            model: &cfg.model,
            key,
            timeout: Duration::from_secs(u64::from(cfg.timeout_secs.max(1))),
            system,
            parts,
            schema,
            thinking,
        };
        match cfg.provider {
            ProviderKind::Gemini => adapters::gemini::complete(http, &call).await,
            ProviderKind::OpenAiCompatible => {
                adapters::openai::complete(http, &call, &self.inner.json_schema_rejected).await
            }
            ProviderKind::Anthropic => adapters::anthropic::complete(http, &call).await,
        }
    }

    /// Tiny request to the tier's configured model (no failover, no schema, thinking LOW).
    pub async fn test_connection(&self, tier: Tier) -> ConnectionResult {
        let cfg = self.inner.settings.tier(tier).clone();
        let key = match self.inner.secrets.get(cfg.provider) {
            Ok(Some(k)) => k,
            _ => return ConnectionResult::KeyMissing,
        };
        let parts = [Part::Text(crate::prompts::CONNECTION_TEST_USER.to_string())];
        match self
            .dispatch(
                &cfg,
                &key,
                crate::prompts::CONNECTION_TEST_SYSTEM,
                &parts,
                None,
                Thinking::Low,
            )
            .await
        {
            Ok(_) => ConnectionResult::Ok,
            Err(e) => ConnectionResult::from(&e),
        }
    }
}

fn check(schema: &Value, text: &str) -> Result<Value, Vec<String>> {
    let v = extract_json(text).ok_or_else(|| vec!["the answer is not valid JSON".to_string()])?;
    validate(schema, &v)?;
    Ok(v)
}

fn repair_text(previous: &str, errors: &[String]) -> String {
    let echo: String = previous.chars().take(REPAIR_ECHO_CHARS).collect();
    format!(
        "{REPAIR_INSTRUCTION}\n\nPrevious answer:\n{echo}\n\nValidation errors:\n- {}",
        errors.join("\n- ")
    )
}
