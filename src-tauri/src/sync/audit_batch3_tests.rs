use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, TimeZone, Utc};
use ulid::Ulid;

use super::conflict::{
    discard_conflict, list_conflicts, make_unique_conflict_rel_path, parse_conflict_created_at,
    parse_target_from_conflict_rel_path, resolve_conflict, ConflictResolutionChoice,
};
use super::engine::run_incremental_sync;
use super::preview::{
    commit_pending_plan_with_provider, prepare_sync_plan_with_provider, PendingSyncAction,
    PreviewLimits, SyncPrepareOutcome,
};
use super::webdav::validate_etag_for_cas;
use super::{
    prune_remote_blobs_impl, RemoteBlobEntry, SyncManager, SyncProvider,
};
use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::entity::{EntityCard, SummaryField};
use crate::models::note::{NoteItem, NoteScope};
use crate::models::sync::{SyncFileEntry, SyncManifest};
use crate::models::workspace::WorkspaceIndex;
use crate::models::{Extensions, SCHEMA_VERSION};
use crate::storage::entity::SaveEntityInput;
use crate::storage::note::SaveNoteInput;
use crate::storage::snapshot::{entity_to_snapshot_json, SnapshotTarget};
use crate::storage::{read_json_file, WorkspaceStore};
use crate::sync::config::{SaveSyncConfigInput, SyncConfig};
use crate::sync::credentials::MemoryCredentialStore;
use crate::sync::path_filter::is_valid_blob_remote_key;
use crate::util::sha256_hex;

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        Self(std::env::temp_dir().join(format!("paperkite_{prefix}_{}", Ulid::new())))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

enum PutManifestBehavior {
    Normal,
    FailAlways(String),
    Fail412OnceThenNormal,
}

struct AuditCloudState {
    manifest: Option<(SyncManifest, String)>,
    etag_seq: u64,
    files: HashMap<String, Vec<u8>>,
    blob_times: HashMap<String, Option<DateTime<Utc>>>,
    server_time: Option<DateTime<Utc>>,
    put_behavior: PutManifestBehavior,
    put_calls: usize,
    delete_calls: Vec<String>,
    upload_calls: Vec<String>,
}

impl Default for AuditCloudState {
    fn default() -> Self {
        Self {
            manifest: None,
            etag_seq: 0,
            files: HashMap::new(),
            blob_times: HashMap::new(),
            server_time: None,
            put_behavior: PutManifestBehavior::Normal,
            put_calls: 0,
            delete_calls: Vec::new(),
            upload_calls: Vec::new(),
        }
    }
}

#[derive(Clone, Default)]
struct AuditMockCloud {
    state: Arc<Mutex<AuditCloudState>>,
}

impl AuditMockCloud {
    fn manifest_snapshot(&self) -> Option<(SyncManifest, String)> {
        self.state.lock().unwrap().manifest.clone()
    }

    fn set_manifest_behavior(&self, behavior: PutManifestBehavior) {
        self.state.lock().unwrap().put_behavior = behavior;
    }

    fn set_server_time(&self, ts: Option<DateTime<Utc>>) {
        self.state.lock().unwrap().server_time = ts;
    }

    fn set_blob(&self, key: &str, bytes: Vec<u8>, last_modified: Option<DateTime<Utc>>) {
        let mut st = self.state.lock().unwrap();
        st.files.insert(key.to_string(), bytes);
        st.blob_times.insert(key.to_string(), last_modified);
    }

    fn set_manifest_raw(&self, manifest: SyncManifest, etag: &str) {
        self.state.lock().unwrap().manifest = Some((manifest, etag.to_string()));
    }

    fn put_calls(&self) -> usize {
        self.state.lock().unwrap().put_calls
    }

    fn delete_calls(&self) -> Vec<String> {
        self.state.lock().unwrap().delete_calls.clone()
    }

    fn upload_calls(&self) -> Vec<String> {
        self.state.lock().unwrap().upload_calls.clone()
    }

    fn reset_upload_calls(&self) {
        self.state.lock().unwrap().upload_calls.clear();
    }

    fn blob_exists(&self, key: &str) -> bool {
        self.state.lock().unwrap().files.contains_key(key)
    }
}

impl SyncProvider for AuditMockCloud {
    fn provider_id(&self) -> &'static str {
        "audit-mock"
    }

    fn test_connection(&self) -> PaperkiteResult<String> {
        Ok("ok".into())
    }

    fn fetch_manifest(&self) -> PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
        let st = self.state.lock().unwrap();
        Ok(st.manifest.clone().map(|(m, etag)| (m, Some(etag))))
    }

    fn put_manifest(
        &self,
        manifest: &SyncManifest,
        expected_etag: Option<&str>,
        create_only: bool,
    ) -> PaperkiteResult<Option<String>> {
        let mut st = self.state.lock().unwrap();
        st.put_calls += 1;
        match &st.put_behavior {
            PutManifestBehavior::Normal => {}
            PutManifestBehavior::FailAlways(msg) => {
                return Err(PaperkiteError::Sync(msg.clone()));
            }
            PutManifestBehavior::Fail412OnceThenNormal => {
                st.put_behavior = PutManifestBehavior::Normal;
                return Err(PaperkiteError::SyncPreconditionFailed(
                    "simulated 412 precondition failed".into(),
                ));
            }
        }
        if create_only {
            if st.manifest.is_some() {
                return Err(PaperkiteError::SyncPreconditionFailed(
                    "manifest already exists".into(),
                ));
            }
        } else if let Some(expected) = expected_etag {
            let current = st.manifest.as_ref().map(|(_, et)| et.as_str());
            if current != Some(expected) {
                return Err(PaperkiteError::SyncPreconditionFailed(
                    "etag mismatch".into(),
                ));
            }
        }
        st.etag_seq += 1;
        let new_etag = format!("\"audit-etag-{}\"", st.etag_seq);
        st.manifest = Some((manifest.clone(), new_etag.clone()));
        Ok(Some(new_etag))
    }

    fn download_file(&self, remote_path: &str) -> PaperkiteResult<Vec<u8>> {
        let st = self.state.lock().unwrap();
        st.files
            .get(remote_path)
            .cloned()
            .ok_or_else(|| PaperkiteError::NotFound(remote_path.into()))
    }

    fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> PaperkiteResult<()> {
        let mut st = self.state.lock().unwrap();
        st.upload_calls.push(remote_path.to_string());
        st.files.insert(remote_path.to_string(), bytes.to_vec());
        Ok(())
    }

    fn delete_file(&self, remote_path: &str) -> PaperkiteResult<()> {
        let mut st = self.state.lock().unwrap();
        st.delete_calls.push(remote_path.to_string());
        st.files.remove(remote_path);
        Ok(())
    }

    fn delete_remote_root(&self) -> PaperkiteResult<()> {
        let mut st = self.state.lock().unwrap();
        st.manifest = None;
        st.files.clear();
        st.blob_times.clear();
        Ok(())
    }

    fn list_blobs(&self) -> PaperkiteResult<Vec<RemoteBlobEntry>> {
        let st = self.state.lock().unwrap();
        Ok(st
            .files
            .iter()
            .filter(|(k, _)| is_valid_blob_remote_key(k))
            .map(|(k, v)| RemoteBlobEntry {
                remote_key: k.clone(),
                size_bytes: Some(v.len() as u64),
                last_modified: st
                    .blob_times
                    .get(k)
                    .cloned()
                    .unwrap_or_else(|| Some(Utc::now())),
            })
            .collect())
    }

    fn last_server_time(&self) -> Option<DateTime<Utc>> {
        self.state.lock().unwrap().server_time
    }
}

