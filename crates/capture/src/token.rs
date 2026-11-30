//! Bot token storage (ADR-009 / ADR-010): OS keyring only, never SQLite, logs or backups. A separate entry from the
//! AI keys so `hm_ai::SecretStore` / `ProviderKind` stay untouched.

use std::sync::Mutex;

pub const KEYRING_SERVICE: &str = "HahnMatek";
pub const KEYRING_USER: &str = "telegram-bot-token";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("credential store unavailable")]
pub struct TokenError;

pub trait TokenStore: Send + Sync {
    fn get(&self) -> Result<Option<String>, TokenError>;
    fn set(&self, token: &str) -> Result<(), TokenError>;
    fn delete(&self) -> Result<(), TokenError>;
}

/// Session-only store (tests, machines without a working keyring).
#[derive(Debug, Default)]
pub struct MemoryToken(Mutex<Option<String>>);

impl MemoryToken {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TokenStore for MemoryToken {
    fn get(&self) -> Result<Option<String>, TokenError> {
        Ok(self.0.lock().map_err(|_| TokenError)?.clone())
    }
    fn set(&self, token: &str) -> Result<(), TokenError> {
        *self.0.lock().map_err(|_| TokenError)? = Some(token.trim().to_string()).filter(|t| !t.is_empty());
        Ok(())
    }
    fn delete(&self) -> Result<(), TokenError> {
        *self.0.lock().map_err(|_| TokenError)? = None;
        Ok(())
    }
}

/// OS keyring entry `HahnMatek / telegram-bot-token`.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringToken;

impl KeyringToken {
    fn entry() -> Result<keyring::Entry, TokenError> {
        keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|_| TokenError)
    }
}

impl TokenStore for KeyringToken {
    fn get(&self) -> Result<Option<String>, TokenError> {
        match Self::entry()?.get_password() {
            Ok(t) => Ok(Some(t.trim().to_string()).filter(|t| !t.is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(TokenError),
        }
    }
    fn set(&self, token: &str) -> Result<(), TokenError> {
        Self::entry()?.set_password(token.trim()).map_err(|_| TokenError)
    }
    fn delete(&self) -> Result<(), TokenError> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(TokenError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_roundtrip() {
        let s = MemoryToken::new();
        assert_eq!(s.get().unwrap(), None);
        s.set(" 123:abc ").unwrap();
        assert_eq!(s.get().unwrap().as_deref(), Some("123:abc"));
        s.delete().unwrap();
        assert_eq!(s.get().unwrap(), None);
    }
}
