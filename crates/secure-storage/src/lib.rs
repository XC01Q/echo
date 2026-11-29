use async_trait::async_trait;
use echo_core::{EchoError, Result};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tracing::{debug, info};

pub const KEYRING_SERVICE: &str = "echo-ai";
pub const KEYRING_ENTRY: &str = "gemini_api_key";

/// Maximum allowed length for a secret entry identifier.
pub const MAX_SECRET_ENTRY_ID_LEN: usize = 64;

/// Windows Credential Manager `CRED_MAX_CREDENTIAL_BLOB_SIZE` limit (2,560 bytes in UTF-16LE).
pub const WINDOWS_MAX_CREDENTIAL_BLOB_BYTES: usize = 2560;

/// Validate and sanitize a keyring secret entry identifier (`1..=64` ASCII `[a-zA-Z0-9_-]`).
pub fn validate_secret_entry_id(entry_id: &str) -> Result<&str> {
    if entry_id.is_empty() || entry_id.len() > MAX_SECRET_ENTRY_ID_LEN {
        return Err(EchoError::Configuration {
            message: format!(
                "Secret entry ID must be between 1 and {MAX_SECRET_ENTRY_ID_LEN} ASCII characters."
            ),
        });
    }
    if !entry_id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(EchoError::Configuration {
            message: "Secret entry ID may only contain ASCII letters, digits, '_', and '-'."
                .to_string(),
        });
    }
    Ok(entry_id)
}

/// Mask an API key for safe display in UI or logs (never reveals full key).
/// Examples:
/// - `"AIzaSyDummyKeyValue12345678907f9b"` -> `"AIza...7f9b"`
/// - `"short"` -> `"****"`
pub fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() < 8 {
        return "****".to_string();
    }
    let prefix: String = chars[..4].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}...{suffix}")
}

/// Validate API key format and platform storage limits without logging the key.
fn validate_api_key(key: &str) -> Result<String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err(EchoError::Configuration {
            message: "API key cannot be empty.".to_string(),
        });
    }
    let utf16_bytes = trimmed.encode_utf16().count() * 2;
    if utf16_bytes > WINDOWS_MAX_CREDENTIAL_BLOB_BYTES {
        return Err(EchoError::Storage {
            message: format!(
                "API key exceeds Windows Credential Manager 2560-byte UTF-16LE limit ({utf16_bytes} bytes)."
            ),
        });
    }
    Ok(trimmed.to_string())
}

/// Abstract secret storage backend for provider API keys and tokens.
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn save_api_key(&self, api_key: &str) -> Result<()>;
    async fn load_api_key(&self) -> Result<Option<String>>;
    async fn delete_api_key(&self) -> Result<()>;
    async fn has_api_key(&self) -> Result<bool>;

    async fn save_secret(&self, entry_id: &str, secret: &str) -> Result<()>;
    async fn load_secret(&self, entry_id: &str) -> Result<Option<String>>;
    async fn delete_secret(&self, entry_id: &str) -> Result<()>;
    async fn has_secret(&self, entry_id: &str) -> Result<bool>;
}

/// OS-native keyring storage:
/// - Windows 11: Windows Credential Manager (`windows-native`)
/// - Arch Linux: Secret Service D-Bus (`gnome-keyring` / `KWallet` via `sync-secret-service`)
#[derive(Debug, Clone)]
pub struct KeyringSecretStore {
    service: String,
    entry: String,
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
            entry: KEYRING_ENTRY.to_string(),
        }
    }
}

impl KeyringSecretStore {
    pub fn new(service: impl Into<String>, entry: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            entry: entry.into(),
        }
    }
}

#[async_trait]
impl SecretStore for KeyringSecretStore {
    async fn save_api_key(&self, api_key: &str) -> Result<()> {
        self.save_secret(&self.entry, api_key).await
    }

    async fn load_api_key(&self) -> Result<Option<String>> {
        self.load_secret(&self.entry).await
    }

    async fn delete_api_key(&self) -> Result<()> {
        self.delete_secret(&self.entry).await
    }

    async fn has_api_key(&self) -> Result<bool> {
        self.has_secret(&self.entry).await
    }