fn find_conflict_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".paperkite" || name == "trash" {
            continue;
        }
        if path.is_dir() {
            find_conflict_files(&path, out);
        } else if name.contains(".conflict.") {
            out.push(path);
        }
    }
}

fn save_entity_input(id: Option<String>, name: &str, detail: &str) -> SaveEntityInput {
    SaveEntityInput {
        id,
        name: name.to_string(),
        icon: "sparkles".into(),
        aliases: vec!["别名甲".into()],
        highlight_enabled: true,
        color_token: "character".into(),
        summary_fields: vec![SummaryField {
            label: "身份".into(),
            value: "测试角色".into(),
        }],
        detail_markdown: detail.to_string(),
        tags: vec!["标签甲".into()],
        extensions: Extensions::new(),
    }
}

fn save_note_input(book_id: &str, id: Option<String>, title: &str, content: &str) -> SaveNoteInput {
    SaveNoteInput {
        id,
        scope: NoteScope::Book,
        book_id: Some(book_id.to_string()),
        title: title.to_string(),
        tags: vec!["笔记标签".into()],
        content: content.to_string(),
        extensions: Extensions::new(),
    }
}

fn setup_two_devices_with_book(
    prefix: &str,
) -> (
    TempDirGuard,
    TempDirGuard,
    WorkspaceStore,
    WorkspaceStore,
    AuditMockCloud,
    String,
    String,
    String,
    String,
) {
    let dir_a = TempDirGuard::new(&format!("{prefix}_a"));
    let dir_b = TempDirGuard::new(&format!("{prefix}_b"));
    let store_a = WorkspaceStore::new(dir_a.path().to_path_buf());
    let store_b = WorkspaceStore::new(dir_b.path().to_path_buf());
    let cloud = AuditMockCloud::default();

    store_a.ensure_initialized().unwrap();
    fs::create_dir_all(store_b.root()).unwrap();

    let book = store_a
        .create_book("测试作品".into(), "测试作者".into(), "测试简介".into())
        .unwrap();
    let ch1 = store_a
        .create_chapter(&book.id, None, "第一章".into(), None)
        .unwrap();
    store_a
        .save_chapter(&book.id, &ch1.id, "初始第一章正文。".into())
        .unwrap();
    let entity = store_a
        .save_entity(&book.id, save_entity_input(None, "角色甲", "初始设定描述。"))
        .unwrap();
    let note = store_a
        .save_note(save_note_input(&book.id, None, "笔记甲", "初始笔记内容。"))
        .unwrap();

    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    (
        dir_a, dir_b, store_a, store_b, cloud, book.id, ch1.id, entity.id, note.id,
    )
}

