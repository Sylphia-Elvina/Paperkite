use std::collections::BTreeMap;
use std::path::PathBuf;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::sync::{DeviceInfo, SyncManifest};
use crate::models::{default_schema_version, Extensions, SCHEMA_VERSION};
use crate::storage::{atomic_write_json, new_prefixed_id, read_json_file, WorkspaceStore};
use crate::sync::credentials::{CredentialStore, SystemCredentialStore};

fn default_provider() -> String {
    "webdav".to_string()
}

fn default_remote_base_path() -> String {
    "Paperkite".to_string()
}

fn default_debounce_secs() -> u64 {
    15
}

fn default_min_interval_secs() -> u64 {
    60
}

fn default_true() -> bool {
    true
}

/// Local-only WebDAV sync configuration persisted in `.paperkite/sync-config.json`.
/// Never contains passwords or secrets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default = "default_remote_base_path")]
    pub remote_base_path: String,
    #[serde(default)]
    pub username: String,
    #[serde(default = "default_true")]
    pub auto_sync: bool,
    #[serde(default = "default_true")]
    pub sync_on_typing: bool,
    #[serde(default = "default_debounce_secs")]
    pub debounce_secs: u64,
    #[serde(default = "default_min_interval_secs")]
    pub min_interval_secs: u64,
    #[serde(default)]
    pub extensions: Extensions,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: false,
            provider: default_provider(),
            endpoint: String::new(),
            remote_base_path: default_remote_base_path(),
            username: String::new(),
            auto_sync: true,
            sync_on_typing: true,
            debounce_secs: default_debounce_secs(),
            min_interval_secs: default_min_interval_secs(),
            extensions: Extensions::new(),
        }
    }
}

impl SyncConfig {
    pub fn credential_account(&self) -> String {
        SystemCredentialStore::account_key(&self.endpoint, &self.username)
    }

    pub fn is_configured(&self) -> bool {
        !self.endpoint.trim().is_empty() && !self.username.trim().is_empty()
    }
}

/// Safe view returned to the frontend (never exposes raw passwords).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfigView {
    pub enabled: bool,
    pub provider: String,
    pub endpoint: String,
    pub remote_base_path: String,
    pub username: String,
    pub has_password: bool,
    pub auto_sync: bool,
    pub sync_on_typing: bool,
    pub debounce_secs: u64,
    pub min_interval_secs: u64,
    pub device: DeviceInfo,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub last_rev: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSyncConfigInput {
    pub enabled: bool,
    pub endpoint: String,
    pub remote_base_path: String,
    pub username: String,
    /// When `Some(non_empty)`, updates the OS credential store.
    /// When `None` or empty, keeps existing stored password unless `clear_password` is true.
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub clear_password: bool,
    #[serde(default = "default_true")]
    pub auto_sync: bool,
    #[serde(default = "default_true")]
    pub sync_on_typing: bool,
    #[serde(default = "default_debounce_secs")]
    pub debounce_secs: u64,
    #[serde(default = "default_min_interval_secs")]
    pub min_interval_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSyncConnectionInput {
    pub endpoint: String,
    pub remote_base_path: String,
    pub username: String,
    #[serde(default)]
    pub password: Option<String>,
}

/// Persisted baseline state in `.paperkite/sync-state.json` (never synced to cloud).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSyncState {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub base_manifest: SyncManifest,
    #[serde(default)]
    pub last_remote_etag: Option<String>,
    #[serde(default)]
    pub last_synced_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub consecutive_failures: u32,
    #[serde(default)]
    pub next_retry_after: Option<DateTime<Utc>>,
    #[serde(default)]
    pub extensions: Extensions,
}

impl Default for LocalSyncState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            base_manifest: SyncManifest {
                schema_version: SCHEMA_VERSION,
                rev: 0,
                updated_at: DateTime::<Utc>::from_timestamp(0, 0).unwrap_or_else(Utc::now),
                files: BTreeMap::new(),
                extensions: Extensions::new(),
            },
            last_remote_etag: None,
            last_synced_at: None,
            consecutive_failures: 0,
            next_retry_after: None,
            extensions: Extensions::new(),
        }
    }
}

