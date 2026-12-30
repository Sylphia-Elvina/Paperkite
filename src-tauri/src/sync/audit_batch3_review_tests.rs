use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use chrono::{Duration, Utc};
use ulid::Ulid;

use crate::error::PaperkiteError;
use crate::models::book::OutlineScope;
use crate::models::entity::{EntityCard, SummaryField};
use crate::models::note::{NoteItem, NoteScope};
use crate::models::stats::DailyStatsLog;
use crate::models::sync::{SyncFileEntry, SyncManifest};
use crate::models::workspace::{AuthorProfile, WorkspaceIndex};
use crate::models::{Extensions, SCHEMA_VERSION};
use crate::storage::entity::SaveEntityInput;
use crate::storage::note::SaveNoteInput;
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{atomic_write_bytes, read_json_file, WorkspaceStore};
use crate::sync::conflict::{
    count_conflicts, discard_conflict, list_conflicts, make_unique_conflict_rel_path,
    parse_target_from_conflict_rel_path, resolve_conflict, ConflictResolutionChoice,
};
use crate::sync::engine::run_incremental_sync;
use crate::sync::path_filter::is_syncable_rel_path;
use crate::sync::preview::{
    build_item_detail, format_entity_readable, format_note_readable, format_profile_readable,
    prepare_sync_plan_with_provider, PendingSyncAction, PreviewLimits, SyncPrepareOutcome,
};
use crate::sync::webdav::WebDavProvider;
use crate::sync::{
    clear_remote_sync_data_with_hook, get_remote_storage_usage_impl, RemoteBlobEntry, SyncManager,
    SyncProvider,
};
use crate::util::sha256_hex;