#[test]
fn p1_2_strict_conflict_freeze_blocks_sync_and_resolves_local_cleanly() {
    let (_dir_a, _dir_b, store_a, store_b, cloud, book_id, ch1_id, ent_id, note_id) =
        setup_two_devices_with_book("p1_2_local");

    let ch_rel = format!("books/{book_id}/chapters/{ch1_id}.txt");
    let ent_rel = format!("books/{book_id}/entities/{ent_id}.json");
    let note_rel = format!("books/{book_id}/notes/{note_id}.json");

    let base_state_before = store_b.load_sync_state().unwrap();
    let base_ch_entry = base_state_before.base_manifest.files.get(&ch_rel).unwrap().clone();
    let base_ent_entry = base_state_before.base_manifest.files.get(&ent_rel).unwrap().clone();
    let base_note_entry = base_state_before.base_manifest.files.get(&note_rel).unwrap().clone();

    // Concurrent edits on both devices across chapter, entity, and note.
    store_a
        .save_chapter(&book_id, &ch1_id, "云端第一章新版。".into())
        .unwrap();
    let remote_ent = store_a
        .save_entity(
            &book_id,
            save_entity_input(Some(ent_id.clone()), "角色甲", "云端设定新版。"),
        )
        .unwrap();
    store_a
        .save_note(save_note_input(
            &book_id,
            Some(note_id.clone()),
            "笔记甲",
            "云端笔记新版。",
        ))
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    let (manifest_before_b, _) = cloud.manifest_snapshot().unwrap();
    let remote_ch_entry = manifest_before_b.files.get(&ch_rel).unwrap().clone();
    let remote_ent_entry = manifest_before_b.files.get(&ent_rel).unwrap().clone();
    let remote_note_entry = manifest_before_b.files.get(&note_rel).unwrap().clone();

    store_b
        .save_chapter(&book_id, &ch1_id, "本地第一章定稿。".into())
        .unwrap();
    let local_ent = store_b
        .save_entity(
            &book_id,
            save_entity_input(Some(ent_id.clone()), "角色甲", "本地设定定稿。"),
        )
        .unwrap();
    store_b
        .save_note(save_note_input(
            &book_id,
            Some(note_id.clone()),
            "笔记甲",
            "本地笔记定稿。",
        ))
        .unwrap();

    let local_ch_bytes = fs::read(store_b.chapter_path(&book_id, &ch1_id).unwrap()).unwrap();
    let local_ent_bytes = fs::read(store_b.entity_path(&book_id, &ent_id).unwrap()).unwrap();
    let local_note_bytes = fs::read(store_b.book_note_path(&book_id, &note_id).unwrap()).unwrap();

    // Sync B -> strict conflict freeze.
    let rep = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    assert_eq!(rep.status, "conflict");
    assert_eq!(rep.conflicts_created, 3);

    // 1. Local primary files untouched.
    assert_eq!(
        fs::read(store_b.chapter_path(&book_id, &ch1_id).unwrap()).unwrap(),
        local_ch_bytes
    );
    assert_eq!(
        fs::read(store_b.entity_path(&book_id, &ent_id).unwrap()).unwrap(),
        local_ent_bytes
    );
    assert_eq!(
        fs::read(store_b.book_note_path(&book_id, &note_id).unwrap()).unwrap(),
        local_note_bytes
    );

    // 2. Cloud manifest entries untouched (never overwritten by local conflicted drafts).
    let (manifest_after_b, _) = cloud.manifest_snapshot().unwrap();
    assert_eq!(manifest_after_b.files.get(&ch_rel), Some(&remote_ch_entry));
    assert_eq!(manifest_after_b.files.get(&ent_rel), Some(&remote_ent_entry));
    assert_eq!(manifest_after_b.files.get(&note_rel), Some(&remote_note_entry));

    // 3. No `pre-sync` snapshot created during conflict branch.
    for target in [
        SnapshotTarget::chapter(&ch1_id),
        SnapshotTarget::entity(&ent_id),
        SnapshotTarget::note(&note_id),
    ] {
        let snaps = store_b.list_snapshots_for_target(&book_id, &target).unwrap();
        assert!(
            snaps.iter().all(|s| s.reason != "pre-sync"),
            "unexpected pre-sync snapshot for {target:?}: {snaps:?}"
        );
    }

    // 4. `.conflict.remote.*` copies exist, `pending_conflicts` records exact remote entries,
    //    and `base_manifest` stays frozen on old baseline.
    let conflicts = list_conflicts(&store_b, None).unwrap();
    assert_eq!(conflicts.len(), 3);
    let state_after_b = store_b.load_sync_state().unwrap();
    assert_eq!(state_after_b.pending_conflicts.len(), 3);
    assert_eq!(state_after_b.base_manifest.files.get(&ch_rel), Some(&base_ch_entry));
    assert_eq!(state_after_b.base_manifest.files.get(&ent_rel), Some(&base_ent_entry));
    assert_eq!(state_after_b.base_manifest.files.get(&note_rel), Some(&base_note_entry));

    let ch_conflict = conflicts.iter().find(|c| c.target_path == ch_rel).unwrap();
    let ent_conflict = conflicts.iter().find(|c| c.target_path == ent_rel).unwrap();
    let note_conflict = conflicts.iter().find(|c| c.target_path == note_rel).unwrap();
    assert!(ch_conflict.id.contains(".conflict.remote."));
    assert_eq!(
        state_after_b.pending_conflicts.get(&ch_conflict.id),
        Some(&remote_ch_entry)
    );
    assert_eq!(
        state_after_b.pending_conflicts.get(&ent_conflict.id),
        Some(&remote_ent_entry)
    );
    assert_eq!(
        state_after_b.pending_conflicts.get(&note_conflict.id),
        Some(&remote_note_entry)
    );

    // 5. All SyncManager entrypoints are blocked while conflicts are pending.
    let manager = SyncManager::new();
    assert!(matches!(
        manager.trigger_sync(&store_b, true),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    assert!(matches!(
        manager.prepare_sync_plan(&store_b, true, false),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    assert!(matches!(
        manager.commit_sync_plan(&store_b, "any-plan-id"),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));

    // 6. Healthy conflicts reject discard_conflict.
    assert!(matches!(
        discard_conflict(&store_b, &ch_conflict.id),
        Err(PaperkiteError::InvalidInput(_))
    ));
    assert!(matches!(
        discard_conflict(&store_b, &ent_conflict.id),
        Err(PaperkiteError::InvalidInput(_))
    ));
    assert!(matches!(
        discard_conflict(&store_b, &note_conflict.id),
        Err(PaperkiteError::InvalidInput(_))
    ));

    // 7. Offline resolution choosing Local snapshots the remote side as `pre-conflict-resolve`,
    //    deletes conflict copies, and aligns `base_manifest` to the exact remote entries.
    resolve_conflict(&store_b, &ch_conflict.id, ConflictResolutionChoice::Local).unwrap();
    resolve_conflict(&store_b, &ent_conflict.id, ConflictResolutionChoice::Local).unwrap();
    resolve_conflict(&store_b, &note_conflict.id, ConflictResolutionChoice::Local).unwrap();

    assert!(list_conflicts(&store_b, None).unwrap().is_empty());
    let state_resolved = store_b.load_sync_state().unwrap();
    assert!(state_resolved.pending_conflicts.is_empty());
    assert_eq!(state_resolved.base_manifest.files.get(&ch_rel), Some(&remote_ch_entry));
    assert_eq!(state_resolved.base_manifest.files.get(&ent_rel), Some(&remote_ent_entry));
    assert_eq!(state_resolved.base_manifest.files.get(&note_rel), Some(&remote_note_entry));

    let ch_snaps = store_b
        .list_snapshots_for_target(&book_id, &SnapshotTarget::chapter(&ch1_id))
        .unwrap();
    let ch_pre = ch_snaps.iter().find(|s| s.reason == "pre-conflict-resolve").unwrap();
    assert_eq!(
        store_b
            .read_snapshot_for_target(&book_id, &SnapshotTarget::chapter(&ch1_id), &ch_pre.id)
            .unwrap()
            .content,
        "云端第一章新版。"
    );

    let ent_snaps = store_b
        .list_snapshots_for_target(&book_id, &SnapshotTarget::entity(&ent_id))
        .unwrap();
    let ent_pre = ent_snaps.iter().find(|s| s.reason == "pre-conflict-resolve").unwrap();
    assert_eq!(
        store_b
            .read_snapshot_for_target(&book_id, &SnapshotTarget::entity(&ent_id), &ent_pre.id)
            .unwrap()
            .content,
        entity_to_snapshot_json(&remote_ent).unwrap()
    );

    let note_snaps = store_b
        .list_snapshots_for_target(&book_id, &SnapshotTarget::note(&note_id))
        .unwrap();
    let note_pre = note_snaps.iter().find(|s| s.reason == "pre-conflict-resolve").unwrap();
    assert_eq!(
        store_b
            .read_snapshot_for_target(&book_id, &SnapshotTarget::note(&note_id), &note_pre.id)
            .unwrap()
            .content,
        "云端笔记新版。"
    );

    // 8. Next sync pushes Local choices cleanly with zero conflict loop.
    let rep_push = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    assert_eq!(rep_push.status, "synced");
    assert_eq!(rep_push.conflicts_created, 0);
    assert_eq!(rep_push.uploaded, 3);

    // Subsequent sync is completely idle.
    let rep_idle = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    assert_eq!(rep_idle.conflicts_created, 0);
    assert_eq!(rep_idle.uploaded, 0);
    assert_eq!(rep_idle.downloaded, 0);

    // Device A converges to Local's final versions.
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    assert_eq!(
        store_a.read_chapter(&book_id, &ch1_id).unwrap().content,
        "本地第一章定稿。"
    );
    let ent_a: EntityCard = read_json_file(&store_a.entity_path(&book_id, &ent_id).unwrap()).unwrap();
    assert_eq!(ent_a.detail_markdown, local_ent.detail_markdown);
    let note_a: NoteItem = read_json_file(&store_a.book_note_path(&book_id, &note_id).unwrap()).unwrap();
    assert_eq!(note_a.content, "本地笔记定稿。");
}

#[test]
fn p1_2_offline_resolve_remote_snapshots_local_and_syncs_without_extra_upload() {
    let (_dir_a, _dir_b, store_a, store_b, cloud, book_id, ch1_id, ent_id, note_id) =
        setup_two_devices_with_book("p1_2_remote");

    let ch_rel = format!("books/{book_id}/chapters/{ch1_id}.txt");
    let ent_rel = format!("books/{book_id}/entities/{ent_id}.json");
    let note_rel = format!("books/{book_id}/notes/{note_id}.json");

    store_a
        .save_chapter(&book_id, &ch1_id, "云端第一章胜出。".into())
        .unwrap();
    let remote_ent = store_a
        .save_entity(
            &book_id,
            save_entity_input(Some(ent_id.clone()), "角色甲", "云端设定胜出。"),
        )
        .unwrap();
    store_a
        .save_note(save_note_input(
            &book_id,
            Some(note_id.clone()),
            "笔记甲",
            "云端笔记胜出。",
        ))
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    store_b
        .save_chapter(&book_id, &ch1_id, "本地第一章旧稿。".into())
        .unwrap();
    let local_ent = store_b
        .save_entity(
            &book_id,
            save_entity_input(Some(ent_id.clone()), "角色甲", "本地设定旧稿。"),
        )
        .unwrap();
    store_b
        .save_note(save_note_input(
            &book_id,
            Some(note_id.clone()),
            "笔记甲",
            "本地笔记旧稿。",
        ))
        .unwrap();

    let rep = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    assert_eq!(rep.conflicts_created, 3);

    let conflicts = list_conflicts(&store_b, None).unwrap();
    for c in &conflicts {
        resolve_conflict(&store_b, &c.id, ConflictResolutionChoice::Remote).unwrap();
    }
    assert!(list_conflicts(&store_b, None).unwrap().is_empty());

    // Verify local primary files overwritten with remote content.
    assert_eq!(
        store_b.read_chapter(&book_id, &ch1_id).unwrap().content,
        "云端第一章胜出。"
    );
    let ent_b: EntityCard = read_json_file(&store_b.entity_path(&book_id, &ent_id).unwrap()).unwrap();
    assert_eq!(ent_b.detail_markdown, remote_ent.detail_markdown);
    let note_b: NoteItem = read_json_file(&store_b.book_note_path(&book_id, &note_id).unwrap()).unwrap();
    assert_eq!(note_b.content, "云端笔记胜出。");

    // Verify local discarded versions saved to `pre-conflict-resolve` snapshots.
    let ch_snaps = store_b
        .list_snapshots_for_target(&book_id, &SnapshotTarget::chapter(&ch1_id))
        .unwrap();
    let ch_pre = ch_snaps.iter().find(|s| s.reason == "pre-conflict-resolve").unwrap();
    assert_eq!(
        store_b
            .read_snapshot_for_target(&book_id, &SnapshotTarget::chapter(&ch1_id), &ch_pre.id)
            .unwrap()
            .content,
        "本地第一章旧稿。"
    );

    let ent_snaps = store_b
        .list_snapshots_for_target(&book_id, &SnapshotTarget::entity(&ent_id))
        .unwrap();
    let ent_pre = ent_snaps.iter().find(|s| s.reason == "pre-conflict-resolve").unwrap();
    assert_eq!(
        store_b
            .read_snapshot_for_target(&book_id, &SnapshotTarget::entity(&ent_id), &ent_pre.id)
            .unwrap()
            .content,
        entity_to_snapshot_json(&local_ent).unwrap()
    );

    let note_snaps = store_b
        .list_snapshots_for_target(&book_id, &SnapshotTarget::note(&note_id))
        .unwrap();
    let note_pre = note_snaps.iter().find(|s| s.reason == "pre-conflict-resolve").unwrap();
    assert_eq!(
        store_b
            .read_snapshot_for_target(&book_id, &SnapshotTarget::note(&note_id), &note_pre.id)
            .unwrap()
            .content,
        "本地笔记旧稿。"
    );

    // Subsequent sync performs ZERO conflicts and NEVER re-uploads chapter/entity/note blobs.
    // Note: `resolve_conflict(Remote)` invokes `save_chapter_locked`, which refreshes `book.json`'s
    // `updated_at` timestamp (and `word_count` if changed), so at most `book.json` metadata may be
    // pushed; verify the resolved chapter, entity, and note blobs themselves are untouched.
    let (manifest_before_after, _) = cloud.manifest_snapshot().unwrap();
    let ch_blob_key = format!(
        "blobs/{}",
        manifest_before_after.files.get(&ch_rel).unwrap().sha256
    );
    let ent_blob_key = format!(
        "blobs/{}",
        manifest_before_after.files.get(&ent_rel).unwrap().sha256
    );
    let note_blob_key = format!(
        "blobs/{}",
        manifest_before_after.files.get(&note_rel).unwrap().sha256
    );
    let book_meta_before_sync = fs::read(store_b.book_meta_path(&book_id).unwrap()).unwrap();
    let book_meta_blob_key = format!("blobs/{}", sha256_hex(&book_meta_before_sync));

    cloud.reset_upload_calls();
    let rep_after = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    assert_eq!(rep_after.status, "synced");
    assert_eq!(rep_after.conflicts_created, 0);
    let uploads = cloud.upload_calls();
    assert!(
        !uploads.contains(&ch_blob_key)
            && !uploads.contains(&ent_blob_key)
            && !uploads.contains(&note_blob_key),
        "resolved content blobs must not be re-uploaded: {uploads:?}"
    );
    assert!(
        uploads.iter().all(|k| k == &book_meta_blob_key),
        "unexpected non-metadata upload after adopting remote: {uploads:?}"
    );
    assert_eq!(rep_after.uploaded, uploads.len());
    let (manifest_final, _) = cloud.manifest_snapshot().unwrap();
    assert!(!manifest_final.files.get(&ch_rel).unwrap().deleted);
    assert!(!manifest_final.files.get(&ent_rel).unwrap().deleted);
    assert!(!manifest_final.files.get(&note_rel).unwrap().deleted);
}

#[test]
fn p0_1_whole_book_trash_vs_remote_chapter_edit_revives_entire_book() {
    let dir_a = TempDirGuard::new("p0_1_revive_a");
    let dir_b = TempDirGuard::new("p0_1_revive_b");
    let store_a = WorkspaceStore::new(dir_a.path().to_path_buf());
    let store_b = WorkspaceStore::new(dir_b.path().to_path_buf());
    let cloud = AuditMockCloud::default();

    store_a.ensure_initialized().unwrap();
    fs::create_dir_all(store_b.root()).unwrap();

    let book = store_a
        .create_book("整书测试作品".into(), "".into(), "".into())
        .unwrap();
    let ch1 = store_a.create_chapter(&book.id, None, "第一章".into(), None).unwrap();
    let ch2 = store_a.create_chapter(&book.id, None, "第二章".into(), None).unwrap();
    let ch3 = store_a.create_chapter(&book.id, None, "第三章".into(), None).unwrap();
    store_a.save_chapter(&book.id, &ch1.id, "第一章正文。".into()).unwrap();
    store_a.save_chapter(&book.id, &ch2.id, "第二章正文。".into()).unwrap();
    store_a.save_chapter(&book.id, &ch3.id, "第三章初始。".into()).unwrap();
    let ent = store_a
        .save_entity(&book.id, save_entity_input(None, "设定甲", "设定内容。"))
        .unwrap();

    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Remote edits chapter 3; local moves the whole book to trash.
    store_a.save_chapter(&book.id, &ch3.id, "第三章远端修改。".into()).unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    store_b.move_book_to_trash(&book.id).unwrap();
    assert!(!store_b.book_dir(&book.id).unwrap().exists());

    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Entire book (ch1~ch3 + entity card) must be restored locally.
    assert_eq!(store_b.read_chapter(&book.id, &ch1.id).unwrap().content, "第一章正文。");
    assert_eq!(store_b.read_chapter(&book.id, &ch2.id).unwrap().content, "第二章正文。");
    assert_eq!(store_b.read_chapter(&book.id, &ch3.id).unwrap().content, "第三章远端修改。");
    assert!(store_b.entity_path(&book.id, &ent.id).unwrap().exists());

    // Cloud chapters 1 and 2 must never be marked deleted.
    let (manifest, _) = cloud.manifest_snapshot().unwrap();
    for cid in [&ch1.id, &ch2.id, &ch3.id] {
        let rel = format!("books/{}/chapters/{cid}.txt", book.id);
        assert!(
            manifest.files.get(&rel).is_some_and(|e| !e.deleted),
            "expected {rel} alive in manifest"
        );
    }
    let ent_rel = format!("books/{}/entities/{}.json", book.id, ent.id);
    assert!(manifest.files.get(&ent_rel).is_some_and(|e| !e.deleted));
}

#[test]
fn p0_1_remote_whole_book_trash_vs_local_entity_edit_preserves_and_reuploads_all() {
    let dir_a = TempDirGuard::new("p0_1_rev_a");
    let dir_b = TempDirGuard::new("p0_1_rev_b");
    let store_a = WorkspaceStore::new(dir_a.path().to_path_buf());
    let store_b = WorkspaceStore::new(dir_b.path().to_path_buf());
    let cloud = AuditMockCloud::default();

    store_a.ensure_initialized().unwrap();
    fs::create_dir_all(store_b.root()).unwrap();

    let book = store_a
        .create_book("反向整书测试".into(), "".into(), "".into())
        .unwrap();
    let ch1 = store_a.create_chapter(&book.id, None, "第一章".into(), None).unwrap();
    let ch2 = store_a.create_chapter(&book.id, None, "第二章".into(), None).unwrap();
    let ch3 = store_a.create_chapter(&book.id, None, "第三章".into(), None).unwrap();
    store_a.save_chapter(&book.id, &ch1.id, "一章内容。".into()).unwrap();
    store_a.save_chapter(&book.id, &ch2.id, "二章内容。".into()).unwrap();
    store_a.save_chapter(&book.id, &ch3.id, "三章内容。".into()).unwrap();
    let ent = store_a
        .save_entity(&book.id, save_entity_input(None, "角色甲", "初始设定。"))
        .unwrap();

    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Remote trashes whole book and pushes.
    store_a.move_book_to_trash(&book.id).unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    // Local ONLY updates an entity card (does NOT touch book.json or workspace.json).
    let book_json_before = fs::read(store_b.book_meta_path(&book.id).unwrap()).unwrap();
    let ws_json_before = fs::read(store_b.workspace_index_path()).unwrap();
    store_b
        .save_entity(
            &book.id,
            save_entity_input(Some(ent.id.clone()), "角色甲", "本地最新设定。"),
        )
        .unwrap();
    assert_eq!(
        fs::read(store_b.book_meta_path(&book.id).unwrap()).unwrap(),
        book_json_before
    );
    assert_eq!(fs::read(store_b.workspace_index_path()).unwrap(), ws_json_before);

    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Local keeps all chapters + updated entity card.
    assert_eq!(store_b.read_chapter(&book.id, &ch1.id).unwrap().content, "一章内容。");
    assert_eq!(store_b.read_chapter(&book.id, &ch2.id).unwrap().content, "二章内容。");
    assert_eq!(store_b.read_chapter(&book.id, &ch3.id).unwrap().content, "三章内容。");
    let ent_b: EntityCard = read_json_file(&store_b.entity_path(&book.id, &ent.id).unwrap()).unwrap();
    assert_eq!(ent_b.detail_markdown, "本地最新设定。");

    // Cloud manifest has workspace entry, book.json, all chapters, and updated entity alive.
    let (manifest, _) = cloud.manifest_snapshot().unwrap();
    for cid in [&ch1.id, &ch2.id, &ch3.id] {
        let rel = format!("books/{}/chapters/{cid}.txt", book.id);
        assert!(
            manifest.files.get(&rel).is_some_and(|e| !e.deleted),
            "expected {rel} re-uploaded and alive in cloud manifest"
        );
    }
    let meta_rel = format!("books/{}/book.json", book.id);
    assert!(manifest.files.get(&meta_rel).is_some_and(|e| !e.deleted));
    let ent_rel = format!("books/{}/entities/{}.json", book.id, ent.id);
    assert!(manifest.files.get(&ent_rel).is_some_and(|e| !e.deleted));

    // Device A syncs and receives the revived book cleanly with zero ghost orphan dirs.
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    let ws_a: WorkspaceIndex = read_json_file(&store_a.workspace_index_path()).unwrap();
    assert!(ws_a.books.iter().any(|b| b.id == book.id));
    assert_eq!(store_a.read_chapter(&book.id, &ch1.id).unwrap().content, "一章内容。");
    let ent_a: EntityCard = read_json_file(&store_a.entity_path(&book.id, &ent.id).unwrap()).unwrap();
    assert_eq!(ent_a.detail_markdown, "本地最新设定。");
}

#[test]
fn p0_1_remote_chapter_trash_vs_local_chapter_rename_preserves_chapter_and_body() {
    let dir_a = TempDirGuard::new("p0_1_ch_a");
    let dir_b = TempDirGuard::new("p0_1_ch_b");
    let store_a = WorkspaceStore::new(dir_a.path().to_path_buf());
    let store_b = WorkspaceStore::new(dir_b.path().to_path_buf());
    let cloud = AuditMockCloud::default();

    store_a.ensure_initialized().unwrap();
    fs::create_dir_all(store_b.root()).unwrap();

    let book = store_a
        .create_book("单章删改测试".into(), "".into(), "".into())
        .unwrap();
    let ch1 = store_a.create_chapter(&book.id, None, "第一章".into(), None).unwrap();
    let ch2 = store_a.create_chapter(&book.id, None, "第二章".into(), None).unwrap();
    store_a.save_chapter(&book.id, &ch1.id, "一章正文。".into()).unwrap();
    store_a.save_chapter(&book.id, &ch2.id, "二章正文。".into()).unwrap();

    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Remote trashes chapter 2; local only renames chapter 2 title without editing its .txt body.
    store_a.move_chapter_to_trash(&book.id, &ch2.id).unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    store_b
        .update_chapter_meta(&book.id, &ch2.id, Some("第二章重命名".into()), None)
        .unwrap();

    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    let ch2_rel = format!("books/{}/chapters/{}.txt", book.id, ch2.id);
    let (manifest, _) = cloud.manifest_snapshot().unwrap();
    assert!(manifest.files.get(&ch2_rel).is_some_and(|e| !e.deleted));

    for st in [&store_b, &store_a] {
        let meta = st.get_book_tree(&book.id).unwrap();
        let found = meta.chapters.iter().find(|c| c.id == ch2.id).unwrap();
        assert_eq!(found.title, "第二章重命名");
        assert_eq!(st.read_chapter(&book.id, &ch2.id).unwrap().content, "二章正文。");
    }
}

#[test]
fn p0_2_put_manifest_failure_leaves_local_disk_untouched_and_412_retry_converges_cleanly() {
    let (_dir_a, _dir_b, store_a, store_b, cloud, book_id, ch1_id, _ent_id, _note_id) =
        setup_two_devices_with_book("p0_2_cas");

    // Prepare a combined sync with:
    // 1. Remote-only modification (ch_dl)
    // 2. Concurrent book.json merge (A adds ch_a, B adds ch_b)
    // 3. Conflict copy (both modify ch1)
    // 4. Local-only upload (ch_b body)
    let ch_dl = store_a
        .create_chapter(&book_id, None, "远端下载章节".into(), None)
        .unwrap();
    store_a
        .save_chapter(&book_id, &ch_dl.id, "远端下载初始。".into())
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    let _ch_a = store_a
        .create_chapter(&book_id, None, "A端新增章节".into(), None)
        .unwrap();
    store_a
        .save_chapter(&book_id, &ch_dl.id, "远端下载最新。".into())
        .unwrap();
    store_a
        .save_chapter(&book_id, &ch1_id, "远端第一章冲突版。".into())
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    let ch_b = store_b
        .create_chapter(&book_id, None, "B端新增章节".into(), None)
        .unwrap();
    store_b
        .save_chapter(&book_id, &ch_b.id, "B端本地新稿。".into())
        .unwrap();
    store_b
        .save_chapter(&book_id, &ch1_id, "本地第一章冲突版。".into())
        .unwrap();

    let ch1_before = fs::read(store_b.chapter_path(&book_id, &ch1_id).unwrap()).unwrap();
    let ch_dl_before = fs::read(store_b.chapter_path(&book_id, &ch_dl.id).unwrap()).unwrap();
    let book_json_before = fs::read(store_b.book_meta_path(&book_id).unwrap()).unwrap();
    let sync_state_before = fs::read(store_b.sync_state_path()).unwrap();

    // Part 1: Permanent put_manifest failure must NOT touch any local file or write conflict copies.
    cloud.set_manifest_behavior(PutManifestBehavior::FailAlways("simulated permanent error".into()));
    let err = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap_err();
    assert!(err.to_string().contains("simulated permanent error"));

    assert_eq!(fs::read(store_b.chapter_path(&book_id, &ch1_id).unwrap()).unwrap(), ch1_before);
    assert_eq!(fs::read(store_b.chapter_path(&book_id, &ch_dl.id).unwrap()).unwrap(), ch_dl_before);
    assert_eq!(fs::read(store_b.book_meta_path(&book_id).unwrap()).unwrap(), book_json_before);
    assert_eq!(fs::read(store_b.sync_state_path()).unwrap(), sync_state_before);
    let mut conflict_files = Vec::new();
    find_conflict_files(store_b.root(), &mut conflict_files);
    assert!(
        conflict_files.is_empty(),
        "no conflict files may be written before put_manifest succeeds: {conflict_files:?}"
    );

    // Part 2: First put_manifest returns 412, second succeeds -> retries cleanly with 1 conflict copy.
    let puts_before_retry = cloud.put_calls();
    cloud.set_manifest_behavior(PutManifestBehavior::Fail412OnceThenNormal);
    let rep = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    assert_eq!(cloud.put_calls() - puts_before_retry, 2);
    assert_eq!(rep.conflicts_created, 1);
    assert!(rep.merged >= 1);

    let mut conflict_files_after = Vec::new();
    find_conflict_files(store_b.root(), &mut conflict_files_after);
    assert_eq!(conflict_files_after.len(), 1);
    assert_eq!(
        store_b.read_chapter(&book_id, &ch_dl.id).unwrap().content,
        "远端下载最新。"
    );
    let merged_book = store_b.get_book_tree(&book_id).unwrap();
    assert!(merged_book.chapters.iter().any(|c| c.title == "A端新增章节"));
    assert!(merged_book.chapters.iter().any(|c| c.title == "B端新增章节"));
}

#[test]
fn p1_8_commit_pending_plan_rejects_local_hash_drift_with_stale_error() {
    let (_dir_a, _dir_b, store_a, store_b, cloud, book_id, ch1_id, _ent_id, note_id) =
        setup_two_devices_with_book("p1_8_stale");

    // Create a remote change so prepare_sync_plan returns Pending.
    store_a
        .save_chapter(&book_id, &ch1_id, "远端更新触发预览。".into())
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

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
    assert!(matches!(outcome, SyncPrepareOutcome::Pending { .. }));
    let plan = plan_opt.expect("expected PendingSyncPlan");

    // Remote stays untouched, but local note is modified after preview generation.
    store_b
        .save_note(save_note_input(
            &book_id,
            Some(note_id.clone()),
            "笔记甲",
            "预览后本地偷偷改动。",
        ))
        .unwrap();

    let err = commit_pending_plan_with_provider(&store_b, &cloud, "dev_b", &plan, None);
    assert!(
        matches!(err, Err(PaperkiteError::SyncPlanStale(_))),
        "expected SyncPlanStale, got: {err:?}"
    );
}

#[test]
fn pre_sync_snapshot_failure_is_fail_closed_for_chapter_and_newer_schema_entity() {
    let (_dir_a, _dir_b, store_a, store_b, cloud, book_id, ch1_id, ent_id, _note_id) =
        setup_two_devices_with_book("pre_sync_fail_closed");

    // Remote updates both chapter 1 and entity card.
    store_a
        .save_chapter(&book_id, &ch1_id, "云端覆盖章节。".into())
        .unwrap();
    store_a
        .save_entity(
            &book_id,
            save_entity_input(Some(ent_id.clone()), "角色甲", "云端覆盖设定。"),
        )
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    let (manifest_before, _) = cloud.manifest_snapshot().unwrap();
    let ch1_before = store_b.read_chapter(&book_id, &ch1_id).unwrap().content;

    // 1. Place a regular file at the chapter's snapshot directory path to force snapshot write error.
    let snap_dir = store_b.snapshots_dir(&book_id, &ch1_id).unwrap();
    if snap_dir.exists() {
        fs::remove_dir_all(&snap_dir).unwrap();
    }
    if let Some(parent) = snap_dir.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&snap_dir, b"blocker").unwrap();

    let ch_err = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap_err();
    let _ = ch_err;
    assert_eq!(
        store_b.read_chapter(&book_id, &ch1_id).unwrap().content,
        ch1_before
    );
    let (manifest_after_ch_fail, _) = cloud.manifest_snapshot().unwrap();
    assert_eq!(manifest_after_ch_fail.rev, manifest_before.rev);

    // Clean up blocker and verify newer schemaVersion on local target entity also fails closed.
    fs::remove_file(&snap_dir).unwrap();
    let ent_path = store_b.entity_path(&book_id, &ent_id).unwrap();
    let mut future_ent: EntityCard = read_json_file(&ent_path).unwrap();
    future_ent.schema_version = SCHEMA_VERSION + 1;
    let future_bytes = serde_json::to_vec_pretty(&future_ent).unwrap();
    fs::write(&ent_path, &future_bytes).unwrap();

    // Update base_manifest entry for entity so engine treats it as remote-only overwrite (triggers pre-sync).
    let mut state = store_b.load_sync_state().unwrap();
    let ent_rel = format!("books/{book_id}/entities/{ent_id}.json");
    state.base_manifest.files.insert(
        ent_rel.clone(),
        SyncFileEntry {
            sha256: sha256_hex(&future_bytes),
            updated_at: Utc::now(),
            size: future_bytes.len() as u64,
            deleted: false,
            remote_key: None,
        },
    );
    store_b.save_sync_state(&state).unwrap();

    let ent_err = run_incremental_sync(&store_b, &cloud, "dev_b").unwrap_err();
    assert!(
        matches!(ent_err, PaperkiteError::UnsupportedSchemaVersion { .. }),
        "expected UnsupportedSchemaVersion, got: {ent_err:?}"
    );
    assert_eq!(fs::read(&ent_path).unwrap(), future_bytes);
    assert_eq!(
        cloud.manifest_snapshot().unwrap().0.rev,
        manifest_before.rev
    );
}

#[test]
fn p2_2_weak_etag_rejected_for_cas() {
    let err = validate_etag_for_cas(Some("W/\"123\"")).unwrap_err();
    assert!(
        err.to_string().contains("弱 ETag"),
        "expected weak ETag error message, got: {err}"
    );
    assert_eq!(
        validate_etag_for_cas(Some("\"strong-123\"")).unwrap(),
        Some("\"strong-123\"")
    );
    assert_eq!(validate_etag_for_cas(None).unwrap(), None);
}

#[test]
fn p2_3_prune_remote_blobs_uses_server_time_and_aborts_on_future_skew() {
    let cloud = AuditMockCloud::default();
    let local_now = Utc.with_ymd_and_hms(2026, 5, 10, 12, 0, 0).unwrap();
    let server_now = local_now - Duration::hours(2);

    let active_bytes = b"active blob".to_vec();
    let active_key = format!("blobs/{}", sha256_hex(&active_bytes));
    let expired_bytes = b"expired orphan blob".to_vec();
    let expired_key = format!("blobs/{}", sha256_hex(&expired_bytes));
    let recent_for_server_bytes = b"recent for server".to_vec();
    let recent_for_server_key = format!("blobs/{}", sha256_hex(&recent_for_server_bytes));

    let mut files = BTreeMap::new();
    files.insert(
        "workspace.json".to_string(),
        SyncFileEntry {
            sha256: sha256_hex(&active_bytes),
            updated_at: server_now,
            size: active_bytes.len() as u64,
            deleted: false,
            remote_key: Some(active_key.clone()),
        },
    );
    cloud.set_manifest_raw(
        SyncManifest {
            schema_version: SCHEMA_VERSION,
            rev: 1,
            updated_at: server_now,
            files,
            extensions: Extensions::new(),
        },
        "\"etag-1\"",
    );
    cloud.set_server_time(Some(server_now));
    cloud.set_blob(&active_key, active_bytes, Some(server_now - Duration::hours(100)));
    cloud.set_blob(&expired_key, expired_bytes.clone(), Some(server_now - Duration::hours(30)));
    // 23 hours before server_now (kept), even though 25 hours before local_now (would be pruned if local_now used).
    cloud.set_blob(
        &recent_for_server_key,
        recent_for_server_bytes,
        Some(server_now - Duration::hours(23)),
    );

    // Case 1: One blob modified > 5 minutes after server_now -> abort with zero deletions.
    let future_bytes = b"future skewed blob".to_vec();
    let future_key = format!("blobs/{}", sha256_hex(&future_bytes));
    cloud.set_blob(&future_key, future_bytes, Some(server_now + Duration::minutes(6)));

    let err = prune_remote_blobs_impl(&cloud, Duration::hours(24), 24, local_now).unwrap_err();
    assert!(err.to_string().contains("5 分钟"), "unexpected error: {err}");
    assert!(cloud.delete_calls().is_empty());
    assert!(cloud.blob_exists(&expired_key));

    // Case 2: Remove future-skewed blob -> prune uses server_now, deletes expired, keeps recent_for_server.
    cloud.state.lock().unwrap().files.remove(&future_key);
    cloud.state.lock().unwrap().blob_times.remove(&future_key);
    let rep = prune_remote_blobs_impl(&cloud, Duration::hours(24), 24, local_now).unwrap();
    assert_eq!(rep.deleted, 1);
    assert_eq!(rep.skipped_recent, 1);
    assert!(!cloud.blob_exists(&expired_key));
    assert!(cloud.blob_exists(&recent_for_server_key));
    assert!(cloud.blob_exists(&active_key));
}

#[test]
fn p2_5_cancel_sync_plan_mismatched_plan_id_preserves_auto_sync() {
    let dir = TempDirGuard::new("p2_5_cancel");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();

    let creds = MemoryCredentialStore::default();
    store
        .save_sync_config(
            SaveSyncConfigInput {
                enabled: true,
                endpoint: "https://example.com/dav".into(),
                remote_base_path: "Paperkite".into(),
                username: "user".into(),
                password: Some("secret".into()),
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

    let manager = SyncManager::new();
    let view = manager
        .cancel_sync_plan(&store, Some("non-existent-plan-id"), true)
        .unwrap();
    assert!(view.auto_sync, "mismatched plan_id must not disable auto_sync");
    let persisted: SyncConfig = read_json_file(&store.sync_config_path()).unwrap();
    assert!(persisted.auto_sync);
}

#[test]
fn p2_6_unique_conflict_rel_path_handles_same_ms_collisions_and_roundtrips() {
    let dir = TempDirGuard::new("p2_6_collision");
    let target = "books/bk_1/chapters/ch_1.txt";
    let ts = Utc.with_ymd_and_hms(2026, 5, 10, 8, 30, 45).unwrap()
        + Duration::milliseconds(123);

    let mut reserved = HashSet::new();
    let p1 = make_unique_conflict_rel_path(dir.path(), target, "remote", ts, &reserved).unwrap();
    assert!(p1.contains(".conflict.remote."));
    reserved.insert(p1.clone());

    let p2 = make_unique_conflict_rel_path(dir.path(), target, "remote", ts, &reserved).unwrap();
    assert!(p2.contains(".conflict.remote-2."));
    reserved.insert(p2.clone());

    let p3 = make_unique_conflict_rel_path(dir.path(), target, "remote", ts, &reserved).unwrap();
    assert!(p3.contains(".conflict.remote-3."));

    for p in [&p1, &p2, &p3] {
        assert_eq!(parse_target_from_conflict_rel_path(p).as_deref(), Some(target));
        assert_eq!(parse_conflict_created_at(p), Some(ts));
    }

    // Also verify disk collision without `reserved`.
    let p1_abs = dir.path().join(&p1);
    fs::create_dir_all(p1_abs.parent().unwrap()).unwrap();
    fs::write(&p1_abs, b"disk copy 1").unwrap();
    let p2_disk =
        make_unique_conflict_rel_path(dir.path(), target, "remote", ts, &HashSet::new()).unwrap();
    assert_eq!(p2_disk, p2);
}

#[test]
fn p2_6_preview_classifies_concurrent_cover_png_edit_as_modify_not_conflict() {
    let (_dir_a, _dir_b, store_a, store_b, cloud, book_id, _ch1_id, _ent_id, _note_id) =
        setup_two_devices_with_book("p2_6_cover");

    let cover_rel = format!("books/{book_id}/cover.png");
    let cover_a = store_a.book_dir(&book_id).unwrap().join("cover.png");
    let cover_b = store_b.book_dir(&book_id).unwrap().join("cover.png");

    fs::write(&cover_a, b"\x89PNG-base-cover").unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    fs::write(&cover_a, b"\x89PNG-remote-cover-v2").unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    fs::write(&cover_b, b"\x89PNG-local-cover-v2").unwrap();

    // 1) When remote cover updated_at is newer -> preview shows Pending with Modify (not Conflict).
    {
        let mut guard = cloud.state.lock().unwrap();
        if let Some((ref mut m, _)) = guard.manifest {
            if let Some(entry) = m.files.get_mut(&cover_rel) {
                entry.updated_at = Utc::now() + Duration::seconds(120);
            }
        }
    }
    let (outcome, _plan) = prepare_sync_plan_with_provider(
        &store_b,
        &cloud,
        "dev_b",
        true,
        false,
        None,
        PreviewLimits::default(),
    )
    .unwrap();
    let SyncPrepareOutcome::Pending { summary } = outcome else {
        panic!("expected Pending outcome when remote cover.png is newer");
    };
    let item = summary.items.iter().find(|i| i.rel_path == cover_rel).unwrap();
    assert_eq!(item.action, PendingSyncAction::Modify);
    assert_eq!(summary.conflict_count, 0);

    // 2) M2-4: When local cover is newer than remote -> preview treats it as local upload (no Pending pull).
    {
        let mut guard = cloud.state.lock().unwrap();
        if let Some((ref mut m, _)) = guard.manifest {
            if let Some(entry) = m.files.get_mut(&cover_rel) {
                entry.updated_at = Utc::now() - Duration::seconds(120);
            }
        }
    }
    let (outcome_local_wins, plan_local_wins) = prepare_sync_plan_with_provider(
        &store_b,
        &cloud,
        "dev_b",
        true,
        false,
        None,
        PreviewLimits::default(),
    )
    .unwrap();
    assert!(plan_local_wins.is_none());
    assert!(matches!(outcome_local_wins, SyncPrepareOutcome::Completed { .. }));
}

#[test]
fn p2_6_save_entity_and_note_backup_corrupt_json_and_reject_newer_schema_version() {
    let dir = TempDirGuard::new("p2_6_corrupt");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();
    let book = store
        .create_book("损坏恢复测试".into(), "".into(), "".into())
        .unwrap();

    let ent = store
        .save_entity(&book.id, save_entity_input(None, "角色甲", "初始内容"))
        .unwrap();
    let note = store
        .save_note(save_note_input(&book.id, None, "笔记甲", "初始笔记"))
        .unwrap();

    let ent_path = store.entity_path(&book.id, &ent.id).unwrap();
    let note_path = store.book_note_path(&book.id, &note.id).unwrap();

    // 1. Corrupt JSON -> backed up as `.corrupt.*.bak`, then new content saved cleanly.
    fs::write(&ent_path, b"{ broken entity json").unwrap();
    fs::write(&note_path, b"{ broken note json").unwrap();

    let saved_ent = store
        .save_entity(
            &book.id,
            save_entity_input(Some(ent.id.clone()), "角色甲", "修复后内容"),
        )
        .unwrap();
    assert_eq!(saved_ent.detail_markdown, "修复后内容");

    let saved_note = store
        .save_note(save_note_input(
            &book.id,
            Some(note.id.clone()),
            "笔记甲",
            "修复后笔记",
        ))
        .unwrap();
    assert_eq!(saved_note.content, "修复后笔记");

    let ent_baks: Vec<_> = fs::read_dir(ent_path.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.contains(".corrupt.") && n.ends_with(".bak")
        })
        .collect();
    assert_eq!(ent_baks.len(), 1);
    assert_eq!(fs::read(ent_baks[0].path()).unwrap(), b"{ broken entity json");

    let note_baks: Vec<_> = fs::read_dir(note_path.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.contains(".corrupt.") && n.ends_with(".bak")
        })
        .collect();
    assert_eq!(note_baks.len(), 1);
    assert_eq!(fs::read(note_baks[0].path()).unwrap(), b"{ broken note json");

    // 2. Newer schemaVersion -> rejected with UnsupportedSchemaVersion and file left intact.
    let mut future_ent = saved_ent;
    future_ent.schema_version = SCHEMA_VERSION + 1;
    let future_ent_bytes = serde_json::to_vec_pretty(&future_ent).unwrap();
    fs::write(&ent_path, &future_ent_bytes).unwrap();
    let ent_err = store
        .save_entity(
            &book.id,
            save_entity_input(Some(ent.id.clone()), "角色甲", "试图降级覆盖"),
        )
        .unwrap_err();
    assert!(matches!(ent_err, PaperkiteError::UnsupportedSchemaVersion { .. }));
    assert_eq!(fs::read(&ent_path).unwrap(), future_ent_bytes);

    let mut future_note = saved_note;
    future_note.schema_version = SCHEMA_VERSION + 1;
    let future_note_bytes = serde_json::to_vec_pretty(&future_note).unwrap();
    fs::write(&note_path, &future_note_bytes).unwrap();
    let note_err = store
        .save_note(save_note_input(
            &book.id,
            Some(note.id.clone()),
            "笔记甲",
            "试图降级覆盖",
        ))
        .unwrap_err();
    assert!(matches!(note_err, PaperkiteError::UnsupportedSchemaVersion { .. }));
    assert_eq!(fs::read(&note_path).unwrap(), future_note_bytes);
}
