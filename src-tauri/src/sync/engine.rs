use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::BookMeta;
use crate::models::entity::EntityCard;
use crate::models::note::NoteItem;
use crate::models::stats::DailyStatsLog;
use crate::models::sync::{SyncFileEntry, SyncManifest};
use crate::models::workspace::{AuthorProfile, WorkspaceIndex};
use crate::models::SCHEMA_VERSION;
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{atomic_write_bytes, read_json_bytes, WorkspaceStore};
use crate::sync::conflict::make_conflict_rel_path;
pub use crate::sync::merge::{merge_book_meta, merge_daily_stats, merge_workspace_index};
use crate::sync::path_filter::{
    extract_book_id_from_rel_path, is_binary_asset_rel_path, is_book_meta_path,
    is_daily_stats_path, is_syncable_rel_path, is_valid_blob_remote_key, parse_book_entity_rel_path,
    parse_book_note_rel_path, parse_chapter_rel_path, parse_outline_rel_path,
    walk_sync_files_with_cache, LocalFileSnapshot, SyncHashCache,
};
use crate::sync::SyncProvider;
use crate::util::{safe_resolve_rel_path as rel_to_abs, sha256_hex};

const MAX_MANIFEST_CAS_RETRIES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyncWriteOutcome {
    Written,
    SkippedLocalChanged,
}

enum StructuralMergeOutcome<T> {
    Merged(T, Vec<u8>),
    Converged(Vec<u8>),
    SkippedLocalChanged,
}

pub(crate) const REMOTE_MANIFEST_EMPTY_GUARD_MSG: &str = "远端同步清单 (sync-manifest.json) 缺失或为空，为防止误删本地书库已中止同步；请确认网盘同步目录未被清空或切换，若确认要以本机数据重新初始化云端，请前往「WebDAV 云同步 → 同步维护与数据清理」点击「重置同步基线」后再同步";

pub(crate) fn format_sync_completion_message(
    downloaded: usize,
    uploaded: usize,
    deleted_local: usize,
    deleted_remote: usize,
    merged: usize,
    conflicts_created: usize,
) -> String {
    if conflicts_created > 0 {
        return format!("同步完成，检测到 {conflicts_created} 处冲突已保留副本");
    }
    let pulled = downloaded + deleted_local + merged;
    let pushed = uploaded + deleted_remote;
    match (pulled, pushed) {
        (0, 0) => "已是最新".to_string(),
        (p, 0) => format!("同步完成：拉取 {p}"),
        (0, u) => format!("同步完成：推送 {u}"),
        (p, u) => format!("同步完成：拉取 {p}、推送 {u}"),
    }
}

pub(crate) fn resolve_download_remote_key(
    rel_path: &str,
    entry: &SyncFileEntry,
) -> PaperkiteResult<String> {
    match entry.remote_key.as_deref() {
        Some(key) => {
            if is_valid_blob_remote_key(key) || is_syncable_rel_path(key) {
                Ok(key.to_string())
            } else {
                Err(PaperkiteError::Sync(format!(
                    "远端同步清单包含非法对象路径 ({key})，已中止同步"
                )))
            }
        }
        None => Ok(rel_path.to_string()),
    }
}

fn upload_immutable_blob(
    provider: &dyn SyncProvider,
    bytes: &[u8],
) -> PaperkiteResult<(String, String)> {
    let sha = sha256_hex(bytes);
    let blob_key = format!("blobs/{sha}");
    provider.upload_file(&blob_key, bytes)?;
    Ok((sha, blob_key))
}

pub(crate) fn is_core_index_rel_path(rel_path: &str) -> bool {
    rel_path == "workspace.json"
        || rel_path == "profile.json"
        || is_book_meta_path(rel_path).is_some()
        || is_daily_stats_path(rel_path)
}

pub(crate) fn verify_downloaded_sha256(
    rel_path: &str,
    bytes: &[u8],
    expected_sha: &str,
) -> PaperkiteResult<String> {
    let actual_sha = sha256_hex(bytes);
    if actual_sha != expected_sha {
        return Err(PaperkiteError::SyncPreconditionFailed(format!(
            "云端文件 {rel_path} 内容哈希与同步清单不一致（可能存在其他设备并发写入），已中止本轮同步以保护数据"
        )));
    }
    Ok(actual_sha)
}

pub(crate) fn validate_downloaded_json_if_applicable(
    rel_path: &str,
    bytes: &[u8],
) -> PaperkiteResult<()> {
    if rel_path == "workspace.json" {
        read_json_bytes::<WorkspaceIndex>(bytes).map_err(|err| match err {
            PaperkiteError::UnsupportedSchemaVersion { .. } => err,
            other => PaperkiteError::Sync(format!(
                "远端 workspace.json 结构损坏，已中止同步以保护本地数据: {other}"
            )),
        })?;
    } else if rel_path == "profile.json" {
        read_json_bytes::<AuthorProfile>(bytes).map_err(|err| match err {
            PaperkiteError::UnsupportedSchemaVersion { .. } => err,
            other => PaperkiteError::Sync(format!(
                "远端 profile.json 结构损坏，已中止同步以保护本地数据: {other}"
            )),
        })?;
    } else if let Some(book_id) = is_book_meta_path(rel_path) {
        let book = read_json_bytes::<BookMeta>(bytes).map_err(|err| match err {
            PaperkiteError::UnsupportedSchemaVersion { .. } => err,
            other => PaperkiteError::Sync(format!(
                "远端 {rel_path} 结构损坏，已中止同步以保护本地目录: {other}"
            )),
        })?;
        if book.id != book_id {
            return Err(PaperkiteError::Sync(format!(
                "远端 {rel_path} 作品 ID ({}) 与路径 ({book_id}) 不一致，已中止同步",
                book.id
            )));
        }
    } else if is_daily_stats_path(rel_path) {
        read_json_bytes::<DailyStatsLog>(bytes).map_err(|err| match err {
            PaperkiteError::UnsupportedSchemaVersion { .. } => err,
            other => PaperkiteError::Sync(format!(
                "远端 {rel_path} 结构损坏，已中止同步: {other}"
            )),
        })?;
    } else if let Some((_, entity_id)) = parse_book_entity_rel_path(rel_path) {
        let card = read_json_bytes::<EntityCard>(bytes).map_err(|err| match err {
            PaperkiteError::UnsupportedSchemaVersion { .. } => err,
            other => PaperkiteError::Sync(format!(
                "远端 {rel_path} 设定结构损坏，已中止同步: {other}"
            )),
        })?;
        if card.id != entity_id {
            return Err(PaperkiteError::Sync(format!(
                "远端 {rel_path} 设定 ID ({}) 与路径 ({entity_id}) 不一致，已中止同步",
                card.id
            )));
        }
    } else if let Some((book_id, note_id)) = parse_book_note_rel_path(rel_path) {
        let note = read_json_bytes::<NoteItem>(bytes).map_err(|err| match err {
            PaperkiteError::UnsupportedSchemaVersion { .. } => err,
            other => PaperkiteError::Sync(format!(
                "远端 {rel_path} 笔记结构损坏，已中止同步: {other}"
            )),
        })?;
        if note.id != note_id || note.book_id.as_deref() != Some(book_id.as_str()) {
            return Err(PaperkiteError::Sync(format!(
                "远端 {rel_path} 笔记标识 ({}, book={:?}) 与路径 ({note_id}, book={book_id}) 不一致，已中止同步",
                note.id, note.book_id
            )));
        }
    }
    Ok(())
}

