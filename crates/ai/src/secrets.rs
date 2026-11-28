//! API key storage (ADR-009 §5). Keys live only in the OS keyring (Windows Credential Manager, macOS Keychain,
//! Secret Service on Linux) or — when no keyring works — in process memory for the current session. They are never
//! written to SQLite, settings JSON, logs or backups, and never cross the IPC boundary (only `KeyStatus` does).
//!
//! The store API is synchronous: keyring calls are short local IPC. `hm-app` may wrap writes in `spawn_blocking`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::ProviderKind;

/// Keyring service name shared by every Hahn-Matek secret (the Telegram token uses its own entry in `hm-capture`).
pub const KEYRING_SERVICE: &str = "HahnMatek";

/// All providers a key can be stored for (one key per wire protocol).
pub const ALL_PROVIDERS: [ProviderKind; 3] = [
    ProviderKind::Gemini,
    ProviderKind::OpenAiCompatible,
    ProviderKind::Anthropic,
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// The OS credential store refused or failed the operation (details intentionally dropped).
    #[error("credential store unavailable")]
    Unavailable,
}

/// Where AI keys are kept.
pub trait SecretStore: Send + Sync {
    /// The stored key, `None` if there is none. Empty/whitespace keys count as missing.
    fn get(&self, provider: ProviderKind) -> Result<Option<String>, SecretError>;
    /// Stores (replaces) the key. An empty key deletes the entry.
    fn set(&self, provider: ProviderKind, key: &str) -> Result<(), SecretError>;
    /// Removes the key; removing a missing key is not an error.
    fn delete(&self, provider: ProviderKind) -> Result<(), SecretError>;
    /// True when keys survive an app restart (OS keyring); false for the session-only memory store.
    fn is_persistent(&self) -> bool;

    /// Whether a usable key is stored (errors count as "no").
    fn has_key(&self, provider: ProviderKind) -> bool {
        matches!(self.get(provider), Ok(Some(_)))
    }
}

/// Keyring entry user name for a provider.
pub fn entry_name(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Gemini => "ai-gemini",
        ProviderKind::OpenAiCompatible => "ai-openai-compatible",
        ProviderKind::Anthropic => "ai-anthropic",
    }
}

fn clean(key: &str) -> Option<String> {
    let k = key.trim();
    (!k.is_empty()).then(|| k.to_string())
}

/// Session-only store (tests, and machines without a working OS keyring).
#[derive(Debug, Default)]
pub struct MemoryStore {
    keys: Mutex<HashMap<ProviderKind, String>>,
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
    fn get(&self, provider: ProviderKind) -> Result<Option<String>, SecretError> {
        let map = self.keys.lock().map_err(|_| SecretError::Unavailable)?;
        Ok(map.get(&provider).cloned())
    }

    fn set(&self, provider: ProviderKind, key: &str) -> Result<(), SecretError> {
        let mut map = self.keys.lock().map_err(|_| SecretError::Unavailable)?;
        match clean(key) {
            Some(k) => {
                map.insert(provider, k);
            }
            None => {
                map.remove(&provider);
            }
        }
        Ok(())
    }

    fn delete(&self, provider: ProviderKind) -> Result<(), SecretError> {
        let mut map = self.keys.lock().map_err(|_| SecretError::Unavailable)?;
        map.remove(&provider);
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
    fn entry(provider: ProviderKind) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(KEYRING_SERVICE, entry_name(provider)).map_err(|_| SecretError::Unavailable)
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
    fn get(&self, provider: ProviderKind) -> Result<Option<String>, SecretError> {
        match Self::entry(provider)?.get_password() {
            Ok(k) => Ok(clean(&k)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(SecretError::Unavailable),
        }
    }

    fn set(&self, provider: ProviderKind, key: &str) -> Result<(), SecretError> {
        match clean(key) {
            Some(k) => Self::entry(provider)?
                .set_password(&k)
                .map_err(|_| SecretError::Unavailable),
            None => self.delete(provider),
        }
    }

    fn delete(&self, provider: ProviderKind) -> Result<(), SecretError> {
        match Self::entry(provider)?.delete_credential() {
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
}
