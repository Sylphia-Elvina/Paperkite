use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use chrono::{DateTime, Utc};
use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::sync::{DeviceInfo, SyncFileEntry, SyncManifest};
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
    #[serde(default = "default_true")]
    pub confirm_before_pull: bool,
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
            confirm_before_pull: true,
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
        !self.endpoint.trim().is_empty()
            && !self.username.trim().is_empty()
            && normalize_remote_base_path(&self.remote_base_path).is_ok()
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
    pub confirm_before_pull: bool,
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
    #[serde(default = "default_true")]
    pub confirm_before_pull: bool,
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
    /// Remote manifest entries captured when strict conflict copies were created,
    /// keyed by conflict copy relative POSIX path, enabling exact offline baseline alignment.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pending_conflicts: BTreeMap<String, SyncFileEntry>,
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
            pending_conflicts: BTreeMap::new(),
            extensions: Extensions::new(),
        }
    }
}

fn is_local_or_private_host(host: &str) -> bool {
    let stripped = host.trim_matches(|c| c == '[' || c == ']');
    if let Ok(ip) = stripped.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback() || v4.is_private() || v4.is_link_local()
            }
            std::net::IpAddr::V6(v6) => {
                if v6.is_loopback() {
                    return true;
                }
                let seg0 = v6.segments()[0];
                let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
                let is_link_local = (seg0 & 0xffc0) == 0xfe80;
                let is_private_mapped = v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_private() || v4.is_link_local());
                is_unique_local || is_link_local || is_private_mapped
            }
        };
    }
    let lower = stripped.trim_end_matches('.').to_ascii_lowercase();
    lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".lan")
}

pub fn normalize_endpoint(raw: &str) -> PaperkiteResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(PaperkiteError::InvalidInput("WebDAV 地址包含非法控制字符".into()));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| PaperkiteError::InvalidInput("WebDAV 地址格式无效，请输入完整 URL".into()))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(PaperkiteError::InvalidInput(
            "WebDAV 地址不允许内嵌账号或密码，请在下方表单中填写".into(),
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(PaperkiteError::InvalidInput(
            "WebDAV 地址不允许包含查询参数或锚点".into(),
        ));
    }
    let Some(host) = parsed.host_str().filter(|h| !h.is_empty()) else {
        return Err(PaperkiteError::InvalidInput("WebDAV 地址缺少有效主机名".into()));
    };
    match parsed.scheme() {
        "https" => {}
        "http" => {
            if !is_local_or_private_host(host) {
                return Err(PaperkiteError::InvalidInput(
                    "公网 WebDAV 地址必须使用 HTTPS 加密传输（纯 HTTP 仅允许本机或局域网 NAS）"
                        .into(),
                ));
            }
        }
        _ => {
            return Err(PaperkiteError::InvalidInput(
                "WebDAV 地址必须以 https:// 或 http:// 开头".into(),
            ));
        }
    }
    Ok(parsed.as_str().trim_end_matches('/').to_string())
}

pub fn normalize_remote_base_path(raw: &str) -> PaperkiteResult<String> {
    let cleaned = raw
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string();
    if cleaned.chars().any(|c| c.is_control()) {
        return Err(PaperkiteError::InvalidInput(
            "云端同步目录包含非法控制字符".into(),
        ));
    }
    let segments: Vec<&str> = cleaned
        .split('/')
        .map(str::trim)
        .filter(|seg| !seg.is_empty())
        .collect();
    if segments.is_empty() {
        return Err(PaperkiteError::InvalidInput(
            "云端同步目录不能为空，请填写专属同步目录名（如 Paperkite）".into(),
        ));
    }
    if segments.iter().any(|seg| *seg == "." || *seg == "..") {
        return Err(PaperkiteError::InvalidInput(
            "云端同步目录不允许包含 . 或 ..".into(),
        ));
    }
    Ok(segments.join("/"))
}