pub(crate) fn read_file_if_exists(path: &Path) -> PaperkiteResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(PaperkiteError::Io(err)),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub status: String,
    pub downloaded: usize,
    pub uploaded: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    pub merged: usize,
    pub conflicts_created: usize,
    pub rev: u64,
    pub synced_at: DateTime<Utc>,
    pub message: String,
}

pub(crate) fn entry_exists(entry: Option<&SyncFileEntry>) -> Option<&SyncFileEntry> {
    entry.filter(|e| !e.deleted)
}

pub(crate) fn same_as_entry(
    local: Option<&LocalFileSnapshot>,
    entry: Option<&SyncFileEntry>,
) -> bool {
    match (local, entry_exists(entry)) {
        (None, None) => true,
        (Some(l), Some(e)) => l.sha256 == e.sha256,
        _ => false,
    }
}

pub(crate) fn entries_same(a: Option<&SyncFileEntry>, b: Option<&SyncFileEntry>) -> bool {
    match (entry_exists(a), entry_exists(b)) {
        (None, None) => true,
        (Some(ea), Some(eb)) => ea.sha256 == eb.sha256,
        _ => false,
    }
}

fn snapshot_chapter_if_applicable(store: &WorkspaceStore, rel_path: &str, local_bytes: &[u8]) {
    if let Some((book_id, chapter_id)) = parse_chapter_rel_path(rel_path) {
        if let Ok(text) = std::str::from_utf8(local_bytes) {
            let _ = store.maybe_create_snapshot_for_target(
                &book_id,
                &SnapshotTarget::chapter(&chapter_id),
                text,
                true,
                "pre-sync",
            );
        }
        return;
    }
    if let Some((book_id, scope_key)) = parse_outline_rel_path(rel_path) {
        if let Ok(text) = std::str::from_utf8(local_bytes) {
            let _ = store.maybe_create_snapshot_for_target(
                &book_id,
                &SnapshotTarget::outline(&scope_key),
                text,
                true,
                "pre-sync",
            );
        }
        return;
    }
    if let Some((book_id, note_id)) = parse_book_note_rel_path(rel_path) {
        if let Ok(note) = serde_json::from_slice::<NoteItem>(local_bytes) {
            let _ = store.maybe_create_snapshot_for_target(
                &book_id,
                &SnapshotTarget::note(&note_id),
                &note.content,
                true,
                "pre-sync",
            );
        }
        return;
    }
    if let Some((book_id, entity_id)) = parse_book_entity_rel_path(rel_path) {
        if let Ok(card) = serde_json::from_slice::<EntityCard>(local_bytes) {
            if let Ok(snap_json) = crate::storage::snapshot::entity_to_snapshot_json(&card) {
                let _ = store.maybe_create_snapshot_for_target(
                    &book_id,
                    &SnapshotTarget::entity(&entity_id),
                    &snap_json,
                    true,
                    "pre-sync",
                );
            }
        }
    }
}

#[derive(Default)]
struct PendingSyncBases {
    workspace_base: Option<WorkspaceIndex>,
    book_bases: BTreeMap<String, BookMeta>,
    removed_book_bases: BTreeSet<String>,
}

impl PendingSyncBases {
    fn stage_from_bytes(&mut self, rel_path: &str, bytes: &[u8]) {
        if rel_path == "workspace.json" {
            if let Ok(ws) = serde_json::from_slice::<WorkspaceIndex>(bytes) {
                self.workspace_base = Some(ws);
            }
            return;
        }
        if let Some(book_id) = is_book_meta_path(rel_path) {
            if let Ok(book) = serde_json::from_slice::<BookMeta>(bytes) {
                self.removed_book_bases.remove(&book_id);
                self.book_bases.insert(book_id, book);
            }
        }
    }

    fn stage_workspace(&mut self, ws: WorkspaceIndex) {
        self.workspace_base = Some(ws);
    }

    fn stage_book(&mut self, book: BookMeta) {
        self.removed_book_bases.remove(&book.id);
        self.book_bases.insert(book.id.clone(), book);
    }

    fn stage_remove_book(&mut self, rel_path: &str) {
        if let Some(book_id) = is_book_meta_path(rel_path) {
            self.book_bases.remove(&book_id);
            self.removed_book_bases.insert(book_id);
        }
    }

