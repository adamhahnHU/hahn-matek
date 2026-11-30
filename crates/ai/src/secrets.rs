//! API key storage (ADR-009 §5). Keys live only in the OS keyring (Windows Credential Manager, macOS Keychain,
//! Secret Service on Linux) or — when no keyring works — in process memory for the current session. They are never
//! written to SQLite, settings JSON, logs or backups, and never cross the IPC boundary (only `KeyStatus` does).
//!
//! Slots: one key per wire protocol (Gemini, Anthropic, OpenAI-compatible = DeepSeek), plus one slot per *host* for
//! OpenAI-compatible models served elsewhere (OpenRouter, a local server): keyring entry `ai-host-<host>`.
//!
//! The store API is synchronous: keyring calls are short local IPC. `hm-app` may wrap writes in `spawn_blocking`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::ProviderKind;

/// Keyring service name shared by every Hahn-Matek secret (the Telegram token uses its own entry in `hm-capture`).
pub const KEYRING_SERVICE: &str = "HahnMatek";

/// All providers a provider-wide key can be stored for (one key per wire protocol).
pub const ALL_PROVIDERS: [ProviderKind; 3] = [
    ProviderKind::Gemini,
    ProviderKind::OpenAiCompatible,
    ProviderKind::Anthropic,
];

/// Host of the DeepSeek endpoint: its key keeps the provider-wide slot of the OpenAI-compatible protocol.
pub const DEEPSEEK_HOST: &str = "api.deepseek.com";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// The OS credential store refused or failed the operation (details intentionally dropped).
    #[error("credential store unavailable")]
    Unavailable,
}