fn is_same_origin(a: &str, b: &str) -> bool {
    let (Ok(ua), Ok(ub)) = (Url::parse(a), Url::parse(b)) else {
        return false;
    };
    ua.scheme() == ub.scheme()
        && ua.host_str().map(|h| h.to_ascii_lowercase())
            == ub.host_str().map(|h| h.to_ascii_lowercase())
        && ua.port_or_known_default() == ub.port_or_known_default()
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
            confirm_before_pull: input.confirm_before_pull,
            debounce_secs: input.debounce_secs.clamp(5, 120),
            min_interval_secs: input.min_interval_secs.clamp(15, 600),
            extensions: prev.extensions.clone(),
        };

        let old_key = prev.credential_account();
        let new_key = next.credential_account();
        let target_changed = prev.endpoint != next.endpoint
            || prev.remote_base_path != next.remote_base_path
            || prev.username != next.username;

        let mut keys_to_delete_after_save: Vec<String> = Vec::new();

        if input.clear_password {
            if prev.is_configured() {
                keys_to_delete_after_save.push(old_key.clone());
            }
            if next.is_configured() && new_key != old_key {
                keys_to_delete_after_save.push(new_key.clone());
            }
        } else if let Some(raw_pw) = input.password.filter(|p| !p.is_empty()) {
            if !next.is_configured() {
                return Err(PaperkiteError::InvalidInput(
                    "保存密码前请先填写 WebDAV 地址与用户名".into(),
                ));
            }
            creds.set_password(&new_key, &raw_pw)?;
            if prev.is_configured() && old_key != new_key {
                keys_to_delete_after_save.push(old_key.clone());
            }
        } else if prev.is_configured()
            && next.is_configured()
            && old_key != new_key
            && is_same_origin(&prev.endpoint, &next.endpoint)
            && prev.username.trim() == next.username.trim()
        {
            // Only migrate existing password across same-origin endpoints with the same username
            // (never cross-origin, HTTPS -> HTTP, or across different accounts).
            if let Some(existing_pw) = creds.get_password(&old_key)? {
                creds.set_password(&new_key, &existing_pw)?;
                keys_to_delete_after_save.push(old_key.clone());
            }
        }

        atomic_write_json(&self.sync_config_path(), &next)?;
        if target_changed {
            self.reset_sync_baseline()?;
        }
        for key in keys_to_delete_after_save {
            let _ = creds.delete_password(&key);
        }
        self.get_sync_config_view(creds)
    }

    pub fn reset_sync_baseline(&self) -> PaperkiteResult<()> {
        let _ws_guard = self.lock_workspace();
        let state_path = self.sync_state_path();
        if state_path.exists() {
            fs::remove_file(&state_path)?;
        }
        let bases_dir = self.sync_bases_dir();
        if bases_dir.exists() {
            fs::remove_dir_all(&bases_dir)?;
        }
        Ok(())
    }

    pub fn disable_sync_enabled(&self) -> PaperkiteResult<()> {
        let _ws_guard = self.lock_workspace();
        let mut cfg = self.load_sync_config()?;
        if cfg.enabled {
            cfg.enabled = false;
            atomic_write_json(&self.sync_config_path(), &cfg)?;
        }
        Ok(())
    }

    pub fn disable_auto_sync(&self) -> PaperkiteResult<()> {
        let _ws_guard = self.lock_workspace();
        let mut cfg = self.load_sync_config()?;
        if cfg.auto_sync {
            cfg.auto_sync = false;
            atomic_write_json(&self.sync_config_path(), &cfg)?;
        }
        Ok(())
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
            confirm_before_pull: cfg.confirm_before_pull,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_sync_config_without_confirm_before_pull_defaults_to_true() {
        let legacy_json = r#"{
            "schemaVersion": 1,
            "enabled": true,
            "provider": "webdav",
            "endpoint": "https://dav.example.com/dav",
            "remoteBasePath": "Paperkite",
            "username": "tester",
            "autoSync": true,
            "syncOnStartup": true,
            "syncOnTyping": true,
            "debounceSecs": 15,
            "minIntervalSecs": 60
        }"#;
        let parsed: SyncConfig = serde_json::from_str(legacy_json).unwrap();
        assert!(parsed.confirm_before_pull);
        assert!(parsed.enabled);
        assert!(parsed.auto_sync);
    }
}