    async fn save_secret(&self, entry_id: &str, secret: &str) -> Result<()> {
        let valid_id = validate_secret_entry_id(entry_id)?.to_string();
        let validated = validate_api_key(secret)?;
        let masked = mask_api_key(&validated);
        let service = self.service.clone();
        let entry_name = valid_id.clone();

        tokio::task::spawn_blocking(move || {
            let entry =
                keyring::Entry::new(&service, &entry_name).map_err(|e| EchoError::Storage {
                    message: format!("Failed to open OS keyring entry: {e}"),
                })?;
            entry
                .set_password(&validated)
                .map_err(|e| EchoError::Storage {
                    message: format!("Failed to store API key in OS keyring: {e}"),
                })
        })
        .await
        .map_err(|e| EchoError::Storage {
            message: format!("Keyring task panicked: {e}"),
        })??;

        info!(entry_id = %valid_id, masked = %masked, "Saved secret to OS keyring");
        Ok(())
    }

    async fn load_secret(&self, entry_id: &str) -> Result<Option<String>> {
        let valid_id = validate_secret_entry_id(entry_id)?.to_string();
        let service = self.service.clone();

        tokio::task::spawn_blocking(move || {
            let entry =
                keyring::Entry::new(&service, &valid_id).map_err(|e| EchoError::Storage {
                    message: format!("Failed to open OS keyring entry: {e}"),
                })?;
            match entry.get_password() {
                Ok(secret) => {
                    debug!(entry_id = %valid_id, "Loaded secret from OS keyring");
                    Ok(Some(secret))
                }
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(EchoError::Storage {
                    message: format!("Failed to read API key from OS keyring: {e}"),
                }),
            }
        })
        .await
        .map_err(|e| EchoError::Storage {
            message: format!("Keyring task panicked: {e}"),
        })?
    }

    async fn delete_secret(&self, entry_id: &str) -> Result<()> {
        let valid_id = validate_secret_entry_id(entry_id)?.to_string();
        let service = self.service.clone();

        tokio::task::spawn_blocking(move || {
            let entry =
                keyring::Entry::new(&service, &valid_id).map_err(|e| EchoError::Storage {
                    message: format!("Failed to open OS keyring entry: {e}"),
                })?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {
                    info!(entry_id = %valid_id, "Deleted secret from OS keyring");
                    Ok(())
                }
                Err(e) => Err(EchoError::Storage {
                    message: format!("Failed to delete API key from OS keyring: {e}"),
                }),
            }
        })
        .await
        .map_err(|e| EchoError::Storage {
            message: format!("Keyring task panicked: {e}"),
        })?
    }

    async fn has_secret(&self, entry_id: &str) -> Result<bool> {
        Ok(self.load_secret(entry_id).await?.is_some())
    }
}