pub fn normalize_endpoint(raw: &str) -> PaperkiteResult<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err(PaperkiteError::InvalidInput(
            "WebDAV 地址必须以 https:// 或 http:// 开头".into(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn normalize_remote_base_path(raw: &str) -> PaperkiteResult<String> {
    let cleaned = raw
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string();
    if cleaned.split('/').any(|seg| seg == "..") {
        return Err(PaperkiteError::InvalidInput("远程目录路径不允许包含 ..".into()));
    }
    Ok(cleaned)
}

impl WorkspaceStore {
    pub fn paperkite_local_dir(&self) -> PathBuf {
        self.root().join(".paperkite")
    }

    pub fn device_info_path(&self) -> PathBuf {
        self.paperkite_local_dir().join("device.json")
    }

    pub fn sync_config_path(&self) -> PathBuf {
        self.paperkite_local_dir().join("sync-config.json")
    }

    pub fn sync_state_path(&self) -> PathBuf {
        self.paperkite_local_dir().join("sync-state.json")
    }

    pub fn get_or_create_device_info(&self) -> PaperkiteResult<DeviceInfo> {
        let path = self.device_info_path();
        if path.exists() {
            return read_json_file(&path);
        }
        let host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| std::env::consts::OS.to_string());
        let info = DeviceInfo {
            schema_version: SCHEMA_VERSION,
            device_id: new_prefixed_id("dev"),
            device_name: host,
            platform: std::env::consts::OS.to_string(),
        };
        atomic_write_json(&path, &info)?;
        Ok(info)
    }

    pub fn load_sync_config(&self) -> PaperkiteResult<SyncConfig> {
        let path = self.sync_config_path();
        if !path.exists() {
            return Ok(SyncConfig::default());
        }
        read_json_file(&path)
    }

    pub fn save_sync_config(
        &self,
        input: SaveSyncConfigInput,
        creds: &dyn CredentialStore,
    ) -> PaperkiteResult<SyncConfigView> {
        let prev = self.load_sync_config()?;
        let endpoint = normalize_endpoint(&input.endpoint)?;
        let remote_base_path = normalize_remote_base_path(&input.remote_base_path)?;
        let username = input.username.trim().to_string();

        if input.enabled && (endpoint.is_empty() || username.is_empty()) {
            return Err(PaperkiteError::InvalidInput(
                "启用 WebDAV 同步前请先填写服务器地址与用户名".into(),
            ));
        }

        let next = SyncConfig {
            schema_version: SCHEMA_VERSION,
            enabled: input.enabled,
            provider: "webdav".to_string(),
            endpoint,
            remote_base_path,
            username,
            auto_sync: input.auto_sync,
            sync_on_typing: input.sync_on_typing,
            debounce_secs: input.debounce_secs.clamp(5, 120),
            min_interval_secs: input.min_interval_secs.clamp(15, 600),
            extensions: prev.extensions.clone(),
        };

        let old_key = prev.credential_account();
        let new_key = next.credential_account();

        if input.clear_password {
            if prev.is_configured() {
                let _ = creds.delete_password(&old_key);
            }
            if next.is_configured() {
                let _ = creds.delete_password(&new_key);
            }
        } else if let Some(raw_pw) = input.password.filter(|p| !p.is_empty()) {
            if !next.is_configured() {
                return Err(PaperkiteError::InvalidInput(
                    "保存密码前请先填写 WebDAV 地址与用户名".into(),
                ));
            }
            creds.set_password(&new_key, &raw_pw)?;
            if prev.is_configured() && old_key != new_key {
                let _ = creds.delete_password(&old_key);
            }
        } else if prev.is_configured() && next.is_configured() && old_key != new_key {
            // Migrate existing password when endpoint or username changes.
            if let Some(existing_pw) = creds.get_password(&old_key)? {
                creds.set_password(&new_key, &existing_pw)?;
                let _ = creds.delete_password(&old_key);
            }
        }

        atomic_write_json(&self.sync_config_path(), &next)?;
        self.get_sync_config_view(creds)
    }

    pub fn get_sync_config_view(&self, creds: &dyn CredentialStore) -> PaperkiteResult<SyncConfigView> {
        let cfg = self.load_sync_config()?;
        let device = self.get_or_create_device_info()?;
        let state = self.load_sync_state()?;
        let has_password = if cfg.is_configured() {
            creds.get_password(&cfg.credential_account())?.is_some()
        } else {
            false
        };
        Ok(SyncConfigView {
            enabled: cfg.enabled,
            provider: cfg.provider,
            endpoint: cfg.endpoint,
            remote_base_path: cfg.remote_base_path,
            username: cfg.username,
            has_password,
            auto_sync: cfg.auto_sync,
            sync_on_typing: cfg.sync_on_typing,
            debounce_secs: cfg.debounce_secs,
            min_interval_secs: cfg.min_interval_secs,
            device,
            last_synced_at: state.last_synced_at,
            last_rev: state.base_manifest.rev,
        })
    }

    pub fn load_sync_state(&self) -> PaperkiteResult<LocalSyncState> {
        let path = self.sync_state_path();
        if !path.exists() {
            return Ok(LocalSyncState::default());
        }
        read_json_file(&path)
    }

    pub fn save_sync_state(&self, state: &LocalSyncState) -> PaperkiteResult<()> {
        atomic_write_json(&self.sync_state_path(), state)
    }
}
