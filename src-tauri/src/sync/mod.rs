pub mod config;
pub mod conflict;
pub mod credentials;
pub mod engine;
pub mod linkage;
pub mod merge;
pub mod path_filter;
pub mod preview;
pub mod webdav;

use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::sync::SyncManifest;
use crate::storage::WorkspaceStore;
use crate::sync::config::{
    normalize_endpoint, normalize_remote_base_path, SaveSyncConfigInput, SyncConfigView,
    TestSyncConnectionInput,
};
use crate::sync::conflict::{ConflictItem, ConflictResolutionChoice};
use crate::sync::credentials::{CredentialStore, SystemCredentialStore};
use crate::sync::engine::{run_incremental_sync_with_cache, SyncReport};
#[cfg(test)]
use crate::sync::engine::run_incremental_sync;
use crate::sync::path_filter::{is_valid_blob_remote_key, SyncHashCache};
use crate::sync::preview::{
    build_item_detail, build_pending_sync_zip_artifact, commit_pending_plan_with_provider,
    prepare_sync_plan_with_provider, PendingSyncItemDetail, PendingSyncPlan, PendingSyncSummary,
    PreviewLimits, SyncPrepareOutcome,
};
use crate::sync::webdav::WebDavProvider;
use crate::transfer::StagedExportArtifact;

const DEFAULT_PRUNE_GRACE_HOURS: u64 = 24;
const MAX_PRUNE_GRACE_HOURS: u64 = 8760;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteBlobEntry {
    pub remote_key: String,
    pub size_bytes: Option<u64>,
    pub last_modified: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneRemoteBlobsReport {
    pub scanned: usize,
    pub referenced: usize,
    pub deleted: usize,
    pub freed_bytes: u64,
    pub skipped_recent: usize,
    pub skipped_unknown_time: usize,
    pub failed: usize,
    #[serde(default)]
    pub pruned_tombstones: usize,
    pub grace_hours: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClearRemoteSyncResult {
    pub remote_path: String,
    pub baseline_reset: bool,
    pub sync_disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStorageUsage {
    pub manifest_exists: bool,
    pub manifest_bytes: u64,
    pub total_bytes: u64,
    pub total_objects: usize,
    pub active_bytes: u64,
    pub active_objects: usize,
    pub stale_bytes: u64,
    pub stale_objects: usize,
    pub prunable_bytes: u64,
    pub prunable_objects: usize,
    pub grace_hours: u64,
}

/// Remote storage abstraction for BYOS synchronization.
/// Phase 2 implements `WebDavProvider`; future providers (S3, Git, etc.) reuse the same trait.
pub trait SyncProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;
    fn test_connection(&self) -> PaperkiteResult<String>;
    fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>>;
    fn put_manifest(
        &self,
        manifest: &SyncManifest,
        expected_etag: Option<&str>,
        create_only: bool,
    ) -> PaperkiteResult<Option<String>>;
    fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>>;
    fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()>;
    fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()>;
    fn delete_remote_root(&self) -> PaperkiteResult<()> {
        Err(PaperkiteError::Sync("当前同步提供方不支持清空云端目录".into()))
    }
    fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>>;
    /// Returns the server's latest observed UTC time (from HTTP `Date` header), if available.
    fn last_server_time(&self) -> Option<DateTime<Utc>> {
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConnectionTestResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusSnapshot {
    pub enabled: bool,
    pub configured: bool,
    pub state: String,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub last_rev: u64,
    pub conflict_count: usize,
    pub consecutive_failures: u32,
    pub next_retry_after: Option<DateTime<Utc>>,
    pub has_pending_pull: bool,
    pub pending_pull_count: usize,
}

struct SyncActivityGuard {
    activity: Arc<(Mutex<bool>, Condvar)>,
}

impl Drop for SyncActivityGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.activity;
        let mut busy = lock.lock().unwrap_or_else(|e| e.into_inner());
        *busy = false;
        cvar.notify_all();
    }
}

/// Process-wide coordinator that serializes sync runs and manages credential lookups.
#[derive(Debug, Clone, Default)]
pub struct SyncManager {
    run_lock: Arc<Mutex<()>>,
    activity: Arc<(Mutex<bool>, Condvar)>,
    hash_cache: Arc<Mutex<SyncHashCache>>,
    pending_plan: Arc<Mutex<Option<PendingSyncPlan>>>,
}

impl SyncManager {
    pub fn new() -> Self {
        Self {
            run_lock: Arc::new(Mutex::new(())),
            activity: Arc::new((Mutex::new(false), Condvar::new())),
            hash_cache: Arc::new(Mutex::new(SyncHashCache::new())),
            pending_plan: Arc::new(Mutex::new(None)),
        }
    }

    fn clear_pending_plan_inner(&self) {
        let mut guard = self
            .pending_plan
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    fn ensure_no_unresolved_conflicts(store: &WorkspaceStore) -> PaperkiteResult<()> {
        let pending = conflict::count_conflicts(store, None)?;
        if pending > 0 {
            return Err(PaperkiteError::SyncConflictsPending(format!(
                "当前有 {pending} 处未解决的同步冲突，请先在冲突窗口中完成二选一后再继续同步"
            )));
        }
        Ok(())
    }

    fn build_webdav_provider(&self, store: &WorkspaceStore) -> PaperkiteResult<WebDavProvider> {
        let cfg = store.load_sync_config()?;
        if !cfg.enabled || !cfg.is_configured() {
            return Err(PaperkiteError::InvalidInput(
                "请先在同步设置中启用并配置 WebDAV".into(),
            ));
        }
        let creds = SystemCredentialStore;
        let password = creds
            .get_password(&cfg.credential_account())?
            .ok_or_else(|| {
                PaperkiteError::Sync("系统安全凭证库中未找到 WebDAV 密码，请重新保存配置".into())
            })?;
        WebDavProvider::new(
            cfg.endpoint,
            cfg.remote_base_path,
            cfg.username,
            password,
        )
    }

    fn mark_active(&self) -> SyncActivityGuard {
        let (lock, _) = &*self.activity;
        let mut busy = lock.lock().unwrap_or_else(|e| e.into_inner());
        *busy = true;
        SyncActivityGuard {
            activity: self.activity.clone(),
        }
    }

    /// Waits up to `timeout` for any in-flight sync or conflict resolution to finish.
    pub fn wait_until_idle(&self, timeout: std::time::Duration) {
        let (lock, cvar) = &*self.activity;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = cvar.wait_timeout_while(guard, timeout, |busy| *busy);
    }

    pub fn get_config(&self, store: &WorkspaceStore) -> PaperkiteResult<SyncConfigView> {
        let creds = SystemCredentialStore;
        store.get_sync_config_view(&creds)
    }

    pub fn save_config(
        &self,
        store: &WorkspaceStore,
        input: SaveSyncConfigInput,
    ) -> PaperkiteResult<SyncConfigView> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();
        let creds = SystemCredentialStore;
        let view = store.save_sync_config(input, &creds)?;
        self.clear_pending_plan_inner();
        Ok(view)
    }

    pub fn reset_sync_baseline(&self, store: &WorkspaceStore) -> PaperkiteResult<()> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();
        self.clear_pending_plan_inner();
        store.reset_sync_baseline()
    }

    pub fn test_connection(
        &self,
        store: &WorkspaceStore,
        input: Option<TestSyncConnectionInput>,
    ) -> PaperkiteResult<SyncConnectionTestResult> {
        let _guard = self.run_lock.try_lock().map_err(|err| match err {
            std::sync::TryLockError::WouldBlock => {
                PaperkiteError::Sync("当前正在执行同步或云端维护，请稍后再试".into())
            }
            std::sync::TryLockError::Poisoned(_) => PaperkiteError::Sync("同步互斥锁异常".into()),
        })?;
        let _active = self.mark_active();
        let creds = SystemCredentialStore;
        let (endpoint, remote_base_path, username, password) = match input {
            Some(inp) => {
                let ep = normalize_endpoint(&inp.endpoint)?;
                let base = normalize_remote_base_path(&inp.remote_base_path)?;
                let user = inp.username.trim().to_string();
                let pw = match inp.password.filter(|p| !p.is_empty()) {
                    Some(p) => p,
                    None => {
                        let key = SystemCredentialStore::account_key(&ep, &user);
                        creds.get_password(&key)?.ok_or_else(|| {
                            PaperkiteError::InvalidInput("请输入 WebDAV 应用密码".into())
                        })?
                    }
                };
                (ep, base, user, pw)
            }
            None => {
                let cfg = store.load_sync_config()?;
                if !cfg.is_configured() {
                    return Err(PaperkiteError::InvalidInput("尚未配置 WebDAV 参数".into()));
                }
                let pw = creds
                    .get_password(&cfg.credential_account())?
                    .ok_or_else(|| PaperkiteError::InvalidInput("未找到已保存的 WebDAV 密码".into()))?;
                (cfg.endpoint, cfg.remote_base_path, cfg.username, pw)
            }
        };

        let provider = WebDavProvider::new(endpoint, remote_base_path, username, password)?;
        match provider.test_connection() {
            Ok(msg) => Ok(SyncConnectionTestResult {
                ok: true,
                message: msg,
            }),
            Err(err) => Ok(SyncConnectionTestResult {
                ok: false,
                message: err.to_string(),
            }),
        }
    }

    pub fn get_status(&self, store: &WorkspaceStore) -> PaperkiteResult<SyncStatusSnapshot> {
        let cfg = store.load_sync_config()?;
        let state = store.load_sync_state()?;
        let conflict_count = conflict::count_conflicts(store, None)?;
        let pending_pull_count = {
            let guard = self
                .pending_plan
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard.as_ref().map(|p| p.summary.items.len()).unwrap_or(0)
        };
        let has_pending_pull = pending_pull_count > 0;
        let configured = cfg.is_configured();
        let status_str = if !cfg.enabled || !configured {
            "unconfigured"
        } else if conflict_count > 0 {
            "conflict"
        } else if has_pending_pull {
            "pending_pull"
        } else if state
            .next_retry_after
            .map(|t| t > Utc::now())
            .unwrap_or(false)
        {
            "backoff"
        } else if state.last_synced_at.is_some() {
            "synced"
        } else {
            "idle"
        };

        Ok(SyncStatusSnapshot {
            enabled: cfg.enabled,
            configured,
            state: status_str.to_string(),
            last_synced_at: state.last_synced_at,
            last_rev: state.base_manifest.rev,
            conflict_count,
            consecutive_failures: state.consecutive_failures,
            next_retry_after: state.next_retry_after,
            has_pending_pull,
            pending_pull_count,
        })
    }

    pub fn trigger_sync(&self, store: &WorkspaceStore, force: bool) -> PaperkiteResult<SyncReport> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();

        Self::ensure_no_unresolved_conflicts(store)?;

        let cfg = store.load_sync_config()?;
        if !cfg.enabled || !cfg.is_configured() {
            return Err(PaperkiteError::InvalidInput(
                "请先在同步设置中启用并配置 WebDAV".into(),
            ));
        }

        let mut local_state = store.load_sync_state()?;
        if !force {
            if let Some(until) = local_state.next_retry_after {
                if until > Utc::now() {
                    let wait = (until - Utc::now()).num_seconds().max(1) as u64;
                    return Err(PaperkiteError::RateLimited {
                        retry_after_secs: wait,
                        message: format!("同步正在退避冷却中，约 {wait} 秒后自动重试"),
                    });
                }
            }
        }

        let creds = SystemCredentialStore;
        let password = creds
            .get_password(&cfg.credential_account())?
            .ok_or_else(|| {
                PaperkiteError::Sync("系统安全凭证库中未找到 WebDAV 密码，请重新保存配置".into())
            })?;

        let device = store.get_or_create_device_info()?;
        let provider = WebDavProvider::new(
            cfg.endpoint.clone(),
            cfg.remote_base_path.clone(),
            cfg.username.clone(),
            password,
        )?;

        let mut local_hash_cache = {
            self.hash_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        };
        let sync_res = run_incremental_sync_with_cache(
            store,
            &provider,
            &device.device_id,
            Some(&mut local_hash_cache),
        );
        {
            let mut guard = self.hash_cache.lock().unwrap_or_else(|e| e.into_inner());
            *guard = local_hash_cache;
        }
        match sync_res {
            Ok(report) => {
                self.clear_pending_plan_inner();
                Ok(report)
            }
            Err(err) => {
                local_state.consecutive_failures = local_state.consecutive_failures.saturating_add(1);
                let backoff_secs = match &err {
                    PaperkiteError::RateLimited { retry_after_secs, .. } => {
                        (*retry_after_secs).clamp(1, 3600)
                    }
                    _ => (10u64 << local_state.consecutive_failures.min(5)).min(300),
                };
                local_state.next_retry_after =
                    Utc::now().checked_add_signed(Duration::seconds(backoff_secs as i64));
                let _ = store.save_sync_state(&local_state);
                Err(err)
            }
        }
    }

    pub fn prepare_sync_plan(
        &self,
        store: &WorkspaceStore,
        force: bool,
        skip_pull_if_pending: bool,
    ) -> PaperkiteResult<SyncPrepareOutcome> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();

        Self::ensure_no_unresolved_conflicts(store)?;

        let cfg = store.load_sync_config()?;
        if !cfg.enabled || !cfg.is_configured() {
            return Err(PaperkiteError::InvalidInput(
                "请先在同步设置中启用并配置 WebDAV".into(),
            ));
        }

        let mut local_state = store.load_sync_state()?;
        if !force {
            if let Some(until) = local_state.next_retry_after {
                if until > Utc::now() {
                    let wait = (until - Utc::now()).num_seconds().max(1) as u64;
                    return Err(PaperkiteError::RateLimited {
                        retry_after_secs: wait,
                        message: format!("同步正在退避冷却中，约 {wait} 秒后自动重试"),
                    });
                }
            }
        }

        let provider = self.build_webdav_provider(store)?;
        let device = store.get_or_create_device_info()?;
        let mut local_hash_cache = {
            self.hash_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        };

        let prep_res = prepare_sync_plan_with_provider(
            store,
            &provider,
            &device.device_id,
            cfg.confirm_before_pull,
            skip_pull_if_pending,
            Some(&mut local_hash_cache),
            PreviewLimits::default(),
        );
        {
            let mut guard = self.hash_cache.lock().unwrap_or_else(|e| e.into_inner());
            *guard = local_hash_cache;
        }

        match prep_res {
            Ok((outcome, plan_opt)) => {
                if let Some(plan) = plan_opt {
                    let mut plan_guard = self
                        .pending_plan
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    *plan_guard = Some(plan);
                } else if matches!(outcome, SyncPrepareOutcome::Completed { .. }) {
                    self.clear_pending_plan_inner();
                }
                Ok(outcome)
            }
            Err(err) => {
                local_state.consecutive_failures =
                    local_state.consecutive_failures.saturating_add(1);
                let backoff_secs = match &err {
                    PaperkiteError::RateLimited {
                        retry_after_secs, ..
                    } => (*retry_after_secs).clamp(1, 3600),
                    _ => (10u64 << local_state.consecutive_failures.min(5)).min(300),
                };
                local_state.next_retry_after =
                    Utc::now().checked_add_signed(Duration::seconds(backoff_secs as i64));
                let _ = store.save_sync_state(&local_state);
                Err(err)
            }
        }
    }

    pub fn get_pending_sync_summary(&self) -> Option<PendingSyncSummary> {
        let guard = self
            .pending_plan
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map(|p| p.summary.clone())
    }

    pub fn get_pending_sync_item_detail(
        &self,
        store: &WorkspaceStore,
        plan_id: &str,
        rel_path: &str,
    ) -> PaperkiteResult<PendingSyncItemDetail> {
        // Short lock: extract item metadata & cached bytes without holding any lock over network I/O
        let (meta, cached_opt) = {
            let guard = self
                .pending_plan
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let Some(plan) = guard.as_ref() else {
                return Err(PaperkiteError::SyncPlanStale(
                    "待确认的同步预览计划已失效，请重新同步".into(),
                ));
            };
            if plan.plan_id != plan_id {
                return Err(PaperkiteError::SyncPlanStale(
                    "同步预览计划已更新，请查看最新变更列表".into(),
                ));
            }
            let meta = plan.items_meta.get(rel_path).cloned().ok_or_else(|| {
                PaperkiteError::NotFound(format!("未在待同步列表中找到文件: {rel_path}"))
            })?;
            let cached = plan.cached_remote_bytes.get(rel_path).cloned();
            (meta, cached)
        };

        let remote_bytes_opt = match cached_opt {
            Some(bytes) => Some(bytes),
            None => {
                if let Some(re) = meta.remote_entry.as_ref() {
                    if meta.is_binary {
                        None
                    } else {
                        let provider = self.build_webdav_provider(store)?;
                        let remote_key =
                            crate::sync::engine::resolve_download_remote_key(rel_path, re)?;
                        let bytes = provider.download_file(&remote_key)?;
                        crate::sync::engine::verify_downloaded_sha256(
                            rel_path, &bytes, &re.sha256,
                        )?;
                        crate::sync::engine::validate_downloaded_json_if_applicable(
                            rel_path, &bytes,
                        )?;
                        let mut guard = self
                            .pending_plan
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        if let Some(plan) = guard.as_mut() {
                            if plan.plan_id == plan_id {
                                plan.cached_remote_bytes
                                    .insert(rel_path.to_string(), bytes.clone());
                                if let Some(item_summary) =
                                    plan.summary.items.iter_mut().find(|i| i.rel_path == rel_path)
                                {
                                    item_summary.content_cached = true;
                                }
                            }
                        }
                        Some(bytes)
                    }
                } else {
                    None
                }
            }
        };

        build_item_detail(store, &meta, remote_bytes_opt.as_deref())
    }

    pub fn commit_sync_plan(
        &self,
        store: &WorkspaceStore,
        plan_id: &str,
    ) -> PaperkiteResult<SyncReport> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();

        Self::ensure_no_unresolved_conflicts(store)?;

        let plan = {
            let mut plan_guard = self
                .pending_plan
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match plan_guard.as_ref() {
                Some(p) if p.plan_id == plan_id => plan_guard.take(),
                _ => None,
            }
        }
        .ok_or_else(|| {
            PaperkiteError::SyncPlanStale("待确认的同步预览计划已失效，请重新同步".into())
        })?;

        let result = (|| -> PaperkiteResult<SyncReport> {
            let provider = self.build_webdav_provider(store)?;
            let device = store.get_or_create_device_info()?;
            let mut local_hash_cache = {
                self.hash_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            };

            let commit_res = commit_pending_plan_with_provider(
                store,
                &provider,
                &device.device_id,
                &plan,
                Some(&mut local_hash_cache),
            );
            {
                let mut guard = self.hash_cache.lock().unwrap_or_else(|e| e.into_inner());
                *guard = local_hash_cache;
            }
            commit_res
        })();

        match result {
            Ok(report) => Ok(report),
            Err(err) => {
                if !matches!(err, PaperkiteError::SyncPlanStale(_)) {
                    let mut plan_guard = self
                        .pending_plan
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if plan_guard.is_none() {
                        *plan_guard = Some(plan);
                    }
                    if let Ok(mut local_state) = store.load_sync_state() {
                        local_state.consecutive_failures =
                            local_state.consecutive_failures.saturating_add(1);
                        let backoff_secs = match &err {
                            PaperkiteError::RateLimited {
                                retry_after_secs, ..
                            } => (*retry_after_secs).clamp(1, 3600),
                            _ => (10u64 << local_state.consecutive_failures.min(5)).min(300),
                        };
                        local_state.next_retry_after =
                            Utc::now().checked_add_signed(Duration::seconds(backoff_secs as i64));
                        let _ = store.save_sync_state(&local_state);
                    }
                }
                Err(err)
            }
        }
    }

    pub fn build_pending_sync_zip(
        &self,
        store: &WorkspaceStore,
        plan_id: &str,
    ) -> PaperkiteResult<StagedExportArtifact> {
        // Snapshot lightweight plan state without holding locks across potential lightweight downloads
        let (summary, items_meta, cached_remote_bytes, need_provider) = {
            let guard = self
                .pending_plan
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let Some(plan) = guard.as_ref() else {
                return Err(PaperkiteError::SyncPlanStale(
                    "待确认的同步预览计划已失效，请重新同步".into(),
                ));
            };
            if plan.plan_id != plan_id {
                return Err(PaperkiteError::SyncPlanStale(
                    "同步预览计划已更新，请重新打开预览后再另存".into(),
                ));
            }
            let need_prov = plan.items_meta.values().any(|meta| {
                meta.remote_entry.is_some() && !plan.cached_remote_bytes.contains_key(&meta.rel_path)
            });
            (
                plan.summary.clone(),
                plan.items_meta.clone(),
                plan.cached_remote_bytes.clone(),
                need_prov,
            )
        };

        let provider_opt = if need_provider {
            Some(self.build_webdav_provider(store)?)
        } else {
            None
        };

        build_pending_sync_zip_artifact(
            store,
            &summary,
            &items_meta,
            &cached_remote_bytes,
            provider_opt.as_ref().map(|p| p as &dyn SyncProvider),
        )
    }

    pub fn cancel_sync_plan(
        &self,
        store: &WorkspaceStore,
        plan_id: Option<&str>,
        disable_auto_sync: bool,
    ) -> PaperkiteResult<SyncConfigView> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();
        let matched = {
            let mut guard = self
                .pending_plan
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let should_clear = match (guard.as_ref(), plan_id) {
                (Some(_), None) => true,
                (Some(p), Some(target)) => p.plan_id == target,
                (None, None) => true,
                (None, Some(_)) => false,
            };
            if should_clear {
                *guard = None;
            }
            should_clear
        };
        if disable_auto_sync && matched {
            store.disable_auto_sync()?;
        }
        self.get_config(store)
    }

    pub fn list_conflicts(
        &self,
        store: &WorkspaceStore,
        book_id: Option<&str>,
    ) -> PaperkiteResult<Vec<ConflictItem>> {
        conflict::list_conflicts(store, book_id)
    }

    pub fn resolve_conflict(
        &self,
        store: &WorkspaceStore,
        conflict_id: &str,
        choice: ConflictResolutionChoice,
    ) -> PaperkiteResult<()> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();
        conflict::resolve_conflict(store, conflict_id, choice)
    }

    pub fn discard_conflict(
        &self,
        store: &WorkspaceStore,
        conflict_id: &str,
    ) -> PaperkiteResult<()> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();
        conflict::discard_conflict(store, conflict_id)
    }

    pub fn prune_remote_blobs(
        &self,
        store: &WorkspaceStore,
        grace_hours: Option<u64>,
    ) -> PaperkiteResult<PruneRemoteBlobsReport> {
        let hours = grace_hours.unwrap_or(DEFAULT_PRUNE_GRACE_HOURS);
        if hours == 0 {
            return Err(PaperkiteError::InvalidInput("安全宽限期至少为 1 小时".into()));
        }
        if hours > MAX_PRUNE_GRACE_HOURS {
            return Err(PaperkiteError::InvalidInput(format!(
                "安全宽限期不能超过 {MAX_PRUNE_GRACE_HOURS} 小时"
            )));
        }

        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();

        let cfg = store.load_sync_config()?;
        if !cfg.is_configured() {
            return Err(PaperkiteError::InvalidInput(
                "请先在同步设置中填写完整的 WebDAV 地址、云端目录与用户名".into(),
            ));
        }

        let creds = SystemCredentialStore;
        let password = creds
            .get_password(&cfg.credential_account())?
            .ok_or_else(|| {
                PaperkiteError::Sync("系统安全凭证库中未找到 WebDAV 密码，请重新保存配置".into())
            })?;
        let provider = WebDavProvider::new(
            cfg.endpoint,
            cfg.remote_base_path,
            cfg.username,
            password,
        )?;
        prune_remote_blobs_impl(
            &provider,
            Duration::hours(hours as i64),
            hours,
            Utc::now(),
        )
    }

    pub fn clear_remote_sync_data(
        &self,
        store: &WorkspaceStore,
    ) -> PaperkiteResult<ClearRemoteSyncResult> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();

        let cfg = store.load_sync_config()?;
        if !cfg.is_configured() {
            return Err(PaperkiteError::InvalidInput(
                "请先在同步设置中填写完整的 WebDAV 地址、云端目录与用户名".into(),
            ));
        }

        let creds = SystemCredentialStore;
        let password = creds
            .get_password(&cfg.credential_account())?
            .ok_or_else(|| {
                PaperkiteError::Sync("系统安全凭证库中未找到 WebDAV 密码，请重新保存配置".into())
            })?;
        let provider = WebDavProvider::new(
            cfg.endpoint,
            cfg.remote_base_path.clone(),
            cfg.username,
            password,
        )?;
        let res = clear_remote_sync_data_with_hook(store, &provider, &cfg.remote_base_path, || {
            self.clear_pending_plan_inner();
        })?;
        self.clear_pending_plan_inner();
        Ok(res)
    }

    pub fn get_remote_storage_usage(
        &self,
        store: &WorkspaceStore,
        grace_hours: Option<u64>,
    ) -> PaperkiteResult<RemoteStorageUsage> {
        let hours = grace_hours.unwrap_or(DEFAULT_PRUNE_GRACE_HOURS);
        if hours == 0 {
            return Err(PaperkiteError::InvalidInput("安全宽限期至少为 1 小时".into()));
        }
        if hours > MAX_PRUNE_GRACE_HOURS {
            return Err(PaperkiteError::InvalidInput(format!(
                "安全宽限期不能超过 {MAX_PRUNE_GRACE_HOURS} 小时"
            )));
        }

        let _guard = self.run_lock.try_lock().map_err(|err| match err {
            std::sync::TryLockError::WouldBlock => {
                PaperkiteError::Sync("当前正在执行同步或云端维护，请稍后再试".into())
            }
            std::sync::TryLockError::Poisoned(_) => PaperkiteError::Sync("同步互斥锁异常".into()),
        })?;
        let _active = self.mark_active();

        let cfg = store.load_sync_config()?;
        if !cfg.is_configured() {
            return Err(PaperkiteError::InvalidInput(
                "请先在同步设置中填写完整的 WebDAV 地址、云端目录与用户名".into(),
            ));
        }

        let creds = SystemCredentialStore;
        let password = creds
            .get_password(&cfg.credential_account())?
            .ok_or_else(|| {
                PaperkiteError::Sync("系统安全凭证库中未找到 WebDAV 密码，请重新保存配置".into())
            })?;
        let provider = WebDavProvider::new(
            cfg.endpoint,
            cfg.remote_base_path,
            cfg.username,
            password,
        )?;
        get_remote_storage_usage_impl(
            &provider,
            Duration::hours(hours as i64),
            hours,
            Utc::now(),
        )
    }
}