struct TempDirGuard(std::path::PathBuf);
impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let p = std::env::temp_dir().join(format!("pk_b3_rev_{prefix}_{}", Ulid::new()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct ReviewCloudState {
    manifest: Option<(SyncManifest, Option<String>)>,
    blobs: BTreeMap<String, Vec<u8>>,
    blob_times: BTreeMap<String, Option<chrono::DateTime<Utc>>>,
    server_time: Option<chrono::DateTime<Utc>>,
    fail_412_remaining: usize,
}

#[derive(Clone, Default)]
struct ReviewCloud(Arc<Mutex<ReviewCloudState>>);

impl ReviewCloud {
    fn set_fail_412(&self, times: usize) {
        self.0.lock().unwrap().fail_412_remaining = times;
    }

    fn set_server_time(&self, ts: Option<chrono::DateTime<Utc>>) {
        self.0.lock().unwrap().server_time = ts;
    }

    fn put_raw_blob(&self, key: &str, bytes: Vec<u8>, mtime: Option<chrono::DateTime<Utc>>) {
        let mut s = self.0.lock().unwrap();
        s.blobs.insert(key.to_string(), bytes);
        s.blob_times.insert(key.to_string(), mtime);
    }

    fn manifest_files(&self) -> BTreeMap<String, SyncFileEntry> {
        self.0
            .lock()
            .unwrap()
            .manifest
            .as_ref()
            .map(|(m, _)| m.files.clone())
            .unwrap_or_default()
    }
}

impl SyncProvider for ReviewCloud {
    fn provider_id(&self) -> &'static str {
        "review-mock"
    }
    fn test_connection(&self) -> crate::error::PaperkiteResult<String> {
        Ok("ok".into())
    }
    fn fetch_manifest(&self) -> crate::error::PaperkiteResult<Option<(SyncManifest, Option<String>)>> {
        Ok(self.0.lock().unwrap().manifest.clone())
    }
    fn put_manifest(
        &self,
        manifest: &SyncManifest,
        expected_etag: Option<&str>,
        create_only: bool,
    ) -> crate::error::PaperkiteResult<Option<String>> {
        let mut s = self.0.lock().unwrap();
        if s.fail_412_remaining > 0 {
            s.fail_412_remaining -= 1;
            return Err(PaperkiteError::SyncPreconditionFailed("412 simulated".into()));
        }
        if create_only && s.manifest.is_some() {
            return Err(PaperkiteError::SyncPreconditionFailed("exists".into()));
        }
        if !create_only {
            if let Some((_, ref cur)) = s.manifest {
                if cur.as_deref() != expected_etag {
                    return Err(PaperkiteError::SyncPreconditionFailed("etag mismatch".into()));
                }
            }
        }
        let next_etag = Some(format!("\"rev-{}\"", manifest.rev));
        s.manifest = Some((manifest.clone(), next_etag.clone()));
        Ok(next_etag)
    }
    fn download_file(&self, remote_path: &str) -> crate::error::PaperkiteResult<Vec<u8>> {
        self.0
            .lock()
            .unwrap()
            .blobs
            .get(remote_path)
            .cloned()
            .ok_or_else(|| PaperkiteError::NotFound(remote_path.to_string()))
    }
    fn upload_file(&self, remote_path: &str, bytes: &[u8]) -> crate::error::PaperkiteResult<()> {
        let mut s = self.0.lock().unwrap();
        s.blobs.insert(remote_path.to_string(), bytes.to_vec());
        s.blob_times
            .entry(remote_path.to_string())
            .or_insert_with(|| Some(Utc::now()));
        Ok(())
    }
    fn delete_file(&self, remote_path: &str) -> crate::error::PaperkiteResult<()> {
        let mut s = self.0.lock().unwrap();
        s.blobs.remove(remote_path);
        s.blob_times.remove(remote_path);
        Ok(())
    }
    fn delete_remote_root(&self) -> crate::error::PaperkiteResult<()> {
        let mut s = self.0.lock().unwrap();
        s.manifest = None;
        s.blobs.clear();
        s.blob_times.clear();
        Ok(())
    }
    fn list_blobs(&self) -> crate::error::PaperkiteResult<Vec<RemoteBlobEntry>> {
        let s = self.0.lock().unwrap();
        Ok(s.blobs
            .iter()
            .filter(|(k, _)| k.starts_with("blobs/"))
            .map(|(k, v)| RemoteBlobEntry {
                remote_key: k.clone(),
                size_bytes: Some(v.len() as u64),
                last_modified: s.blob_times.get(k).copied().flatten(),
            })
            .collect())
    }
    fn last_server_time(&self) -> Option<chrono::DateTime<Utc>> {
        self.0.lock().unwrap().server_time
    }
}

fn setup_pair(
    prefix: &str,
) -> (
    TempDirGuard,
    TempDirGuard,
    WorkspaceStore,
    WorkspaceStore,
    ReviewCloud,
    String,
) {
    let dir_a = TempDirGuard::new(&format!("{prefix}_a"));
    let dir_b = TempDirGuard::new(&format!("{prefix}_b"));
    let store_a = WorkspaceStore::new(dir_a.path().to_path_buf());
    let store_b = WorkspaceStore::new(dir_b.path().to_path_buf());
    store_a.ensure_initialized().unwrap();
    store_b.ensure_initialized().unwrap();
    let cloud = ReviewCloud::default();
    let book = store_a
        .create_book("测试作品".into(), "作者甲".into(), "".into())
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    (dir_a, dir_b, store_a, store_b, cloud, book.id)
}

#[test]
fn h1_volume_delete_vs_rename_and_volume_outline_edit_preserve_both_sides_and_align_preview() {
    let (_da, _db, store_a, store_b, cloud, book_id) = setup_pair("h1_vol");

    let vol1 = store_a.create_volume(&book_id, "第一卷".into()).unwrap();
    let vol2 = store_a.create_volume(&book_id, "第二卷".into()).unwrap();
    let vol1_scope = OutlineScope::Volume {
        volume_id: vol1.id.clone(),
    };
    let vol2_scope = OutlineScope::Volume {
        volume_id: vol2.id.clone(),
    };
    store_a
        .save_outline(&book_id, vol1_scope.clone(), "第一卷卷纲初版".into())
        .unwrap();
    store_a
        .save_outline(&book_id, vol2_scope.clone(), "第二卷卷纲初版".into())
        .unwrap();

    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Case 1: Device A deletes vol1; Device B renames vol1 without editing vol1 outline.
    store_a.delete_volume(&book_id, &vol1.id, false).unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    store_b
        .update_volume(&book_id, &vol1.id, Some("第一卷（重命名）".into()), None)
        .unwrap();

    // Case 2: Device A deletes vol2; Device B edits vol2 outline only (did not touch book.json).
    store_a.delete_volume(&book_id, &vol2.id, false).unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    store_b
        .save_outline(&book_id, vol2_scope.clone(), "第二卷卷纲新版内容".into())
        .unwrap();

    // Verify preview aligns with engine: neither vol1 outline nor vol2 outline is marked Delete!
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
    let SyncPrepareOutcome::Pending { summary } = outcome else {
        panic!("expected Pending preview for book.json merge");
    };
    let vol1_rel = format!("books/{book_id}/outlines/vol_{}.md", vol1.id);
    let vol2_rel = format!("books/{book_id}/outlines/vol_{}.md", vol2.id);
    assert!(
        !summary
            .items
            .iter()
            .any(|i| (i.rel_path == vol1_rel || i.rel_path == vol2_rel)
                && i.action == PendingSyncAction::Delete),
        "preview must not schedule surviving volume outlines for deletion"
    );

    // Inspect book.json merge preview detail -> must contain BOTH vol1 and vol2 (M2-1).
    let plan = plan_opt.unwrap();
    let book_rel = format!("books/{book_id}/book.json");
    let meta = plan.items_meta.get(&book_rel).unwrap();
    let detail = build_item_detail(
        &store_b,
        meta,
        plan.cached_remote_bytes.get(&book_rel).map(Vec::as_slice),
    )
    .unwrap();
    assert!(detail.remote_content.contains(&vol1.id));
    assert!(detail.remote_content.contains(&vol2.id));

    // Actual sync on Device B and Device A converges with both volumes and both outlines intact.
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    for store in [&store_a, &store_b] {
        let tree = store.get_book_tree(&book_id).unwrap();
        assert!(tree.volumes.iter().any(|v| v.id == vol1.id));
        assert!(tree.volumes.iter().any(|v| v.id == vol2.id));
        assert_eq!(
            store.read_outline(&book_id, vol1_scope.clone()).unwrap().content,
            "第一卷卷纲初版"
        );
        assert_eq!(
            store.read_outline(&book_id, vol2_scope.clone()).unwrap().content,
            "第二卷卷纲新版内容"
        );
    }
}

#[test]
fn h2_412_retry_deduplicates_pre_sync_snapshots_and_delays_corrupt_bak_until_phase_d() {
    let (_da, _db, store_a, store_b, cloud, book_id) = setup_pair("h2_cas");

    let ch = store_a
        .create_chapter(&book_id, None, "第一章".into(), Some("初版正文".into()))
        .unwrap();
    let ent = store_a
        .save_entity(
            &book_id,
            SaveEntityInput {
                id: None,
                name: "角色甲".into(),
                icon: "user".into(),
                aliases: vec![],
                highlight_enabled: true,
                color_token: "character".into(),
                summary_fields: vec![],
                detail_markdown: "设定初版".into(),
                tags: vec![],
                extensions: Extensions::new(),
            },
        )
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Device A modifies ch1 and ent; Device B also creates a local chapter so put_manifest is needed.
    store_a
        .save_chapter(&book_id, &ch.id, "远端修改正文".into())
        .unwrap();
    store_a
        .save_entity(
            &book_id,
            SaveEntityInput {
                id: Some(ent.id.clone()),
                name: "角色甲（远端更新）".into(),
                icon: "user".into(),
                aliases: vec![],
                highlight_enabled: true,
                color_token: "character".into(),
                summary_fields: vec![],
                detail_markdown: "设定远端新版".into(),
                tags: vec![],
                extensions: Extensions::new(),
            },
        )
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    // Device B creates an independent local chapter (triggers put_manifest) and corrupts local entity JSON
    // while keeping local_state base matching corrupt bytes? Instead: make remote newer & base unchanged,
    // by corrupting local entity ONLY AFTER syncing? Wait: if local entity is corrupt, its sha differs from base,
    // so it would be Case 3 unless base_manifest matches corrupt sha -> simulate corrupt bytes matching base
    // (corrupt-on-disk that was previously untouched) so Case 1 overwrites it cleanly!
    let _ch_local_b = store_b
        .create_chapter(&book_id, None, "本地第二章".into(), Some("本地正文".into()))
        .unwrap();
    let ent_abs_b = store_b.entity_path(&book_id, &ent.id).unwrap();
    let corrupt_bytes = b"{broken_json";
    fs::write(&ent_abs_b, corrupt_bytes).unwrap();
    let mut state_b = store_b.load_sync_state().unwrap();
    let ent_rel = format!("books/{book_id}/entities/{}.json", ent.id);
    if let Some(entry) = state_b.base_manifest.files.get_mut(&ent_rel) {
        entry.sha256 = sha256_hex(corrupt_bytes);
    }
    store_b.save_sync_state(&state_b).unwrap();

    // Fail ALL 3 CAS attempts -> zero `.corrupt.*.bak` may be created before CAS succeeds!
    cloud.set_fail_412(3);
    assert!(matches!(
        run_incremental_sync(&store_b, &cloud, "dev_b"),
        Err(PaperkiteError::SyncPreconditionFailed(_))
    ));

    let ent_dir_b = store_b.book_dir(&book_id).unwrap().join("entities");
    let bak_after_fail: Vec<_> = fs::read_dir(&ent_dir_b)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".corrupt."))
        .collect();
    assert!(
        bak_after_fail.is_empty(),
        "Phase B must NEVER write .corrupt.*.bak before put_manifest CAS succeeds"
    );

    // Even across 3 attempts, ch1 received at most 1 pre-sync snapshot (deduplicated!).
    let snaps_after_fail = store_b
        .list_snapshots_for_target(&book_id, &SnapshotTarget::chapter(&ch.id))
        .unwrap();
    let pre_sync_count = snaps_after_fail
        .iter()
        .filter(|s| s.reason == "pre-sync")
        .count();
    assert_eq!(
        pre_sync_count, 1,
        "412 retries must not duplicate pre-sync snapshots"
    );

    // Now fail twice and succeed on 3rd attempt -> Phase D backs up corrupt entity and overwrites it.
    cloud.set_fail_412(2);
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    let bak_after_success: Vec<_> = fs::read_dir(&ent_dir_b)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".corrupt."))
        .collect();
    assert_eq!(
        bak_after_success.len(),
        1,
        "Phase D must back up corrupt local JSON right before overwriting"
    );
    let recovered: EntityCard = read_json_file(&ent_abs_b).unwrap();
    assert_eq!(recovered.name, "角色甲（远端更新）");
}

