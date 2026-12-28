pub mod config;
pub mod conflict;
pub mod credentials;
pub mod engine;
pub mod merge;
pub mod path_filter;
pub mod webdav;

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
use crate::sync::conflict::ConflictItem;
use crate::sync::credentials::{CredentialStore, SystemCredentialStore};
use crate::sync::engine::{run_incremental_sync, SyncReport};
use crate::sync::webdav::WebDavProvider;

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
}

impl SyncManager {
    pub fn new() -> Self {
        Self {
            run_lock: Arc::new(Mutex::new(())),
            activity: Arc::new((Mutex::new(false), Condvar::new())),
        }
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
        let creds = SystemCredentialStore;
        store.save_sync_config(input, &creds)
    }

    pub fn test_connection(
        &self,
        store: &WorkspaceStore,
        input: Option<TestSyncConnectionInput>,
    ) -> PaperkiteResult<SyncConnectionTestResult> {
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
        let conflicts = conflict::list_conflicts(store, None)?;
        let configured = cfg.is_configured();
        let status_str = if !cfg.enabled || !configured {
            "unconfigured"
        } else if !conflicts.is_empty() {
            "conflict"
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
            conflict_count: conflicts.len(),
            consecutive_failures: state.consecutive_failures,
            next_retry_after: state.next_retry_after,
        })
    }

    pub fn trigger_sync(&self, store: &WorkspaceStore, force: bool) -> PaperkiteResult<SyncReport> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();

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

        match run_incremental_sync(store, &provider, &device.device_id) {
            Ok(report) => Ok(report),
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
        resolved_content: String,
    ) -> PaperkiteResult<()> {
        let _guard = self
            .run_lock
            .lock()
            .map_err(|_| PaperkiteError::Sync("同步互斥锁异常".into()))?;
        let _active = self.mark_active();
        conflict::resolve_conflict(store, conflict_id, resolved_content)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::sync::{Arc, Mutex};
    use ulid::Ulid;

    use super::*;
    use crate::sync::credentials::MemoryCredentialStore;

    #[derive(Default, Clone)]
    struct MockCloud {
        manifest: Arc<Mutex<Option<(SyncManifest, String)>>>,
        etag_seq: Arc<Mutex<u64>>,
        files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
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

        // 4. Inspect conflict list & resolve it cleanly.
        let conflicts = conflict::list_conflicts(&store_b, Some(&book_id)).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].chapter_id.as_deref(), Some(ch1_id.as_str()));

        conflict::resolve_conflict(
            &store_b,
            &conflicts[0].id,
            "手工合并后的最终完美版本。".into(),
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
            "手工合并后的最终完美版本。"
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
        assert_eq!(
            String::from_utf8(cloud.download_file(&ch3_rel).unwrap()).unwrap(),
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
        crate::storage::atomic_write_bytes(&store.root().join(&outline_conflict_rel), b"remote outline").unwrap();
        crate::storage::atomic_write_bytes(&store.root().join(&note_conflict_rel), b"{}").unwrap();

        conflict::resolve_conflict(&store, &outline_conflict_rel, "第一行\r\n第二行\r第三行".into())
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

        let mut updated_note = note.clone();
        updated_note.content = "合并后的笔记".into();
        let note_json = serde_json::to_string_pretty(&updated_note).unwrap();
        conflict::resolve_conflict(&store, &note_conflict_rel, note_json).unwrap();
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
                if remote_path.ends_with(&format!("{}.txt", self.chapter_id)) {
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
        let hook_provider = DownloadEditHookProvider {
            inner: cloud.clone(),
            store_to_edit: store_b.clone(),
            book_id: book.id.clone(),
            chapter_id: ch.id.clone(),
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
        let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);
        let cloud_bytes = cloud.download_file(&ch_rel).unwrap();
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
                Some("新书名".into()),
                None,
                None,
                None,
                None,
                None,
                None,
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
            "x".into()
        )
        .is_err());
        assert!(conflict::resolve_conflict(
            &store,
            ".paperkite/sync-config.conflict.dev.20261228T000000Z.json",
            "{}".into()
        )
        .is_err());

        let bad_ent_conflict = format!(
            "books/{}/entities/ent_1.conflict.remote.20261228T000000Z.json",
            book.id
        );
        crate::storage::atomic_write_bytes(&store.root().join(&bad_ent_conflict), b"{}").unwrap();
        assert!(conflict::resolve_conflict(&store, &bad_ent_conflict, "not json".into()).is_err());

        // Binary cover image conflict must reject plain-text overwrite and preserve original bytes.
        let cover_rel = format!("books/{}/cover.png", book.id);
        let cover_conflict = format!(
            "books/{}/cover.conflict.remote.20261228T000000Z.png",
            book.id
        );
        let png_bytes = b"\x89PNG\r\n\x1a\nfake-image";
        crate::storage::atomic_write_bytes(&store.root().join(&cover_rel), png_bytes).unwrap();
        crate::storage::atomic_write_bytes(&store.root().join(&cover_conflict), b"other").unwrap();
        assert!(
            conflict::resolve_conflict(&store, &cover_conflict, "corrupt text".into()).is_err()
        );
        assert_eq!(fs::read(store.root().join(&cover_rel)).unwrap(), png_bytes);

        // Malformed book.json conflict must reject invalid JSON.
        let bad_book_conflict = format!(
            "books/{}/book.conflict.remote.20261228T000000Z.json",
            book.id
        );
        crate::storage::atomic_write_bytes(&store.root().join(&bad_book_conflict), b"{}").unwrap();
        assert!(conflict::resolve_conflict(&store, &bad_book_conflict, "not json".into()).is_err());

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
            .update_book(&book.id, Some("A改书名".into()), None, None, None, None, None, None)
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

        // Simulate concurrent overwrite of the remote object without updating manifest yet.
        let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);
        cloud
            .files
            .lock()
            .unwrap()
            .insert(ch_rel, "已被并发改写但未更新清单的内容".as_bytes().to_vec());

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
                },
            );
            manifest.files.insert(
                "workspace.json".to_string(),
                crate::models::sync::SyncFileEntry {
                    sha256: future_sha,
                    updated_at: chrono::Utc::now(),
                    size: future_ws.len() as u64,
                    deleted: false,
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

        let err = conflict::resolve_conflict(&store, &book_conflict_rel, wrong_book_json).unwrap_err();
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
            conflict::resolve_conflict(&store, &ent_conflict_rel, bad_ent_json),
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
        conflict::resolve_conflict(&store, prof_conflict_rel, profile_json).unwrap();
        assert!(!root.join(prof_conflict_rel).exists());
        assert_eq!(store.get_author_profile().unwrap().nickname, "测试作者");

        let _ = fs::remove_dir_all(&root);
    }
}