/// Shared clock resolution & 5-minute future-skew guard (M5) used by both
/// `get_remote_storage_usage_impl` and `prune_remote_blobs_impl`.
/// Returns `(effective_now, used_server_time)`.
fn resolve_clock_and_check_blob_skew(
    provider: &dyn SyncProvider,
    blobs: &[RemoteBlobEntry],
    fallback_now: DateTime<Utc>,
    action_label: &str,
) -> PaperkiteResult<(DateTime<Utc>, bool)> {
    let (effective_now, used_server_time) = match provider.last_server_time() {
        Some(server_now) => (server_now, true),
        None => {
            crate::logging::log_backend_warn(
                "sync:clock",
                &format!(
                    "WebDAV 服务端未返回有效 Date 响应头，{action_label}已回退使用本机系统时间并启用保守时钟偏差校验"
                ),
            );
            (fallback_now, false)
        }
    };

    let max_future_skew = Duration::minutes(5);
    for entry in blobs {
        if !is_valid_blob_remote_key(&entry.remote_key) {
            continue;
        }
        if let Some(last_modified) = entry.last_modified {
            if last_modified.signed_duration_since(effective_now) > max_future_skew {
                return Err(PaperkiteError::Sync(format!(
                    "检测到云端对象修改时间晚于当前基准时间超过 5 分钟，可能存在系统或服务端时钟偏差，已中止{action_label}以防误判"
                )));
            }
        }
    }

    Ok((effective_now, used_server_time))
}

pub(crate) fn get_remote_storage_usage_impl(
    provider: &dyn SyncProvider,
    grace_duration: Duration,
    grace_hours: u64,
    now: DateTime<Utc>,
) -> PaperkiteResult<RemoteStorageUsage> {
    let manifest_opt = provider.fetch_manifest()?.map(|(m, _)| m);
    let manifest_exists = manifest_opt.is_some();
    let manifest_non_empty = manifest_opt
        .as_ref()
        .is_some_and(|m| !m.files.is_empty());
    let manifest_bytes = manifest_opt
        .as_ref()
        .and_then(|m| serde_json::to_vec_pretty(m).ok())
        .map(|b| b.len() as u64)
        .unwrap_or(0);

    let referenced_keys: BTreeSet<String> = manifest_opt
        .as_ref()
        .map(|m| {
            m.files
                .values()
                .filter(|entry| !entry.deleted)
                .filter_map(|entry| entry.remote_key.as_deref())
                .filter(|key| is_valid_blob_remote_key(key))
                .map(|key| key.to_string())
                .collect()
        })
        .unwrap_or_default();

    let blobs = provider.list_blobs()?;
    let (effective_now, _) =
        resolve_clock_and_check_blob_skew(provider, &blobs, now, "统计云端存储占用")?;

    let mut seen_keys = BTreeSet::new();
    let mut active_objects = 0usize;
    let mut active_bytes = 0u64;
    let mut stale_objects = 0usize;
    let mut stale_bytes = 0u64;
    let mut prunable_objects = 0usize;
    let mut prunable_bytes = 0u64;

    for entry in blobs {
        if !is_valid_blob_remote_key(&entry.remote_key) {
            continue;
        }
        if !seen_keys.insert(entry.remote_key.clone()) {
            continue;
        }
        let size = entry.size_bytes.unwrap_or(0);
        if referenced_keys.contains(&entry.remote_key) {
            active_objects += 1;
            active_bytes = active_bytes.saturating_add(size);
        } else {
            stale_objects += 1;
            stale_bytes = stale_bytes.saturating_add(size);
            if manifest_non_empty
                && entry
                    .last_modified
                    .is_some_and(|lm| effective_now.signed_duration_since(lm) >= grace_duration)
            {
                prunable_objects += 1;
                prunable_bytes = prunable_bytes.saturating_add(size);
            }
        }
    }

    let total_objects = active_objects + stale_objects;
    let total_bytes = manifest_bytes
        .saturating_add(active_bytes)
        .saturating_add(stale_bytes);

    Ok(RemoteStorageUsage {
        manifest_exists,
        manifest_bytes,
        total_bytes,
        total_objects,
        active_bytes,
        active_objects,
        stale_bytes,
        stale_objects,
        prunable_bytes,
        prunable_objects,
        grace_hours,
    })
}

pub(crate) fn clear_remote_sync_data_with_hook<F: FnOnce()>(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    remote_base_path: &str,
    on_remote_cleared: F,
) -> PaperkiteResult<ClearRemoteSyncResult> {
    let normalized_path = normalize_remote_base_path(remote_base_path)?;
    provider.delete_remote_root()?;
    on_remote_cleared();
    store.reset_sync_baseline()?;
    store.disable_sync_enabled()?;
    Ok(ClearRemoteSyncResult {
        remote_path: normalized_path,
        baseline_reset: true,
        sync_disabled: true,
    })
}

#[cfg(test)]
pub(crate) fn clear_remote_sync_data_impl(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    remote_base_path: &str,
) -> PaperkiteResult<ClearRemoteSyncResult> {
    clear_remote_sync_data_with_hook(store, provider, remote_base_path, || {})
}

fn build_pruned_manifest(
    manifest: &SyncManifest,
    grace_duration: Duration,
    now: DateTime<Utc>,
    used_server_time: bool,
) -> Option<(SyncManifest, usize)> {
    // M5: When falling back to local wall clock (no server Date header), abort tombstone pruning
    // if any tombstone timestamp is > 5 minutes ahead of `now` (indicates local clock lag/skew).
    let max_future_skew = Duration::minutes(5);
    if !used_server_time
        && manifest
            .files
            .values()
            .any(|e| e.deleted && e.updated_at.signed_duration_since(now) > max_future_skew)
    {
        crate::logging::log_backend_warn(
            "sync:prune",
            "无服务端 Date 基准且检测到远端墓碑时间戳晚于本机超过 5 分钟，已跳过本轮过期墓碑清理",
        );
        return None;
    }

    let mut expired_keys: Vec<(&String, DateTime<Utc>)> = manifest
        .files
        .iter()
        .filter(|(_, entry)| {
            entry.deleted && now.signed_duration_since(entry.updated_at) >= grace_duration
        })
        .map(|(k, entry)| (k, entry.updated_at))
        .collect();

    if expired_keys.is_empty() {
        return None;
    }

    // Empty-manifest guard: if removing all expired tombstones would leave `files` empty,
    // keep the single newest tombstone (by `updated_at`, tie-break by key).
    if expired_keys.len() == manifest.files.len() {
        expired_keys.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(a.0)));
        expired_keys.remove(0);
    }

    if expired_keys.is_empty() {
        return None;
    }

    let mut next_manifest = manifest.clone();
    let mut pruned_count = 0usize;
    for (key, _) in expired_keys {
        if next_manifest.files.remove(key).is_some() {
            pruned_count += 1;
        }
    }
    if pruned_count == 0 {
        return None;
    }
    next_manifest.rev = next_manifest.rev.saturating_add(1);
    next_manifest.updated_at = now;
    Some((next_manifest, pruned_count))
}