#[test]
fn h3_resolve_conflict_remote_guards_schema_version_and_updates_sync_bases_for_all_metadata() {
    let dir = TempDirGuard::new("h3_meta");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();
    let book = store
        .create_book("本地书名".into(), "本地作者".into(), "".into())
        .unwrap();
    let bo = store
        .create_book_outline(&book.id, "主线总纲".into())
        .unwrap();
    let bo_scope = OutlineScope::Book {
        outline_id: bo.id.clone(),
    };
    store
        .save_outline(&book.id, bo_scope.clone(), "本地总纲".into())
        .unwrap();
    store
        .record_daily_delta_unlocked(&book.id, 100, 100, 10)
        .unwrap();
    let local_profile = AuthorProfile {
        schema_version: SCHEMA_VERSION,
        nickname: "本地笔名".into(),
        bio: "本地签名".into(),
        avatar_path: None,
        updated_at: Utc::now(),
        extensions: Default::default(),
    };
    atomic_write_bytes(
        &store.profile_path(),
        &serde_json::to_vec_pretty(&local_profile).unwrap(),
    )
    .unwrap();

    // Prepare valid remote conflict copies for workspace.json, book.json, profile.json, daily-stats.json, outline.
    let ws_conflict = "workspace.conflict.remote.20261229T010101.000Z.json";
    let mut remote_ws: WorkspaceIndex = read_json_file(&store.workspace_index_path()).unwrap();
    remote_ws.books[0].title = "远端书名".into();
    atomic_write_bytes(
        &dir.path().join(ws_conflict),
        &serde_json::to_vec_pretty(&remote_ws).unwrap(),
    )
    .unwrap();

    let book_conflict = format!("books/{}/book.conflict.remote.20261229T010101.000Z.json", book.id);
    let mut remote_book = store.get_book_tree(&book.id).unwrap();
    remote_book.title = "远端书名".into();
    atomic_write_bytes(
        &dir.path().join(&book_conflict),
        &serde_json::to_vec_pretty(&remote_book).unwrap(),
    )
    .unwrap();

    let profile_conflict = "profile.conflict.remote.20261229T010101.000Z.json";
    let remote_profile = AuthorProfile {
        schema_version: SCHEMA_VERSION,
        nickname: "远端笔名".into(),
        bio: "远端签名".into(),
        avatar_path: None,
        updated_at: Utc::now(),
        extensions: Default::default(),
    };
    atomic_write_bytes(
        &dir.path().join(profile_conflict),
        &serde_json::to_vec_pretty(&remote_profile).unwrap(),
    )
    .unwrap();

    let stats_conflict = format!(
        "books/{}/stats/daily-stats.conflict.remote.20261229T010101.000Z.json",
        book.id
    );
    let remote_stats = DailyStatsLog {
        schema_version: SCHEMA_VERSION,
        entries: vec![],
        extensions: Extensions::new(),
    };
    atomic_write_bytes(
        &dir.path().join(&stats_conflict),
        &serde_json::to_vec_pretty(&remote_stats).unwrap(),
    )
    .unwrap();

    let outline_conflict = format!(
        "books/{}/outlines/book_{}.conflict.remote.20261229T010101.000Z.md",
        book.id, bo.id
    );
    atomic_write_bytes(&dir.path().join(&outline_conflict), b"remote outline").unwrap();

    // Inject future schemaVersion = 99 into workspace.json, book.json, profile.json, daily-stats.json -> must REJECT downgrade!
    let orig_ws = fs::read(store.workspace_index_path()).unwrap();
    let orig_book = fs::read(store.book_meta_path(&book.id).unwrap()).unwrap();
    let _orig_profile = fs::read(store.profile_path()).unwrap();
    let stats_path = store.stats_path(&book.id).unwrap();
    let orig_stats = fs::read(&stats_path).unwrap();

    for (path, conflict_id) in [
        (store.workspace_index_path(), ws_conflict.to_string()),
        (store.book_meta_path(&book.id).unwrap(), book_conflict.clone()),
        (store.profile_path(), profile_conflict.to_string()),
        (stats_path.clone(), stats_conflict.clone()),
    ] {
        let mut val: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        val["schemaVersion"] = serde_json::json!(SCHEMA_VERSION + 9);
        fs::write(&path, serde_json::to_vec_pretty(&val).unwrap()).unwrap();
        let err = resolve_conflict(&store, &conflict_id, ConflictResolutionChoice::Remote)
            .expect_err("newer schemaVersion primary must reject remote downgrade");
        assert!(matches!(err, PaperkiteError::UnsupportedSchemaVersion { .. }));
    }

    // Restore valid local files (corrupting profile.json to verify corrupt backup too), then resolve Remote!
    fs::write(store.workspace_index_path(), &orig_ws).unwrap();
    fs::write(store.book_meta_path(&book.id).unwrap(), &orig_book).unwrap();
    fs::write(store.profile_path(), b"{corrupt_profile").unwrap();
    fs::write(&stats_path, &orig_stats).unwrap();

    resolve_conflict(&store, ws_conflict, ConflictResolutionChoice::Remote).unwrap();
    resolve_conflict(&store, &book_conflict, ConflictResolutionChoice::Remote).unwrap();
    resolve_conflict(&store, profile_conflict, ConflictResolutionChoice::Remote).unwrap();
    resolve_conflict(&store, &stats_conflict, ConflictResolutionChoice::Remote).unwrap();
    resolve_conflict(&store, &outline_conflict, ConflictResolutionChoice::Remote).unwrap();

    // Verify sync-bases were updated for workspace.json & book.json (M6-1)
    assert_eq!(store.read_sync_workspace_base().unwrap().books[0].title, "远端书名");
    assert_eq!(store.read_sync_book_base(&book.id).unwrap().title, "远端书名");
    // Verify corrupt profile.json was backed up before overwrite
    let has_profile_bak = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with("profile.json.corrupt.") && n.ends_with(".bak")
        });
    assert!(has_profile_bak);
    assert_eq!(
        store.read_outline(&book.id, bo_scope).unwrap().content,
        "remote outline"
    );
}

