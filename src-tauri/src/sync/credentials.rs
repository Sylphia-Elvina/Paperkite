use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{PaperkiteError, PaperkiteResult};

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
const SERVICE_NAME: &str = "io.paperkite.app.webdav";

/// Abstraction for storing WebDAV secrets in the OS secure credential store.
/// Secrets are NEVER written to workspace JSON files or uploaded to remote storage.
pub trait CredentialStore: Send + Sync {
    fn set_password(&self, account: &str, password: &str) -> PaperkiteResult<()>;
    fn get_password(&self, account: &str) -> PaperkiteResult<Option<String>>;
    fn delete_password(&self, account: &str) -> PaperkiteResult<()>;
}

/// Platform-native credential store backed by Windows Credential Manager / macOS Keychain / Linux Secret Service.
#[derive(Debug, Default)]
pub struct SystemCredentialStore;

impl SystemCredentialStore {
    pub fn account_key(endpoint: &str, username: &str) -> String {
        let norm_ep = endpoint.trim().trim_end_matches('/').to_lowercase();
        let norm_user = username.trim().to_lowercase();
        format!("{norm_user}@{norm_ep}")
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
impl CredentialStore for SystemCredentialStore {
    fn set_password(&self, account: &str, password: &str) -> PaperkiteResult<()> {
        if account.trim().is_empty() {
            return Err(PaperkiteError::InvalidInput("凭证账号标识不能为空".into()));
        }
        let entry = keyring::Entry::new(SERVICE_NAME, account)
            .map_err(|e| PaperkiteError::Sync(format!("无法访问系统安全凭证库: {e}")))?;
        entry
            .set_password(password)
            .map_err(|e| PaperkiteError::Sync(format!("写入系统安全凭证失败: {e}")))?;
        Ok(())
    }

    fn get_password(&self, account: &str) -> PaperkiteResult<Option<String>> {
        if account.trim().is_empty() {
            return Ok(None);
        }
        let entry = keyring::Entry::new(SERVICE_NAME, account)
            .map_err(|e| PaperkiteError::Sync(format!("无法访问系统安全凭证库: {e}")))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(PaperkiteError::Sync(format!("读取系统安全凭证失败: {e}"))),
        }
    }

    fn delete_password(&self, account: &str) -> PaperkiteResult<()> {
        if account.trim().is_empty() {
            return Ok(());
        }
        let entry = keyring::Entry::new(SERVICE_NAME, account)
            .map_err(|e| PaperkiteError::Sync(format!("无法访问系统安全凭证库: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(PaperkiteError::Sync(format!("清除系统安全凭证失败: {e}"))),
        }
    }
}

#[cfg(target_os = "android")]
impl CredentialStore for SystemCredentialStore {
    fn set_password(&self, account: &str, password: &str) -> PaperkiteResult<()> {
        if account.trim().is_empty() {
            return Err(PaperkiteError::InvalidInput("凭证账号标识不能为空".into()));
        }
        tauri_plugin_paperkite_keystore::set_password(account, password)
            .map_err(|e| PaperkiteError::Sync(format!("写入 Android Keystore 失败: {e}")))
    }

    fn get_password(&self, account: &str) -> PaperkiteResult<Option<String>> {
        if account.trim().is_empty() {
            return Ok(None);
        }
        tauri_plugin_paperkite_keystore::get_password(account)
            .map_err(|e| PaperkiteError::Sync(format!("读取 Android Keystore 失败: {e}")))
    }

    fn delete_password(&self, account: &str) -> PaperkiteResult<()> {
        if account.trim().is_empty() {
            return Ok(());
        }
        tauri_plugin_paperkite_keystore::delete_password(account)
            .map_err(|e| PaperkiteError::Sync(format!("清除 Android Keystore 失败: {e}")))
    }
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux",
    target_os = "android"
)))]
impl CredentialStore for SystemCredentialStore {
    fn set_password(&self, _account: &str, _password: &str) -> PaperkiteResult<()> {
        Err(PaperkiteError::Sync(
            "当前平台尚未接入系统安全凭证库".into(),
        ))
    }

    fn get_password(&self, _account: &str) -> PaperkiteResult<Option<String>> {
        Ok(None)
    }

    fn delete_password(&self, _account: &str) -> PaperkiteResult<()> {
        Ok(())
    }
}

/// In-memory credential store for deterministic unit and integration testing.
#[derive(Debug, Default)]
pub struct MemoryCredentialStore {
    inner: Mutex<HashMap<String, String>>,
}

impl CredentialStore for MemoryCredentialStore {
    fn set_password(&self, account: &str, password: &str) -> PaperkiteResult<()> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| PaperkiteError::Sync("内存凭证锁异常".into()))?;
        guard.insert(account.to_string(), password.to_string());
        Ok(())
    }

    fn get_password(&self, account: &str) -> PaperkiteResult<Option<String>> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| PaperkiteError::Sync("内存凭证锁异常".into()))?;
        Ok(guard.get(account).cloned())
    }

    fn delete_password(&self, account: &str) -> PaperkiteResult<()> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| PaperkiteError::Sync("内存凭证锁异常".into()))?;
        guard.remove(account);
        Ok(())
    }
}
