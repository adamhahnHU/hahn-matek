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
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::adapters::{self, Call, RawAnswer, ToolCtx};
use crate::debug::{
    AiCallRecord, CallKind, DebugLog, RESPONSE_BYTES, USER_TEXT_CHARS, now_ms, truncate_bytes, truncate_chars,
};
use crate::prompts::REPAIR_INSTRUCTION;
use crate::schema::{parse_model_json, prune_undeclared, validate};
use crate::secrets::SecretStore;
use crate::settings::{AiSettings, ConnectionResult, TierConfig};
use crate::tools::{Route, ToolRequest, ToolResponse};
use crate::{AiError, AiRequest, AiResponse, Part, ProviderKind, Thinking, Tier};

/// Max characters of the invalid answer echoed back in the repair request.
const REPAIR_ECHO_CHARS: usize = 6_000;

struct Inner {
    settings: AiSettings,
    secrets: Arc<dyn SecretStore>,
    /// `None` only if the TLS backend failed to initialize; every call then reports `Offline`.
    http: Option<reqwest::Client>,
    /// OpenAI-compatible base URLs that answered 400 to `response_format: json_schema`.
    json_schema_rejected: Mutex<HashSet<String>>,
    /// Call records for the debug view; shared with routers rebuilt by [`Router::with_settings`].
    debug: Arc<DebugLog>,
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
        Self::with_client(
            settings,
            secrets,
            reqwest::Client::builder().build().ok(),
            Arc::new(DebugLog::new()),
        )
    }

    fn with_client(
        settings: AiSettings,
        secrets: Arc<dyn SecretStore>,
        http: Option<reqwest::Client>,
        debug: Arc<DebugLog>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                settings,
                secrets,
                http,
                json_schema_rejected: Mutex::new(HashSet::new()),
                debug,
            }),
        }
    }

    /// A router with new settings that shares the secret store, HTTP connection pool and debug log (call after
    /// `save_ai_settings`).
    pub fn with_settings(&self, settings: AiSettings) -> Self {
        Self::with_client(
            settings,
            self.inner.secrets.clone(),
            self.inner.http.clone(),
            self.inner.debug.clone(),
        )
    }

    /// The last [`crate::debug::CAPACITY`] AI calls, oldest first (no keys, no headers, no image bytes).
    pub fn debug_log(&self) -> Vec<AiCallRecord> {
        self.inner.debug.snapshot()
    }

    pub fn clear_debug_log(&self) {
        self.inner.debug.clear();
    }

    /// A record pre-filled with the request side; the caller fills the outcome and pushes it.
    fn record(
        &self,
        cfg: &TierConfig,
        task: &str,
        kind: CallKind,
        thinking: Thinking,
        parts: &[Part],
    ) -> AiCallRecord {
        AiCallRecord {
            id: self.inner.debug.next_id(),
            started_at_ms: now_ms(),
            duration_ms: 0,
            task: task.to_string(),
            kind,
            provider: cfg.provider,
            model: cfg.model.clone(),
            thinking,
            fallback: false,
            prompt_id: task.to_string(),
            attempt: None,
            error: None,
            http_status: None,
            finish_reason: None,
            input_tokens: 0,
            output_tokens: 0,
            thinking_tokens: 0,
            cached_input_tokens: 0,
            user_text: truncate_chars(&parts_text(parts), USER_TEXT_CHARS),
            response_text: String::new(),
            parsed_json: None,
            validation_errors: Vec::new(),
        }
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
            .filter(|f| self.inner.secrets.has_key_for(f.provider, &f.base_url))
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
            if has_images && !self.inner.settings.vision_for(cfg) {
                vision_skip = true;
                continue;
            }
            let key = match self.inner.secrets.get_for(cfg.provider, &cfg.base_url) {
                Ok(Some(k)) => k,
                _ => {
                    first_err.get_or_insert(AiError::KeyMissing);
                    continue;
                }
            };
            match self
                .call_validated(cfg, &key, &req, thinking, cand.is_fallback)
                .await
            {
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

    /// One native function-calling round (ADR-009 Phase 4 notes).
    ///
    /// Same candidate rules as [`Router::complete`] (vision check before any network call, key presence, failover on
    /// outages) for the first round. With `pin` (the [`Route`] of the conversation's first answer) only that model is
    /// used: provider-native model turns (Gemini thought signatures, DeepSeek reasoning content, Anthropic thinking
    /// blocks) cannot be replayed to another vendor. No schema handling here: the caller validates the final answer.
    pub async fn complete_tools(
        &self,
        req: &ToolRequest,
        pin: Option<&Route>,
    ) -> Result<ToolResponse, AiError> {
        let thinking = req.effective_thinking();
        let has_images = req.has_images();
        let mut first_err: Option<AiError> = None;
        let mut vision_skip = false;
        let candidates: Vec<Candidate> = match pin {
            None => self.candidates(req.task.tier()),
            Some(p) => {
                let s = &self.inner.settings;
                let tier = req.task.tier();
                let primary = s.tier(tier).clone();
                let all = [
                    Some((primary, false)),
                    s.effective_fallback(tier).map(|f| (f, true)),
                ];
                let found = all.into_iter().flatten().find(|(c, _)| {
                    c.provider == p.provider && c.model == p.model && c.base_url == p.base_url
                });
                match found {
                    Some((config, is_fallback)) => vec![Candidate { config, is_fallback }],
                    // Settings changed mid-conversation: the history cannot be replayed elsewhere.
                    None => return Err(AiError::BadResponse),
                }
            }
        };
        for cand in candidates {
            let cfg = &cand.config;
            if has_images && !self.inner.settings.vision_for(cfg) {
                vision_skip = true;
                continue;
            }
            let key = match self.inner.secrets.get_for(cfg.provider, &cfg.base_url) {
                Ok(Some(k)) => k,
                _ => {
                    first_err.get_or_insert(AiError::KeyMissing);
                    continue;
                }
            };
            let Some(http) = self.inner.http.as_ref() else {
                first_err.get_or_insert(AiError::Offline);
                break;
            };
            let ctx = ToolCtx {
                base_url: &cfg.base_url,
                model: &cfg.model,
                key: &key,
                timeout: Duration::from_secs(u64::from(cfg.timeout_secs.max(1))),
                system: &req.system,
                messages: &req.messages,
                tools: &req.tools,
                choice: req.choice,
                thinking,
            };
            let last_user: Vec<Part> = req
                .messages
                .iter()
                .rev()
                .find_map(|m| match m {
                    crate::tools::Message::User(p) => Some(p.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            let mut rec = self.record(cfg, req.task.code(), CallKind::Tools, thinking, &last_user);
            rec.fallback = cand.is_fallback;
            let started = Instant::now();
            let result = match cfg.provider {
                ProviderKind::Gemini => adapters::gemini::complete_tools(http, &ctx).await,
                ProviderKind::OpenAiCompatible => adapters::openai::complete_tools(http, &ctx).await,
                ProviderKind::Anthropic => adapters::anthropic::complete_tools(http, &ctx).await,
            };
            rec.duration_ms = elapsed_ms(started);
            match &result {
                Ok(raw) => {
                    rec.http_status = Some(200);
                    rec.set_usage(&raw.usage);
                    let calls: Vec<String> = raw
                        .turn
                        .calls
                        .iter()
                        .map(|c| format!("{}({})", c.name, c.args))
                        .collect();
                    let text = if calls.is_empty() {
                        raw.turn.text.clone()
                    } else {
                        format!("{}\n[tool calls] {}", raw.turn.text, calls.join("; "))
                    };
                    rec.response_text = truncate_bytes(&text, RESPONSE_BYTES);
                }
                Err(e) => rec.error = Some(e.code().to_string()),
            }
            self.inner.debug.push(rec);
            match result {
                Ok(raw) => {
                    return Ok(ToolResponse {
                        turn: raw.turn,
                        route: Route {
                            provider: cfg.provider,
                            base_url: cfg.base_url.clone(),
                            model: cfg.model.clone(),
                        },
                        usage: raw.usage,
                        used_fallback: cand.is_fallback,
                    });
                }
                Err(e) => {
                    let failover = e.allows_failover() && pin.is_none();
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

    /// One candidate: adapter call + local parsing/validation ([`check`]) with a single repair retry. Every round
    /// trip is recorded in the debug log.
    async fn call_validated(
        &self,
        cfg: &TierConfig,
        key: &str,
        req: &AiRequest,
        thinking: Thinking,
        is_fallback: bool,
    ) -> Result<(Option<Value>, RawAnswer), AiError> {
        let (raw, first_check) = self
            .logged_dispatch(
                cfg,
                key,
                req,
                &req.parts,
                CallKind::Complete,
                thinking,
                is_fallback,
            )
            .await?;
        let errors = match first_check {
            // No schema: plain text answer.
            None => return Ok((None, raw)),
            Some(Ok(v)) => return Ok((Some(v), raw)),
            Some(Err(errors)) => errors,
        };
        let mut parts = req.parts.clone();
        parts.push(Part::Text(repair_text(&raw.text, &errors)));
        let (second, second_check) = self
            .logged_dispatch(cfg, key, req, &parts, CallKind::Repair, thinking, is_fallback)
            .await?;
        let usage = raw.usage.add(&second.usage);
        match second_check {
            Some(Ok(v)) => Ok((
                Some(v),
                RawAnswer {
                    text: second.text,
                    usage,
                    finish_reason: second.finish_reason,
                },
            )),
            _ => Err(AiError::BadResponse),
        }
    }

    /// Adapter call + (with a schema) parse/validate, recorded as one [`AiCallRecord`].
    #[allow(clippy::too_many_arguments)]
    async fn logged_dispatch(
        &self,
        cfg: &TierConfig,
        key: &str,
        req: &AiRequest,
        parts: &[Part],
        kind: CallKind,
        thinking: Thinking,
        is_fallback: bool,
    ) -> Result<(RawAnswer, Option<Result<Value, Vec<String>>>), AiError> {
        let mut rec = self.record(cfg, req.task.code(), kind, thinking, parts);
        rec.fallback = is_fallback;
        rec.attempt = req.attempt;
        if let Some(id) = &req.prompt_id {
            rec.prompt_id = id.clone();
        }
        let started = Instant::now();
        let result = self
            .dispatch(cfg, key, &req.system, parts, req.schema.as_ref(), thinking)
            .await;
        rec.duration_ms = elapsed_ms(started);
        let out = match result {
            Ok(raw) => {
                rec.http_status = Some(200);
                rec.set_usage(&raw.usage);
                rec.finish_reason = raw.finish_reason.clone();
                rec.response_text = truncate_bytes(&raw.text, RESPONSE_BYTES);
                let checked = req.schema.as_ref().map(|schema| check(schema, &raw.text));
                match &checked {
                    Some(Ok(v)) => rec.parsed_json = Some(v.clone()),
                    Some(Err(CheckError { code, errors, parsed })) => {
                        rec.error = Some((*code).to_string());
                        rec.validation_errors = errors.clone();
                        rec.parsed_json = parsed.clone();
                    }
                    None => {}
                }
                Ok((raw, checked.map(|c| c.map_err(|e| e.errors))))
            }
            Err(e) => {
                rec.error = Some(e.code().to_string());
                Err(e)
            }
        };
        self.inner.debug.push(rec);
        out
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
        let key = match self.inner.secrets.get_for(cfg.provider, &cfg.base_url) {
            Ok(Some(k)) => k,
            _ => return ConnectionResult::KeyMissing,
        };
        let parts = [Part::Text(crate::prompts::CONNECTION_TEST_USER.to_string())];
        let mut rec = self.record(
            &cfg,
            "connection_test",
            CallKind::ConnectionTest,
            Thinking::Low,
            &parts,
        );
        let started = Instant::now();
        let result = self
            .dispatch(
                &cfg,
                &key,
                crate::prompts::CONNECTION_TEST_SYSTEM,
                &parts,
                None,
                Thinking::Low,
            )
            .await;
        rec.duration_ms = elapsed_ms(started);
        let out = match result {
            Ok(raw) => {
                rec.http_status = Some(200);
                rec.set_usage(&raw.usage);
                rec.finish_reason = raw.finish_reason;
                rec.response_text = truncate_bytes(&raw.text, RESPONSE_BYTES);
                ConnectionResult::Ok
            }
            Err(e) => {
                rec.error = Some(e.code().to_string());
                ConnectionResult::from(&e)
            }
        };
        self.inner.debug.push(rec);
        out
    }
}

fn elapsed_ms(t: Instant) -> u64 {
    u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Request text for the debug log: text parts joined, images as a marker (bytes are never logged).
fn parts_text(parts: &[Part]) -> String {
    parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => t.clone(),
            Part::Image { mime, bytes } => format!("[kép: {mime}, {} bájt]", bytes.len()),
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Why an answer failed the local check.
struct CheckError {
    /// `no_json`, `invalid_json` or `schema_invalid`.
    code: &'static str,
    /// English lines fed back in the repair request.
    errors: Vec<String>,
    /// The parsed value when only the schema validation failed.
    parsed: Option<Value>,
}

/// The single parse → repair → validate path for every structured answer (ADR-017).
fn check(schema: &Value, text: &str) -> Result<Value, CheckError> {
    let mut v = parse_model_json(text).map_err(|f| CheckError {
        code: f.code(),
        errors: vec![f.detail_en()],
        parsed: None,
    })?;
    prune_undeclared(schema, &mut v);
    validate(schema, &v).map_err(|errors| CheckError {
        code: "schema_invalid",
        errors,
        parsed: Some(v.clone()),
    })?;
    Ok(v)
}

fn repair_text(previous: &str, errors: &[String]) -> String {
    let echo: String = previous.chars().take(REPAIR_ECHO_CHARS).collect();
    format!(
        "{REPAIR_INSTRUCTION}\n\nPrevious answer:\n{echo}\n\nValidation errors:\n- {}",
        errors.join("\n- ")
    )
}