    fn commit(self, store: &WorkspaceStore) {
        if let Some(ws) = self.workspace_base {
            let _ = store.write_sync_workspace_base(&ws);
        }
        for (_, book) in self.book_bases {
            let _ = store.write_sync_book_base(&book);
        }
        for book_id in self.removed_book_bases {
            let _ = store.remove_sync_book_base(&book_id);
        }
    }
}

pub(crate) fn with_rel_path_lock<T, F>(
    store: &WorkspaceStore,
    rel_path: &str,
    f: F,
) -> PaperkiteResult<T>
where
    F: FnOnce() -> PaperkiteResult<T>,
{
    if let Some(book_id) = extract_book_id_from_rel_path(rel_path) {
        let book_lock = store.book_mutex(&book_id)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        return f();
    }
    let _ws_guard = store.lock_workspace();
    f()
}

/// Writes `bytes` to `abs` only if the current on-disk SHA-256 still matches `expected_local_sha`.
/// Protects live local edits that happened during long-running network downloads against TOCTOU overwrite.
pub(crate) fn write_synced_file_if_unchanged(
    store: &WorkspaceStore,
    rel_path: &str,
    abs: &Path,
    expected_local_sha: Option<&str>,
    bytes: &[u8],
    snapshot_before_overwrite: bool,
) -> PaperkiteResult<SyncWriteOutcome> {
    with_rel_path_lock(store, rel_path, || {
        let current_bytes = if abs.exists() {
            Some(fs::read(abs)?)
        } else {
            None
        };
        let current_sha = current_bytes.as_deref().map(sha256_hex);
        if current_sha.as_deref() != expected_local_sha {
            return Ok(SyncWriteOutcome::SkippedLocalChanged);
        }
        if snapshot_before_overwrite {
            if let Some(old_bytes) = current_bytes.as_deref() {
                snapshot_chapter_if_applicable(store, rel_path, old_bytes);
            }
        }
        atomic_write_bytes(abs, bytes)?;
        Ok(SyncWriteOutcome::Written)
    })
}

fn remove_synced_file_if_unchanged(
    store: &WorkspaceStore,
    rel_path: &str,
    abs: &Path,
    expected_local_sha: Option<&str>,
) -> PaperkiteResult<SyncWriteOutcome> {
    with_rel_path_lock(store, rel_path, || {
        if !abs.exists() {
            return Ok(SyncWriteOutcome::Written);
        }
        let current_bytes = fs::read(abs)?;
        let current_sha = sha256_hex(&current_bytes);
        if Some(current_sha.as_str()) != expected_local_sha {
            return Ok(SyncWriteOutcome::SkippedLocalChanged);
        }
        snapshot_chapter_if_applicable(store, rel_path, &current_bytes);
        match fs::remove_file(abs) {
            Ok(()) => Ok(SyncWriteOutcome::Written),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(SyncWriteOutcome::Written),
            Err(_) => Ok(SyncWriteOutcome::SkippedLocalChanged),
        }
    })
}

fn read_bytes_for_upload(
    store: &WorkspaceStore,
    rel_path: &str,
    abs: &Path,
) -> PaperkiteResult<Option<(Vec<u8>, DateTime<Utc>)>> {
    with_rel_path_lock(store, rel_path, || {
        if !abs.exists() {
            return Ok(None);
        }
        let bytes = fs::read(abs)?;
        let updated_at = fs::metadata(abs)
            .and_then(|m| m.modified())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(|_| Utc::now());
        Ok(Some((bytes, updated_at)))
    })
}

#[derive(Debug, Clone)]
pub(crate) struct ExpectedRemoteManifestGuard {
    pub etag: Option<String>,
    pub rev: u64,
    pub manifest_missing: bool,
    pub file_hashes: BTreeMap<String, Option<String>>,
}

impl ExpectedRemoteManifestGuard {
    pub(crate) fn matches(
        &self,
        remote_manifest_opt: Option<&SyncManifest>,
        remote_etag: Option<&str>,
    ) -> bool {
        if self.manifest_missing != remote_manifest_opt.is_none() {
            return false;
        }
        if self.etag.as_deref() != remote_etag {
            return false;
        }
        let Some(remote_manifest) = remote_manifest_opt else {
            return self.rev == 0 && self.file_hashes.is_empty();
        };
        if remote_manifest.rev != self.rev {
            return false;
        }
        if remote_manifest.files.len() != self.file_hashes.len() {
            return false;
        }
        for (path, expected_sha) in &self.file_hashes {
            let actual_sha = remote_manifest
                .files
                .get(path)
                .filter(|entry| !entry.deleted)
                .map(|entry| entry.sha256.as_str());
            if actual_sha != expected_sha.as_deref() {
                return false;
            }
        }
        true
    }
}

/// Runs one full incremental three-way sync cycle using `SyncProvider`,
/// retrying up to `MAX_MANIFEST_CAS_RETRIES` times on `412 SyncPreconditionFailed`.
pub fn run_incremental_sync(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    device_id: &str,
) -> PaperkiteResult<SyncReport> {
    run_incremental_sync_with_cache(store, provider, device_id, None)
}

pub fn run_incremental_sync_with_cache(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    device_id: &str,
    hash_cache: Option<&mut SyncHashCache>,
) -> PaperkiteResult<SyncReport> {
    run_incremental_sync_with_options(store, provider, device_id, hash_cache, None, None)
}