/// Lower-cased `host[:port]` of a base URL (`None` for anything without a host).
pub fn host_of(base_url: &str) -> Option<String> {
    let trimmed = base_url.trim();
    let rest = trimmed.split_once("://").map_or(trimmed, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("").to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// The per-host key slot of an endpoint: only OpenAI-compatible models on a host other than DeepSeek get their own
/// slot; every other model uses its provider's slot.
pub fn key_host(provider: ProviderKind, base_url: &str) -> Option<String> {
    if provider != ProviderKind::OpenAiCompatible {
        return None;
    }
    host_of(base_url).filter(|h| h != DEEPSEEK_HOST)
}

/// Keyring entry user name for a provider.
pub fn entry_name(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Gemini => "ai-gemini",
        ProviderKind::OpenAiCompatible => "ai-openai-compatible",
        ProviderKind::Anthropic => "ai-anthropic",
    }
}

/// Keyring entry user name of a slot (the provider slot when `host` is `None`).
pub fn slot_name(provider: ProviderKind, host: Option<&str>) -> String {
    match host {
        Some(h) => format!("ai-host-{}", h.trim().to_ascii_lowercase()),
        None => entry_name(provider).to_string(),
    }
}

/// Where AI keys are kept. Slots are named strings ([`slot_name`]); the provider/endpoint helpers build on them.
pub trait SecretStore: Send + Sync {
    /// The key in a slot, `None` if there is none. Empty/whitespace keys count as missing.
    fn get_slot(&self, slot: &str) -> Result<Option<String>, SecretError>;
    /// Stores (replaces) the key. An empty key deletes the entry.
    fn set_slot(&self, slot: &str, key: &str) -> Result<(), SecretError>;
    /// Removes the key; removing a missing key is not an error.
    fn delete_slot(&self, slot: &str) -> Result<(), SecretError>;
    /// True when keys survive an app restart (OS keyring); false for the session-only memory store.
    fn is_persistent(&self) -> bool;

    /// The provider-wide key.
    fn get(&self, provider: ProviderKind) -> Result<Option<String>, SecretError> {
        self.get_slot(&slot_name(provider, None))
    }
    /// Stores (replaces) the provider-wide key. An empty key deletes the entry.
    fn set(&self, provider: ProviderKind, key: &str) -> Result<(), SecretError> {
        self.set_slot(&slot_name(provider, None), key)
    }
    /// Removes the provider-wide key.
    fn delete(&self, provider: ProviderKind) -> Result<(), SecretError> {
        self.delete_slot(&slot_name(provider, None))
    }
    /// Whether a usable provider-wide key is stored (errors count as "no").
    fn has_key(&self, provider: ProviderKind) -> bool {
        matches!(self.get(provider), Ok(Some(_)))
    }

    /// The key a model at `base_url` uses: its host slot (OpenAI-compatible, non-DeepSeek) or the provider slot.
    fn get_for(&self, provider: ProviderKind, base_url: &str) -> Result<Option<String>, SecretError> {
        let host = key_host(provider, base_url);
        self.get_slot(&slot_name(provider, host.as_deref()))
    }
    /// Whether the key for a model at `base_url` exists.
    fn has_key_for(&self, provider: ProviderKind, base_url: &str) -> bool {
        matches!(self.get_for(provider, base_url), Ok(Some(_)))
    }
    /// Stores (`Some`, non-empty) or deletes (`None`/empty) the key of `provider` + optional `host`.
    fn set_for(
        &self,
        provider: ProviderKind,
        host: Option<&str>,
        key: Option<&str>,
    ) -> Result<(), SecretError> {
        let slot = slot_name(provider, host);
        match key.map(str::trim).filter(|k| !k.is_empty()) {
            Some(k) => self.set_slot(&slot, k),
            None => self.delete_slot(&slot),
        }
    }
}

fn clean(key: &str) -> Option<String> {
    let k = key.trim();
    (!k.is_empty()).then(|| k.to_string())
}

/// Session-only store (tests, and machines without a working OS keyring).
#[derive(Debug, Default)]
pub struct MemoryStore {
    keys: Mutex<HashMap<String, String>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Convenience for tests and fixtures.
    pub fn with_keys(keys: &[(ProviderKind, &str)]) -> Self {
        let store = Self::new();
        for (p, k) in keys {
            // Memory store cannot fail.
            let _ = store.set(*p, k);
        }
        store
    }
}

impl SecretStore for MemoryStore {
    fn get_slot(&self, slot: &str) -> Result<Option<String>, SecretError> {
        let map = self.keys.lock().map_err(|_| SecretError::Unavailable)?;
        Ok(map.get(slot).cloned())
    }

    fn set_slot(&self, slot: &str, key: &str) -> Result<(), SecretError> {
        let mut map = self.keys.lock().map_err(|_| SecretError::Unavailable)?;
        match clean(key) {
            Some(k) => {
                map.insert(slot.to_string(), k);
            }
            None => {
                map.remove(slot);
            }
        }
        Ok(())
    }

    fn delete_slot(&self, slot: &str) -> Result<(), SecretError> {
        let mut map = self.keys.lock().map_err(|_| SecretError::Unavailable)?;
        map.remove(slot);
        Ok(())
    }

    fn is_persistent(&self) -> bool {
        false
    }
}

/// OS keyring via `keyring` 4 (`v1` API: Windows Credential Manager / macOS Keychain / Secret Service).
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringStore;

impl KeyringStore {
    fn entry(slot: &str) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(KEYRING_SERVICE, slot).map_err(|_| SecretError::Unavailable)
    }

    /// Probes the platform store once: initialization must succeed and a read of a probe entry must either find it
    /// or report `NoEntry`. Anything else (no Secret Service on Linux CI, locked store) means "not available".
    pub fn probe() -> bool {
        if keyring::Entry::store_status().is_err() {
            return false;
        }
        match keyring::Entry::new(KEYRING_SERVICE, "probe") {
            Ok(entry) => matches!(entry.get_password(), Ok(_) | Err(keyring::Error::NoEntry)),
            Err(_) => false,
        }
    }
}

