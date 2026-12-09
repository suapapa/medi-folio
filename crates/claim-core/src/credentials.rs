//! macOS Keychain-backed credential store for optional OpenAI-compatible API keys.

use crate::error::{CoreError, recover_mutex};
use std::collections::HashMap;
use std::sync::Mutex;

const KEYRING_SERVICE: &str = "dev.homin.medi-folio";
const OPENAI_ACCOUNT: &str = "openai:api_key";

/// Stores API secrets exclusively in macOS Keychain, never in `config.json`.
pub struct CredentialStore {
    cache: Mutex<HashMap<String, String>>,
}

impl Default for CredentialStore {
    fn default() -> Self {
        Self {
            cache: Mutex::new(HashMap::new()),
        }
    }
}

impl CredentialStore {
    pub fn get_openai_api_key(&self) -> Option<String> {
        self.get_secret(OPENAI_ACCOUNT)
    }

    pub fn set_openai_api_key(&self, value: &str) -> Result<(), CoreError> {
        self.set_secret(OPENAI_ACCOUNT, value)
    }

    fn get_secret(&self, account: &str) -> Option<String> {
        {
            let guard = recover_mutex(&self.cache, "credential_cache");
            if let Some(val) = guard.get(account) {
                return (!val.trim().is_empty()).then(|| val.clone());
            }
        }
        let val = read_keyring(account).unwrap_or_default();
        recover_mutex(&self.cache, "credential_cache").insert(account.to_string(), val.clone());
        (!val.trim().is_empty()).then_some(val)
    }

    fn set_secret(&self, account: &str, value: &str) -> Result<(), CoreError> {
        let trimmed = value.trim().to_string();
        write_keyring(account, &trimmed)?;
        recover_mutex(&self.cache, "credential_cache").insert(account.to_string(), trimmed);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn read_keyring(account: &str) -> Result<String, CoreError> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account)
        .map_err(|e| CoreError::Config(format!("Keychain 오류: {e}")))?;
    match entry.get_password() {
        Ok(pw) => Ok(pw),
        Err(keyring::Error::NoEntry) => Ok(String::new()),
        Err(e) => Err(CoreError::Config(format!("Keychain 읽기 실패: {e}"))),
    }
}

#[cfg(not(target_os = "macos"))]
fn read_keyring(_account: &str) -> Result<String, CoreError> {
    Ok(String::new())
}

#[cfg(target_os = "macos")]
fn write_keyring(account: &str, value: &str) -> Result<(), CoreError> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account)
        .map_err(|e| CoreError::Config(format!("Keychain 오류: {e}")))?;
    if value.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(CoreError::Config(format!("Keychain 삭제 실패: {e}"))),
        }
    } else {
        entry
            .set_password(value)
            .map_err(|e| CoreError::Config(format!("Keychain 저장 실패: {e}")))
    }
}

#[cfg(not(target_os = "macos"))]
fn write_keyring(_account: &str, _value: &str) -> Result<(), CoreError> {
    Ok(())
}