pub(crate) fn run_incremental_sync_with_options(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    device_id: &str,
    mut hash_cache: Option<&mut SyncHashCache>,
    staged_remote_bytes: Option<&BTreeMap<String, Vec<u8>>>,
    expected_guard: Option<&ExpectedRemoteManifestGuard>,
) -> PaperkiteResult<SyncReport> {
    let mut total_downloaded = 0usize;
    let mut total_uploaded = 0usize;
    let mut total_deleted_local = 0usize;
    let mut total_deleted_remote = 0usize;
    let mut total_merged = 0usize;
    let mut total_conflicts_created = 0usize;

    for attempt in 0..MAX_MANIFEST_CAS_RETRIES {
        let mut local_state = store.load_sync_state()?;
        let base_manifest = local_state.base_manifest.clone();

        let mut local_files: BTreeMap<String, LocalFileSnapshot> = BTreeMap::new();
        walk_sync_files_with_cache(
            store.root(),
            store.root(),
            &mut local_files,
            hash_cache.as_deref_mut(),
        )?;

        let (remote_manifest_opt, remote_etag) = match provider.fetch_manifest()? {
            Some((m, etag)) => (Some(m), etag),
            None => (None, None),
        };
        if let Some(guard) = expected_guard {
            if !guard.matches(remote_manifest_opt.as_ref(), remote_etag.as_deref()) {
                return Err(PaperkiteError::SyncPlanStale(
                    "云端内容已更新，正在重新获取最新变更清单".into(),
                ));
            }
        }
        let manifest_missing_remotely = remote_manifest_opt.is_none();
        let remote_manifest_empty = remote_manifest_opt
            .as_ref()
            .is_some_and(|m| m.files.is_empty());

        if (manifest_missing_remotely || remote_manifest_empty)
            && base_manifest.files.values().any(|entry| !entry.deleted)
        {
            return Err(PaperkiteError::Sync(
                REMOTE_MANIFEST_EMPTY_GUARD_MSG.into(),
            ));
        }

        let remote_manifest = remote_manifest_opt.unwrap_or_else(|| SyncManifest {
            schema_version: SCHEMA_VERSION,
            rev: 0,
            updated_at: DateTime::<Utc>::from_timestamp(0, 0).unwrap_or_else(Utc::now),
            files: BTreeMap::new(),
            extensions: Default::default(),
        });

        let mut all_paths: BTreeSet<String> = BTreeSet::new();
        for p in local_files.keys() {
            all_paths.insert(p.clone());
        }
        for p in base_manifest.files.keys() {
            if is_syncable_rel_path(p) {
                all_paths.insert(p.clone());
            }
        }
        for p in remote_manifest.files.keys() {
            if is_syncable_rel_path(p) {
                all_paths.insert(p.clone());
            }
        }

        let mut next_files: BTreeMap<String, SyncFileEntry> = remote_manifest.files.clone();
        // Paths skipped because local files changed during network I/O keep their previous base entry
        // in local `base_manifest` so the next sync properly merges or detects conflicts.
        let mut skipped_base_overrides: BTreeMap<String, Option<SyncFileEntry>> = BTreeMap::new();
        // Defer persisting local 3-way merge baselines until `put_manifest` commits so 412 CAS retries
        // still see the true last-synced baseline instead of uncommitted attempt data.
        let mut pending_bases = PendingSyncBases::default();
        let mut downloaded = 0usize;
        let mut uploaded = 0usize;
        let mut deleted_local = 0usize;
        let mut deleted_remote = 0usize;
        let mut merged = 0usize;
        let mut conflicts_created = 0usize;
        let mut remote_mutated = false;

        let mut ordered_paths: Vec<String> = all_paths.into_iter().collect();
        ordered_paths.sort_by_key(|p| {
            if p == "workspace.json" {
                2u8
            } else if is_book_meta_path(p).is_some() {
                1u8
            } else {
                0u8
            }
        });

        // Pre-fetch and validate core index JSONs slated for download/merge before mutating any local child files.
        let mut prefetched_remote: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        if let Some(staged) = staged_remote_bytes {
            for (rel_path, bytes) in staged {
                if let Some(re) = entry_exists(remote_manifest.files.get(rel_path)) {
                    if sha256_hex(bytes) == re.sha256 {
                        prefetched_remote.insert(rel_path.clone(), bytes.clone());
                    }
                }
            }
        }
        for rel_path in &ordered_paths {
            if !is_core_index_rel_path(rel_path) {
                continue;
            }
            if prefetched_remote.contains_key(rel_path) {
                continue;
            }
            let local_snap = local_files.get(rel_path);
            let base_entry = base_manifest.files.get(rel_path);
            let remote_entry = remote_manifest.files.get(rel_path);
            if same_as_entry(local_snap, remote_entry) {
                continue;
            }
            let local_unchanged = same_as_entry(local_snap, base_entry);
            let remote_unchanged = entries_same(remote_entry, base_entry);
            if remote_unchanged && !local_unchanged {
                continue;
            }
            if let Some(re) = entry_exists(remote_entry) {
                let remote_key = resolve_download_remote_key(rel_path, re)?;
                let bytes = provider.download_file(&remote_key)?;
                verify_downloaded_sha256(rel_path, &bytes, &re.sha256)?;
                validate_downloaded_json_if_applicable(rel_path, &bytes)?;
                prefetched_remote.insert(rel_path.clone(), bytes);
            }
        }

        for rel_path in ordered_paths {
            let local_snap = local_files.get(&rel_path);
            let base_entry = base_manifest.files.get(&rel_path);
            let remote_entry = remote_manifest.files.get(&rel_path);

            // Case 0: Local and Remote are identical (same content hash or both absent).
            if same_as_entry(local_snap, remote_entry) {
                if let Some(l) = local_snap {
                    let base_stale = !same_as_entry(local_snap, base_entry);
                    if rel_path == "workspace.json"
                        && (base_stale || store.read_sync_workspace_base().is_none())
                    {
                        if let Ok(Some(bytes)) = with_rel_path_lock(store, &rel_path, || {
                            read_file_if_exists(&l.abs_path)
                        }) {
                            if sha256_hex(&bytes) == l.sha256 {
                                pending_bases.stage_from_bytes(&rel_path, &bytes);
                            }
                        }
                    } else if let Some(book_id) = is_book_meta_path(&rel_path) {
                        if base_stale || store.read_sync_book_base(&book_id).is_none() {
                            if let Ok(Some(bytes)) = with_rel_path_lock(store, &rel_path, || {
                                read_file_if_exists(&l.abs_path)
                            }) {
                                if sha256_hex(&bytes) == l.sha256 {
                                    pending_bases.stage_from_bytes(&rel_path, &bytes);
                                }
                            }
                        }
                    }
                    next_files.insert(
                        rel_path.clone(),
                        SyncFileEntry {
                            sha256: l.sha256.clone(),
                            updated_at: remote_entry.map(|e| e.updated_at).unwrap_or(l.updated_at),
                            size: l.size,
                            deleted: false,
                            remote_key: remote_entry.and_then(|e| e.remote_key.clone()),
                        },
                    );
                }
                continue;
            }

            let local_unchanged = same_as_entry(local_snap, base_entry);
            let remote_unchanged = entries_same(remote_entry, base_entry);

            // Case 1: Only Remote changed (Base == Local != Remote).
            if local_unchanged && !remote_unchanged {
                match entry_exists(remote_entry) {
                    Some(re) => {
                        let bytes = match prefetched_remote.remove(&rel_path) {
                            Some(pre) => pre,
                            None => {
                                let remote_key = resolve_download_remote_key(&rel_path, re)?;
                                let raw = provider.download_file(&remote_key)?;
                                verify_downloaded_sha256(&rel_path, &raw, &re.sha256)?;
                                validate_downloaded_json_if_applicable(&rel_path, &raw)?;
                                raw
                            }
                        };
                        let actual_sha = sha256_hex(&bytes);
                        let abs = rel_to_abs(store.root(), &rel_path)?;
                        let expected_sha = local_snap.map(|l| l.sha256.as_str());
                        match write_synced_file_if_unchanged(
                            store,
                            &rel_path,
                            &abs,
                            expected_sha,
                            &bytes,
                            true,
                        )? {
                            SyncWriteOutcome::Written => {
                                pending_bases.stage_from_bytes(&rel_path, &bytes);
                                next_files.insert(
                                    rel_path.clone(),
                                    SyncFileEntry {
                                        sha256: actual_sha,
                                        updated_at: re.updated_at,
                                        size: bytes.len() as u64,
                                        deleted: false,
                                        remote_key: re.remote_key.clone(),
                                    },
                                );
                                downloaded += 1;
                            }
                            SyncWriteOutcome::SkippedLocalChanged => {
                                skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                            }
                        }
                    }
                    None => {
                        // Deleted remotely -> remove locally only if unchanged since scan.
                        let abs = rel_to_abs(store.root(), &rel_path)?;
                        let expected_sha = local_snap.map(|l| l.sha256.as_str());
                        match remove_synced_file_if_unchanged(store, &rel_path, &abs, expected_sha)?
                        {
                            SyncWriteOutcome::Written => {
                                if local_snap.is_some() {
                                    deleted_local += 1;
                                }
                                pending_bases.stage_remove_book(&rel_path);
                                if let Some(re) = remote_entry {
                                    next_files.insert(rel_path.clone(), re.clone());
                                }
                            }
                            SyncWriteOutcome::SkippedLocalChanged => {
                                skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                            }
                        }
                    }
                }
                continue;
            }

            // Case 2: Only Local changed (Base == Remote != Local).
            if remote_unchanged && !local_unchanged {
                match local_snap {
                    Some(ls) => {
                        let Some((bytes, actual_updated_at)) =
                            read_bytes_for_upload(store, &rel_path, &ls.abs_path)?
                        else {
                            skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                            continue;
                        };
                        let actual_size = bytes.len() as u64;
                        let (actual_sha, blob_key) = upload_immutable_blob(provider, &bytes)?;
                        pending_bases.stage_from_bytes(&rel_path, &bytes);
                        next_files.insert(
                            rel_path.clone(),
                            SyncFileEntry {
                                sha256: actual_sha,
                                updated_at: actual_updated_at,
                                size: actual_size,
                                deleted: false,
                                remote_key: Some(blob_key),
                            },
                        );
                        uploaded += 1;
                        remote_mutated = true;
                    }
                    None => {
                        // Deleted locally -> verify it still does not exist before scheduling remote deletion.
                        let abs = rel_to_abs(store.root(), &rel_path)?;
                        if abs.exists() {
                            skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                            continue;
                        }
                        pending_bases.stage_remove_book(&rel_path);
                        next_files.insert(
                            rel_path.clone(),
                            SyncFileEntry {
                                sha256: String::new(),
                                updated_at: Utc::now(),
                                size: 0,
                                deleted: true,
                                remote_key: None,
                            },
                        );
                        deleted_remote += 1;
                        remote_mutated = true;
                    }
                }
                continue;
            }

            // Case 3: Both Local and Remote changed (or first sync with same path differing).
            match (local_snap, entry_exists(remote_entry)) {
                (Some(ls), Some(re)) => {
                    let remote_bytes = match prefetched_remote.remove(&rel_path) {
                        Some(pre) => pre,
                        None => {
                            let remote_key = resolve_download_remote_key(&rel_path, re)?;
                            let raw = provider.download_file(&remote_key)?;
                            verify_downloaded_sha256(&rel_path, &raw, &re.sha256)?;
                            raw
                        }
                    };
                    let remote_sha = sha256_hex(&remote_bytes);

                    // 3A. Three-way structural merge for workspace.json (never fall through to plain-text conflict)
                    if rel_path == "workspace.json" {
                        let remote_ws = read_json_bytes::<WorkspaceIndex>(&remote_bytes).map_err(
                            |err| match err {
                                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                other => PaperkiteError::Sync(format!(
                                    "远端 workspace.json 结构损坏，已中止同步以保护本地数据: {other}"
                                )),
                            },
                        )?;
                        let outcome = with_rel_path_lock(store, &rel_path, || {
                            let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)? else {
                                return Ok(StructuralMergeOutcome::SkippedLocalChanged);
                            };
                            if sha256_hex(&latest_local_bytes) == remote_sha {
                                return Ok(StructuralMergeOutcome::Converged(latest_local_bytes));
                            }
                            let local_ws = read_json_bytes::<WorkspaceIndex>(&latest_local_bytes)
                                .map_err(|err| match err {
                                    PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                    other => PaperkiteError::Sync(format!(
                                        "本地 workspace.json 结构损坏，已中止同步: {other}"
                                    )),
                                })?;
                            let base_ws = store.read_sync_workspace_base();
                            let merged_ws =
                                merge_workspace_index(&local_ws, base_ws.as_ref(), &remote_ws);
                            let merged_bytes = serde_json::to_vec_pretty(&merged_ws)?;
                            atomic_write_bytes(&ls.abs_path, &merged_bytes)?;
                            Ok(StructuralMergeOutcome::Merged(merged_ws, merged_bytes))
                        })?;
                        match outcome {
                            StructuralMergeOutcome::Merged(merged_ws, merged_bytes) => {
                                let (merged_sha, blob_key) =
                                    upload_immutable_blob(provider, &merged_bytes)?;
                                pending_bases.stage_workspace(merged_ws);
                                next_files.insert(
                                    rel_path.clone(),
                                    SyncFileEntry {
                                        sha256: merged_sha,
                                        updated_at: Utc::now(),
                                        size: merged_bytes.len() as u64,
                                        deleted: false,
                                        remote_key: Some(blob_key),
                                    },
                                );
                                merged += 1;
                                remote_mutated = true;
                            }
                            StructuralMergeOutcome::Converged(latest) => {
                                pending_bases.stage_from_bytes(&rel_path, &latest);
                                next_files.insert(rel_path.clone(), re.clone());
                            }
                            StructuralMergeOutcome::SkippedLocalChanged => {
                                skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                            }
                        }
                        continue;
                    }

                    // 3B. Three-way structural field-level merge for books/<bookId>/book.json
                    if let Some(book_id) = is_book_meta_path(&rel_path) {
                        let remote_book = read_json_bytes::<BookMeta>(&remote_bytes).map_err(
                            |err| match err {
                                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                other => PaperkiteError::Sync(format!(
                                    "远端 {rel_path} 结构损坏，已中止同步以保护本地目录: {other}"
                                )),
                            },
                        )?;
                        if remote_book.id != book_id {
                            return Err(PaperkiteError::Sync(format!(
                                "远端 {rel_path} 作品 ID ({}) 与路径 ({book_id}) 不一致，已中止同步",
                                remote_book.id
                            )));
                        }
                        let outcome = with_rel_path_lock(store, &rel_path, || {
                            let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)? else {
                                return Ok(StructuralMergeOutcome::SkippedLocalChanged);
                            };
                            if sha256_hex(&latest_local_bytes) == remote_sha {
                                return Ok(StructuralMergeOutcome::Converged(latest_local_bytes));
                            }
                            let local_book = read_json_bytes::<BookMeta>(&latest_local_bytes)
                                .map_err(|err| match err {
                                    PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                    other => PaperkiteError::Sync(format!(
                                        "本地 {rel_path} 结构损坏，已中止同步: {other}"
                                    )),
                                })?;
                            let base_book = store.read_sync_book_base(&book_id);
                            let merged_book =
                                merge_book_meta(&local_book, base_book.as_ref(), &remote_book);
                            let merged_bytes = serde_json::to_vec_pretty(&merged_book)?;
                            atomic_write_bytes(&ls.abs_path, &merged_bytes)?;
                            Ok(StructuralMergeOutcome::Merged(merged_book, merged_bytes))
                        })?;
                        match outcome {
                            StructuralMergeOutcome::Merged(merged_book, merged_bytes) => {
                                let (merged_sha, blob_key) =
                                    upload_immutable_blob(provider, &merged_bytes)?;
                                pending_bases.stage_book(merged_book);
                                next_files.insert(
                                    rel_path.clone(),
                                    SyncFileEntry {
                                        sha256: merged_sha,
                                        updated_at: Utc::now(),
                                        size: merged_bytes.len() as u64,
                                        deleted: false,
                                        remote_key: Some(blob_key),
                                    },
                                );
                                merged += 1;
                                remote_mutated = true;
                            }
                            StructuralMergeOutcome::Converged(latest) => {
                                pending_bases.stage_from_bytes(&rel_path, &latest);
                                next_files.insert(rel_path.clone(), re.clone());
                            }
                            StructuralMergeOutcome::SkippedLocalChanged => {
                                skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                            }
                        }
                        continue;
                    }

                    // 3C. Structural merge for daily-stats.json
                    if is_daily_stats_path(&rel_path) {
                        let remote_stats = read_json_bytes::<DailyStatsLog>(&remote_bytes).map_err(
                            |err| match err {
                                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                other => PaperkiteError::Sync(format!(
                                    "远端 {rel_path} 结构损坏，已中止同步: {other}"
                                )),
                            },
                        )?;
                        let outcome = with_rel_path_lock(store, &rel_path, || {
                            let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)? else {
                                return Ok(StructuralMergeOutcome::SkippedLocalChanged);
                            };
                            if sha256_hex(&latest_local_bytes) == remote_sha {
                                return Ok(StructuralMergeOutcome::Converged(latest_local_bytes));
                            }
                            let local_stats =
                                read_json_bytes::<DailyStatsLog>(&latest_local_bytes).map_err(
                                    |err| match err {
                                        PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                        other => PaperkiteError::Sync(format!(
                                            "本地 {rel_path} 结构损坏，已中止同步: {other}"
                                        )),
                                    },
                                )?;
                            let merged_stats = merge_daily_stats(&local_stats, &remote_stats);
                            let merged_bytes = serde_json::to_vec_pretty(&merged_stats)?;
                            atomic_write_bytes(&ls.abs_path, &merged_bytes)?;
                            Ok(StructuralMergeOutcome::Merged((), merged_bytes))
                        })?;
                        match outcome {
                            StructuralMergeOutcome::Merged(_, merged_bytes) => {
                                let (merged_sha, blob_key) =
                                    upload_immutable_blob(provider, &merged_bytes)?;
                                next_files.insert(
                                    rel_path.clone(),
                                    SyncFileEntry {
                                        sha256: merged_sha,
                                        updated_at: Utc::now(),
                                        size: merged_bytes.len() as u64,
                                        deleted: false,
                                        remote_key: Some(blob_key),
                                    },
                                );
                                merged += 1;
                                remote_mutated = true;
                            }
                            StructuralMergeOutcome::Converged(_) => {
                                next_files.insert(rel_path.clone(), re.clone());
                            }
                            StructuralMergeOutcome::SkippedLocalChanged => {
                                skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                            }
                        }
                        continue;
                    }

                    // 3D. Content conflict (chapters, outlines, entities, notes, profile, binary assets):
                    // Validate JSON payload before touching primary files or creating conflict copies.
                    validate_downloaded_json_if_applicable(&rel_path, &remote_bytes)?;

                    // Binary assets (avatar/cover) resolve via LWW without creating unresolvable text conflict files.
                    // Re-read latest local content inside lock; never overwrite fresher live edits.
                    enum ConflictAction {
                        Skipped,
                        Converged(Vec<u8>),
                        BinaryRemotePrimary(Vec<u8>),
                        BinaryLocalPrimary(Vec<u8>, DateTime<Utc>),
                        ResolvedRemotePrimary(Vec<u8>),
                        ResolvedLocalPrimary(Vec<u8>, DateTime<Utc>),
                    }

                    let is_binary_asset = is_binary_asset_rel_path(&rel_path);
                    let action = with_rel_path_lock(store, &rel_path, || {
                        let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)? else {
                            return Ok(ConflictAction::Skipped);
                        };
                        let latest_local_sha = sha256_hex(&latest_local_bytes);
                        if latest_local_sha == remote_sha {
                            return Ok(ConflictAction::Converged(latest_local_bytes));
                        }

                        let latest_local_updated = fs::metadata(&ls.abs_path)
                            .and_then(|m| m.modified())
                            .map(DateTime::<Utc>::from)
                            .unwrap_or_else(|_| Utc::now());
                        // If local changed again while downloading remote, treat local as fresher so we never clobber live input.
                        let local_changed_mid_sync = latest_local_sha != ls.sha256;
                        let remote_is_newer =
                            !local_changed_mid_sync && re.updated_at > ls.updated_at;

                        if is_binary_asset {
                            if remote_is_newer {
                                atomic_write_bytes(&ls.abs_path, &remote_bytes)?;
                                return Ok(ConflictAction::BinaryRemotePrimary(
                                    remote_bytes.clone(),
                                ));
                            }
                            return Ok(ConflictAction::BinaryLocalPrimary(
                                latest_local_bytes,
                                latest_local_updated,
                            ));
                        }

                        snapshot_chapter_if_applicable(store, &rel_path, &latest_local_bytes);
                        let now = Utc::now();
                        let (conflict_bytes, conflict_tag) = if remote_is_newer {
                            (latest_local_bytes.as_slice(), device_id)
                        } else {
                            (remote_bytes.as_slice(), "remote")
                        };
                        let conflict_rel = make_conflict_rel_path(&rel_path, conflict_tag, now);
                        let conflict_abs = rel_to_abs(store.root(), &conflict_rel)?;
                        atomic_write_bytes(&conflict_abs, conflict_bytes)?;

                        if remote_is_newer {
                            atomic_write_bytes(&ls.abs_path, &remote_bytes)?;
                            Ok(ConflictAction::ResolvedRemotePrimary(remote_bytes.clone()))
                        } else {
                            Ok(ConflictAction::ResolvedLocalPrimary(
                                latest_local_bytes,
                                latest_local_updated,
                            ))
                        }
                    })?;

                    match action {
                        ConflictAction::Skipped => {
                            skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                        }
                        ConflictAction::Converged(latest_bytes) => {
                            pending_bases.stage_from_bytes(&rel_path, &latest_bytes);
                            next_files.insert(rel_path.clone(), re.clone());
                        }
                        ConflictAction::BinaryRemotePrimary(primary_bytes) => {
                            next_files.insert(
                                rel_path.clone(),
                                SyncFileEntry {
                                    sha256: sha256_hex(&primary_bytes),
                                    updated_at: re.updated_at,
                                    size: primary_bytes.len() as u64,
                                    deleted: false,
                                    remote_key: re.remote_key.clone(),
                                },
                            );
                            downloaded += 1;
                        }
                        ConflictAction::BinaryLocalPrimary(primary_bytes, updated_at) => {
                            let (primary_sha, blob_key) =
                                upload_immutable_blob(provider, &primary_bytes)?;
                            next_files.insert(
                                rel_path.clone(),
                                SyncFileEntry {
                                    sha256: primary_sha,
                                    updated_at,
                                    size: primary_bytes.len() as u64,
                                    deleted: false,
                                    remote_key: Some(blob_key),
                                },
                            );
                            uploaded += 1;
                            remote_mutated = true;
                        }
                        ConflictAction::ResolvedRemotePrimary(primary_bytes) => {
                            next_files.insert(
                                rel_path.clone(),
                                SyncFileEntry {
                                    sha256: sha256_hex(&primary_bytes),
                                    updated_at: re.updated_at,
                                    size: primary_bytes.len() as u64,
                                    deleted: false,
                                    remote_key: re.remote_key.clone(),
                                },
                            );
                            conflicts_created += 1;
                        }
                        ConflictAction::ResolvedLocalPrimary(primary_bytes, updated_at) => {
                            let (primary_sha, blob_key) =
                                upload_immutable_blob(provider, &primary_bytes)?;
                            next_files.insert(
                                rel_path.clone(),
                                SyncFileEntry {
                                    sha256: primary_sha,
                                    updated_at,
                                    size: primary_bytes.len() as u64,
                                    deleted: false,
                                    remote_key: Some(blob_key),
                                },
                            );
                            remote_mutated = true;
                            conflicts_created += 1;
                        }
                    }
                }
                // Local exists, remote was deleted -> preserve local copy and re-upload actual bytes.
                (Some(ls), None) => {
                    let Some((bytes, actual_updated_at)) =
                        read_bytes_for_upload(store, &rel_path, &ls.abs_path)?
                    else {
                        skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                        continue;
                    };
                    let actual_size = bytes.len() as u64;
                    let (actual_sha, blob_key) = upload_immutable_blob(provider, &bytes)?;
                    pending_bases.stage_from_bytes(&rel_path, &bytes);
                    next_files.insert(
                        rel_path.clone(),
                        SyncFileEntry {
                            sha256: actual_sha,
                            updated_at: actual_updated_at,
                            size: actual_size,
                            deleted: false,
                            remote_key: Some(blob_key),
                        },
                    );
                    uploaded += 1;
                    remote_mutated = true;
                }
                // Local was deleted, remote was modified -> restore remote copy only if still absent locally.
                (None, Some(re)) => {
                    let bytes = match prefetched_remote.remove(&rel_path) {
                        Some(pre) => pre,
                        None => {
                            let remote_key = resolve_download_remote_key(&rel_path, re)?;
                            let raw = provider.download_file(&remote_key)?;
                            verify_downloaded_sha256(&rel_path, &raw, &re.sha256)?;
                            validate_downloaded_json_if_applicable(&rel_path, &raw)?;
                            raw
                        }
                    };
                    let actual_sha = sha256_hex(&bytes);
                    let abs = rel_to_abs(store.root(), &rel_path)?;
                    match write_synced_file_if_unchanged(
                        store,
                        &rel_path,
                        &abs,
                        None,
                        &bytes,
                        false,
                    )? {
                        SyncWriteOutcome::Written => {
                            pending_bases.stage_from_bytes(&rel_path, &bytes);
                            next_files.insert(
                                rel_path.clone(),
                                SyncFileEntry {
                                    sha256: actual_sha,
                                    updated_at: re.updated_at,
                                    size: bytes.len() as u64,
                                    deleted: false,
                                    remote_key: re.remote_key.clone(),
                                },
                            );
                            downloaded += 1;
                        }
                        SyncWriteOutcome::SkippedLocalChanged => {
                            skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                        }
                    }
                }
                (None, None) => {}
            }
        }

        total_downloaded += downloaded;
        total_uploaded += uploaded;
        total_deleted_local += deleted_local;
        total_deleted_remote += deleted_remote;
        total_merged += merged;
        total_conflicts_created += conflicts_created;

        let now = Utc::now();
        let should_put_manifest = remote_mutated || manifest_missing_remotely || remote_manifest.rev == 0;
        let next_rev = if should_put_manifest {
            remote_manifest.rev + 1
        } else {
            remote_manifest.rev
        };

        let next_manifest = SyncManifest {
            schema_version: SCHEMA_VERSION,
            rev: next_rev,
            updated_at: now,
            files: next_files,
            extensions: remote_manifest.extensions,
        };

        let final_etag = if should_put_manifest {
            match provider.put_manifest(
                &next_manifest,
                remote_etag.as_deref(),
                manifest_missing_remotely,
            ) {
                Ok(new_etag) => new_etag,
                Err(PaperkiteError::SyncPreconditionFailed(_))
                    if attempt + 1 < MAX_MANIFEST_CAS_RETRIES =>
                {
                    continue;
                }
                Err(err) => return Err(err),
            }
        } else {
            remote_etag
        };

        pending_bases.commit(store);

        let mut next_base_manifest = next_manifest;
        for (rel_path, prev_entry) in skipped_base_overrides {
            match prev_entry {
                Some(entry) => {
                    next_base_manifest.files.insert(rel_path, entry);
                }
                None => {
                    next_base_manifest.files.remove(&rel_path);
                }
            }
        }

        local_state.base_manifest = next_base_manifest;
        local_state.last_remote_etag = final_etag;
        local_state.last_synced_at = Some(now);
        local_state.consecutive_failures = 0;
        local_state.next_retry_after = None;
        store.save_sync_state(&local_state)?;

        let status = if total_conflicts_created > 0 {
            "conflict"
        } else {
            "synced"
        };
        let message = format_sync_completion_message(
            total_downloaded,
            total_uploaded,
            total_deleted_local,
            total_deleted_remote,
            total_merged,
            total_conflicts_created,
        );

        return Ok(SyncReport {
            status: status.to_string(),
            downloaded: total_downloaded,
            uploaded: total_uploaded,
            deleted_local: total_deleted_local,
            deleted_remote: total_deleted_remote,
            merged: total_merged,
            conflicts_created: total_conflicts_created,
            rev: next_rev,
            synced_at: now,
            message,
        });
    }

    Err(PaperkiteError::SyncPreconditionFailed(
        "多端并发同步冲突重试次数已达上限，请稍后重试".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::format_sync_completion_message;

    #[test]
    fn format_sync_completion_message_covers_all_directions_and_conflicts() {
        assert_eq!(format_sync_completion_message(0, 0, 0, 0, 0, 0), "已是最新");
        assert_eq!(
            format_sync_completion_message(2, 0, 1, 0, 1, 0),
            "同步完成：拉取 4"
        );
        assert_eq!(
            format_sync_completion_message(0, 1, 0, 2, 0, 0),
            "同步完成：推送 3"
        );
        assert_eq!(
            format_sync_completion_message(2, 1, 1, 1, 1, 0),
            "同步完成：拉取 4、推送 2"
        );
        assert_eq!(
            format_sync_completion_message(0, 0, 0, 0, 2, 0),
            "同步完成：拉取 2"
        );
        assert_eq!(
            format_sync_completion_message(1, 2, 0, 0, 0, 3),
            "同步完成，检测到 3 处冲突已保留副本"
        );
    }
}
