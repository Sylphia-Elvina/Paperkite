pub mod config;
pub mod conflict;
pub mod credentials;
pub mod engine;
pub mod merge;
pub mod path_filter;
pub mod webdav;

use std::sync::{Arc, Mutex};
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
    fn put_manifest(&self, manifest: &SyncManifest) -> PaperkiteResult<()>;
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

/// Process-wide coordinator that serializes sync runs and manages credential lookups.
#[derive(Debug, Clone, Default)]
pub struct SyncManager {
    run_lock: Arc<Mutex<()>>,
}

impl SyncManager {
    pub fn new() -> Self {
        Self {
            run_lock: Arc::new(Mutex::new(())),
        }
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
                    PaperkiteError::RateLimited { retry_after_secs, .. } => *retry_after_secs,
                    _ => (10u64 << local_state.consecutive_failures.min(5)).min(300),
                };
                local_state.next_retry_after = Some(Utc::now() + Duration::seconds(backoff_secs as i64));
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
        manifest: Arc<Mutex<Option<SyncManifest>>>,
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
            Ok(guard.clone().map(|m| (m, Some("\"mock-etag\"".into()))))
        }

        fn put_manifest(&self, manifest: &SyncManifest) -> PaperkiteResult<()> {
            let mut guard = self.manifest.lock().unwrap();
            *guard = Some(manifest.clone());
            Ok(())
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
}