#[test]
fn h4_six_delete_guards_outline_catalog_check_and_strict_escape_hatch() {
    let (_da, _db, store_a, store_b, cloud, book_id) = setup_pair("h4_guard");

    let vol = store_a.create_volume(&book_id, "卷一".into()).unwrap();
    let ch = store_a
        .create_chapter(&book_id, Some(vol.id.clone()), "第一章".into(), Some("正文".into()))
        .unwrap();
    let bo = store_a.create_book_outline(&book_id, "总纲".into()).unwrap();
    let ent = store_a
        .save_entity(
            &book_id,
            SaveEntityInput {
                id: None,
                name: "设定甲".into(),
                icon: "sparkles".into(),
                aliases: vec![],
                highlight_enabled: true,
                color_token: "character".into(),
                summary_fields: vec![],
                detail_markdown: "内容".into(),
                tags: vec![],
                extensions: Extensions::new(),
            },
        )
        .unwrap();
    let note = store_a
        .save_note(SaveNoteInput {
            id: None,
            scope: NoteScope::Book,
            book_id: Some(book_id.clone()),
            title: "笔记甲".into(),
            content: "正文".into(),
            tags: vec![],
            extensions: Extensions::new(),
        })
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    let root = store_b.root();
    let ch_cf = format!("books/{book_id}/chapters/{}.conflict.remote.20261229T000000.000Z.txt", ch.id);
    let ch_out_cf = format!("books/{book_id}/outlines/chap_{}.conflict.remote.20261229T000000.000Z.md", ch.id);
    let vol_out_cf = format!("books/{book_id}/outlines/vol_{}.conflict.remote.20261229T000000.000Z.md", vol.id);
    let book_out_cf = format!("books/{book_id}/outlines/book_{}.conflict.remote.20261229T000000.000Z.md", bo.id);
    let ent_cf = format!("books/{book_id}/entities/{}.conflict.remote.20261229T000000.000Z.json", ent.id);
    let note_cf = format!("books/{book_id}/notes/{}.conflict.remote.20261229T000000.000Z.json", note.id);

    // 1. Chapter body conflict blocks move_chapter_to_trash, delete_volume(delete_chapters=true), and move_book_to_trash
    atomic_write_bytes(&root.join(&ch_cf), b"remote ch").unwrap();
    assert!(matches!(
        store_b.move_chapter_to_trash(&book_id, &ch.id),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    assert!(matches!(
        store_b.delete_volume(&book_id, &vol.id, true),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    assert!(matches!(
        store_b.move_book_to_trash(&book_id),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    fs::remove_file(root.join(&ch_cf)).unwrap();

    // 2. Chapter outline conflict blocks move_chapter_to_trash
    atomic_write_bytes(&root.join(&ch_out_cf), b"remote ch out").unwrap();
    assert!(matches!(
        store_b.move_chapter_to_trash(&book_id, &ch.id),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    fs::remove_file(root.join(&ch_out_cf)).unwrap();

    // 3. Volume outline conflict blocks delete_volume(false)
    atomic_write_bytes(&root.join(&vol_out_cf), b"remote vol out").unwrap();
    assert!(matches!(
        store_b.delete_volume(&book_id, &vol.id, false),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    fs::remove_file(root.join(&vol_out_cf)).unwrap();

    // 4. Book outline conflict blocks delete_book_outline
    atomic_write_bytes(&root.join(&book_out_cf), b"remote book out").unwrap();
    assert!(matches!(
        store_b.delete_book_outline(&book_id, &bo.id),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    fs::remove_file(root.join(&book_out_cf)).unwrap();

    // 5. Entity & Note conflicts block move_entity_to_trash / move_note_to_trash
    let ent_bytes = serde_json::to_vec(&ent).unwrap();
    let note_bytes = serde_json::to_vec(&note).unwrap();
    atomic_write_bytes(&root.join(&ent_cf), &ent_bytes).unwrap();
    assert!(matches!(
        store_b.move_entity_to_trash(&book_id, &ent.id),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    // 6. H4-3: If local entity file is missing externally, remote is STILL healthy -> discard_conflict MUST REJECT!
    fs::remove_file(store_b.entity_path(&book_id, &ent.id).unwrap()).unwrap();
    let err = discard_conflict(&store_b, &ent_cf).expect_err("one-side healthy must reject discard_conflict");
    assert!(err.to_string().contains("健康版本"));
    // Recover via Remote works cleanly!
    resolve_conflict(&store_b, &ent_cf, ConflictResolutionChoice::Remote).unwrap();
    assert!(store_b.entity_path(&book_id, &ent.id).unwrap().exists());

    atomic_write_bytes(&root.join(&note_cf), &note_bytes).unwrap();
    assert!(matches!(
        store_b.move_note_to_trash(&NoteScope::Book, Some(&book_id), &note.id),
        Err(PaperkiteError::SyncConflictsPending(_))
    ));
    fs::remove_file(root.join(&note_cf)).unwrap();

    // 7. H4-2: Outline catalog existence check for book/vol/chap outlines
    let ghost_outlines = [
        format!("books/{book_id}/outlines/book_bo_missing.conflict.remote.20261229T000000.000Z.md"),
        format!("books/{book_id}/outlines/vol_vol_missing.conflict.remote.20261229T000000.000Z.md"),
        format!("books/{book_id}/outlines/chap_ch_missing.conflict.remote.20261229T000000.000Z.md"),
    ];
    for cf in &ghost_outlines {
        atomic_write_bytes(&root.join(cf), b"ghost outline").unwrap();
    }
    let items = list_conflicts(&store_b, Some(&book_id)).unwrap();
    assert_eq!(items.len(), 3);
    for item in &items {
        assert!(item.target_missing);
        assert!(!item.can_adopt_local);
        assert!(!item.can_adopt_remote);
        assert!(resolve_conflict(&store_b, &item.id, ConflictResolutionChoice::Remote).is_err());
        discard_conflict(&store_b, &item.id).unwrap();
    }
    assert_eq!(count_conflicts(&store_b, Some(&book_id)).unwrap(), 0);

    // 8. H4-3: Both-broken escape hatch removes conflict copy with ZERO `.bak` files and NEVER advances base_manifest,
    //    so next sync pulls back remote healthy version!
    store_a
        .save_chapter(&book_id, &ch.id, "云端最新健康版".into())
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    // Corrupt both local chapter and conflict copy with invalid UTF-8 bytes
    let ch_abs_b = store_b.chapter_path(&book_id, &ch.id).unwrap();
    fs::write(&ch_abs_b, [0xff, 0xfe, 0x80]).unwrap();
    atomic_write_bytes(&root.join(&ch_cf), &[0xff, 0xfe, 0x81]).unwrap();
    let base_before = store_b.load_sync_state().unwrap().base_manifest.files.clone();

    discard_conflict(&store_b, &ch_cf).unwrap();
    assert!(!root.join(&ch_cf).exists());
    let has_bak = fs::read_dir(store_b.book_dir(&book_id).unwrap().join("chapters"))
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().contains(".bak"));
    assert!(!has_bak, "discard_conflict must never create hidden .bak files");
    let base_after = store_b.load_sync_state().unwrap().base_manifest.files;
    assert_eq!(
        base_before.get(&format!("books/{book_id}/chapters/{}.txt", ch.id)).map(|e| &e.sha256),
        base_after.get(&format!("books/{book_id}/chapters/{}.txt", ch.id)).map(|e| &e.sha256),
        "discard_conflict must never advance base_manifest"
    );
}

#[test]
fn m1_case2_upload_rejects_corrupt_local_json_without_poisoning_cloud() {
    let (_da, _db, store_a, _store_b, cloud, book_id) = setup_pair("m1_corrupt_upload");
    let ent = store_a
        .save_entity(
            &book_id,
            SaveEntityInput {
                id: None,
                name: "角色乙".into(),
                icon: "sparkles".into(),
                aliases: vec![],
                highlight_enabled: true,
                color_token: "character".into(),
                summary_fields: vec![],
                detail_markdown: "好数据".into(),
                tags: vec![],
                extensions: Extensions::new(),
            },
        )
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    let ent_rel = format!("books/{book_id}/entities/{}.json", ent.id);
    let cloud_sha_before = cloud.manifest_files()[&ent_rel].sha256.clone();

    // Corrupt local entity JSON -> Case 2 upload must refuse!
    fs::write(store_a.entity_path(&book_id, &ent.id).unwrap(), b"{not valid json").unwrap();
    let err = run_incremental_sync(&store_a, &cloud, "dev_a")
        .expect_err("corrupt local JSON must be rejected before upload");
    assert!(err.to_string().contains("结构损坏"));
    assert_eq!(cloud.manifest_files()[&ent_rel].sha256, cloud_sha_before);
}

#[test]
fn m3_phase_d_midway_io_failure_persists_already_written_pending_conflicts() {
    let (_da, _db, store_a, store_b, cloud, book_id) = setup_pair("m3_phase_d");
    let ch1 = store_a
        .create_chapter(&book_id, None, "第一章".into(), Some("初版1".into()))
        .unwrap();
    let ch2 = store_a
        .create_chapter(&book_id, None, "第二章".into(), Some("初版2".into()))
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Both devices modify ch1 (will create a conflict copy in Phase D).
    // Device A also adds a new book outline whose target path on Device B is blocked by a directory!
    store_a.save_chapter(&book_id, &ch1.id, "A版1".into()).unwrap();
    store_a.save_chapter(&book_id, &ch2.id, "A版2".into()).unwrap();
    let bo_new = store_a.create_book_outline(&book_id, "阻断测试纲".into()).unwrap();
    store_a
        .save_outline(
            &book_id,
            OutlineScope::Book {
                outline_id: bo_new.id.clone(),
            },
            "远端新大纲".into(),
        )
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    store_b.save_chapter(&book_id, &ch1.id, "B版1".into()).unwrap();
    // Place a directory at the outline file path so Phase D WriteFile fails midway AFTER ch1 conflict copy is written
    // (chapters/ sorts alphabetically before outlines/!).
    let blocking_dir = store_b
        .outline_path(
            &book_id,
            &OutlineScope::Book {
                outline_id: bo_new.id.clone(),
            },
        )
        .unwrap();
    fs::create_dir_all(&blocking_dir).unwrap();

    assert!(run_incremental_sync(&store_b, &cloud, "dev_b").is_err());
    let state_b = store_b.load_sync_state().unwrap();
    assert!(
        !state_b.pending_conflicts.is_empty(),
        "Phase D midway failure must best-effort persist already-written pending_conflicts"
    );
}

#[test]
fn m4_and_m5_webdav_http_recheck_and_server_date_header_handling() {
    #[derive(Clone, Default)]
    struct MockHttpState {
        get_status: u16,
        get_body: String,
        get_etag: Option<String>,
        get_date: Option<String>,
        put_if_match_seen: Option<String>,
        put_called: bool,
    }

    let state = Arc::new(Mutex::new(MockHttpState::default()));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let state_srv = state.clone();

    let handle = thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                continue;
            }
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let first_line = req.lines().next().unwrap_or("");
            if first_line.starts_with("QUIT") {
                break;
            }
            let mut st = state_srv.lock().unwrap();
            let response = if first_line.starts_with("MKCOL") {
                "HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n".to_string()
            } else if first_line.starts_with("GET") {
                let mut hdr = format!(
                    "HTTP/1.1 {} OK\r\nContent-Length: {}\r\n",
                    st.get_status,
                    st.get_body.len()
                );
                if let Some(ref etag) = st.get_etag {
                    hdr.push_str(&format!("ETag: {etag}\r\n"));
                }
                if let Some(ref date) = st.get_date {
                    hdr.push_str(&format!("Date: {date}\r\n"));
                }
                hdr.push_str("\r\n");
                hdr.push_str(&st.get_body);
                hdr
            } else if first_line.starts_with("PUT") {
                st.put_called = true;
                st.put_if_match_seen = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("if-match:"))
                    .map(|l| l.split_once(':').unwrap().1.trim().to_string());
                "HTTP/1.1 204 No Content\r\nETag: \"rev-next\"\r\nDate: Tue, 29 Dec 2026 10:00:00 GMT\r\nContent-Length: 0\r\n\r\n".to_string()
            } else {
                "HTTP/1.1 404 Not Found\r\nDate: Thu, 01 Jan 1970 00:00:00 GMT\r\nContent-Length: 0\r\n\r\n".to_string()
            };
            let _ = stream.write_all(response.as_bytes());
        }
    });

    let provider = WebDavProvider::new(
        format!("http://{addr}"),
        "paperkite".into(),
        "user".into(),
        "pass".into(),
    )
    .unwrap();

    let make_manifest = |rev: u64| SyncManifest {
        schema_version: SCHEMA_VERSION,
        rev,
        updated_at: Utc::now(),
        files: BTreeMap::new(),
        extensions: Default::default(),
    };

    // Case 1: Re-fetch returns 404 (manifest vanished remotely) -> MUST abort with SyncPreconditionFailed, zero PUT!
    {
        let mut st = state.lock().unwrap();
        st.get_status = 404;
        st.get_body.clear();
        st.get_etag = None;
        st.get_date = Some("Thu, 01 Jan 1970 00:00:00 GMT".into());
        st.put_called = false;
    }
    let err1 = provider.put_manifest(&make_manifest(5), None, false).unwrap_err();
    assert!(matches!(err1, PaperkiteError::SyncPreconditionFailed(_)));
    assert!(!state.lock().unwrap().put_called);
    // M5-1: 404 Date header must NOT pollute last_server_time
    assert!(provider.last_server_time().is_none());

    // Case 2: Re-fetch returns rev regression (remote rev=1 while target rev=5) -> MUST abort!
    {
        let mut st = state.lock().unwrap();
        st.get_status = 200;
        st.get_body = serde_json::to_string(&make_manifest(1)).unwrap();
        st.get_etag = None;
        st.get_date = Some("Tue, 29 Dec 2026 09:00:00 GMT".into());
        st.put_called = false;
    }
    let err2 = provider.put_manifest(&make_manifest(5), None, false).unwrap_err();
    assert!(matches!(err2, PaperkiteError::SyncPreconditionFailed(_)));
    assert!(!state.lock().unwrap().put_called);
    // 200 OK Date header WAS recorded!
    let recorded_t = provider.last_server_time().unwrap();
    assert_eq!(recorded_t.format("%Y-%m-%dT%H:%M:%SZ").to_string(), "2026-12-29T09:00:00Z");

    // Case 3: Re-fetch returns exact rev=4 AND a strong ETag -> MUST pass that strong ETag in `If-Match`!
    {
        let mut st = state.lock().unwrap();
        st.get_status = 200;
        st.get_body = serde_json::to_string(&make_manifest(4)).unwrap();
        st.get_etag = Some("\"strong-etag-4\"".into());
        st.put_called = false;
        st.put_if_match_seen = None;
    }
    provider.put_manifest(&make_manifest(5), None, false).unwrap();
    {
        let st = state.lock().unwrap();
        assert!(st.put_called);
        assert_eq!(st.put_if_match_seen.as_deref(), Some("\"strong-etag-4\""));
    }

    // Subsequent 404 must NOT overwrite previously recorded valid server Date
    {
        let mut st = state.lock().unwrap();
        st.get_status = 404;
        st.get_body.clear();
        st.get_date = Some("Thu, 01 Jan 1970 00:00:00 GMT".into());
    }
    assert!(provider.fetch_manifest().unwrap().is_none());
    assert_eq!(
        provider.last_server_time().unwrap().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        "2026-12-29T10:00:00Z"
    );

    if let Ok(mut s) = std::net::TcpStream::connect(addr) {
        let _ = s.write_all(b"QUIT / HTTP/1.1\r\n\r\n");
    }
    let _ = handle.join();
}

#[test]
fn m5_get_remote_storage_usage_aborts_on_future_clock_skew() {
    let cloud = ReviewCloud::default();
    let now = Utc::now();
    cloud.set_server_time(Some(now));
    let key = format!("blobs/{}", sha256_hex(b"future_blob"));
    cloud.put_raw_blob(&key, b"future_blob".to_vec(), Some(now + Duration::minutes(15)));

    let err = get_remote_storage_usage_impl(&cloud, Duration::hours(24), 24, now)
        .expect_err("future blob > 5min ahead must abort usage calculation");
    assert!(err.to_string().contains("5 分钟"));
}

#[test]
fn m6_multi_copy_conflict_resolution_and_local_discard_corrupt_remote_no_bak() {
    let dir = TempDirGuard::new("m6_multi");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();
    let book = store.create_book("测试书".into(), "".into(), "".into()).unwrap();
    let ch = store
        .create_chapter(&book.id, None, "第一章".into(), Some("本地正文".into()))
        .unwrap();
    let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);

    // Two sibling conflict copies for the SAME target file (with collision suffix `-2`)
    let ts = Utc::now();
    let mut reserved = HashSet::new();
    let cf1 = make_unique_conflict_rel_path(store.root(), &ch_rel, "remote", ts, &reserved).unwrap();
    reserved.insert(cf1.clone());
    let cf2 = make_unique_conflict_rel_path(store.root(), &ch_rel, "remote", ts, &reserved).unwrap();
    assert!(cf2.contains("remote-2"));
    assert_eq!(parse_target_from_conflict_rel_path(&cf2).as_deref(), Some(ch_rel.as_str()));

    atomic_write_bytes(&dir.path().join(&cf1), b"remote version 1").unwrap();
    atomic_write_bytes(&dir.path().join(&cf2), &[0xff, 0xfe, 0x80]).unwrap(); // corrupt UTF-8 remote copy

    // Record both in pending_conflicts
    let mut state = store.load_sync_state().unwrap();
    state.base_manifest.files.insert(
        ch_rel.clone(),
        SyncFileEntry {
            sha256: "orig-base-sha".into(),
            updated_at: ts,
            size: 10,
            deleted: false,
            remote_key: None,
        },
    );
    state.pending_conflicts.insert(
        cf1.clone(),
        SyncFileEntry {
            sha256: "remote-1-sha".into(),
            updated_at: ts,
            size: 16,
            deleted: false,
            remote_key: None,
        },
    );
    state.pending_conflicts.insert(
        cf2.clone(),
        SyncFileEntry {
            sha256: "remote-2-sha".into(),
            updated_at: ts,
            size: 3,
            deleted: false,
            remote_key: None,
        },
    );
    store.save_sync_state(&state).unwrap();

    // Resolving cf1 while cf2 still exists MUST NOT advance base_manifest yet!
    resolve_conflict(&store, &cf1, ConflictResolutionChoice::Local).unwrap();
    let state_mid = store.load_sync_state().unwrap();
    assert_eq!(state_mid.base_manifest.files[&ch_rel].sha256, "orig-base-sha");

    // Resolving cf2 (corrupt remote copy) with Local MUST advance base_manifest AND leave zero `.bak` files!
    resolve_conflict(&store, &cf2, ConflictResolutionChoice::Local).unwrap();
    let state_end = store.load_sync_state().unwrap();
    assert_eq!(state_end.base_manifest.files[&ch_rel].sha256, "remote-2-sha");
    let has_bak = fs::read_dir(store.book_dir(&book.id).unwrap().join("chapters"))
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
    assert!(
        !has_bak,
        "resolve_conflict(Local) discarding corrupt remote copy must not write .corrupt.*.bak"
    );
    assert!(!is_syncable_rel_path(&format!("{ch_rel}.corrupt.20261229T000000Z.bak")));
}

#[test]
fn m7_get_status_prioritizes_conflict_over_pending_pull_and_clear_remote_clears_plan_on_config_err() {
    let dir = TempDirGuard::new("m7_status");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();
    let book = store.create_book("测试书".into(), "".into(), "".into()).unwrap();
    let ch = store
        .create_chapter(&book.id, None, "第一章".into(), Some("正文".into()))
        .unwrap();

    // Enable sync config directly
    let mut cfg = store.load_sync_config().unwrap();
    cfg.enabled = true;
    cfg.endpoint = "https://dav.example.com/dav".into();
    cfg.remote_base_path = "paperkite".into();
    cfg.username = "u".into();
    crate::storage::atomic_write_json(&store.sync_config_path(), &cfg).unwrap();

    let manager = SyncManager::new();
    // Seed a pending plan AND a conflict file simultaneously
    let dummy_plan = crate::sync::preview::PendingSyncPlan {
        plan_id: "sp_test_1".into(),
        remote_etag: None,
        remote_rev: 1,
        manifest_missing_remotely: false,
        remote_manifest: SyncManifest {
            schema_version: SCHEMA_VERSION,
            rev: 1,
            updated_at: Utc::now(),
            files: BTreeMap::new(),
            extensions: Default::default(),
        },
        local_file_hashes: BTreeMap::new(),
        summary: crate::sync::preview::PendingSyncSummary {
            plan_id: "sp_test_1".into(),
            created_at: Utc::now(),
            remote_rev: 1,
            lightweight_mode: false,
            degraded_reason: None,
            total_remote_bytes: 10,
            add_count: 1,
            modify_count: 0,
            delete_count: 0,
            merge_count: 0,
            conflict_count: 0,
            local_upload_count: 0,
            local_delete_remote_count: 0,
            items: vec![crate::sync::preview::PendingSyncItemSummary {
                rel_path: format!("books/{}/chapters/{}.txt", book.id, ch.id),
                action: PendingSyncAction::Modify,
                kind: crate::sync::preview::PendingSyncItemKind::Chapter,
                book_id: Some(book.id.clone()),
                book_title: Some("测试书".into()),
                title: "第一章".into(),
                subtitle: None,
                added_lines: Some(1),
                deleted_lines: Some(0),
                summary_text: None,
                local_size_bytes: 6,
                remote_size_bytes: 10,
                content_cached: true,
                is_binary: false,
            }],
        },
        items_meta: BTreeMap::new(),
        cached_remote_bytes: BTreeMap::new(),
    };
    *manager.pending_plan.lock().unwrap() = Some(dummy_plan);

    let ch_cf = format!(
        "books/{}/chapters/{}.conflict.remote.20261229T000000.000Z.txt",
        book.id, ch.id
    );
    atomic_write_bytes(&dir.path().join(&ch_cf), b"conflict copy").unwrap();

    let status = manager.get_status(&store).unwrap();
    assert_eq!(status.state, "conflict");
    assert_eq!(status.conflict_count, 1);
    assert!(status.has_pending_pull);

    // M-cancel: cancel_sync_plan with mismatched plan_id keeps plan intact
    manager.cancel_sync_plan(&store, Some("sp_other"), true).unwrap();
    assert!(manager.get_pending_sync_summary().is_some());

    // Clear remote hook clears pending_plan even if subsequent config write fails
    let cloud = ReviewCloud::default();
    fs::remove_file(store.sync_config_path()).unwrap();
    fs::create_dir_all(store.sync_config_path()).unwrap(); // make disable_sync_enabled fail
    let cleared = Arc::new(Mutex::new(false));
    let cleared_flag = cleared.clone();
    let res = clear_remote_sync_data_with_hook(&store, &cloud, "paperkite", || {
        *cleared_flag.lock().unwrap() = true;
        *manager.pending_plan.lock().unwrap() = None;
    });
    assert!(res.is_err());
    assert!(*cleared.lock().unwrap());
    assert!(manager.get_pending_sync_summary().is_none());
}

#[test]
fn remove_file_pre_sync_snapshot_failure_blocks_deletion_fail_closed() {
    let (_da, _db, store_a, store_b, cloud, book_id) = setup_pair("remove_fail_closed");
    let ch = store_a
        .create_chapter(&book_id, None, "第一章".into(), Some("重要内容".into()))
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    // Device A deletes ch -> Device B will schedule RemoveFile
    store_a.move_chapter_to_trash(&book_id, &ch.id).unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    // Block snapshot directory on Device B with a file so pre-sync snapshot write fails
    let snap_dir = store_b.book_snapshots_dir(&book_id).unwrap();
    if snap_dir.exists() {
        fs::remove_dir_all(&snap_dir).unwrap();
    }
    if let Some(parent) = snap_dir.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&snap_dir, b"blocker").unwrap();

    assert!(run_incremental_sync(&store_b, &cloud, "dev_b").is_err());
    // Local chapter MUST remain intact!
    assert_eq!(
        fs::read_to_string(store_b.chapter_path(&book_id, &ch.id).unwrap()).unwrap(),
        "重要内容"
    );
}

#[test]
fn m10_backend_readable_formatters_match_frontend_contract() {
    let card = EntityCard {
        schema_version: SCHEMA_VERSION,
        id: "ent_1".into(),
        name: "林清".into(),
        icon: "user".into(),
        aliases: vec!["清儿".into()],
        highlight_enabled: true,
        color_token: "character".into(),
        summary_fields: vec![SummaryField {
            label: "境界".into(),
            value: "筑基".into(),
        }],
        detail_markdown: "性格沉稳".into(),
        tags: vec!["主角".into()],
        order: Some(0),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        extensions: Default::default(),
    };
    let ent_text = format_entity_readable(&serde_json::to_vec(&card).unwrap()).unwrap();
    assert_eq!(
        ent_text,
        "名称：林清\n图标与色标：人物 · 靛蓝\n正文高亮：开启\n别名：清儿\n标签：主角\n\n【核心属性】\n境界：筑基\n\n【详细设定】\n性格沉稳"
    );

    let note = NoteItem {
        schema_version: SCHEMA_VERSION,
        id: "nt_1".into(),
        scope: NoteScope::Book,
        book_id: Some("bk_1".into()),
        title: "".into(),
        content: "".into(),
        tags: vec![],
        order: Some(0),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        extensions: Default::default(),
    };
    let note_text = format_note_readable(&serde_json::to_vec(&note).unwrap()).unwrap();
    assert_eq!(note_text, "标题：无标题笔记\n标签：无\n\n【笔记正文】\n（暂无正文）");

    let profile = AuthorProfile {
        schema_version: SCHEMA_VERSION,
        nickname: "".into(),
        bio: "".into(),
        avatar_path: None,
        updated_at: Utc::now(),
        extensions: Default::default(),
    };
    let profile_text = format_profile_readable(&serde_json::to_vec(&profile).unwrap()).unwrap();
    assert_eq!(
        profile_text,
        "笔名：未设置\n头像文件：未设置\n\n【个人签名】\n（暂无签名）"
    );
}

#[test]
fn conflict_newer_schema_local_with_valid_remote_unlocks_escape_hatch_without_downgrade() {
    let dir = TempDirGuard::new("schema_escape");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();
    let book = store
        .create_book("测试作品".into(), "作者甲".into(), "".into())
        .unwrap();
    let ent = store
        .save_entity(
            &book.id,
            SaveEntityInput {
                id: None,
                name: "角色甲".into(),
                icon: "user".into(),
                aliases: vec![],
                highlight_enabled: true,
                color_token: "character".into(),
                summary_fields: vec![],
                detail_markdown: "初始设定".into(),
                tags: vec![],
                extensions: Extensions::new(),
            },
        )
        .unwrap();

    let ent_rel = format!("books/{}/entities/{}.json", book.id, ent.id);
    let ent_abs = store.entity_path(&book.id, &ent.id).unwrap();
    let valid_remote_bytes = fs::read(&ent_abs).unwrap();

    let mut newer_val: serde_json::Value = serde_json::from_slice(&valid_remote_bytes).unwrap();
    newer_val["schemaVersion"] = serde_json::json!(99);
    let newer_local_bytes = serde_json::to_vec_pretty(&newer_val).unwrap();
    atomic_write_bytes(&ent_abs, &newer_local_bytes).unwrap();

    let ts = Utc::now();
    let ent_cf =
        make_unique_conflict_rel_path(store.root(), &ent_rel, "remote", ts, &HashSet::new())
            .unwrap();
    atomic_write_bytes(&dir.path().join(&ent_cf), &valid_remote_bytes).unwrap();

    let mut state = store.load_sync_state().unwrap();
    state.base_manifest.files.insert(
        ent_rel.clone(),
        SyncFileEntry {
            sha256: "orig-base-sha".into(),
            updated_at: ts,
            size: 10,
            deleted: false,
            remote_key: None,
        },
    );
    state.pending_conflicts.insert(
        ent_cf.clone(),
        SyncFileEntry {
            sha256: sha256_hex(&valid_remote_bytes),
            updated_at: ts,
            size: valid_remote_bytes.len() as u64,
            deleted: false,
            remote_key: None,
        },
    );
    store.save_sync_state(&state).unwrap();

    let items = list_conflicts(&store, Some(&book.id)).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, ent_cf);
    assert!(!items[0].can_adopt_local);
    assert!(!items[0].can_adopt_remote);

    let err = resolve_conflict(&store, &ent_cf, ConflictResolutionChoice::Remote)
        .expect_err("must reject downgrading newer schemaVersion local file");
    assert!(matches!(
        err,
        PaperkiteError::UnsupportedSchemaVersion {
            found: 99,
            supported: SCHEMA_VERSION,
            ..
        }
    ));

    discard_conflict(&store, &ent_cf).unwrap();
    assert!(!dir.path().join(&ent_cf).exists());
    assert_eq!(fs::read(&ent_abs).unwrap(), newer_local_bytes);

    let state_after = store.load_sync_state().unwrap();
    assert_eq!(
        state_after
            .base_manifest
            .files
            .get(&ent_rel)
            .map(|e| e.sha256.as_str()),
        Some("orig-base-sha")
    );
    assert!(!state_after.pending_conflicts.contains_key(&ent_cf));
}

#[test]
fn linkage_reconciled_fast_path_rejects_newer_schema_and_backs_up_corrupt_local() {
    // Subcase A: local book.json with schemaVersion 99 + remote change triggers linkage ->
    // must abort with UnsupportedSchemaVersion and leave local high-version book.json untouched.
    let (_da, _db, store_a, store_b, cloud, book_id) = setup_pair("linkage_newer_schema");
    store_a
        .create_chapter(&book_id, None, "第一章".into(), Some("初版".into()))
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();
    run_incremental_sync(&store_b, &cloud, "dev_b").unwrap();

    let book_abs_b = store_b.book_dir(&book_id).unwrap().join("book.json");
    let mut book_val: serde_json::Value =
        serde_json::from_slice(&fs::read(&book_abs_b).unwrap()).unwrap();
    book_val["schemaVersion"] = serde_json::json!(99);
    let newer_book_bytes = serde_json::to_vec_pretty(&book_val).unwrap();
    atomic_write_bytes(&book_abs_b, &newer_book_bytes).unwrap();

    store_a
        .create_chapter(&book_id, None, "第二章".into(), Some("远端新增".into()))
        .unwrap();
    run_incremental_sync(&store_a, &cloud, "dev_a").unwrap();

    let err = run_incremental_sync(&store_b, &cloud, "dev_b")
        .expect_err("linkage must abort on newer schemaVersion local book.json");
    assert!(matches!(
        err,
        PaperkiteError::UnsupportedSchemaVersion {
            found: 99,
            supported: SCHEMA_VERSION,
            ..
        }
    ));
    assert_eq!(fs::read(&book_abs_b).unwrap(), newer_book_bytes);

    // Subcase B: corrupt local workspace.json + locally created book triggers linkage.reconciled_workspace
    // fast path (snapshot_before_overwrite: local_snap.is_some()) -> repairs workspace.json and writes
    // `workspace.json.corrupt.*.bak`.
    // Note: linkage.reconciled_books cannot be triggered when local book.json itself is corrupt because
    // read_local_json_checked returns None for parse errors, leaving target_book == remote_book.clone()
    // where ensure_book_entries_alive(book, remote) is always a no-op.
    let (_da2, _db2, store_a2, store_b2, cloud2, book_id2) = setup_pair("linkage_corrupt_local");
    let local_book2 = store_b2
        .create_book("本地新书".into(), "作者乙".into(), "".into())
        .unwrap();
    let ws_abs_b2 = store_b2.workspace_index_path();
    atomic_write_bytes(&ws_abs_b2, b"{corrupt").unwrap();

    store_a2
        .create_chapter(&book_id2, None, "远端章".into(), Some("远端内容".into()))
        .unwrap();
    run_incremental_sync(&store_a2, &cloud2, "dev_a").unwrap();

    run_incremental_sync(&store_b2, &cloud2, "dev_b").unwrap();
    let repaired_ws: WorkspaceIndex = read_json_file(&ws_abs_b2).unwrap();
    assert!(repaired_ws.books.iter().any(|b| b.id == book_id2));
    assert!(repaired_ws.books.iter().any(|b| b.id == local_book2.id));
    let has_ws_bak = fs::read_dir(store_b2.root())
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with("workspace.json.corrupt.") && name.ends_with(".bak")
        });
    assert!(
        has_ws_bak,
        "linkage reconciled fast path must back up corrupt local index as .corrupt.*.bak"
    );
}

#[test]
fn multi_sibling_conflicts_resolved_newest_first_preserves_high_watermark_baseline() {
    let dir = TempDirGuard::new("multi_newest_first");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();
    let book = store.create_book("测试书".into(), "".into(), "".into()).unwrap();
    let ch = store
        .create_chapter(&book.id, None, "第一章".into(), Some("本地正文".into()))
        .unwrap();
    let ch_rel = format!("books/{}/chapters/{}.txt", book.id, ch.id);

    let ts_old = Utc::now() - Duration::seconds(30);
    let ts_new = ts_old + Duration::seconds(20);
    let cf_old =
        make_unique_conflict_rel_path(store.root(), &ch_rel, "remote", ts_old, &HashSet::new())
            .unwrap();
    let mut reserved = HashSet::new();
    reserved.insert(cf_old.clone());
    let cf_new =
        make_unique_conflict_rel_path(store.root(), &ch_rel, "remote", ts_new, &reserved).unwrap();

    atomic_write_bytes(&dir.path().join(&cf_old), b"remote old").unwrap();
    atomic_write_bytes(&dir.path().join(&cf_new), b"remote new").unwrap();

    let mut state = store.load_sync_state().unwrap();
    state.base_manifest.files.insert(
        ch_rel.clone(),
        SyncFileEntry {
            sha256: "orig-base-sha".into(),
            updated_at: ts_old - Duration::seconds(10),
            size: 10,
            deleted: false,
            remote_key: None,
        },
    );
    state.pending_conflicts.insert(
        cf_old.clone(),
        SyncFileEntry {
            sha256: "old-remote-sha".into(),
            updated_at: ts_old,
            size: 10,
            deleted: false,
            remote_key: None,
        },
    );
    state.pending_conflicts.insert(
        cf_new.clone(),
        SyncFileEntry {
            sha256: "new-remote-sha".into(),
            updated_at: ts_new,
            size: 10,
            deleted: false,
            remote_key: None,
        },
    );
    store.save_sync_state(&state).unwrap();

    // Resolve newest first (default UI order): base_manifest must NOT advance yet.
    resolve_conflict(&store, &cf_new, ConflictResolutionChoice::Local).unwrap();
    let state_mid = store.load_sync_state().unwrap();
    assert_eq!(state_mid.base_manifest.files[&ch_rel].sha256, "orig-base-sha");

    // Resolve older sibling: base_manifest must keep high-watermark `new-remote-sha`.
    resolve_conflict(&store, &cf_old, ConflictResolutionChoice::Local).unwrap();
    let state_end = store.load_sync_state().unwrap();
    assert_eq!(state_end.base_manifest.files[&ch_rel].sha256, "new-remote-sha");
}

#[test]
fn resolve_conflict_remote_book_meta_syncs_workspace_total_words() {
    let dir = TempDirGuard::new("remote_book_words");
    let store = WorkspaceStore::new(dir.path().to_path_buf());
    store.ensure_initialized().unwrap();
    let book = store.create_book("测试书".into(), "".into(), "".into()).unwrap();
    let ch = store
        .create_chapter(&book.id, None, "第一章".into(), Some("短正文".into()))
        .unwrap();

    let book_rel = format!("books/{}/book.json", book.id);
    let mut remote_book = store.get_book_tree(&book.id).unwrap();
    remote_book
        .chapters
        .iter_mut()
        .find(|c| c.id == ch.id)
        .unwrap()
        .word_count = 1234;
    let remote_bytes = serde_json::to_vec_pretty(&remote_book).unwrap();

    let book_cf = make_unique_conflict_rel_path(
        store.root(),
        &book_rel,
        "remote",
        Utc::now(),
        &HashSet::new(),
    )
    .unwrap();
    atomic_write_bytes(&dir.path().join(&book_cf), &remote_bytes).unwrap();

    resolve_conflict(&store, &book_cf, ConflictResolutionChoice::Remote).unwrap();
    let ws = store.get_workspace().unwrap();
    let summary = ws.books.iter().find(|b| b.id == book.id).unwrap();
    assert_eq!(summary.total_words, 1234);
}