pub(crate) fn prune_remote_blobs_impl(
    provider: &dyn SyncProvider,
    grace_duration: Duration,
    grace_hours: u64,
    now: DateTime<Utc>,
) -> PaperkiteResult<PruneRemoteBlobsReport> {
    let Some((manifest, remote_etag)) = provider.fetch_manifest()? else {
        return Err(PaperkiteError::Sync(
            "远端同步清单 (sync-manifest.json) 缺失，已中止清理历史对象以防误删".into(),
        ));
    };
    if manifest.files.is_empty() {
        return Err(PaperkiteError::Sync(
            "远端同步清单 (sync-manifest.json) 为空，已中止清理历史对象以防误删".into(),
        ));
    }

    let referenced_keys: BTreeSet<String> = manifest
        .files
        .values()
        .filter(|entry| !entry.deleted)
        .filter_map(|entry| entry.remote_key.as_deref())
        .filter(|key| is_valid_blob_remote_key(key))
        .map(|key| key.to_string())
        .collect();

    let blobs = provider.list_blobs()?;
    let (effective_now, used_server_time) =
        resolve_clock_and_check_blob_skew(provider, &blobs, now, "清理历史对象")?;

    let mut seen_keys = BTreeSet::new();
    let mut scanned = 0usize;
    let mut deleted = 0usize;
    let mut freed_bytes = 0u64;
    let mut skipped_recent = 0usize;
    let mut skipped_unknown_time = 0usize;
    let mut failed = 0usize;

    for entry in blobs {
        if !is_valid_blob_remote_key(&entry.remote_key) {
            continue;
        }
        if !seen_keys.insert(entry.remote_key.clone()) {
            continue;
        }
        scanned += 1;
        if referenced_keys.contains(&entry.remote_key) {
            continue;
        }
        let Some(last_modified) = entry.last_modified else {
            skipped_unknown_time += 1;
            continue;
        };
        if effective_now.signed_duration_since(last_modified) < grace_duration {
            skipped_recent += 1;
            continue;
        }
        match provider.delete_file(&entry.remote_key) {
            Ok(()) => {
                deleted += 1;
                freed_bytes = freed_bytes.saturating_add(entry.size_bytes.unwrap_or(0));
            }
            Err(_) => {
                failed += 1;
            }
        }
    }

    let mut pruned_tombstones = 0usize;
    let mut current_manifest = manifest;
    let mut current_etag = remote_etag;
    for attempt in 0..2 {
        let Some((next_manifest, candidate_pruned)) =
            build_pruned_manifest(&current_manifest, grace_duration, effective_now, used_server_time)
        else {
            break;
        };
        match provider.put_manifest(&next_manifest, current_etag.as_deref(), false) {
            Ok(_) => {
                pruned_tombstones = candidate_pruned;
                break;
            }
            Err(PaperkiteError::SyncPreconditionFailed(_)) if attempt == 0 => {
                match provider.fetch_manifest() {
                    Ok(Some((refetched, refetched_etag))) if !refetched.files.is_empty() => {
                        current_manifest = refetched;
                        current_etag = refetched_etag;
                    }
                    _ => break,
                }
            }
            Err(PaperkiteError::SyncPreconditionFailed(_)) => break,
            Err(err) => {
                crate::logging::log_backend_warn(
                    "sync:prune",
                    &format!("清理远端过期墓碑时写回清单失败（已完成的孤儿对象清理不受影响）: {err}"),
                );
                break;
            }
        }
    }

    Ok(PruneRemoteBlobsReport {
        scanned,
        referenced: referenced_keys.len(),
        deleted,
        freed_bytes,
        skipped_recent,
        skipped_unknown_time,
        failed,
        pruned_tombstones,
        grace_hours,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::sync::{Arc, Mutex};
    use ulid::Ulid;

    use super::*;
    use crate::sync::credentials::MemoryCredentialStore;
    use crate::util::sha256_hex;

    #[derive(Default, Clone)]
    struct MockCloud {
        manifest: Arc<Mutex<Option<(SyncManifest, String)>>>,
        etag_seq: Arc<Mutex<u64>>,
        files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
        blob_times: Arc<Mutex<HashMap<String, Option<DateTime<Utc>>>>>,
    }

    impl SyncProvider for MockCloud {
        fn provider_id(&self) -> &'static str {
            "mock"
        }

        fn test_connection(&self) -> PaperkiteResult<String> {
            Ok("ok".into())
        }

        fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
            let guard = self.manifest.lock().unwrap();
            Ok(guard.clone().map(|(m, etag)| (m, Some(etag))))
        }

        fn put_manifest(
            &self,
            manifest: &SyncManifest,
            expected_etag: Option<&str>,
            create_only: bool,
        ) -> PaperkiteResult<Option<String>> {
            let mut guard = self.manifest.lock().unwrap();
            if create_only {
                if guard.is_some() {
                    return Err(PaperkiteError::SyncPreconditionFailed(
                        "manifest already exists".into(),
                    ));
                }
            } else if let Some(expected) = expected_etag {
                let current = guard.as_ref().map(|(_, et)| et.as_str());
                if current != Some(expected) {
                    return Err(PaperkiteError::SyncPreconditionFailed(
                        "etag mismatch".into(),
                    ));
                }
            }
            let mut seq = self.etag_seq.lock().unwrap();
            *seq += 1;
            let new_etag = format!("\"mock-etag-{}\"", *seq);
            *guard = Some((manifest.clone(), new_etag.clone()));
            Ok(Some(new_etag))
        }

        fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
            let guard = self.files.lock().unwrap();
            guard
                .get(remote_path)
                .cloned()
                .ok_or_else(|| PaperkiteError::NotFound(remote_path.into()))
        }

        fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
            let mut guard = self.files.lock().unwrap();
            guard.insert(remote_path.to_string(), bytes.to_vec());
            Ok(())
        }

        fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
            let mut guard = self.files.lock().unwrap();
            guard.remove(remote_path);
            Ok(())
        }

        fn delete_remote_root(&self) -> PaperkiteResult<()> {
            *self.manifest.lock().unwrap() = None;
            self.files.lock().unwrap().clear();
            self.blob_times.lock().unwrap().clear();
            Ok(())
        }

        fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
            let files = self.files.lock().unwrap();
            let times = self.blob_times.lock().unwrap();
            Ok(files
                .iter()
                .filter(|(k, _)| is_valid_blob_remote_key(k))
                .map(|(k, v)| RemoteBlobEntry {
                    remote_key: k.clone(),
                    size_bytes: Some(v.len() as u64),
                    last_modified: times.get(k).cloned().unwrap_or_else(|| Some(Utc::now())),
                })
                .collect())
        }
    }

    #[test]
    fn incremental_sync_merges_catalog_and_detects_resolves_chapter_conflict() {
        let root_a = std::env::temp_dir().join(format!("paperkite_sync_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_sync_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        let cloud = MockCloud::default();

        // 1. Device A initializes workspace, creates a book, and pushes initial state.
        let ws_a = store_a.ensure_initialized().unwrap();
        assert_eq!(ws_a.books.len(), 0);
        let created = store_a
            .create_book("同步测试书".into(), "".into(), "测试简介".into())
            .unwrap();
        let book_id = created.id.clone();
        let ch1_id = store_a
            .create_chapter(&book_id, None, "第一章".into(), None)
            .unwrap()
            .id;
        store_a
            .save_chapter(&book_id, &ch1_id, "初始共同正文。".into())
            .unwrap();

        let rep_a1 = run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        assert!(rep_a1.uploaded >= 3);
        assert_eq!(rep_a1.conflicts_created, 0);

        // 2. Device B pulls initial state from cloud.
        fs::create_dir_all(store_b.root()).unwrap();
        let rep_b1 = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
        assert!(rep_b1.downloaded >= 3);
        assert_eq!(
            store_b.read_chapter(&book_id, &ch1_id).unwrap().content,
            "初始共同正文。"
        );

        // 3. Offline concurrent edits on A and B:
        //    - Both add different new chapters -> book.json must merge and keep both.
        //    - Both edit ch1 -> conflict copy must be created, no silent overwrite.
        let ch_a = store_a
            .create_chapter(&book_id, None, "A端新增番外".into(), Some("A番外".into()))
            .unwrap();
        let ch_b = store_b
            .create_chapter(&book_id, None, "B端新增楔子".into(), Some("B楔子".into()))
            .unwrap();

        store_a
            .save_chapter(&book_id, &ch1_id, "设备A离线改写的版本。".into())
            .unwrap();
        store_b
            .save_chapter(&book_id, &ch1_id, "设备B离线改写的另一版本。".into())
            .unwrap();

        // A pushes first, then B syncs -> triggers structural merge + chapter conflict copy.
        let _ = run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        let rep_b2 = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
        assert!(rep_b2.merged >= 1);
        assert_eq!(rep_b2.conflicts_created, 1);

        let book_b = store_b.get_book_tree(&book_id).unwrap();
        assert!(book_b.chapters.iter().any(|c| c.id == ch_a.id));
        assert!(book_b.chapters.iter().any(|c| c.id == ch_b.id));
        let ch1_meta = book_b.chapters.iter().find(|c| c.id == ch1_id).unwrap();
        assert!(ch1_meta.has_conflict);

        // 4. Inspect conflict list & resolve it cleanly via strict two-way choice.
        let conflicts = conflict::list_conflicts(&store_b, Some(&book_id)).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].chapter_id.as_deref(), Some(ch1_id.as_str()));
        // Strict freeze: local primary file on B stays untouched until resolved.
        assert_eq!(
            store_b.read_chapter(&book_id, &ch1_id).unwrap().content,
            "设备B离线改写的另一版本。"
        );
        assert_eq!(conflicts[0].conflict_content, "设备A离线改写的版本。");

        conflict::resolve_conflict(
            &store_b,
            &conflicts[0].id,
            ConflictResolutionChoice::Remote,
        )
        .unwrap();

        assert!(conflict::list_conflicts(&store_b, Some(&book_id))
            .unwrap()
            .is_empty());
        let ch1_after = store_b
            .get_book_tree(&book_id)
            .unwrap()
            .chapters
            .into_iter()
            .find(|c| c.id == ch1_id)
            .unwrap();
        assert!(!ch1_after.has_conflict);
        assert_eq!(
            store_b.read_chapter(&book_id, &ch1_id).unwrap().content,
            "设备A离线改写的版本。"
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn sync_config_never_writes_password_to_disk() {
        let root = std::env::temp_dir().join(format!("paperkite_cfg_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        let creds = MemoryCredentialStore::default();

        let view = store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: "https://dav.jianguoyun.com/dav/".into(),
                    remote_base_path: "/Paperkite".into(),
                    username: "writer@example.com".into(),
                    password: Some("super-secret-app-password".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert!(view.has_password);

        let raw_json = fs::read_to_string(store.sync_config_path()).unwrap();
        assert!(!raw_json.contains("super-secret-app-password"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn incremental_sync_handles_deletions_and_preserves_edit_over_delete() {
        let root_a = std::env::temp_dir().join(format!("paperkite_sync_del_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_sync_del_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        let cloud = MockCloud::default();

        store_a.ensure_initialized().unwrap();
        let created = store_a
            .create_book("删除测试书".into(), "".into(), "".into())
            .unwrap();
        let book_id = created.id.clone();
        let ch1_id = store_a
            .create_chapter(&book_id, None, "第一章".into(), None)
            .unwrap()
            .id;
        let ch2 = store_a
            .create_chapter(&book_id, None, "第二章".into(), Some("初始二章".into()))
            .unwrap();
        let ch3 = store_a
            .create_chapter(&book_id, None, "第三章".into(), Some("初始三章".into()))
            .unwrap();
        store_a
            .save_chapter(&book_id, &ch1_id, "初始一章".into())
            .unwrap();

        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        fs::create_dir_all(store_b.root()).unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // A deletes ch2 cleanly; B does not touch ch2.
        store_a.move_chapter_to_trash(&book_id, &ch2.id).unwrap();
        // A deletes ch3, while B edits ch3 offline -> B's edit must be preserved!
        store_a.move_chapter_to_trash(&book_id, &ch3.id).unwrap();
        store_b
            .save_chapter(&book_id, &ch3.id, "B端离线修改的三章内容".into())
            .unwrap();

        let rep_a = run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        assert!(rep_a.deleted_remote >= 2);

        let rep_b = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
        assert!(rep_b.deleted_local >= 1);
        assert!(rep_b.uploaded >= 1);

        // ch2 was deleted locally on B (with pre-sync safety snapshot) and removed from book.json via 3-way merge.
        assert!(!store_b.chapter_path(&book_id, &ch2.id).unwrap().exists());
        assert!(!store_b.list_snapshots(&book_id, &ch2.id).unwrap().is_empty());
        let book_b = store_b.get_book_tree(&book_id).unwrap();
        assert!(!book_b.chapters.iter().any(|c| c.id == ch2.id));
        assert!(book_b.chapters.iter().any(|c| c.id == ch3.id));
        assert!(store_b.read_sync_book_base(&book_id).is_some());

        // ch3 survived on B and was re-uploaded to cloud.
        assert_eq!(
            store_b.read_chapter(&book_id, &ch3.id).unwrap().content,
            "B端离线修改的三章内容"
        );
        let ch3_rel = format!("books/{book_id}/chapters/{}.txt", ch3.id);
        let (manifest, _) = cloud.fetch_manifest().unwrap().unwrap();
        let ch3_remote_key = manifest.files[&ch3_rel]
            .remote_key
            .as_deref()
            .unwrap_or(&ch3_rel);
        assert_eq!(
            String::from_utf8(cloud.download_file(ch3_remote_key).unwrap()).unwrap(),
            "B端离线修改的三章内容"
        );

        // Purging trashed book removes its local sync baseline too.
        let trashed_book = store_b.move_book_to_trash(&book_id).unwrap();
        store_b.purge_trash_item(&trashed_book.id).unwrap();
        assert!(store_b.read_sync_book_base(&book_id).is_none());

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn resolve_conflict_creates_safety_snapshot_for_outline_and_note_and_normalizes_cr() {
        let root = std::env::temp_dir().join(format!("paperkite_conflict_snap_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("冲突快照测试".into(), "".into(), "".into())
            .unwrap();
        let bo = store.create_book_outline(&book.id, "总纲一".into()).unwrap();
        let scope = crate::models::book::OutlineScope::Book {
            outline_id: bo.id.clone(),
        };
        store
            .save_outline(&book.id, scope.clone(), "旧总纲内容".into())
            .unwrap();
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "旧笔记内容".into(),
                extensions: Default::default(),
            })
            .unwrap();

        let outline_conflict_rel =
            format!("books/{}/outlines/book_{}.conflict.remote.20261224T000000Z.md", book.id, bo.id);
        let note_conflict_rel =
            format!("books/{}/notes/{}.conflict.remote.20261224T000000Z.json", book.id, note.id);
        crate::storage::atomic_write_bytes(
            &store.root().join(&outline_conflict_rel),
            "第一行\r\n第二行\r第三行".as_bytes(),
        )
        .unwrap();
        let mut updated_note = note.clone();
        updated_note.content = "合并后的笔记".into();
        let note_json = serde_json::to_string_pretty(&updated_note).unwrap();
        crate::storage::atomic_write_bytes(
            &store.root().join(&note_conflict_rel),
            note_json.as_bytes(),
        )
        .unwrap();

        conflict::resolve_conflict(
            &store,
            &outline_conflict_rel,
            ConflictResolutionChoice::Remote,
        )
        .unwrap();
        let outline_after = store.read_outline(&book.id, scope.clone()).unwrap();
        assert_eq!(outline_after.content, "第一行\n第二行\n第三行");
        let outline_snaps = store
            .list_snapshots_for_target(
                &book.id,
                &crate::storage::snapshot::SnapshotTarget::outline_from_scope(&scope),
            )
            .unwrap();
        assert!(outline_snaps.iter().any(|s| s.reason == "pre-conflict-resolve"));

        conflict::resolve_conflict(
            &store,
            &note_conflict_rel,
            ConflictResolutionChoice::Remote,
        )
        .unwrap();
        let note_snaps = store
            .list_snapshots_for_target(
                &book.id,
                &crate::storage::snapshot::SnapshotTarget::note(&note.id),
            )
            .unwrap();
        assert!(note_snaps.iter().any(|s| s.reason == "pre-conflict-resolve"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cas_412_retry_merges_concurrent_pushes_without_losing_chapters() {
        struct RaceHookProvider {
            inner: MockCloud,
            injected: Arc<Mutex<bool>>,
            on_before_first_put: Arc<dyn Fn() + Send + Sync>,
        }

        impl SyncProvider for RaceHookProvider {
            fn provider_id(&self) -> &'static str {
                "race-mock"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                let mut done = self.injected.lock().unwrap();
                if !*done {
                    *done = true;
                    drop(done);
                    (self.on_before_first_put)();
                }
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                self.inner.download_file(remote_path)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        let root_a = std::env::temp_dir().join(format!("paperkite_cas_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_cas_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        let cloud = MockCloud::default();

        store_a.ensure_initialized().unwrap();
        let book = store_a.create_book("并发测试书".into(), "".into(), "".into()).unwrap();
        let bid = book.id.clone();
        store_a
            .create_chapter(&bid, None, "第一章".into(), Some("共享初稿".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        fs::create_dir_all(store_b.root()).unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        let ch_a = store_a
            .create_chapter(&bid, None, "A新增章".into(), Some("A正文".into()))
            .unwrap();
        let ch_b = store_b
            .create_chapter(&bid, None, "B新增章".into(), Some("B正文".into()))
            .unwrap();

        let cloud_for_b = cloud.clone();
        let store_b_clone = store_b.clone();
        let race_provider = RaceHookProvider {
            inner: cloud.clone(),
            injected: Arc::new(Mutex::new(false)),
            on_before_first_put: Arc::new(move || {
                // Device B wins the manifest PUT just before Device A submits its manifest.
                run_incremental_sync(&store_b_clone, &cloud_for_b, "dev_b").unwrap();
            }),
        };

        // Device A hits 412 on first manifest PUT, retries automatically, and merges both chapters.
        run_incremental_sync(&store_a, &race_provider, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        let tree_a = store_a.get_book_tree(&bid).unwrap();
        let tree_b = store_b.get_book_tree(&bid).unwrap();
        assert!(tree_a.chapters.iter().any(|c| c.id == ch_a.id));
        assert!(tree_a.chapters.iter().any(|c| c.id == ch_b.id));
        assert!(tree_b.chapters.iter().any(|c| c.id == ch_a.id));
        assert!(tree_b.chapters.iter().any(|c| c.id == ch_b.id));
        assert_eq!(store_b.read_chapter(&bid, &ch_a.id).unwrap().content, "A正文");
        assert_eq!(store_a.read_chapter(&bid, &ch_b.id).unwrap().content, "B正文");

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn toctou_download_skips_overwriting_live_local_edit_and_upload_hash_matches_bytes() {
        struct DownloadEditHookProvider {
            inner: MockCloud,
            store_to_edit: WorkspaceStore,
            book_id: String,
            chapter_id: String,
            target_remote_key: String,
            triggered: Arc<Mutex<bool>>,
        }

        impl SyncProvider for DownloadEditHookProvider {
            fn provider_id(&self) -> &'static str {
                "toctou-mock"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                let bytes = self.inner.download_file(remote_path)?;
                if remote_path == self.target_remote_key {
                    let mut done = self.triggered.lock().unwrap();
                    if !*done {
                        *done = true;
                        // Simulate user saving live edits during slow remote download.
                        self.store_to_edit
                            .save_chapter(&self.book_id, &self.chapter_id, "实时新输入正文".into())
                            .unwrap();
                    }
                }
                Ok(bytes)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        let root_a = std::env::temp_dir().join(format!("paperkite_toctou_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_toctou_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        let cloud = MockCloud::default();

        store_a.ensure_initialized().unwrap();
        let book = store_a.create_book("防覆盖测试".into(), "".into(), "".into()).unwrap();
        let ch = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("初始版本".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        fs::create_dir_all(store_b.root()).unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Device A updates ch and pushes to cloud.
        store_a
            .save_chapter(&book.id, &ch.id, "远端更新版本".into())
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

        // Device B syncs, but user saves a new local edit while download_file is in flight.
        let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);
        let target_remote_key = {
            let (m, _) = cloud.fetch_manifest().unwrap().unwrap();
            m.files[&ch_rel]
                .remote_key
                .clone()
                .unwrap_or_else(|| ch_rel.clone())
        };
        let hook_provider = DownloadEditHookProvider {
            inner: cloud.clone(),
            store_to_edit: store_b.clone(),
            book_id: book.id.clone(),
            chapter_id: ch.id.clone(),
            target_remote_key,
            triggered: Arc::new(Mutex::new(false)),
        };
        run_incremental_sync(&store_b, &hook_provider, "dev_b").unwrap();

        // Live local input MUST NOT be overwritten!
        assert_eq!(
            store_b.read_chapter(&book.id, &ch.id).unwrap().content,
            "实时新输入正文"
        );

        // Next sync detects both local and remote changed since base and creates a conflict copy rather than clobbering.
        let rep_next = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
        assert_eq!(rep_next.conflicts_created, 1);

        // Verify uploaded manifest hash always matches uploaded cloud bytes.
        let (manifest, _) = cloud.fetch_manifest().unwrap().unwrap();
        let ch_remote_key = manifest.files[&ch_rel]
            .remote_key
            .as_deref()
            .unwrap_or(&ch_rel);
        let cloud_bytes = cloud.download_file(ch_remote_key).unwrap();
        assert_eq!(
            manifest.files[&ch_rel].sha256,
            crate::util::sha256_hex(&cloud_bytes)
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn has_conflict_is_derived_locally_and_never_pollutes_other_devices_book_json() {
        let root_a = std::env::temp_dir().join(format!("paperkite_flag_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_flag_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        let cloud = MockCloud::default();

        store_a.ensure_initialized().unwrap();
        let book = store_a.create_book("角标隔离测试".into(), "".into(), "".into()).unwrap();
        let ch = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("初版".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        fs::create_dir_all(store_b.root()).unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        store_a.save_chapter(&book.id, &ch.id, "A改版".into()).unwrap();
        store_b.save_chapter(&book.id, &ch.id, "B改版".into()).unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        let rep_b = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
        assert_eq!(rep_b.conflicts_created, 1);

        // Device B has conflict copy locally -> get_book_tree derives has_conflict == true.
        assert!(store_b.get_book_tree(&book.id).unwrap().chapters[0].has_conflict);

        // Raw book.json on disk & cloud must NOT persist `hasConflict: true`.
        let raw_b = fs::read_to_string(store_b.book_meta_path(&book.id).unwrap()).unwrap();
        assert!(!raw_b.contains("\"hasConflict\": true"));

        // Device A syncs after B -> A has no conflict copy, so A never sees phantom conflict flag.
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        assert!(!store_a.get_book_tree(&book.id).unwrap().chapters[0].has_conflict);

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn field_level_three_way_merge_preserves_disjoint_edits_and_deletions() {
        let root_a = std::env::temp_dir().join(format!("paperkite_3way_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_3way_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        let cloud = MockCloud::default();

        store_a.ensure_initialized().unwrap();
        let book1 = store_a.create_book("原书名".into(), "".into(), "".into()).unwrap();
        let book2 = store_a.create_book("待删书籍".into(), "".into(), "".into()).unwrap();
        let bo1 = store_a.create_book_outline(&book1.id, "待删总纲".into()).unwrap();
        let bo2 = store_a.create_book_outline(&book1.id, "保留总纲".into()).unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        fs::create_dir_all(store_b.root()).unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // A deletes book2 and bo1, and renames book1 title.
        store_a.move_book_to_trash(&book2.id).unwrap();
        store_a.delete_book_outline(&book1.id, &bo1.id).unwrap();
        store_a
            .update_book(
                &book1.id,
                crate::storage::workspace::BookUpdatePatch {
                    title: Some("新书名".into()),
                    ..Default::default()
                },
            )
            .unwrap();

        // B adds a new chapter to book1 (raising book1.updated_at later than A) and creates book3.
        let ch_b = store_b
            .create_chapter(&book1.id, None, "B端新章".into(), Some("新章内容".into()))
            .unwrap();
        let book3 = store_b.create_book("B端新书".into(), "".into(), "".into()).unwrap();

        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        let ws_b = store_b.get_workspace().unwrap();
        assert!(ws_b.books.iter().any(|b| b.id == book1.id));
        assert!(ws_b.books.iter().any(|b| b.id == book3.id));
        assert!(!ws_b.books.iter().any(|b| b.id == book2.id));

        let merged_book = store_b.get_book_tree(&book1.id).unwrap();
        assert_eq!(merged_book.title, "新书名");
        assert!(merged_book.chapters.iter().any(|c| c.id == ch_b.id));
        assert!(!merged_book.book_outlines.iter().any(|o| o.id == bo1.id));
        assert!(merged_book.book_outlines.iter().any(|o| o.id == bo2.id));

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn endpoint_retry_after_and_external_url_security_rules_hold() {
        // Retry-After huge integer clamps to 3600s without chrono overflow panic.
        assert_eq!(
            crate::sync::webdav::parse_retry_after_str("99999999999999"),
            Some(3600)
        );
        assert_eq!(crate::sync::webdav::parse_retry_after_str("0"), Some(1));
        assert!(Utc::now()
            .checked_add_signed(Duration::seconds(3600))
            .is_some());

        // Endpoint validation: allow https & LAN/loopback http; block public plaintext http & userinfo.
        assert!(normalize_endpoint("https://dav.jianguoyun.com/dav/").is_ok());
        assert!(normalize_endpoint("http://192.168.1.10:5005/dav").is_ok());
        assert!(normalize_endpoint("http://10.0.0.2/dav").is_ok());
        assert!(normalize_endpoint("http://localhost:8080/dav").is_ok());
        assert!(normalize_endpoint("http://127.0.0.1:8080/dav").is_ok());
        assert!(normalize_endpoint("http://[::1]:8080/dav").is_ok());
        assert!(normalize_endpoint("http://nas.local/dav").is_ok());
        assert!(normalize_endpoint("http://home.lan/dav").is_ok());

        assert!(normalize_endpoint("http://dav.example.com/dav").is_err());
        assert!(normalize_endpoint("https://user:pass@dav.jianguoyun.com/dav").is_err());
        assert!(normalize_endpoint("https://dav.jianguoyun.com/dav?token=1").is_err());
        assert!(normalize_endpoint("ftp://dav.jianguoyun.com/dav").is_err());

        // External URL validation.
        assert!(crate::commands::system::validate_external_https_url(
            "https://github.com/Sylphia-Elvina/Paperkite/releases"
        )
        .is_ok());
        assert!(crate::commands::system::validate_external_https_url("http://example.com").is_err());
        assert!(crate::commands::system::validate_external_https_url(
            "https://user:pass@github.com/"
        )
        .is_err());
        assert!(crate::commands::system::validate_external_https_url(
            "https://github.com/\nfoo"
        )
        .is_err());

        // Conflict resolution rejects non-syncable paths, drive prefixes, and malformed entity JSON.
        let root = std::env::temp_dir().join(format!("paperkite_conf_sec_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store.create_book("安全测试".into(), "".into(), "".into()).unwrap();
        assert!(conflict::resolve_conflict(
            &store,
            "books/C:/chapters/ch_1.conflict.dev.20261228T000000Z.txt",
            ConflictResolutionChoice::Remote
        )
        .is_err());
        assert!(conflict::resolve_conflict(
            &store,
            ".paperkite/sync-config.conflict.dev.20261228T000000Z.json",
            ConflictResolutionChoice::Remote
        )
        .is_err());

        let bad_ent_conflict = format!(
            "books/{}/entities/ent_1.conflict.remote.20261228T000000Z.json",
            book.id
        );
        crate::storage::atomic_write_bytes(&store.root().join(&bad_ent_conflict), b"not json")
            .unwrap();
        assert!(conflict::resolve_conflict(
            &store,
            &bad_ent_conflict,
            ConflictResolutionChoice::Remote
        )
        .is_err());

        // Binary cover image conflict must reject plain-text overwrite and preserve original bytes.
        let cover_rel = format!("books/{}/cover.png", book.id);
        let cover_conflict = format!(
            "books/{}/cover.conflict.remote.20261228T000000Z.png",
            book.id
        );
        let png_bytes = b"\x89PNG\r\n\x1a\nfake-image";
        crate::storage::atomic_write_bytes(&store.root().join(&cover_rel), png_bytes).unwrap();
        crate::storage::atomic_write_bytes(&store.root().join(&cover_conflict), b"other").unwrap();
        assert!(conflict::resolve_conflict(
            &store,
            &cover_conflict,
            ConflictResolutionChoice::Remote
        )
        .is_err());
        assert_eq!(fs::read(store.root().join(&cover_rel)).unwrap(), png_bytes);

        // Malformed book.json conflict must reject invalid JSON.
        let bad_book_conflict = format!(
            "books/{}/book.conflict.remote.20261228T000000Z.json",
            book.id
        );
        crate::storage::atomic_write_bytes(&store.root().join(&bad_book_conflict), b"not json")
            .unwrap();
        assert!(conflict::resolve_conflict(
            &store,
            &bad_book_conflict,
            ConflictResolutionChoice::Remote
        )
        .is_err());

        // SyncManager::wait_until_idle returns promptly when idle.
        let mgr = SyncManager::new();
        mgr.wait_until_idle(std::time::Duration::from_millis(50));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_remote_book_json_errors_instead_of_falling_into_text_conflict() {
        let root_a = std::env::temp_dir().join(format!("paperkite_corrupt_json_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_corrupt_json_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();
        let book = store_a.create_book("正常书名".into(), "".into(), "".into()).unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Device A edits book title locally.
        store_a
            .update_book(
                &book.id,
                crate::storage::workspace::BookUpdatePatch {
                    title: Some("A改书名".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        // Remote book.json is corrupted and manifest points to it.
        let book_rel = format!("books/{}/book.json", book.id);
        let corrupt = b"{ truncated json";
        cloud.upload_file(&book_rel, corrupt).unwrap();
        {
            let mut guard = cloud.manifest.lock().unwrap();
            let (cur, etag) = guard.as_mut().unwrap();
            cur.rev += 1;
            cur.files.insert(
                book_rel.clone(),
                crate::models::sync::SyncFileEntry {
                    sha256: crate::util::sha256_hex(corrupt),
                    updated_at: Utc::now() + Duration::seconds(10),
                    size: corrupt.len() as u64,
                    deleted: false,
                    remote_key: None,
                },
            );
            *etag = "\"mock-etag-corrupt\"".into();
        }

        let err = run_incremental_sync(&store_a, &cloud, "dev_a").unwrap_err();
        assert_eq!(err.code(), "SYNC_ERROR");
        // Local book.json remains intact and no plain-text conflict copy overwrote it.
        assert_eq!(store_a.get_book_tree(&book.id).unwrap().title, "A改书名");

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn deferred_remote_delete_prevents_404_when_cas_412_retries_against_concurrent_edit() {
        struct DeleteRaceProvider {
            inner: MockCloud,
            injected: Arc<Mutex<bool>>,
            on_before_first_put: Arc<dyn Fn() + Send + Sync>,
        }
        impl SyncProvider for DeleteRaceProvider {
            fn provider_id(&self) -> &'static str {
                "del-race-mock"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                let mut done = self.injected.lock().unwrap();
                if !*done {
                    *done = true;
                    drop(done);
                    (self.on_before_first_put)();
                }
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                self.inner.download_file(remote_path)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        let root_a = std::env::temp_dir().join(format!("paperkite_del412_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_del412_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();
        let book = store_a.create_book("删改并发书".into(), "".into(), "".into()).unwrap();
        let ch = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("初稿".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Device A deletes chapter locally.
        store_a.move_chapter_to_trash(&book.id, &ch.id).unwrap();

        // While Device A is about to put_manifest, Device B edits the same chapter and wins CAS first.
        let store_b_clone = store_b.clone();
        let cloud_clone = cloud.clone();
        let book_id_clone = book.id.clone();
        let ch_id_clone = ch.id.clone();
        let race = DeleteRaceProvider {
            inner: cloud.clone(),
            injected: Arc::new(Mutex::new(false)),
            on_before_first_put: Arc::new(move || {
                store_b_clone
                    .save_chapter(&book_id_clone, &ch_id_clone, "B端重要新稿".into())
                    .unwrap();
                run_incremental_sync(&store_b_clone, &cloud_clone, "dev_b").unwrap();
            }),
        };

        // Because A defers remote DELETE until CAS succeeds, A's 412 retry finds B's live chapter intact.
        let report = run_incremental_sync(&store_a, &race, "dev_a").unwrap();
        assert!(report.downloaded >= 1);
        assert_eq!(
            store_a.read_chapter(&book.id, &ch.id).unwrap().content,
            "B端重要新稿"
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn download_hash_mismatch_aborts_sync_without_overwriting_local() {
        let root_a = std::env::temp_dir().join(format!("paperkite_hash_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_hash_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();
        let book = store_a.create_book("测试作品".into(), "".into(), "".into()).unwrap();
        let ch = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("初稿".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Device A updates chapter and syncs cleanly to cloud.
        store_a.save_chapter(&book.id, &ch.id, "远端清单记录的版本".into()).unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

        // Simulate corrupt/tampered remote object without updating manifest hash.
        let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);
        let remote_obj_key = {
            let guard = cloud.manifest.lock().unwrap();
            let (m, _) = guard.as_ref().unwrap();
            m.files
                .get(&ch_rel)
                .and_then(|e| e.remote_key.clone())
                .unwrap_or_else(|| ch_rel.clone())
        };
        cloud
            .files
            .lock()
            .unwrap()
            .insert(remote_obj_key, "已被并发改写但未更新清单的内容".as_bytes().to_vec());

        // Device B also edits locally -> Case 3 downloads mismatched bytes -> must abort with SyncPreconditionFailed.
        store_b.save_chapter(&book.id, &ch.id, "本地待保留新稿".into()).unwrap();
        let err = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap_err();
        assert!(
            matches!(err, PaperkiteError::SyncPreconditionFailed(_)),
            "expected SyncPreconditionFailed, got {err:?}"
        );
        assert_eq!(
            store_b.read_chapter(&book.id, &ch.id).unwrap().content,
            "本地待保留新稿"
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn case1_corrupt_or_future_schema_json_aborts_sync_without_overwriting() {
        let root_a = std::env::temp_dir().join(format!("paperkite_case1_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_case1_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();
        let book = store_a.create_book("测试作品".into(), "".into(), "".into()).unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        let original_book_json =
            fs::read_to_string(store_b.root().join("books").join(&book.id).join("book.json"))
                .unwrap();

        // Inject a corrupt book.json into cloud AND update manifest sha256 so hash check passes.
        let book_rel = format!("books/{}/book.json", book.id);
        let corrupt_bytes = b"{not-valid-json".to_vec();
        let corrupt_sha = crate::util::sha256_hex(&corrupt_bytes);
        cloud
            .files
            .lock()
            .unwrap()
            .insert(book_rel.clone(), corrupt_bytes.clone());
        {
            let mut m = cloud.manifest.lock().unwrap();
            let (ref mut manifest, _) = m.as_mut().unwrap();
            manifest.rev += 1;
            manifest.files.insert(
                book_rel.clone(),
                crate::models::sync::SyncFileEntry {
                    sha256: corrupt_sha,
                    updated_at: chrono::Utc::now(),
                    size: corrupt_bytes.len() as u64,
                    deleted: false,
                    remote_key: None,
                },
            );
        }

        let err = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap_err();
        assert!(matches!(err, PaperkiteError::Sync(_)), "got {err:?}");
        assert_eq!(
            fs::read_to_string(store_b.root().join("books").join(&book.id).join("book.json"))
                .unwrap(),
            original_book_json
        );

        // Inject a future schemaVersion workspace.json -> must propagate UnsupportedSchemaVersion.
        let future_ws = br#"{"schemaVersion":999,"books":[]}"#.to_vec();
        let future_sha = crate::util::sha256_hex(&future_ws);
        // Restore valid book.json on cloud first.
        cloud
            .files
            .lock()
            .unwrap()
            .insert(book_rel.clone(), original_book_json.as_bytes().to_vec());
        cloud
            .files
            .lock()
            .unwrap()
            .insert("workspace.json".to_string(), future_ws.clone());
        {
            let mut m = cloud.manifest.lock().unwrap();
            let (ref mut manifest, _) = m.as_mut().unwrap();
            manifest.rev += 1;
            manifest.files.insert(
                book_rel,
                crate::models::sync::SyncFileEntry {
                    sha256: crate::util::sha256_hex(original_book_json.as_bytes()),
                    updated_at: chrono::Utc::now(),
                    size: original_book_json.len() as u64,
                    deleted: false,
                    remote_key: None,
                },
            );
            manifest.files.insert(
                "workspace.json".to_string(),
                crate::models::sync::SyncFileEntry {
                    sha256: future_sha,
                    updated_at: chrono::Utc::now(),
                    size: future_ws.len() as u64,
                    deleted: false,
                    remote_key: None,
                },
            );
        }

        let err2 = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap_err();
        assert!(
            matches!(err2, PaperkiteError::UnsupportedSchemaVersion { found: 999, .. }),
            "got {err2:?}"
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn binary_asset_conflict_resolves_lww_without_text_conflict_file() {
        let root_a = std::env::temp_dir().join(format!("paperkite_bin_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_bin_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();
        let book = store_a.create_book("测试作品".into(), "".into(), "".into()).unwrap();
        let cover_rel = format!("books/{}/cover.png", book.id);
        fs::write(store_a.root().join(&cover_rel), b"png-v1").unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Both devices modify binary cover offline.
        fs::write(store_a.root().join(&cover_rel), b"png-a-v2").unwrap();
        fs::write(store_b.root().join(&cover_rel), b"png-b-v2").unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        let rep_b = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        assert_eq!(rep_b.conflicts_created, 0);
        assert!(conflict::list_conflicts(&store_b, None).unwrap().is_empty());

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn conflict_resolve_rejects_mismatched_json_id_and_supports_profile_json() {
        let root = std::env::temp_dir().join(format!("paperkite_cresolve_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book_a = store.create_book("测试作品甲".into(), "".into(), "".into()).unwrap();
        let book_b = store.create_book("测试作品乙".into(), "".into(), "".into()).unwrap();

        // 1. book.json conflict with mismatched book.id must be rejected without mutating book_b.
        let book_conflict_rel = format!("books/{}/book.conflict.remote.20261228T000000Z.json", book_a.id);
        let book_conflict_abs = root.join(&book_conflict_rel);
        let mut wrong_book = store.get_book_tree(&book_b.id).unwrap();
        wrong_book.title = "篡改标题".into();
        let wrong_book_json = serde_json::to_string_pretty(&wrong_book).unwrap();
        fs::write(&book_conflict_abs, &wrong_book_json).unwrap();

        let err = conflict::resolve_conflict(
            &store,
            &book_conflict_rel,
            ConflictResolutionChoice::Remote,
        )
        .unwrap_err();
        assert!(matches!(err, PaperkiteError::InvalidInput(_)), "got {err:?}");
        assert!(book_conflict_abs.exists());
        assert_eq!(store.get_book_tree(&book_b.id).unwrap().title, "测试作品乙");

        // 2. entity conflict with mismatched card.id must be rejected.
        let ent = store
            .save_entity(
                &book_a.id,
                crate::storage::entity::SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "".into(),
                    tags: vec![],
                    extensions: crate::models::Extensions::new(),
                },
            )
            .unwrap();
        let ent_conflict_rel = format!(
            "books/{}/entities/{}.conflict.remote.20261228T000000Z.json",
            book_a.id, ent.id
        );
        let mut bad_ent = ent.clone();
        bad_ent.id = "ent_other".into();
        let bad_ent_json = serde_json::to_string_pretty(&bad_ent).unwrap();
        fs::write(root.join(&ent_conflict_rel), &bad_ent_json).unwrap();
        assert!(matches!(
            conflict::resolve_conflict(
                &store,
                &ent_conflict_rel,
                ConflictResolutionChoice::Remote
            ),
            Err(PaperkiteError::InvalidInput(_))
        ));

        // 3. profile.json conflict resolves cleanly and deletes the conflict copy.
        let profile = crate::models::workspace::AuthorProfile {
            schema_version: crate::models::SCHEMA_VERSION,
            nickname: "测试作者".into(),
            bio: "简介文本".into(),
            avatar_path: None,
            updated_at: chrono::Utc::now(),
            extensions: crate::models::Extensions::new(),
        };
        let profile_json = serde_json::to_string_pretty(&profile).unwrap();
        let prof_conflict_rel = "profile.conflict.remote.20261228T000000Z.json";
        fs::write(root.join(prof_conflict_rel), &profile_json).unwrap();
        conflict::resolve_conflict(
            &store,
            prof_conflict_rel,
            ConflictResolutionChoice::Remote,
        )
        .unwrap();
        assert!(!root.join(prof_conflict_rel).exists());
        assert_eq!(store.get_author_profile().unwrap().nickname, "测试作者");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn switching_sync_target_resets_baseline_and_preserves_local_files_on_empty_remote() {
        let root = std::env::temp_dir().join(format!("paperkite_switch_target_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let creds = MemoryCredentialStore::default();
        let cloud_1 = MockCloud::default();
        let cloud_2 = MockCloud::default();

        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("本地稿件内容".into()))
            .unwrap();
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "笔记内容".into(),
                extensions: Default::default(),
            })
            .unwrap();

        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: "https://dav.example.com/dav/".into(),
                    remote_base_path: "/dir1".into(),
                    username: "user1".into(),
                    password: Some("pw-1".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        run_incremental_sync(&store, &cloud_1, "dev_a").unwrap();
        assert!(store.sync_state_path().exists());
        assert!(store.sync_bases_dir().exists());

        // Switching remote_base_path resets baseline.
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: "https://dav.example.com/dav/".into(),
                    remote_base_path: "/dir2".into(),
                    username: "user1".into(),
                    password: None,
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert!(!store.sync_state_path().exists());
        assert!(!store.sync_bases_dir().exists());

        // Syncing against an empty remote preserves all local files and uploads them.
        let rep = run_incremental_sync(&store, &cloud_2, "dev_a").unwrap();
        assert_eq!(rep.deleted_local, 0);
        assert!(rep.uploaded >= 3);
        assert_eq!(
            store.read_chapter(&book.id, &ch.id).unwrap().content,
            "本地稿件内容"
        );
        let (m2, _) = cloud_2.fetch_manifest().unwrap().unwrap();
        let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);
        let note_rel = format!("books/{}/notes/{}.json", book.id, note.id);
        assert!(m2.files.contains_key("workspace.json"));
        assert!(m2.files.contains_key(&ch_rel));
        assert!(m2.files.contains_key(&note_rel));

        // Switching endpoint also resets baseline.
        assert!(store.sync_state_path().exists());
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: "https://other.example.com/dav/".into(),
                    remote_base_path: "/dir2".into(),
                    username: "user1".into(),
                    password: Some("pw-2".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert!(!store.sync_state_path().exists());
        assert!(!store.sync_bases_dir().exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_remote_manifest_with_nonempty_base_aborts_without_wiping_local() {
        let root = std::env::temp_dir().join(format!("paperkite_missing_manifest_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let cloud = MockCloud::default();

        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("不能丢失的正文".into()))
            .unwrap();
        run_incremental_sync(&store, &cloud, "dev_a").unwrap();

        // Simulate remote manifest being accidentally deleted.
        *cloud.manifest.lock().unwrap() = None;

        let err = run_incremental_sync(&store, &cloud, "dev_a").unwrap_err();
        assert!(matches!(err, PaperkiteError::Sync(_)), "got {err:?}");
        assert_eq!(
            store.read_chapter(&book.id, &ch.id).unwrap().content,
            "不能丢失的正文"
        );

        // Resetting baseline allows clean re-upload to recover.
        store.reset_sync_baseline().unwrap();
        let rep = run_incremental_sync(&store, &cloud, "dev_a").unwrap();
        assert!(rep.uploaded >= 3);
        let (manifest, _) = cloud.fetch_manifest().unwrap().unwrap();
        let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);
        assert!(manifest.files.contains_key(&ch_rel));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn immutable_blob_uploads_avoid_deadlock_on_412_same_file_and_cross_file_concurrency() {
        struct RaceHookProvider {
            inner: MockCloud,
            injected: Arc<Mutex<bool>>,
            on_before_first_put: Arc<dyn Fn() + Send + Sync>,
        }
        impl SyncProvider for RaceHookProvider {
            fn provider_id(&self) -> &'static str {
                "blob-race-mock"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                let mut done = self.injected.lock().unwrap();
                if !*done {
                    *done = true;
                    drop(done);
                    (self.on_before_first_put)();
                }
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                self.inner.download_file(remote_path)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        // Scenario A: Same-file chapter concurrent edit under 412 race.
        let root_a1 = std::env::temp_dir().join(format!("paperkite_blob_a1_{}", Ulid::new()));
        let root_b1 = std::env::temp_dir().join(format!("paperkite_blob_b1_{}", Ulid::new()));
        let store_a1 = WorkspaceStore::new(root_a1.clone());
        let store_b1 = WorkspaceStore::new(root_b1.clone());
        store_a1.ensure_initialized().unwrap();
        store_b1.ensure_initialized().unwrap();
        let cloud1 = MockCloud::default();

        let book1 = store_a1
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch1 = store_a1
            .create_chapter(&book1.id, None, "第一章".into(), Some("初版正文".into()))
            .unwrap();
        run_incremental_sync(&store_a1, &cloud1, "dev_a").unwrap();
        run_incremental_sync(&store_b1, &cloud1, "dev_b").unwrap();

        let ch1_rel = format!("books/{}/chapters/{}.txt", book1.id, ch1.id);
        let initial_ch1_key = cloud1
            .fetch_manifest()
            .unwrap()
            .unwrap()
            .0
            .files[&ch1_rel]
            .remote_key
            .clone()
            .unwrap();

        store_a1
            .save_chapter(&book1.id, &ch1.id, "设备A新版正文".into())
            .unwrap();
        store_b1
            .save_chapter(&book1.id, &ch1.id, "设备B新版正文".into())
            .unwrap();

        let b1_clone = store_b1.clone();
        let c1_clone = cloud1.clone();
        let race1 = RaceHookProvider {
            inner: cloud1.clone(),
            injected: Arc::new(Mutex::new(false)),
            on_before_first_put: Arc::new(move || {
                run_incremental_sync(&b1_clone, &c1_clone, "dev_b").unwrap();
            }),
        };

        let rep_a1 = run_incremental_sync(&store_a1, &race1, "dev_a").unwrap();
        assert_eq!(rep_a1.conflicts_created, 1);

        let conflicts1 = conflict::list_conflicts(&store_a1, Some(&book1.id)).unwrap();
        assert_eq!(conflicts1.len(), 1);
        let mut texts = vec![
            conflicts1[0].current_content.clone(),
            conflicts1[0].conflict_content.clone(),
        ];
        texts.sort();
        assert_eq!(texts, vec!["设备A新版正文", "设备B新版正文"]);

        let (m1, _) = cloud1.fetch_manifest().unwrap().unwrap();
        let files1 = cloud1.files.lock().unwrap();
        assert!(
            files1.contains_key(&initial_ch1_key),
            "replaced chapter blob must be retained (no immediate auto-DELETE)"
        );
        for (rel, entry) in m1.files.iter().filter(|(_, e)| !e.deleted) {
            let key = entry.remote_key.as_deref().unwrap_or(rel);
            let bytes = files1.get(key).expect("referenced blob must remain");
            assert_eq!(sha256_hex(bytes), entry.sha256);
        }
        drop(files1);

        let _ = fs::remove_dir_all(&root_a1);
        let _ = fs::remove_dir_all(&root_b1);

        // Scenario B: Cross-file concurrency — A merges book.json while B edits profile.json.
        let root_a2 = std::env::temp_dir().join(format!("paperkite_blob_a2_{}", Ulid::new()));
        let root_b2 = std::env::temp_dir().join(format!("paperkite_blob_b2_{}", Ulid::new()));
        let store_a2 = WorkspaceStore::new(root_a2.clone());
        let store_b2 = WorkspaceStore::new(root_b2.clone());
        store_a2.ensure_initialized().unwrap();
        store_b2.ensure_initialized().unwrap();
        let cloud2 = MockCloud::default();

        store_a2
            .save_author_profile("初始作者".into(), "".into(), None, false)
            .unwrap();
        let book2 = store_a2
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        run_incremental_sync(&store_a2, &cloud2, "dev_a").unwrap();
        run_incremental_sync(&store_b2, &cloud2, "dev_b").unwrap();

        let book2_rel = format!("books/{}/book.json", book2.id);
        let (init_m2, _) = cloud2.fetch_manifest().unwrap().unwrap();
        let initial_profile_key = init_m2.files["profile.json"].remote_key.clone().unwrap();
        let initial_book_key = init_m2.files[&book2_rel].remote_key.clone().unwrap();

        // B adds ch_b first so A will trigger a 3B merge of book.json;
        // then during A's first put_manifest hook, B updates profile.json and commits.
        let ch_b = store_b2
            .create_chapter(&book2.id, None, "B端新章".into(), Some("B正文".into()))
            .unwrap();
        run_incremental_sync(&store_b2, &cloud2, "dev_b").unwrap();

        let ch_a = store_a2
            .create_chapter(&book2.id, None, "A端新章".into(), Some("A正文".into()))
            .unwrap();

        let b2_clone = store_b2.clone();
        let c2_clone = cloud2.clone();
        let race2 = RaceHookProvider {
            inner: cloud2.clone(),
            injected: Arc::new(Mutex::new(false)),
            on_before_first_put: Arc::new(move || {
                b2_clone
                    .save_author_profile("B端新昵称".into(), "".into(), None, false)
                    .unwrap();
                run_incremental_sync(&b2_clone, &c2_clone, "dev_b").unwrap();
            }),
        };

        let rep_a2 = run_incremental_sync(&store_a2, &race2, "dev_a").unwrap();
        assert!(rep_a2.merged >= 1);
        run_incremental_sync(&store_b2, &cloud2, "dev_b").unwrap();

        let tree_a2 = store_a2.get_book_tree(&book2.id).unwrap();
        let tree_b2 = store_b2.get_book_tree(&book2.id).unwrap();
        assert!(tree_a2.chapters.iter().any(|c| c.id == ch_a.id));
        assert!(tree_a2.chapters.iter().any(|c| c.id == ch_b.id));
        assert!(tree_b2.chapters.iter().any(|c| c.id == ch_a.id));
        assert!(tree_b2.chapters.iter().any(|c| c.id == ch_b.id));
        assert_eq!(store_a2.get_author_profile().unwrap().nickname, "B端新昵称");
        assert_eq!(store_b2.get_author_profile().unwrap().nickname, "B端新昵称");

        let (m2, _) = cloud2.fetch_manifest().unwrap().unwrap();
        let files2 = cloud2.files.lock().unwrap();
        assert!(
            files2.contains_key(&initial_profile_key),
            "replaced profile blob must be retained (no immediate auto-DELETE)"
        );
        assert!(
            files2.contains_key(&initial_book_key),
            "replaced book blob must be retained (no immediate auto-DELETE)"
        );
        for (rel, entry) in m2.files.iter().filter(|(_, e)| !e.deleted) {
            let key = entry.remote_key.as_deref().unwrap_or(rel);
            let bytes = files2.get(key).expect("referenced blob must remain");
            assert_eq!(sha256_hex(bytes), entry.sha256);
        }
        drop(files2);

        let _ = fs::remove_dir_all(&root_a2);
        let _ = fs::remove_dir_all(&root_b2);
    }

    #[test]
    fn case0_does_not_pollute_sync_base_when_book_json_mutated_concurrently() {
        struct MutateBookOnDownloadProvider {
            inner: MockCloud,
            store_to_mutate: WorkspaceStore,
            book_id: String,
            trigger_key: String,
            fired: Arc<Mutex<bool>>,
        }
        impl SyncProvider for MutateBookOnDownloadProvider {
            fn provider_id(&self) -> &'static str {
                "case0-mutate-mock"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                let bytes = self.inner.download_file(remote_path)?;
                if remote_path == self.trigger_key {
                    let mut done = self.fired.lock().unwrap();
                    if !*done {
                        *done = true;
                        self.store_to_mutate
                            .update_book(
                                &self.book_id,
                                crate::storage::workspace::BookUpdatePatch {
                                    title: Some("并发改写标题".into()),
                                    ..Default::default()
                                },
                            )
                            .unwrap();
                    }
                }
                Ok(bytes)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        // Part 1 (P1-1): Case 0 must skip staging sync base if book.json changed since scan.
        let root_a = std::env::temp_dir().join(format!("paperkite_case0_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_case0_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();
        let cloud = MockCloud::default();

        let book = store_a
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("初版正文".into()))
            .unwrap();
        let ent = store_a
            .save_entity(
                &book.id,
                crate::storage::entity::SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "初始设定".into(),
                    tags: vec![],
                    extensions: Default::default(),
                },
            )
            .unwrap();
        let note = store_a
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "初始笔记".into(),
                extensions: Default::default(),
            })
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Update only ch1 on cloud so Case 1 downloads ch1 (priority 0) while book.json stays in Case 0 (priority 1).
        let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);
        let new_ch_bytes = b"remote updated ch1".to_vec();
        let new_ch_sha = sha256_hex(&new_ch_bytes);
        let new_ch_key = format!("blobs/{new_ch_sha}");
        cloud.upload_file(&new_ch_key, &new_ch_bytes).unwrap();
        {
            let mut guard = cloud.manifest.lock().unwrap();
            let (m, etag) = guard.as_mut().unwrap();
            m.rev += 1;
            m.files.insert(
                ch_rel.clone(),
                crate::models::sync::SyncFileEntry {
                    sha256: new_ch_sha,
                    updated_at: Utc::now() + Duration::seconds(5),
                    size: new_ch_bytes.len() as u64,
                    deleted: false,
                    remote_key: Some(new_ch_key.clone()),
                },
            );
            *etag = "\"mock-etag-ch-only\"".into();
        }
        let _ = fs::remove_file(store_b.sync_book_base_path(&book.id).unwrap());

        let hook = MutateBookOnDownloadProvider {
            inner: cloud.clone(),
            store_to_mutate: store_b.clone(),
            book_id: book.id.clone(),
            trigger_key: new_ch_key,
            fired: Arc::new(Mutex::new(false)),
        };
        run_incremental_sync(&store_b, &hook, "dev_b").unwrap();
        assert!(
            store_b.read_sync_book_base(&book.id).is_none(),
            "Case 0 must not persist concurrently mutated book.json as sync base"
        );

        // Part 2 (P1-3): Corrupt or mismatched ID/bookId in entities/*.json & notes/*.json
        // must abort sync in both Case 1 and Case 3D without overwriting primary files.
        let ent_rel = format!("books/{}/entities/{}.json", book.id, ent.id);
        let note_rel = format!("books/{}/notes/{}.json", book.id, note.id);
        let ent_orig_raw = fs::read_to_string(store_b.entity_path(&book.id, &ent.id).unwrap()).unwrap();
        let note_orig_raw = fs::read_to_string(store_b.book_note_path(&book.id, &note.id).unwrap()).unwrap();

        let inject_remote_file = |rel: &str, bytes: &[u8], tag: &str| {
            let sha = sha256_hex(bytes);
            let key = format!("blobs/{sha}");
            cloud.upload_file(&key, bytes).unwrap();
            let mut guard = cloud.manifest.lock().unwrap();
            let (m, etag) = guard.as_mut().unwrap();
            m.rev += 1;
            m.files.insert(
                rel.to_string(),
                crate::models::sync::SyncFileEntry {
                    sha256: sha,
                    updated_at: Utc::now() + Duration::seconds(10),
                    size: bytes.len() as u64,
                    deleted: false,
                    remote_key: Some(key),
                },
            );
            *etag = format!("\"{tag}\"");
        };

        let saved_ent_entry = cloud.fetch_manifest().unwrap().unwrap().0.files[&ent_rel].clone();
        let saved_note_entry = cloud.fetch_manifest().unwrap().unwrap().0.files[&note_rel].clone();

        // Case 1: corrupt entity
        inject_remote_file(&ent_rel, b"{corrupt-entity", "c1-bad-ent");
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.entity_path(&book.id, &ent.id).unwrap()).unwrap(),
            ent_orig_raw
        );

        // Case 1: entity ID mismatch
        let mut wrong_ent = ent.clone();
        wrong_ent.id = "ent_wrong_id".into();
        inject_remote_file(
            &ent_rel,
            serde_json::to_vec(&wrong_ent).unwrap().as_slice(),
            "c1-id-ent",
        );
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.entity_path(&book.id, &ent.id).unwrap()).unwrap(),
            ent_orig_raw
        );

        // Restore valid entity entry in manifest
        cloud.manifest.lock().unwrap().as_mut().unwrap().0.files.insert(ent_rel.clone(), saved_ent_entry.clone());

        // Case 1: corrupt note
        inject_remote_file(&note_rel, b"{corrupt-note", "c1-bad-note");
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.book_note_path(&book.id, &note.id).unwrap()).unwrap(),
            note_orig_raw
        );

        // Case 1: note book_id mismatch
        let mut wrong_note = note.clone();
        wrong_note.book_id = Some("bk_other".into());
        inject_remote_file(
            &note_rel,
            serde_json::to_vec(&wrong_note).unwrap().as_slice(),
            "c1-bid-note",
        );
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.book_note_path(&book.id, &note.id).unwrap()).unwrap(),
            note_orig_raw
        );

        // Restore valid note entry in manifest
        cloud.manifest.lock().unwrap().as_mut().unwrap().0.files.insert(note_rel.clone(), saved_note_entry.clone());

        // Now modify local entity & note to exercise Case 3D validation.
        store_b
            .save_entity(
                &book.id,
                crate::storage::entity::SaveEntityInput {
                    id: Some(ent.id.clone()),
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "本地新设定".into(),
                    tags: vec![],
                    extensions: Default::default(),
                },
            )
            .unwrap();
        store_b
            .save_note(crate::storage::note::SaveNoteInput {
                id: Some(note.id.clone()),
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "本地新笔记".into(),
                extensions: Default::default(),
            })
            .unwrap();
        let ent_local_raw = fs::read_to_string(store_b.entity_path(&book.id, &ent.id).unwrap()).unwrap();
        let note_local_raw = fs::read_to_string(store_b.book_note_path(&book.id, &note.id).unwrap()).unwrap();

        // Case 3D: entity corrupt & id mismatch
        inject_remote_file(&ent_rel, b"{corrupt-3d-ent", "c3-bad-ent");
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.entity_path(&book.id, &ent.id).unwrap()).unwrap(),
            ent_local_raw
        );
        inject_remote_file(
            &ent_rel,
            serde_json::to_vec(&wrong_ent).unwrap().as_slice(),
            "c3-id-ent",
        );
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.entity_path(&book.id, &ent.id).unwrap()).unwrap(),
            ent_local_raw
        );
        cloud.manifest.lock().unwrap().as_mut().unwrap().0.files.insert(ent_rel, saved_ent_entry);

        // Case 3D: note corrupt & book_id mismatch
        inject_remote_file(&note_rel, b"{corrupt-3d-note", "c3-bad-note");
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.book_note_path(&book.id, &note.id).unwrap()).unwrap(),
            note_local_raw
        );
        inject_remote_file(
            &note_rel,
            serde_json::to_vec(&wrong_note).unwrap().as_slice(),
            "c3-bid-note",
        );
        assert!(matches!(
            run_incremental_sync(&store_b, &cloud, "dev_b"),
            Err(PaperkiteError::Sync(_))
        ));
        assert_eq!(
            fs::read_to_string(store_b.book_note_path(&book.id, &note.id).unwrap()).unwrap(),
            note_local_raw
        );
        assert!(conflict::list_conflicts(&store_b, Some(&book.id)).unwrap().is_empty());

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn preflight_corrupt_book_json_prevents_partial_child_file_deletion() {
        let root_a = std::env::temp_dir().join(format!("paperkite_preflight_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_preflight_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();
        let cloud = MockCloud::default();

        let book = store_a
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let _ch1 = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("章节一内容".into()))
            .unwrap();
        let ch2 = store_a
            .create_chapter(&book.id, None, "第二章".into(), Some("章节二内容".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Remotely mark ch2 as deleted AND corrupt book.json (with matching sha256).
        let ch2_rel = format!("books/{}/chapters/{}.txt", book.id, ch2.id);
        let book_rel = format!("books/{}/book.json", book.id);
        let corrupt_book = b"{corrupt-book-json".to_vec();
        let corrupt_sha = sha256_hex(&corrupt_book);
        let corrupt_key = format!("blobs/{corrupt_sha}");
        cloud.upload_file(&corrupt_key, &corrupt_book).unwrap();
        {
            let mut guard = cloud.manifest.lock().unwrap();
            let (m, etag) = guard.as_mut().unwrap();
            m.rev += 1;
            m.files.insert(
                ch2_rel,
                crate::models::sync::SyncFileEntry {
                    sha256: String::new(),
                    updated_at: Utc::now() + Duration::seconds(5),
                    size: 0,
                    deleted: true,
                    remote_key: None,
                },
            );
            m.files.insert(
                book_rel,
                crate::models::sync::SyncFileEntry {
                    sha256: corrupt_sha,
                    updated_at: Utc::now() + Duration::seconds(5),
                    size: corrupt_book.len() as u64,
                    deleted: false,
                    remote_key: Some(corrupt_key),
                },
            );
            *etag = "\"mock-etag-preflight\"".into();
        }

        let err = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap_err();
        assert!(matches!(err, PaperkiteError::Sync(_)), "got {err:?}");
        assert!(
            store_b.chapter_path(&book.id, &ch2.id).unwrap().exists(),
            "preflight validation must abort before deleting local child chapter"
        );
        assert_eq!(
            store_b.read_chapter(&book.id, &ch2.id).unwrap().content,
            "章节二内容"
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn save_sync_config_blocks_cross_origin_password_migration_and_preserves_old_on_write_failure() {
        let root = std::env::temp_dir().join(format!("paperkite_cred_mig_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let creds = MemoryCredentialStore::default();

        // 1. Save initial config.
        let ep1 = "https://dav.example.com/dav/";
        let key1 = crate::sync::credentials::SystemCredentialStore::account_key(ep1, "user1");
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep1.into(),
                    remote_base_path: "/dir1".into(),
                    username: "user1".into(),
                    password: Some("secret-1".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert_eq!(creds.get_password(&key1).unwrap().as_deref(), Some("secret-1"));

        // 2. Same-origin path change with same username migrates password and removes old key.
        let ep1_alt = "https://dav.example.com/dav-alt/";
        let key1_alt =
            crate::sync::credentials::SystemCredentialStore::account_key(ep1_alt, "user1");
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep1_alt.into(),
                    remote_base_path: "/dir2".into(),
                    username: "user1".into(),
                    password: None,
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert_eq!(
            creds.get_password(&key1_alt).unwrap().as_deref(),
            Some("secret-1")
        );
        assert_eq!(creds.get_password(&key1).unwrap(), None);

        // 2b. Same-origin username change must NOT migrate password to the new account.
        let key2 = crate::sync::credentials::SystemCredentialStore::account_key(ep1_alt, "user2");
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep1_alt.into(),
                    remote_base_path: "/dir2".into(),
                    username: "user2".into(),
                    password: None,
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert_eq!(creds.get_password(&key2).unwrap(), None);
        assert_eq!(
            creds.get_password(&key1_alt).unwrap().as_deref(),
            Some("secret-1")
        );

        // Restore explicit password on key2 for the cross-origin test below.
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep1_alt.into(),
                    remote_base_path: "/dir2".into(),
                    username: "user2".into(),
                    password: Some("secret-1".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert_eq!(creds.get_password(&key2).unwrap().as_deref(), Some("secret-1"));

        // 3. Cross-origin host change must NOT migrate old password.
        let ep_other = "https://other.example.com/dav/";
        let key_other =
            crate::sync::credentials::SystemCredentialStore::account_key(ep_other, "user2");
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep_other.into(),
                    remote_base_path: "/dir2".into(),
                    username: "user2".into(),
                    password: None,
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert_eq!(creds.get_password(&key_other).unwrap(), None);
        assert_eq!(creds.get_password(&key2).unwrap().as_deref(), Some("secret-1"));

        // 4. Scheme downgrade (https -> http on loopback) must NOT migrate password.
        let ep_https_local = "https://127.0.0.1:8080/dav/";
        let ep_http_local = "http://127.0.0.1:8080/dav/";
        let key_https_local =
            crate::sync::credentials::SystemCredentialStore::account_key(ep_https_local, "localu");
        let key_http_local =
            crate::sync::credentials::SystemCredentialStore::account_key(ep_http_local, "localu");
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep_https_local.into(),
                    remote_base_path: "/dav".into(),
                    username: "localu".into(),
                    password: Some("local-secret".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep_http_local.into(),
                    remote_base_path: "/dav".into(),
                    username: "localu".into(),
                    password: None,
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        assert_eq!(creds.get_password(&key_http_local).unwrap(), None);
        assert_eq!(
            creds.get_password(&key_https_local).unwrap().as_deref(),
            Some("local-secret")
        );

        // 5. Write failure preserves old credential (do not delete old key before config write succeeds).
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep_https_local.into(),
                    remote_base_path: "/dav".into(),
                    username: "localu".into(),
                    password: Some("keep-me".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();
        let cfg_path = store.sync_config_path();
        fs::remove_file(&cfg_path).unwrap();
        fs::create_dir_all(cfg_path.join("blocker")).unwrap();

        let err = store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: ep_https_local.into(),
                    remote_base_path: "/dav".into(),
                    username: "localu2".into(),
                    password: Some("new-secret".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap_err();
        let _ = err;
        assert_eq!(
            creds.get_password(&key_https_local).unwrap().as_deref(),
            Some("keep-me")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn conflict_discard_and_deleted_book_guard() {
        let root = std::env::temp_dir().join(format!("paperkite_conflict_del_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文".into()))
            .unwrap();
        let bo = store.create_book_outline(&book.id, "总纲一".into()).unwrap();
        let ent = store
            .save_entity(
                &book.id,
                crate::storage::entity::SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "设定".into(),
                    tags: vec![],
                    extensions: Default::default(),
                },
            )
            .unwrap();
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "笔记".into(),
                extensions: Default::default(),
            })
            .unwrap();

        let ch_conflict = format!(
            "books/{}/chapters/{}.conflict.remote.20261228T000000Z.txt",
            book.id, ch.id
        );
        let outline_conflict = format!(
            "books/{}/outlines/book_{}.conflict.remote.20261228T000000Z.md",
            book.id, bo.id
        );
        let ent_conflict = format!(
            "books/{}/entities/{}.conflict.remote.20261228T000000Z.json",
            book.id, ent.id
        );
        let note_conflict = format!(
            "books/{}/notes/{}.conflict.remote.20261228T000000Z.json",
            book.id, note.id
        );
        let bad_utf8_conflict = format!(
            "books/{}/outlines/book_{}.conflict.badutf8.20261228T000001Z.md",
            book.id, bo.id
        );

        let ent_json = serde_json::to_string(&ent).unwrap();
        let note_json = serde_json::to_string(&note).unwrap();
        crate::storage::atomic_write_bytes(&root.join(&ch_conflict), b"remote ch").unwrap();
        crate::storage::atomic_write_bytes(&root.join(&outline_conflict), b"remote outline").unwrap();
        crate::storage::atomic_write_bytes(&root.join(&ent_conflict), ent_json.as_bytes()).unwrap();
        crate::storage::atomic_write_bytes(&root.join(&note_conflict), note_json.as_bytes()).unwrap();
        crate::storage::atomic_write_bytes(&root.join(&bad_utf8_conflict), &[0xff, 0xfe, 0x80]).unwrap();

        // H4: Deleting chapter or book while unresolved conflicts exist must be blocked.
        assert!(matches!(
            store.move_chapter_to_trash(&book.id, &ch.id),
            Err(PaperkiteError::SyncConflictsPending(_))
        ));
        assert!(matches!(
            store.move_book_to_trash(&book.id),
            Err(PaperkiteError::SyncConflictsPending(_))
        ));

        // Remove conflict files first to test catalog-missing orphan conflicts created externally.
        fs::remove_file(root.join(&ch_conflict)).unwrap();
        fs::remove_file(root.join(&outline_conflict)).unwrap();
        fs::remove_file(root.join(&ent_conflict)).unwrap();
        fs::remove_file(root.join(&note_conflict)).unwrap();
        fs::remove_file(root.join(&bad_utf8_conflict)).unwrap();

        // Deleting chapter then dropping an external conflict copy marks target_missing == true;
        // non-UTF-8 conflict reports read_error.
        store.move_chapter_to_trash(&book.id, &ch.id).unwrap();
        crate::storage::atomic_write_bytes(&root.join(&ch_conflict), b"remote ch").unwrap();
        crate::storage::atomic_write_bytes(&root.join(&bad_utf8_conflict), &[0xff, 0xfe, 0x80]).unwrap();
        let listed = conflict::list_conflicts(&store, Some(&book.id)).unwrap();
        let ch_item = listed.iter().find(|c| c.id == ch_conflict).unwrap();
        assert!(ch_item.target_missing);
        assert!(!ch_item.can_adopt_local);
        assert!(!ch_item.can_adopt_remote);
        let bad_item = listed.iter().find(|c| c.id == bad_utf8_conflict).unwrap();
        assert!(bad_item.read_error.is_some());

        // Clear remaining conflicts so the parent book can be moved to trash, then recreate
        // standalone orphan conflict copies outside the trashed book.
        conflict::discard_conflict(&store, &ch_conflict).unwrap();
        fs::remove_file(root.join(&bad_utf8_conflict)).unwrap();
        store.move_book_to_trash(&book.id).unwrap();
        crate::storage::atomic_write_bytes(&root.join(&outline_conflict), b"orphan outline").unwrap();
        crate::storage::atomic_write_bytes(&root.join(&ent_conflict), ent_json.as_bytes()).unwrap();
        crate::storage::atomic_write_bytes(&root.join(&note_conflict), note_json.as_bytes()).unwrap();

        let orphans = conflict::list_conflicts(&store, Some(&book.id)).unwrap();
        assert_eq!(orphans.len(), 3);
        assert!(orphans.iter().all(|c| c.target_missing));

        // resolve_conflict must refuse writing back into a deleted book directory.
        assert!(conflict::resolve_conflict(
            &store,
            &outline_conflict,
            ConflictResolutionChoice::Remote
        )
        .is_err());
        assert!(conflict::resolve_conflict(
            &store,
            &ent_conflict,
            ConflictResolutionChoice::Remote
        )
        .is_err());
        assert!(conflict::resolve_conflict(
            &store,
            &note_conflict,
            ConflictResolutionChoice::Remote
        )
        .is_err());
        assert!(!store
            .outline_path(
                &book.id,
                &crate::models::book::OutlineScope::Book {
                    outline_id: bo.id.clone(),
                },
            )
            .unwrap()
            .exists());
        assert!(!store.entity_path(&book.id, &ent.id).unwrap().exists());
        assert!(!store.book_note_path(&book.id, &note.id).unwrap().exists());
        assert!(!store.book_meta_path(&book.id).unwrap().exists());

        // discard_conflict cleanly removes orphaned conflict copies.
        conflict::discard_conflict(&store, &outline_conflict).unwrap();
        conflict::discard_conflict(&store, &ent_conflict).unwrap();
        conflict::discard_conflict(&store, &note_conflict).unwrap();
        assert!(conflict::list_conflicts(&store, Some(&book.id)).unwrap().is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_remote_manifest_aborts_sync_without_deleting_local_books() {
        let root = std::env::temp_dir().join(format!("paperkite_empty_manifest_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let cloud = MockCloud::default();

        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文内容".into()))
            .unwrap();
        run_incremental_sync(&store, &cloud, "dev_a").unwrap();

        // Replace remote manifest with an empty files map.
        {
            let mut m_guard = cloud.manifest.lock().unwrap();
            let (mut m, etag) = m_guard.clone().unwrap();
            m.rev += 1;
            m.files.clear();
            *m_guard = Some((m, etag));
        }

        let err = run_incremental_sync(&store, &cloud, "dev_a").unwrap_err();
        assert!(matches!(err, PaperkiteError::Sync(_)), "got {err:?}");
        assert!(err.to_string().contains("空"), "unexpected message: {err}");
        assert_eq!(
            store.read_chapter(&book.id, &ch.id).unwrap().content,
            "正文内容",
            "local chapter must remain untouched"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cas_412_retry_accumulates_report_counters_across_attempts() {
        struct RetryOnceProvider {
            inner: MockCloud,
            injected: Arc<Mutex<bool>>,
            on_before_first_put: Arc<dyn Fn() + Send + Sync>,
        }
        impl SyncProvider for RetryOnceProvider {
            fn provider_id(&self) -> &'static str {
                "retry-count-mock"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                let mut done = self.injected.lock().unwrap();
                if !*done {
                    *done = true;
                    drop(done);
                    (self.on_before_first_put)();
                }
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                self.inner.download_file(remote_path)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        let root_a = std::env::temp_dir().join(format!("paperkite_cnt_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("paperkite_cnt_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();
        let cloud = MockCloud::default();

        let book = store_a
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch_remote = store_a
            .create_chapter(&book.id, None, "远端章".into(), Some("初稿".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Device B updates ch_remote and pushes so Device A will download it in attempt 0.
        store_b
            .save_chapter(&book.id, &ch_remote.id, "远端更新稿".into())
            .unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Device A creates a local chapter to trigger upload + put_manifest on attempt 0.
        store_a
            .create_chapter(&book.id, None, "本地章".into(), Some("本地稿".into()))
            .unwrap();

        let b_clone = store_b.clone();
        let c_clone = cloud.clone();
        let provider = RetryOnceProvider {
            inner: cloud.clone(),
            injected: Arc::new(Mutex::new(false)),
            on_before_first_put: Arc::new(move || {
                b_clone
                    .create_chapter(&book.id, None, "并发章".into(), Some("并发稿".into()))
                    .unwrap();
                run_incremental_sync(&b_clone, &c_clone, "dev_b").unwrap();
            }),
        };

        let report = run_incremental_sync(&store_a, &provider, "dev_a").unwrap();
        // Attempt 0 downloaded ch_remote; attempt 1 saw ch_remote already up to date and downloaded 并发章.
        // Without accumulation across retries, downloaded would be lower than the true total across attempts.
        assert!(
            report.downloaded >= 2,
            "expected accumulated downloaded count >= 2 across 412 retry, got {}",
            report.downloaded
        );
        assert!(report.uploaded >= 1);

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn prune_remote_blobs_respects_manifest_grace_window_and_failures() {
        struct FailOneDeleteProvider {
            inner: MockCloud,
            fail_key: String,
        }
        impl SyncProvider for FailOneDeleteProvider {
            fn provider_id(&self) -> &'static str {
                "fail-one-mock"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                self.inner.download_file(remote_path)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                if remote_path == self.fail_key {
                    return Err(PaperkiteError::Sync("simulated delete error".into()));
                }
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                let mut items = self.inner.list_blobs()?;
                // Inject an invalid non-hex key to confirm secondary whitelist filtering.
                items.push(RemoteBlobEntry {
                    remote_key: "blobs/../escape".into(),
                    size_bytes: Some(999),
                    last_modified: Some(Utc::now() - Duration::hours(100)),
                });
                Ok(items)
            }
        }

        let cloud = MockCloud::default();
        let now = Utc::now();

        // 1. Missing manifest must abort immediately.
        let err = prune_remote_blobs_impl(&cloud, Duration::hours(24), 24, now).unwrap_err();
        assert!(matches!(err, PaperkiteError::Sync(_)));

        // 2. Grace hours validation on SyncManager.
        let root = std::env::temp_dir().join(format!("paperkite_prune_val_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let mgr = SyncManager::new();
        assert!(matches!(
            mgr.prune_remote_blobs(&store, Some(0)),
            Err(PaperkiteError::InvalidInput(_))
        ));
        assert!(matches!(
            mgr.prune_remote_blobs(&store, Some(8761)),
            Err(PaperkiteError::InvalidInput(_))
        ));
        let _ = fs::remove_dir_all(&root);

        // 3. Mixed blobs: referenced, recent unreferenced, unknown-time unreferenced, old deletable, old failing.
        let active_key = format!("blobs/{}", sha256_hex(b"active"));
        let recent_key = format!("blobs/{}", sha256_hex(b"recent"));
        let unknown_key = format!("blobs/{}", sha256_hex(b"unknown"));
        let old_ok_key = format!("blobs/{}", sha256_hex(b"old-ok-payload"));
        let old_fail_key = format!("blobs/{}", sha256_hex(b"old-fail"));

        let mut files_map = std::collections::BTreeMap::new();
        files_map.insert(
            "books/bk_1/chapters/ch_1.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"active"),
                updated_at: now,
                size: 6,
                deleted: false,
                remote_key: Some(active_key.clone()),
            },
        );
        let manifest = SyncManifest {
            schema_version: crate::models::SCHEMA_VERSION,
            rev: 1,
            updated_at: now,
            files: files_map,
            extensions: Default::default(),
        };
        cloud
            .put_manifest(&manifest, None, true)
            .unwrap();

        {
            let mut f = cloud.files.lock().unwrap();
            f.insert(active_key.clone(), b"active".to_vec());
            f.insert(recent_key.clone(), b"recent".to_vec());
            f.insert(unknown_key.clone(), b"unknown".to_vec());
            f.insert(old_ok_key.clone(), b"old-ok-payload".to_vec());
            f.insert(old_fail_key.clone(), b"old-fail".to_vec());
        }
        {
            let mut t = cloud.blob_times.lock().unwrap();
            t.insert(active_key.clone(), Some(now - Duration::hours(100)));
            t.insert(recent_key.clone(), Some(now - Duration::hours(2)));
            t.insert(unknown_key.clone(), None);
            t.insert(old_ok_key.clone(), Some(now - Duration::hours(48)));
            t.insert(old_fail_key.clone(), Some(now - Duration::hours(48)));
        }

        let provider = FailOneDeleteProvider {
            inner: cloud.clone(),
            fail_key: old_fail_key.clone(),
        };
        let report = prune_remote_blobs_impl(&provider, Duration::hours(24), 24, now).unwrap();
        assert_eq!(report.scanned, 5);
        assert_eq!(report.referenced, 1);
        assert_eq!(report.deleted, 1);
        assert_eq!(report.freed_bytes, b"old-ok-payload".len() as u64);
        assert_eq!(report.skipped_recent, 1);
        assert_eq!(report.skipped_unknown_time, 1);
        assert_eq!(report.failed, 1);
        assert_eq!(report.pruned_tombstones, 0);
        assert_eq!(report.grace_hours, 24);

        let remaining = cloud.files.lock().unwrap();
        assert!(remaining.contains_key(&active_key));
        assert!(remaining.contains_key(&recent_key));
        assert!(remaining.contains_key(&unknown_key));
        assert!(!remaining.contains_key(&old_ok_key));
        assert!(remaining.contains_key(&old_fail_key));
    }

    #[test]
    fn remote_base_path_rejects_empty_and_dot_segments() {
        assert!(normalize_remote_base_path("").is_err());
        assert!(normalize_remote_base_path("   ").is_err());
        assert!(normalize_remote_base_path("/").is_err());
        assert!(normalize_remote_base_path("///").is_err());
        assert!(normalize_remote_base_path(".").is_err());
        assert!(normalize_remote_base_path("Paperkite/../other").is_err());
        assert!(normalize_remote_base_path("Paperkite/./sub").is_err());
        assert_eq!(
            normalize_remote_base_path(" /Paperkite//novels/ ").unwrap(),
            "Paperkite/novels"
        );
    }

    #[test]
    fn clear_remote_sync_data_deletes_cloud_resets_baseline_disables_sync_and_keeps_local_books() {
        struct FailingClearProvider;
        impl SyncProvider for FailingClearProvider {
            fn provider_id(&self) -> &'static str {
                "failing"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                Ok("ok".into())
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                Ok(None)
            }
            fn put_manifest(
                &self,
                _manifest: &SyncManifest,
                _expected_etag: Option<&str>,
                _create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                Ok(None)
            }
            fn download_file(&self, _remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                Err(PaperkiteError::NotFound("none".into()))
            }
            fn upload_file(&self, _remote_path: &str, _bytes: &[u8]) -> PaperkiteResult<()> {
                Ok(())
            }
            fn delete_file(&self, _remote_path: &str) -> PaperkiteResult<()> {
                Ok(())
            }
            fn delete_remote_root(&self) -> PaperkiteResult<()> {
                Err(PaperkiteError::Sync("simulated network failure".into()))
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                Ok(Vec::new())
            }
        }

        let root = std::env::temp_dir().join(format!("paperkite_clear_remote_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let creds = MemoryCredentialStore::default();

        // Empty remote_base_path must be rejected when saving config.
        let empty_err = store.save_sync_config(
            SaveSyncConfigInput {
                enabled: false,
                endpoint: "https://dav.example.com/dav".into(),
                remote_base_path: "   ".into(),
                username: "user@example.com".into(),
                password: Some("pw".into()),
                clear_password: false,
                auto_sync: true,
                sync_on_typing: true,
                    confirm_before_pull: true,
                debounce_secs: 15,
                min_interval_secs: 60,
            },
            &creds,
        );
        assert!(matches!(empty_err, Err(PaperkiteError::InvalidInput(_))));

        // Valid config + synced local book.
        store
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: "https://dav.example.com/dav".into(),
                    remote_base_path: "/Paperkite/".into(),
                    username: "user@example.com".into(),
                    password: Some("pw".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();

        let book = store
            .create_book("本地保留作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("珍贵正文内容".into()))
            .unwrap();

        let cloud = MockCloud::default();
        run_incremental_sync(&store, &cloud, "dev_1").unwrap();
        assert!(store.sync_state_path().exists());
        assert!(cloud.fetch_manifest().unwrap().is_some());

        // Negative 1: empty remote path rejected before touching provider or local state.
        assert!(matches!(
            clear_remote_sync_data_impl(&store, &cloud, ""),
            Err(PaperkiteError::InvalidInput(_))
        ));
        assert!(cloud.fetch_manifest().unwrap().is_some());
        assert!(store.sync_state_path().exists());
        assert!(store.load_sync_config().unwrap().enabled);

        // Negative 2: remote delete failure must NOT reset baseline or disable sync.
        let fail_err = clear_remote_sync_data_impl(&store, &FailingClearProvider, "Paperkite");
        assert!(matches!(fail_err, Err(PaperkiteError::Sync(_))));
        assert!(store.sync_state_path().exists());
        assert!(store.load_sync_config().unwrap().enabled);

        // Happy path: remote cleared, baseline reset, sync disabled, local book intact.
        let result = clear_remote_sync_data_impl(&store, &cloud, "/Paperkite/").unwrap();
        assert_eq!(
            result,
            ClearRemoteSyncResult {
                remote_path: "Paperkite".into(),
                baseline_reset: true,
                sync_disabled: true,
            }
        );
        assert!(cloud.fetch_manifest().unwrap().is_none());
        assert!(cloud.files.lock().unwrap().is_empty());
        assert!(!store.sync_state_path().exists());
        assert!(!store.sync_bases_dir().exists());
        assert!(!store.load_sync_config().unwrap().enabled);
        assert_eq!(
            store.read_chapter(&book.id, &ch.id).unwrap().content,
            "珍贵正文内容"
        );

        // Re-syncing afterwards works cleanly as fresh first-time upload without protection error.
        let rep = run_incremental_sync(&store, &cloud, "dev_1").unwrap();
        assert!(rep.uploaded >= 3);
        assert!(cloud.fetch_manifest().unwrap().is_some());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preview_sync_pure_local_upload_completes_silently_without_pending_plan() {
        let root = std::env::temp_dir().join(format!("pk_prev_upload_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        store
            .create_chapter(&book.id, None, "第一章".into(), Some("本地新建正文".into()))
            .unwrap();

        let cloud = MockCloud::default();
        let (outcome, plan_opt) = prepare_sync_plan_with_provider(
            &store,
            &cloud,
            "dev_a",
            true,
            false,
            None,
            PreviewLimits::default(),
        )
        .unwrap();

        assert!(plan_opt.is_none());
        match outcome {
            SyncPrepareOutcome::Completed { report } => {
                assert!(report.uploaded >= 3);
                assert_eq!(report.downloaded, 0);
            }
            other => panic!("expected Completed for pure local upload, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preview_sync_stages_remote_changes_without_disk_mutation_and_commits_cleanly() {
        let root_a = std::env::temp_dir().join(format!("pk_prev_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("pk_prev_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();

        // Device A initializes a book with 2 chapters and syncs
        let book = store_a
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch1 = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("第一行\n第二行".into()))
            .unwrap();
        let ch2 = store_a
            .create_chapter(&book.id, None, "第二章".into(), Some("待删除章节".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Device A modifies ch1, deletes ch2, and adds ch3
        store_a
            .save_chapter(&book.id, &ch1.id, "第一行\n修改后的第二行\n新增第三行".into())
            .unwrap();
        store_a.move_chapter_to_trash(&book.id, &ch2.id).unwrap();
        let ch3 = store_a
            .create_chapter(&book.id, None, "第三章".into(), Some("全新章节内容".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

        // Device B prepares sync preview -> must NOT touch local disk yet
        let (outcome, plan_opt) = prepare_sync_plan_with_provider(
            &store_b,
            &cloud,
            "dev_b",
            true,
            false,
            None,
            PreviewLimits::default(),
        )
        .unwrap();

        let plan = plan_opt.expect("expected pending sync plan");
        let summary = match outcome {
            SyncPrepareOutcome::Pending { summary } => summary,
            other => panic!("expected Pending outcome, got {other:?}"),
        };

        assert!(!summary.lightweight_mode);
        assert!(summary.add_count >= 1);
        assert!(summary.modify_count >= 1);
        assert!(summary.delete_count >= 1);

        let ch1_rel = format!("books/{}/chapters/{}.txt", book.id, ch1.id);
        let ch2_rel = format!("books/{}/chapters/{}.txt", book.id, ch2.id);
        let ch3_rel = format!("books/{}/chapters/{}.txt", book.id, ch3.id);

        let ch1_item = summary.items.iter().find(|i| i.rel_path == ch1_rel).unwrap();
        assert_eq!(ch1_item.title, "第一章");
        assert_eq!(ch1_item.book_title.as_deref(), Some("测试作品"));
        assert_eq!(ch1_item.action, crate::sync::preview::PendingSyncAction::Modify);
        assert_eq!(ch1_item.added_lines, Some(2));
        assert_eq!(ch1_item.deleted_lines, Some(1));

        let ch2_item = summary.items.iter().find(|i| i.rel_path == ch2_rel).unwrap();
        assert_eq!(ch2_item.action, crate::sync::preview::PendingSyncAction::Delete);

        let ch3_item = summary.items.iter().find(|i| i.rel_path == ch3_rel).unwrap();
        assert_eq!(ch3_item.title, "第三章");
        assert_eq!(ch3_item.action, crate::sync::preview::PendingSyncAction::Add);

        // Verify local disk on Device B is completely untouched before commit
        assert_eq!(
            store_b.read_chapter(&book.id, &ch1.id).unwrap().content,
            "第一行\n第二行"
        );
        assert!(store_b.read_chapter(&book.id, &ch2.id).is_ok());
        assert!(store_b.read_chapter(&book.id, &ch3.id).is_err());

        // Inspect detail before commit
        let detail = build_item_detail(
            &store_b,
            plan.items_meta.get(&ch1_rel).unwrap(),
            plan.cached_remote_bytes.get(&ch1_rel).map(|v| v.as_slice()),
        )
        .unwrap();
        assert_eq!(detail.local_content, "第一行\n第二行");
        assert_eq!(detail.remote_content, "第一行\n修改后的第二行\n新增第三行");

        // Commit plan -> applies changes atomically and creates pre-sync snapshot
        let report =
            commit_pending_plan_with_provider(&store_b, &cloud, "dev_b", &plan, None).unwrap();
        assert!(report.downloaded >= 2);
        assert!(report.deleted_local >= 1);
        assert_eq!(
            store_b.read_chapter(&book.id, &ch1.id).unwrap().content,
            "第一行\n修改后的第二行\n新增第三行"
        );
        assert_eq!(
            store_b.read_chapter(&book.id, &ch3.id).unwrap().content,
            "全新章节内容"
        );
        let snaps = store_b.list_snapshots(&book.id, &ch1.id).unwrap();
        assert!(snaps.iter().any(|s| s.reason == "pre-sync"));

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn preview_sync_rejects_stale_plan_and_supports_lightweight_degradation() {
        let root_a = std::env::temp_dir().join(format!("pk_prev_stale_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("pk_prev_stale_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();
        let book = store_a
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch1 = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("初始版本".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Remote changes from Device A
        store_a
            .save_chapter(&book.id, &ch1.id, "远端版本一，内容超过阈值用于触发轻量模式".into())
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

        // Prepare with tiny byte limit to force lightweight manifest degradation
        let (outcome, plan_opt) = prepare_sync_plan_with_provider(
            &store_b,
            &cloud,
            "dev_b",
            true,
            false,
            None,
            PreviewLimits {
                max_bytes: 10,
                max_files: 500,
            },
        )
        .unwrap();
        let plan = plan_opt.expect("expected lightweight pending plan");
        let summary = match outcome {
            SyncPrepareOutcome::Pending { summary } => summary,
            other => panic!("expected Pending, got {other:?}"),
        };
        assert!(summary.lightweight_mode);
        assert!(summary.degraded_reason.is_some());

        let ch1_rel = format!("books/{}/chapters/{}.txt", book.id, ch1.id);
        let ch1_summary = summary.items.iter().find(|i| i.rel_path == ch1_rel).unwrap();
        assert_eq!(ch1_summary.title, "第一章");
        assert!(!ch1_summary.content_cached);

        // Another device pushes newer revision while preview modal is open
        store_a
            .save_chapter(&book.id, &ch1.id, "远端版本二".into())
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

        // Committing the stale plan must fail with SyncPlanStale and leave Device B disk untouched
        let err = commit_pending_plan_with_provider(&store_b, &cloud, "dev_b", &plan, None);
        assert!(matches!(err, Err(PaperkiteError::SyncPlanStale(_))));
        assert_eq!(
            store_b.read_chapter(&book.id, &ch1.id).unwrap().content,
            "初始版本"
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn preview_sync_export_zip_and_skip_pull_and_disable_auto_sync_leave_workspace_intact() {
        let root_a = std::env::temp_dir().join(format!("pk_prev_zip_a_{}", Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("pk_prev_zip_b_{}", Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();
        let creds = MemoryCredentialStore::default();

        store_b
            .save_sync_config(
                SaveSyncConfigInput {
                    enabled: true,
                    endpoint: "https://dav.example.com/dav".into(),
                    remote_base_path: "Paperkite".into(),
                    username: "user@example.com".into(),
                    password: Some("pw".into()),
                    clear_password: false,
                    auto_sync: true,
                    sync_on_typing: true,
                    confirm_before_pull: true,
                    debounce_secs: 15,
                    min_interval_secs: 60,
                },
                &creds,
            )
            .unwrap();

        let cloud = MockCloud::default();
        let book = store_a
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch1 = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("旧内容".into()))
            .unwrap();
        let ch2 = store_a
            .create_chapter(&book.id, None, "待删章".into(), Some("旧待删".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
        run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

        // Remote modifies ch1, deletes ch2, adds two chapters with duplicate title "重复章"
        store_a
            .save_chapter(&book.id, &ch1.id, "云端新内容".into())
            .unwrap();
        store_a.move_chapter_to_trash(&book.id, &ch2.id).unwrap();
        store_a
            .create_chapter(&book.id, None, "重复章".into(), Some("重复正文一".into()))
            .unwrap();
        store_a
            .create_chapter(&book.id, None, "重复章".into(), Some("重复正文二".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

        // Leave/background skip_pull_if_pending returns SkippedPendingPull without mutating disk
        let (skip_out, skip_plan) = prepare_sync_plan_with_provider(
            &store_b,
            &cloud,
            "dev_b",
            true,
            true,
            None,
            PreviewLimits::default(),
        )
        .unwrap();
        assert!(skip_plan.is_none());
        assert!(matches!(
            skip_out,
            SyncPrepareOutcome::SkippedPendingPull { change_count, .. } if change_count >= 4
        ));

        // Prepare normal preview & build readable ZIP
        let (_, plan_opt) = prepare_sync_plan_with_provider(
            &store_b,
            &cloud,
            "dev_b",
            true,
            false,
            None,
            PreviewLimits::default(),
        )
        .unwrap();
        let plan = plan_opt.expect("expected pending plan");
        let artifact = build_pending_sync_zip_artifact(
            &store_b,
            &plan.summary,
            &plan.items_meta,
            &plan.cached_remote_bytes,
            Some(&cloud),
        )
        .unwrap();

        let file = fs::File::open(&artifact.staging_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut names: Vec<String> = Vec::new();
        for i in 0..archive.len() {
            names.push(archive.by_index(i).unwrap().name().to_string());
        }
        assert!(names.iter().any(|n| n == "变更摘要.txt"));
        assert!(names.iter().any(|n| n == "测试作品/修改/第一章.txt"));
        assert!(names.iter().any(|n| n == "测试作品/新增/重复章.txt"));
        assert!(names.iter().any(|n| n == "测试作品/新增/重复章 (2).txt"));
        assert!(names.iter().any(|n| n == "测试作品/云端已删除清单.txt"));

        // Local workspace remains completely untouched
        assert_eq!(store_b.read_chapter(&book.id, &ch1.id).unwrap().content, "旧内容");
        assert!(store_b.read_chapter(&book.id, &ch2.id).is_ok());

        // disable_auto_sync switches to manual-only while preserving enabled=true and config
        store_b.disable_auto_sync().unwrap();
        let cfg = store_b.load_sync_config().unwrap();
        assert!(cfg.enabled);
        assert!(!cfg.auto_sync);
        assert_eq!(cfg.endpoint, "https://dav.example.com/dav");

        let _ = fs::remove_file(&artifact.staging_path);
        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn preview_sync_triggers_lightweight_on_max_files_and_preserves_plan_on_transient_commit_failure() {
        let root_a = std::env::temp_dir().join(format!("pk_prev_f_a_{}", ulid::Ulid::new()));
        let root_b = std::env::temp_dir().join(format!("pk_prev_f_b_{}", ulid::Ulid::new()));
        let store_a = WorkspaceStore::new(root_a.clone());
        let store_b = WorkspaceStore::new(root_b.clone());
        store_a.ensure_initialized().unwrap();
        store_b.ensure_initialized().unwrap();

        let cloud = MockCloud::default();
        let book = store_a
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch1 = store_a
            .create_chapter(&book.id, None, "第一章".into(), Some("正文一".into()))
            .unwrap();
        let _ch2 = store_a
            .create_chapter(&book.id, None, "第二章".into(), Some("正文二".into()))
            .unwrap();
        run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

        // Exceed max_files limit -> triggers lightweight mode
        let (outcome, plan_opt) = prepare_sync_plan_with_provider(
            &store_b,
            &cloud,
            "dev_b",
            true,
            false,
            None,
            PreviewLimits {
                max_bytes: 48 * 1024 * 1024,
                max_files: 1,
            },
        )
        .unwrap();
        let plan = plan_opt.expect("expected lightweight pending plan");
        assert!(matches!(
            outcome,
            SyncPrepareOutcome::Pending { ref summary } if summary.lightweight_mode && summary.degraded_reason.is_some()
        ));

        let ch1_rel = format!("books/{}/chapters/{}.txt", book.id, ch1.id);
        assert!(!plan.cached_remote_bytes.contains_key(&ch1_rel));

        // On-demand detail fetches single item cleanly
        let meta = plan.items_meta.get(&ch1_rel).unwrap();
        let remote_key = crate::sync::engine::resolve_download_remote_key(
            &ch1_rel,
            meta.remote_entry.as_ref().unwrap(),
        )
        .unwrap();
        let remote_bytes = cloud.download_file(&remote_key).unwrap();
        let detail = build_item_detail(&store_b, meta, Some(&remote_bytes)).unwrap();
        assert_eq!(detail.remote_content, "正文一");

        // Commit failure due to non-stale error (e.g. missing WebDAV credentials/config) must preserve pending_plan
        let manager = SyncManager::new();
        let plan_id = plan.plan_id.clone();
        {
            let mut guard = manager.pending_plan.lock().unwrap();
            *guard = Some(plan);
        }
        let err = manager.commit_sync_plan(&store_b, &plan_id);
        assert!(err.is_err());
        assert!(!matches!(err, Err(PaperkiteError::SyncPlanStale(_))));
        // Plan is still intact so user can retry or export ZIP
        let summary_after = manager.get_pending_sync_summary();
        assert_eq!(
            summary_after.as_ref().map(|s| s.plan_id.as_str()),
            Some(plan_id.as_str())
        );

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn prune_remote_blobs_prunes_expired_tombstones_and_keeps_recent_and_active() {
        let cloud = MockCloud::default();
        let now = Utc::now();
        let mut files = std::collections::BTreeMap::new();
        files.insert(
            "books/bk_1/chapters/ch_active.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"active"),
                updated_at: now - Duration::hours(100),
                size: 6,
                deleted: false,
                remote_key: None,
            },
        );
        files.insert(
            "books/bk_1/chapters/ch_old_del.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"old"),
                updated_at: now - Duration::hours(48),
                size: 0,
                deleted: true,
                remote_key: None,
            },
        );
        files.insert(
            "books/bk_1/chapters/ch_recent_del.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"recent"),
                updated_at: now - Duration::hours(2),
                size: 0,
                deleted: true,
                remote_key: None,
            },
        );
        let manifest = SyncManifest {
            schema_version: crate::models::SCHEMA_VERSION,
            rev: 5,
            updated_at: now - Duration::hours(2),
            files,
            extensions: Default::default(),
        };
        cloud.put_manifest(&manifest, None, true).unwrap();

        let report = prune_remote_blobs_impl(&cloud, Duration::hours(24), 24, now).unwrap();
        assert_eq!(report.pruned_tombstones, 1);

        let (updated, _) = cloud.fetch_manifest().unwrap().unwrap();
        assert_eq!(updated.rev, 6);
        assert!(updated.files.contains_key("books/bk_1/chapters/ch_active.txt"));
        assert!(updated.files.contains_key("books/bk_1/chapters/ch_recent_del.txt"));
        assert!(!updated.files.contains_key("books/bk_1/chapters/ch_old_del.txt"));
    }

    #[test]
    fn prune_remote_blobs_all_tombstone_manifest_keeps_newest_entry() {
        let cloud = MockCloud::default();
        let now = Utc::now();
        let mut files = std::collections::BTreeMap::new();
        files.insert(
            "books/bk_1/chapters/ch_a.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"a"),
                updated_at: now - Duration::hours(72),
                size: 0,
                deleted: true,
                remote_key: None,
            },
        );
        files.insert(
            "books/bk_1/chapters/ch_b.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"b"),
                updated_at: now - Duration::hours(48),
                size: 0,
                deleted: true,
                remote_key: None,
            },
        );
        files.insert(
            "books/bk_1/chapters/ch_c.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"c"),
                updated_at: now - Duration::hours(48),
                size: 0,
                deleted: true,
                remote_key: None,
            },
        );
        let manifest = SyncManifest {
            schema_version: crate::models::SCHEMA_VERSION,
            rev: 10,
            updated_at: now - Duration::hours(48),
            files,
            extensions: Default::default(),
        };
        cloud.put_manifest(&manifest, None, true).unwrap();

        let report = prune_remote_blobs_impl(&cloud, Duration::hours(24), 24, now).unwrap();
        assert_eq!(report.pruned_tombstones, 2);

        let (updated, _) = cloud.fetch_manifest().unwrap().unwrap();
        assert_eq!(updated.rev, 11);
        assert_eq!(updated.files.len(), 1);
        // Tie-break between ch_b and ch_c (same updated_at) keeps the lexicographically greatest key.
        assert!(updated.files.contains_key("books/bk_1/chapters/ch_c.txt"));
    }

    #[test]
    fn prune_remote_blobs_retries_once_on_precondition_failed_and_succeeds() {
        struct ConflictOnceProvider {
            inner: MockCloud,
            failed_once: Arc<Mutex<bool>>,
        }
        impl SyncProvider for ConflictOnceProvider {
            fn provider_id(&self) -> &'static str {
                "conflict-once"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                manifest: &SyncManifest,
                expected_etag: Option<&str>,
                create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                let mut f = self.failed_once.lock().unwrap();
                if !*f {
                    *f = true;
                    return Err(PaperkiteError::SyncPreconditionFailed("simulated 412".into()));
                }
                self.inner.put_manifest(manifest, expected_etag, create_only)
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                self.inner.download_file(remote_path)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        let cloud = MockCloud::default();
        let now = Utc::now();
        let mut files = std::collections::BTreeMap::new();
        files.insert(
            "books/bk_1/chapters/ch_keep.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"keep"),
                updated_at: now,
                size: 4,
                deleted: false,
                remote_key: None,
            },
        );
        files.insert(
            "books/bk_1/chapters/ch_old_del.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"old"),
                updated_at: now - Duration::hours(48),
                size: 0,
                deleted: true,
                remote_key: None,
            },
        );
        let manifest = SyncManifest {
            schema_version: crate::models::SCHEMA_VERSION,
            rev: 3,
            updated_at: now,
            files,
            extensions: Default::default(),
        };
        cloud.put_manifest(&manifest, None, true).unwrap();

        let provider = ConflictOnceProvider {
            inner: cloud.clone(),
            failed_once: Arc::new(Mutex::new(false)),
        };
        let report = prune_remote_blobs_impl(&provider, Duration::hours(24), 24, now).unwrap();
        assert_eq!(report.pruned_tombstones, 1);

        let (updated, _) = cloud.fetch_manifest().unwrap().unwrap();
        assert_eq!(updated.rev, 4);
        assert!(!updated.files.contains_key("books/bk_1/chapters/ch_old_del.txt"));
    }

    #[test]
    fn prune_remote_blobs_persistent_412_preserves_blob_cleanup_with_zero_pruned_tombstones() {
        struct AlwaysConflictProvider {
            inner: MockCloud,
        }
        impl SyncProvider for AlwaysConflictProvider {
            fn provider_id(&self) -> &'static str {
                "always-conflict"
            }
            fn test_connection(&self) -> PaperkiteResult<String> {
                self.inner.test_connection()
            }
            fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
                self.inner.fetch_manifest()
            }
            fn put_manifest(
                &self,
                _manifest: &SyncManifest,
                _expected_etag: Option<&str>,
                _create_only: bool,
            ) -> PaperkiteResult<Option<String>> {
                Err(PaperkiteError::SyncPreconditionFailed("persistent 412".into()))
            }
            fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
                self.inner.download_file(remote_path)
            }
            fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
                self.inner.upload_file(remote_path, bytes)
            }
            fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
                self.inner.delete_file(remote_path)
            }
            fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
                self.inner.list_blobs()
            }
        }

        let cloud = MockCloud::default();
        let now = Utc::now();
        let old_blob_key = format!("blobs/{}", sha256_hex(b"orphan"));
        let mut files = std::collections::BTreeMap::new();
        files.insert(
            "books/bk_1/chapters/ch_keep.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"keep"),
                updated_at: now,
                size: 4,
                deleted: false,
                remote_key: None,
            },
        );
        files.insert(
            "books/bk_1/chapters/ch_old_del.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"old"),
                updated_at: now - Duration::hours(48),
                size: 0,
                deleted: true,
                remote_key: None,
            },
        );
        let manifest = SyncManifest {
            schema_version: crate::models::SCHEMA_VERSION,
            rev: 7,
            updated_at: now,
            files,
            extensions: Default::default(),
        };
        cloud.put_manifest(&manifest, None, true).unwrap();
        cloud.files.lock().unwrap().insert(old_blob_key.clone(), b"orphan".to_vec());
        cloud
            .blob_times
            .lock()
            .unwrap()
            .insert(old_blob_key.clone(), Some(now - Duration::hours(72)));

        let provider = AlwaysConflictProvider {
            inner: cloud.clone(),
        };
        let report = prune_remote_blobs_impl(&provider, Duration::hours(24), 24, now).unwrap();
        assert_eq!(report.deleted, 1);
        assert_eq!(report.pruned_tombstones, 0);
        assert!(!cloud.files.lock().unwrap().contains_key(&old_blob_key));

        let (still_there, _) = cloud.fetch_manifest().unwrap().unwrap();
        assert_eq!(still_there.rev, 7);
        assert!(still_there.files.contains_key("books/bk_1/chapters/ch_old_del.txt"));
    }

    #[test]
    fn get_remote_storage_usage_splits_active_stale_prunable_and_handles_missing_manifest() {
        let now = Utc::now();
        let active_key = format!("blobs/{}", sha256_hex(b"active-content"));
        let stale_old_key = format!("blobs/{}", sha256_hex(b"stale-old"));
        let stale_recent_key = format!("blobs/{}", sha256_hex(b"stale-recent"));
        let stale_unknown_key = format!("blobs/{}", sha256_hex(b"stale-unknown"));

        // Case 1: missing manifest returns manifest_exists = false and prunable = 0.
        let empty_cloud = MockCloud::default();
        empty_cloud
            .files
            .lock()
            .unwrap()
            .insert(stale_old_key.clone(), vec![1u8; 500]);
        empty_cloud
            .blob_times
            .lock()
            .unwrap()
            .insert(stale_old_key.clone(), Some(now - Duration::hours(72)));

        let empty_usage =
            get_remote_storage_usage_impl(&empty_cloud, Duration::hours(24), 24, now).unwrap();
        assert!(!empty_usage.manifest_exists);
        assert_eq!(empty_usage.manifest_bytes, 0);
        assert_eq!(empty_usage.total_objects, 1);
        assert_eq!(empty_usage.active_objects, 0);
        assert_eq!(empty_usage.stale_objects, 1);
        assert_eq!(empty_usage.stale_bytes, 500);
        assert_eq!(empty_usage.prunable_objects, 0);
        assert_eq!(empty_usage.prunable_bytes, 0);

        // Case 2: manifest present with active + stale (old/recent/unknown time).
        let cloud = MockCloud::default();
        let mut files = std::collections::BTreeMap::new();
        files.insert(
            "books/bk_1/chapters/ch_1.txt".into(),
            crate::models::sync::SyncFileEntry {
                sha256: sha256_hex(b"active-content"),
                updated_at: now,
                size: 100,
                deleted: false,
                remote_key: Some(active_key.clone()),
            },
        );
        let manifest = SyncManifest {
            schema_version: crate::models::SCHEMA_VERSION,
            rev: 3,
            updated_at: now,
            files,
            extensions: Default::default(),
        };
        cloud.put_manifest(&manifest, None, true).unwrap();
        {
            let mut f = cloud.files.lock().unwrap();
            f.insert(active_key.clone(), vec![0u8; 100]);
            f.insert(stale_old_key.clone(), vec![0u8; 250]);
            f.insert(stale_recent_key.clone(), vec![0u8; 80]);
            f.insert(stale_unknown_key.clone(), vec![0u8; 40]);
        }
        {
            let mut t = cloud.blob_times.lock().unwrap();
            t.insert(active_key.clone(), Some(now - Duration::hours(100)));
            t.insert(stale_old_key.clone(), Some(now - Duration::hours(30)));
            t.insert(stale_recent_key.clone(), Some(now - Duration::hours(2)));
            t.insert(stale_unknown_key.clone(), None);
        }

        let usage = get_remote_storage_usage_impl(&cloud, Duration::hours(24), 24, now).unwrap();
        assert!(usage.manifest_exists);
        assert!(usage.manifest_bytes > 0);
        assert_eq!(usage.total_objects, 4);
        assert_eq!(usage.active_objects, 1);
        assert_eq!(usage.active_bytes, 100);
        assert_eq!(usage.stale_objects, 3);
        assert_eq!(usage.stale_bytes, 370);
        assert_eq!(usage.prunable_objects, 1);
        assert_eq!(usage.prunable_bytes, 250);
        assert_eq!(usage.total_bytes, usage.manifest_bytes + 470);
        assert_eq!(usage.grace_hours, 24);
    }

    #[test]
    fn test_connection_and_storage_usage_fail_fast_when_run_lock_held() {
        let root = std::env::temp_dir().join(format!("paperkite_run_lock_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        let manager = SyncManager::new();
        let _held_guard = manager.run_lock.lock().unwrap();

        let conn_err = manager
            .test_connection(&store, None)
            .expect_err("test_connection should fail fast when run_lock is held");
        assert!(
            conn_err.to_string().contains("正在执行同步或云端维护"),
            "unexpected error: {conn_err}"
        );

        let usage_err = manager
            .get_remote_storage_usage(&store, Some(24))
            .expect_err("get_remote_storage_usage should fail fast when run_lock is held");
        assert!(
            usage_err.to_string().contains("正在执行同步或云端维护"),
            "unexpected error: {usage_err}"
        );

        let invalid_hours_err = manager
            .get_remote_storage_usage(&store, Some(0))
            .expect_err("invalid grace_hours should be rejected before acquiring run_lock");
        assert!(
            invalid_hours_err.to_string().contains("至少为 1 小时"),
            "unexpected error: {invalid_hours_err}"
        );

        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod audit_batch3_tests;

#[cfg(test)]
mod audit_batch3_review_tests;