impl SecretStore for KeyringStore {
    fn get_slot(&self, slot: &str) -> Result<Option<String>, SecretError> {
        match Self::entry(slot)?.get_password() {
            Ok(k) => Ok(clean(&k)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(SecretError::Unavailable),
        }
    }

    fn set_slot(&self, slot: &str, key: &str) -> Result<(), SecretError> {
        match clean(key) {
            Some(k) => Self::entry(slot)?
                .set_password(&k)
                .map_err(|_| SecretError::Unavailable),
            None => self.delete_slot(slot),
        }
    }

    fn delete_slot(&self, slot: &str) -> Result<(), SecretError> {
        match Self::entry(slot)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(SecretError::Unavailable),
        }
    }

    fn is_persistent(&self) -> bool {
        true
    }
}

/// The OS keyring when it works (probed once), else a session-only [`MemoryStore`]. `is_persistent()` on the
/// result is what `AiSettingsView::keyring_available` reports.
pub fn best_available() -> Arc<dyn SecretStore> {
    if KeyringStore::probe() {
        Arc::new(KeyringStore)
    } else {
        Arc::new(MemoryStore::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrip_and_blank_keys() {
        let s = MemoryStore::new();
        assert!(!s.is_persistent());
        assert_eq!(s.get(ProviderKind::Gemini).unwrap(), None);
        s.set(ProviderKind::Gemini, "  abc  ").unwrap();
        assert_eq!(s.get(ProviderKind::Gemini).unwrap().as_deref(), Some("abc"));
        assert!(s.has_key(ProviderKind::Gemini));
        s.set(ProviderKind::Gemini, "   ").unwrap();
        assert!(!s.has_key(ProviderKind::Gemini));
        s.set(ProviderKind::Anthropic, "k").unwrap();
        s.delete(ProviderKind::Anthropic).unwrap();
        s.delete(ProviderKind::Anthropic).unwrap();
        assert!(!s.has_key(ProviderKind::Anthropic));
    }

    #[test]
    fn best_available_always_returns_a_store() {
        // Linux CI/dev has no Secret Service → memory fallback; a desktop with a keyring → persistent store.
        let store = best_available();
        assert_eq!(store.is_persistent(), KeyringStore::probe());
    }

    #[test]
    fn entry_names_are_distinct() {
        let names: std::collections::HashSet<_> = ALL_PROVIDERS.iter().map(|p| entry_name(*p)).collect();
        assert_eq!(names.len(), 3);
    }

    #[test]
    fn host_slots_are_separate_from_provider_slots() {
        let oai = ProviderKind::OpenAiCompatible;
        assert_eq!(
            host_of("https://OpenRouter.ai/api/v1"),
            Some("openrouter.ai".into())
        );
        assert_eq!(host_of("http://localhost:8080"), Some("localhost:8080".into()));
        assert_eq!(key_host(oai, "https://api.deepseek.com"), None);
        assert_eq!(
            key_host(oai, "https://openrouter.ai/api/v1"),
            Some("openrouter.ai".into())
        );
        assert_eq!(key_host(ProviderKind::Gemini, "https://proxy.example/x"), None);
        let s = MemoryStore::with_keys(&[(oai, "deepseek-key")]);
        s.set_for(oai, Some("openrouter.ai"), Some(" or-key ")).unwrap();
        assert_eq!(
            s.get_for(oai, "https://api.deepseek.com").unwrap().as_deref(),
            Some("deepseek-key")
        );
        assert_eq!(
            s.get_for(oai, "https://openrouter.ai/api/v1").unwrap().as_deref(),
            Some("or-key")
        );
        assert!(!s.has_key_for(oai, "http://localhost:8080"));
        s.set_for(oai, Some("openrouter.ai"), None).unwrap();
        assert!(!s.has_key_for(oai, "https://openrouter.ai/api/v1"));
        assert_eq!(slot_name(oai, Some("OpenRouter.ai")), "ai-host-openrouter.ai");
    }
}