/// In-memory secret store for unit and integration tests without touching the OS keyring.
#[derive(Debug, Default, Clone)]
pub struct InMemorySecretStore {
    secrets: Arc<RwLock<HashMap<String, String>>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SecretStore for InMemorySecretStore {
    async fn save_api_key(&self, api_key: &str) -> Result<()> {
        self.save_secret(KEYRING_ENTRY, api_key).await
    }

    async fn load_api_key(&self) -> Result<Option<String>> {
        self.load_secret(KEYRING_ENTRY).await
    }

    async fn delete_api_key(&self) -> Result<()> {
        self.delete_secret(KEYRING_ENTRY).await
    }

    async fn has_api_key(&self) -> Result<bool> {
        self.has_secret(KEYRING_ENTRY).await
    }

    async fn save_secret(&self, entry_id: &str, secret: &str) -> Result<()> {
        let valid_id = validate_secret_entry_id(entry_id)?;
        let validated = validate_api_key(secret)?;
        let masked = mask_api_key(&validated);
        let mut guard = self.secrets.write().expect("secret lock");
        guard.insert(valid_id.to_string(), validated);
        debug!(entry_id = %valid_id, masked = %masked, "Saved secret in memory store");
        Ok(())
    }

    async fn load_secret(&self, entry_id: &str) -> Result<Option<String>> {
        let valid_id = validate_secret_entry_id(entry_id)?;
        let guard = self.secrets.read().expect("secret lock");
        Ok(guard.get(valid_id).cloned())
    }

    async fn delete_secret(&self, entry_id: &str) -> Result<()> {
        let valid_id = validate_secret_entry_id(entry_id)?;
        let mut guard = self.secrets.write().expect("secret lock");
        guard.remove(valid_id);
        Ok(())
    }

    async fn has_secret(&self, entry_id: &str) -> Result<bool> {
        let valid_id = validate_secret_entry_id(entry_id)?;
        let guard = self.secrets.read().expect("secret lock");
        Ok(guard.contains_key(valid_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_api_keys_safely() {
        assert_eq!(mask_api_key("AIzaSyTestKey12345678907f9b"), "AIza...7f9b");
        assert_eq!(mask_api_key("short"), "****");
        assert_eq!(mask_api_key(""), "****");
        assert_eq!(mask_api_key("1234567"), "****");
        assert_eq!(mask_api_key("12345678"), "1234...5678");
    }

    #[tokio::test]
    async fn in_memory_store_round_trip_and_limits() {
        let store = InMemorySecretStore::new();
        assert!(!store.has_api_key().await.unwrap());
        assert_eq!(store.load_api_key().await.unwrap(), None);

        // Empty key rejected
        let empty_err = store.save_api_key("   ").await.unwrap_err();
        assert!(matches!(empty_err, EchoError::Configuration { .. }));

        // Oversized key (> 2560 UTF-16LE bytes = > 1280 ASCII chars) rejected
        let huge = "A".repeat(1281);
        let size_err = store.save_api_key(&huge).await.unwrap_err();
        assert!(matches!(size_err, EchoError::Storage { .. }));

        // Valid key round-trip
        store
            .save_api_key("  AIzaSyValidKey123456789  ")
            .await
            .unwrap();
        assert!(store.has_api_key().await.unwrap());
        assert_eq!(
            store.load_api_key().await.unwrap().as_deref(),
            Some("AIzaSyValidKey123456789")
        );

        store.delete_api_key().await.unwrap();
        assert!(!store.has_api_key().await.unwrap());
        assert_eq!(store.load_api_key().await.unwrap(), None);
    }

    #[tokio::test]
    async fn multi_secret_entries_and_entry_id_sanitization() {
        let store = InMemorySecretStore::new();

        // Valid entry IDs (1..=64 ASCII [a-zA-Z0-9_-])
        let max_len_id = "a".repeat(MAX_SECRET_ENTRY_ID_LEN);
        for valid in ["a", "openai_api_key", "provider-1_key", max_len_id.as_str()] {
            assert!(validate_secret_entry_id(valid).is_ok());
        }

        // Invalid entry IDs rejected
        let too_long = "a".repeat(MAX_SECRET_ENTRY_ID_LEN + 1);
        for invalid in [
            "",
            too_long.as_str(),
            "has space",
            "../etc/passwd",
            "foo/bar",
            "foo:bar",
            "key.name",
            "key\0null",
            "ключ",
        ] {
            let err = store
                .save_secret(invalid, "sk-valid12345678")
                .await
                .unwrap_err();
            assert!(matches!(err, EchoError::Configuration { .. }));
            assert!(matches!(
                store.load_secret(invalid).await.unwrap_err(),
                EchoError::Configuration { .. }
            ));
            assert!(matches!(
                store.delete_secret(invalid).await.unwrap_err(),
                EchoError::Configuration { .. }
            ));
            assert!(matches!(
                store.has_secret(invalid).await.unwrap_err(),
                EchoError::Configuration { .. }
            ));
        }

        // Backward compatibility: save_api_key maps to "gemini_api_key"
        store
            .save_api_key("AIzaSyGeminiKey1234567890")
            .await
            .unwrap();
        assert_eq!(
            store.load_secret(KEYRING_ENTRY).await.unwrap().as_deref(),
            Some("AIzaSyGeminiKey1234567890")
        );

        // Multiple provider secrets are isolated
        store
            .save_secret("openai_default", "sk-openai-1234567890")
            .await
            .unwrap();
        store
            .save_secret("anthropic_default", "sk-ant-1234567890")
            .await
            .unwrap();

        assert!(store.has_secret("openai_default").await.unwrap());
        assert!(store.has_secret("anthropic_default").await.unwrap());
        assert!(!store.has_secret("groq_default").await.unwrap());
        assert_eq!(
            store
                .load_secret("openai_default")
                .await
                .unwrap()
                .as_deref(),
            Some("sk-openai-1234567890")
        );
        assert_eq!(
            store
                .load_secret("anthropic_default")
                .await
                .unwrap()
                .as_deref(),
            Some("sk-ant-1234567890")
        );

        // Deleting one provider key does not affect others or gemini_api_key
        store.delete_secret("openai_default").await.unwrap();
        assert!(!store.has_secret("openai_default").await.unwrap());
        assert!(store.has_secret("anthropic_default").await.unwrap());
        assert!(store.has_api_key().await.unwrap());
    }
}
