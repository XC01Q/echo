use async_trait::async_trait;
use echo_core::{EchoError, Result};
use std::sync::{Arc, RwLock};
use tracing::{debug, info};

pub const KEYRING_SERVICE: &str = "echo-ai";
pub const KEYRING_ENTRY: &str = "gemini_api_key";

/// Windows Credential Manager `CRED_MAX_CREDENTIAL_BLOB_SIZE` limit (2,560 bytes in UTF-16LE).
pub const WINDOWS_MAX_CREDENTIAL_BLOB_BYTES: usize = 2560;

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

/// Abstract secret storage backend for the Gemini API key.
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn save_api_key(&self, api_key: &str) -> Result<()>;
    async fn load_api_key(&self) -> Result<Option<String>>;
    async fn delete_api_key(&self) -> Result<()>;
    async fn has_api_key(&self) -> Result<bool>;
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
        let validated = validate_api_key(api_key)?;
        let masked = mask_api_key(&validated);
        let service = self.service.clone();
        let entry_name = self.entry.clone();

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

        info!(masked = %masked, "Saved API key to OS keyring");
        Ok(())
    }

    async fn load_api_key(&self) -> Result<Option<String>> {
        let service = self.service.clone();
        let entry_name = self.entry.clone();

        tokio::task::spawn_blocking(move || {
            let entry =
                keyring::Entry::new(&service, &entry_name).map_err(|e| EchoError::Storage {
                    message: format!("Failed to open OS keyring entry: {e}"),
                })?;
            match entry.get_password() {
                Ok(secret) => {
                    debug!("Loaded API key from OS keyring");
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

    async fn delete_api_key(&self) -> Result<()> {
        let service = self.service.clone();
        let entry_name = self.entry.clone();

        tokio::task::spawn_blocking(move || {
            let entry =
                keyring::Entry::new(&service, &entry_name).map_err(|e| EchoError::Storage {
                    message: format!("Failed to open OS keyring entry: {e}"),
                })?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {
                    info!("Deleted API key from OS keyring");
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

    async fn has_api_key(&self) -> Result<bool> {
        Ok(self.load_api_key().await?.is_some())
    }
}

/// In-memory secret store for unit and integration tests without touching the OS keyring.
#[derive(Debug, Default, Clone)]
pub struct InMemorySecretStore {
    secret: Arc<RwLock<Option<String>>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SecretStore for InMemorySecretStore {
    async fn save_api_key(&self, api_key: &str) -> Result<()> {
        let validated = validate_api_key(api_key)?;
        let masked = mask_api_key(&validated);
        let mut guard = self.secret.write().expect("secret lock");
        *guard = Some(validated);
        debug!(masked = %masked, "Saved API key in memory store");
        Ok(())
    }

    async fn load_api_key(&self) -> Result<Option<String>> {
        let guard = self.secret.read().expect("secret lock");
        Ok(guard.clone())
    }

    async fn delete_api_key(&self) -> Result<()> {
        let mut guard = self.secret.write().expect("secret lock");
        *guard = None;
        Ok(())
    }

    async fn has_api_key(&self) -> Result<bool> {
        let guard = self.secret.read().expect("secret lock");
        Ok(guard.is_some())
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
}
