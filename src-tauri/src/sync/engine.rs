use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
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
use crate::storage::{atomic_write_bytes, backup_corrupt_json_file, read_json_bytes, WorkspaceStore};
use crate::sync::conflict::make_unique_conflict_rel_path;
use crate::sync::linkage::compute_sync_linkage_plan;
pub use crate::sync::merge::{merge_book_meta, merge_daily_stats, merge_workspace_index};
use crate::sync::path_filter::{
    is_syncable_rel_path, is_valid_blob_remote_key, parse_sync_path_target,
    parse_sync_text_doc_target, walk_sync_files_with_cache, LocalFileSnapshot, SyncHashCache,
    SyncPathTarget, SyncTextDocTarget,
};
use crate::sync::SyncProvider;
use crate::util::{safe_resolve_rel_path as rel_to_abs, sha256_hex};

const MAX_MANIFEST_CAS_RETRIES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyncWriteOutcome {
    Written,
    SkippedLocalChanged,
}

enum StructuralComputeOutcome<T> {
    Merged(T, Vec<u8>, String),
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
    parse_sync_text_doc_target(rel_path).is_some_and(|t| t.is_core_index())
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

fn validate_json_bytes_for_target(
    target: &SyncTextDocTarget,
    rel_path: &str,
    bytes: &[u8],
    source_label: &str,
) -> PaperkiteResult<()> {
    match target {
        SyncTextDocTarget::WorkspaceIndex => {
            read_json_bytes::<WorkspaceIndex>(bytes).map_err(|err| match err {
                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                other => PaperkiteError::Sync(format!(
                    "{source_label} workspace.json 结构损坏，已中止同步以保护数据: {other}"
                )),
            })?;
        }
        SyncTextDocTarget::AuthorProfile => {
            read_json_bytes::<AuthorProfile>(bytes).map_err(|err| match err {
                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                other => PaperkiteError::Sync(format!(
                    "{source_label} profile.json 结构损坏，已中止同步以保护数据: {other}"
                )),
            })?;
        }
        SyncTextDocTarget::BookMeta { book_id } => {
            let book = read_json_bytes::<BookMeta>(bytes).map_err(|err| match err {
                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                other => PaperkiteError::Sync(format!(
                    "{source_label} {rel_path} 结构损坏，已中止同步以保护目录: {other}"
                )),
            })?;
            if book.id != *book_id {
                return Err(PaperkiteError::Sync(format!(
                    "{source_label} {rel_path} 作品 ID ({}) 与路径 ({book_id}) 不一致，已中止同步",
                    book.id
                )));
            }
        }
        SyncTextDocTarget::DailyStats { .. } => {
            read_json_bytes::<DailyStatsLog>(bytes).map_err(|err| match err {
                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                other => PaperkiteError::Sync(format!(
                    "{source_label} {rel_path} 结构损坏，已中止同步: {other}"
                )),
            })?;
        }
        SyncTextDocTarget::Entity { entity_id, .. } => {
            let card = read_json_bytes::<EntityCard>(bytes).map_err(|err| match err {
                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                other => PaperkiteError::Sync(format!(
                    "{source_label} {rel_path} 设定结构损坏，已中止同步: {other}"
                )),
            })?;
            if card.id != *entity_id {
                return Err(PaperkiteError::Sync(format!(
                    "{source_label} {rel_path} 设定 ID ({}) 与路径 ({entity_id}) 不一致，已中止同步",
                    card.id
                )));
            }
        }
        SyncTextDocTarget::Note { book_id, note_id } => {
            let note = read_json_bytes::<NoteItem>(bytes).map_err(|err| match err {
                PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                other => PaperkiteError::Sync(format!(
                    "{source_label} {rel_path} 笔记结构损坏，已中止同步: {other}"
                )),
            })?;
            if note.id != *note_id || note.book_id.as_deref() != Some(book_id.as_str()) {
                return Err(PaperkiteError::Sync(format!(
                    "{source_label} {rel_path} 笔记标识 ({}, book={:?}) 与路径 ({note_id}, book={book_id}) 不一致，已中止同步",
                    note.id, note.book_id
                )));
            }
        }
        SyncTextDocTarget::Chapter { .. } | SyncTextDocTarget::Outline { .. } => {}
    }
    Ok(())
}

pub(crate) fn validate_downloaded_json_if_applicable(
    rel_path: &str,
    bytes: &[u8],
) -> PaperkiteResult<()> {
    if let Some(target) = parse_sync_text_doc_target(rel_path) {
        validate_json_bytes_for_target(&target, rel_path, bytes, "远端")?;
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

/// Phase B pre-sync snapshot & schema guard (H2):
/// - Strictly creates `pre-sync` protection snapshots for valid Chapter/Outline/Entity/Note docs;
/// - Refuses to downgrade any newer `schemaVersion` JSON document (fail-closed);
/// - NEVER writes `.corrupt.*.bak` into the workspace prior to CAS success.
///
/// Returns `Ok(true)` when a snapshot was created and can be recorded in the retry dedupe set.
fn prepare_pre_sync_snapshot_phase_b(
    store: &WorkspaceStore,
    rel_path: &str,
    local_bytes: &[u8],
) -> PaperkiteResult<bool> {
    let Some(target) = parse_sync_text_doc_target(rel_path) else {
        return Ok(false);
    };
    match &target {
        SyncTextDocTarget::Chapter {
            book_id,
            chapter_id,
        } => {
            let text = std::str::from_utf8(local_bytes).map_err(|e| {
                PaperkiteError::Sync(format!(
                    "创建同步前保护快照失败：本地章节 {rel_path} 不是有效 UTF-8 ({e})"
                ))
            })?;
            store.maybe_create_snapshot_for_target(
                book_id,
                &SnapshotTarget::chapter(chapter_id),
                text,
                true,
                "pre-sync",
            )?;
            Ok(true)
        }
        SyncTextDocTarget::Outline { book_id, scope } => {
            let text = std::str::from_utf8(local_bytes).map_err(|e| {
                PaperkiteError::Sync(format!(
                    "创建同步前保护快照失败：本地大纲 {rel_path} 不是有效 UTF-8 ({e})"
                ))
            })?;
            store.maybe_create_snapshot_for_target(
                book_id,
                &SnapshotTarget::outline_from_scope(scope),
                text,
                true,
                "pre-sync",
            )?;
            Ok(true)
        }
        SyncTextDocTarget::Note { book_id, note_id } => {
            match read_json_bytes::<NoteItem>(local_bytes) {
                Ok(note) => {
                    store.maybe_create_snapshot_for_target(
                        book_id,
                        &SnapshotTarget::note(note_id),
                        &note.content,
                        true,
                        "pre-sync",
                    )?;
                    Ok(true)
                }
                Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
                Err(_) => Ok(false),
            }
        }
        SyncTextDocTarget::Entity { book_id, entity_id } => {
            match read_json_bytes::<EntityCard>(local_bytes) {
                Ok(card) => {
                    let snap_json = crate::storage::snapshot::entity_to_snapshot_json(&card)?;
                    store.maybe_create_snapshot_for_target(
                        book_id,
                        &SnapshotTarget::entity(entity_id),
                        &snap_json,
                        true,
                        "pre-sync",
                    )?;
                    Ok(true)
                }
                Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
                Err(_) => Ok(false),
            }
        }
        SyncTextDocTarget::BookMeta { .. } => {
            if let Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) =
                read_json_bytes::<BookMeta>(local_bytes)
            {
                return Err(err);
            }
            Ok(false)
        }
        SyncTextDocTarget::WorkspaceIndex => {
            if let Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) =
                read_json_bytes::<WorkspaceIndex>(local_bytes)
            {
                return Err(err);
            }
            Ok(false)
        }
        SyncTextDocTarget::AuthorProfile => {
            if let Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) =
                read_json_bytes::<AuthorProfile>(local_bytes)
            {
                return Err(err);
            }
            Ok(false)
        }
        SyncTextDocTarget::DailyStats { .. } => {
            if let Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) =
                read_json_bytes::<DailyStatsLog>(local_bytes)
            {
                return Err(err);
            }
            Ok(false)
        }
    }
}

/// Phase D corrupt-JSON backup (H2): called ONLY under lock right before overwriting or removing
/// a local file AFTER `put_manifest` CAS has succeeded.
fn backup_corrupt_local_before_phase_d_mutation(
    rel_path: &str,
    abs: &Path,
    local_bytes: &[u8],
) -> PaperkiteResult<()> {
    let Some(target) = parse_sync_text_doc_target(rel_path) else {
        return Ok(());
    };
    match &target {
        SyncTextDocTarget::Note { .. } => match read_json_bytes::<NoteItem>(local_bytes) {
            Ok(_) => Ok(()),
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
            Err(err) => {
                backup_corrupt_json_file(abs, "sync:pre-sync", &err)?;
                Ok(())
            }
        },
        SyncTextDocTarget::Entity { .. } => match read_json_bytes::<EntityCard>(local_bytes) {
            Ok(_) => Ok(()),
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
            Err(err) => {
                backup_corrupt_json_file(abs, "sync:pre-sync", &err)?;
                Ok(())
            }
        },
        SyncTextDocTarget::BookMeta { .. } => match read_json_bytes::<BookMeta>(local_bytes) {
            Ok(_) => Ok(()),
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
            Err(err) => {
                backup_corrupt_json_file(abs, "sync:pre-sync", &err)?;
                Ok(())
            }
        },
        SyncTextDocTarget::WorkspaceIndex => match read_json_bytes::<WorkspaceIndex>(local_bytes) {
            Ok(_) => Ok(()),
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
            Err(err) => {
                backup_corrupt_json_file(abs, "sync:pre-sync", &err)?;
                Ok(())
            }
        },
        SyncTextDocTarget::AuthorProfile => match read_json_bytes::<AuthorProfile>(local_bytes) {
            Ok(_) => Ok(()),
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
            Err(err) => {
                backup_corrupt_json_file(abs, "sync:pre-sync", &err)?;
                Ok(())
            }
        },
        SyncTextDocTarget::DailyStats { .. } => {
            match read_json_bytes::<DailyStatsLog>(local_bytes) {
                Ok(_) => Ok(()),
                Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
                Err(err) => {
                    backup_corrupt_json_file(abs, "sync:pre-sync", &err)?;
                    Ok(())
                }
            }
        }
        SyncTextDocTarget::Chapter { .. } | SyncTextDocTarget::Outline { .. } => Ok(()),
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
        let Some(target) = parse_sync_text_doc_target(rel_path) else {
            return;
        };
        match target {
            SyncTextDocTarget::WorkspaceIndex => {
                if let Ok(ws) = serde_json::from_slice::<WorkspaceIndex>(bytes) {
                    self.workspace_base = Some(ws);
                }
            }
            SyncTextDocTarget::BookMeta { book_id } => {
                if let Ok(book) = serde_json::from_slice::<BookMeta>(bytes) {
                    self.removed_book_bases.remove(&book_id);
                    self.book_bases.insert(book_id, book);
                }
            }
            SyncTextDocTarget::Chapter { .. }
            | SyncTextDocTarget::Outline { .. }
            | SyncTextDocTarget::Entity { .. }
            | SyncTextDocTarget::Note { .. }
            | SyncTextDocTarget::DailyStats { .. }
            | SyncTextDocTarget::AuthorProfile => {}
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
        if let Some(SyncTextDocTarget::BookMeta { book_id }) = parse_sync_text_doc_target(rel_path)
        {
            self.book_bases.remove(&book_id);
            self.removed_book_bases.insert(book_id);
        }
    }

    fn commit(self, store: &WorkspaceStore) -> PaperkiteResult<()> {
        if let Some(ws) = self.workspace_base {
            store.write_sync_workspace_base(&ws)?;
        }
        for (_, book) in self.book_bases {
            store.write_sync_book_base(&book)?;
        }
        for book_id in self.removed_book_bases {
            store.remove_sync_book_base(&book_id)?;
        }
        Ok(())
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
    if let Some(book_id) = parse_sync_path_target(rel_path).and_then(|t| t.book_id().map(str::to_string)) {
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
    backup_corrupt_before_overwrite: bool,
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
        if backup_corrupt_before_overwrite {
            if let Some(old_bytes) = current_bytes.as_deref() {
                backup_corrupt_local_before_phase_d_mutation(rel_path, abs, old_bytes)?;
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
    backup_corrupt_before_delete: bool,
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
        if backup_corrupt_before_delete {
            backup_corrupt_local_before_phase_d_mutation(rel_path, abs, &current_bytes)?;
        }
        match fs::remove_file(abs) {
            Ok(()) => Ok(SyncWriteOutcome::Written),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(SyncWriteOutcome::Written),
            Err(err) => Err(PaperkiteError::Io(err)),
        }
    })
}

fn read_bytes_for_upload(
    store: &WorkspaceStore,
    rel_path: &str,
    abs: &Path,
) -> PaperkiteResult<Option<(Vec<u8>, DateTime<Utc>)>> {
    let maybe_data = with_rel_path_lock(store, rel_path, || {
        if !abs.exists() {
            return Ok(None);
        }
        let bytes = fs::read(abs)?;
        let updated_at = fs::metadata(abs)
            .and_then(|m| m.modified())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(|_| Utc::now());
        Ok(Some((bytes, updated_at)))
    })?;
    if let Some((ref bytes, _)) = maybe_data {
        // M1: Refuse uploading corrupt local JSON files so other devices are never poisoned.
        if let Some(target) = parse_sync_text_doc_target(rel_path) {
            validate_json_bytes_for_target(&target, rel_path, bytes, "本地")?;
        }
    }
    Ok(maybe_data)
}

#[derive(Debug, Clone)]
pub(crate) struct ExpectedRemoteManifestGuard {
    pub etag: Option<String>,
    pub rev: u64,
    pub manifest_missing: bool,
    pub file_hashes: BTreeMap<String, Option<String>>,
    /// Local workspace file hashes captured when the preview plan was generated (P1-8).
    pub local_file_hashes: BTreeMap<String, String>,
}

impl ExpectedRemoteManifestGuard {
    pub(crate) fn matches_remote(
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

    pub(crate) fn matches_local(
        &self,
        local_files: &BTreeMap<String, LocalFileSnapshot>,
    ) -> bool {
        if local_files.len() != self.local_file_hashes.len() {
            return false;
        }
        for (path, expected_sha) in &self.local_file_hashes {
            if local_files.get(path).map(|s| s.sha256.as_str()) != Some(expected_sha.as_str()) {
                return false;
            }
        }
        true
    }
}

struct PendingUpload {
    rel_path: String,
    bytes: Vec<u8>,
    updated_at: DateTime<Utc>,
    stage_base_on_upload: bool,
    count_as_upload: bool,
}

enum StagedLocalOp {
    WriteFile {
        rel_path: String,
        abs: PathBuf,
        expected_local_sha: Option<String>,
        bytes: Vec<u8>,
        snapshot_before_overwrite: bool,
        base_entry: Option<SyncFileEntry>,
        stage_base_on_write: bool,
        count_as_download: bool,
    },
    RemoveFile {
        rel_path: String,
        abs: PathBuf,
        expected_local_sha: Option<String>,
        base_entry: Option<SyncFileEntry>,
        had_local: bool,
    },
    WriteConflictCopy {
        rel_path: String,
        abs: PathBuf,
        remote_bytes: Vec<u8>,
        remote_entry: SyncFileEntry,
        base_entry: Option<SyncFileEntry>,
    },
}

impl StagedLocalOp {
    fn rel_path(&self) -> &str {
        match self {
            StagedLocalOp::WriteFile { rel_path, .. }
            | StagedLocalOp::RemoveFile { rel_path, .. }
            | StagedLocalOp::WriteConflictCopy { rel_path, .. } => rel_path,
        }
    }

    fn apply_order(&self) -> u8 {
        match parse_sync_text_doc_target(self.rel_path()) {
            Some(SyncTextDocTarget::WorkspaceIndex) => 2u8,
            Some(SyncTextDocTarget::BookMeta { .. }) => 1u8,
            Some(
                SyncTextDocTarget::Chapter { .. }
                | SyncTextDocTarget::Outline { .. }
                | SyncTextDocTarget::Entity { .. }
                | SyncTextDocTarget::Note { .. }
                | SyncTextDocTarget::DailyStats { .. }
                | SyncTextDocTarget::AuthorProfile,
            )
            | None => 0u8,
        }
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
    _device_id: &str,
    mut hash_cache: Option<&mut SyncHashCache>,
    staged_remote_bytes: Option<&BTreeMap<String, Vec<u8>>>,
    expected_guard: Option<&ExpectedRemoteManifestGuard>,
) -> PaperkiteResult<SyncReport> {
    // H2: Track `(rel_path, local_sha)` across 412 CAS retries so pre-sync snapshots are never duplicated.
    let mut snapshotted: HashSet<(String, String)> = HashSet::new();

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

        if let Some(guard) = expected_guard {
            if !guard.matches_local(&local_files) {
                return Err(PaperkiteError::SyncPlanStale(
                    "本地内容在预览后发生了变化，正在重新获取最新变更清单".into(),
                ));
            }
        }

        let (remote_manifest_opt, remote_etag) = match provider.fetch_manifest()? {
            Some((m, etag)) => (Some(m), etag),
            None => (None, None),
        };
        if let Some(guard) = expected_guard {
            if !guard.matches_remote(remote_manifest_opt.as_ref(), remote_etag.as_deref()) {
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

        // Pre-fetch and validate core index JSONs before linkage computation and child decisions.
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
        for rel_path in &all_paths {
            if !is_core_index_rel_path(rel_path) {
                continue;
            }
            if prefetched_remote.contains_key(rel_path) {
                continue;
            }
            let local_snap = local_files.get(rel_path);
            let remote_entry = remote_manifest.files.get(rel_path);
            if same_as_entry(local_snap, remote_entry) {
                continue;
            }
            if let Some(re) = entry_exists(remote_entry) {
                // Only skip downloading when remote is unchanged AND local exists and changed
                // (except workspace.json / book.json which may participate in P0-1 linkage).
                let base_entry = base_manifest.files.get(rel_path);
                let local_unchanged = same_as_entry(local_snap, base_entry);
                let remote_unchanged = entries_same(remote_entry, base_entry);
                let is_structural_index =
                    parse_sync_text_doc_target(rel_path).is_some_and(|t| t.is_structural_index());
                if remote_unchanged && !local_unchanged && !is_structural_index {
                    continue;
                }
                let remote_key = resolve_download_remote_key(rel_path, re)?;
                let bytes = provider.download_file(&remote_key)?;
                verify_downloaded_sha256(rel_path, &bytes, &re.sha256)?;
                validate_downloaded_json_if_applicable(rel_path, &bytes)?;
                prefetched_remote.insert(rel_path.clone(), bytes);
            }
        }

        // Phase A-1 (P0-1): Compute index merge & child survival constraints BEFORE per-file decisions.
        let linkage = compute_sync_linkage_plan(
            store,
            &all_paths,
            &local_files,
            &base_manifest,
            &remote_manifest,
            &prefetched_remote,
        )?;

        let mut next_files: BTreeMap<String, SyncFileEntry> = remote_manifest.files.clone();
        let mut skipped_base_overrides: BTreeMap<String, Option<SyncFileEntry>> = BTreeMap::new();
        let mut pending_bases = PendingSyncBases::default();
        let mut pending_uploads: Vec<PendingUpload> = Vec::new();
        let mut staged_local_ops: Vec<StagedLocalOp> = Vec::new();

        let mut uploaded = 0usize;
        let mut deleted_remote = 0usize;
        let mut merged = 0usize;
        let mut remote_mutated = false;

        let mut ordered_paths: Vec<String> = all_paths.into_iter().collect();
        ordered_paths.sort_by_key(|p| match parse_sync_text_doc_target(p) {
            Some(SyncTextDocTarget::WorkspaceIndex) => 2u8,
            Some(SyncTextDocTarget::BookMeta { .. }) => 1u8,
            Some(
                SyncTextDocTarget::Chapter { .. }
                | SyncTextDocTarget::Outline { .. }
                | SyncTextDocTarget::Entity { .. }
                | SyncTextDocTarget::Note { .. }
                | SyncTextDocTarget::DailyStats { .. }
                | SyncTextDocTarget::AuthorProfile,
            )
            | None => 0u8,
        });

        // Phase A-2: Compute every path decision in memory (zero local disk writes before CAS commit).
        for rel_path in ordered_paths {
            let Some(path_target) = parse_sync_path_target(&rel_path) else {
                continue;
            };
            let local_snap = local_files.get(&rel_path);
            let base_entry = base_manifest.files.get(&rel_path);
            let remote_entry = remote_manifest.files.get(&rel_path);

            // Handle linkage-reconciled workspace.json or book.json overrides first.
            match &path_target {
                SyncPathTarget::TextDoc(SyncTextDocTarget::WorkspaceIndex) => {
                    if let Some(ref reconciled_ws) = linkage.reconciled_workspace {
                        let merged_bytes = serde_json::to_vec_pretty(reconciled_ws)?;
                        let merged_sha = sha256_hex(&merged_bytes);
                        let abs = rel_to_abs(store.root(), &rel_path)?;
                        if local_snap.map(|l| l.sha256.as_str()) != Some(merged_sha.as_str()) {
                            staged_local_ops.push(StagedLocalOp::WriteFile {
                                rel_path: rel_path.clone(),
                                abs,
                                expected_local_sha: local_snap.map(|l| l.sha256.clone()),
                                bytes: merged_bytes.clone(),
                                snapshot_before_overwrite: local_snap.is_some(),
                                base_entry: base_entry.cloned(),
                                stage_base_on_write: true,
                                count_as_download: false,
                            });
                        } else {
                            pending_bases.stage_workspace(reconciled_ws.clone());
                        }
                        if entry_exists(remote_entry).map(|e| e.sha256.as_str())
                            != Some(merged_sha.as_str())
                        {
                            pending_uploads.push(PendingUpload {
                                rel_path: rel_path.clone(),
                                bytes: merged_bytes,
                                updated_at: Utc::now(),
                                stage_base_on_upload: false,
                                count_as_upload: false,
                            });
                            remote_mutated = true;
                        }
                        merged += 1;
                        continue;
                    }
                }
                SyncPathTarget::TextDoc(SyncTextDocTarget::BookMeta { book_id }) => {
                    if let Some(reconciled_book) = linkage.reconciled_books.get(book_id) {
                        let merged_bytes = serde_json::to_vec_pretty(reconciled_book)?;
                        let merged_sha = sha256_hex(&merged_bytes);
                        let abs = rel_to_abs(store.root(), &rel_path)?;
                        if local_snap.map(|l| l.sha256.as_str()) != Some(merged_sha.as_str()) {
                            staged_local_ops.push(StagedLocalOp::WriteFile {
                                rel_path: rel_path.clone(),
                                abs,
                                expected_local_sha: local_snap.map(|l| l.sha256.clone()),
                                bytes: merged_bytes.clone(),
                                snapshot_before_overwrite: local_snap.is_some(),
                                base_entry: base_entry.cloned(),
                                stage_base_on_write: true,
                                count_as_download: false,
                            });
                        } else {
                            pending_bases.stage_book(reconciled_book.clone());
                        }
                        if entry_exists(remote_entry).map(|e| e.sha256.as_str())
                            != Some(merged_sha.as_str())
                        {
                            pending_uploads.push(PendingUpload {
                                rel_path: rel_path.clone(),
                                bytes: merged_bytes,
                                updated_at: Utc::now(),
                                stage_base_on_upload: false,
                                count_as_upload: false,
                            });
                            remote_mutated = true;
                        }
                        merged += 1;
                        continue;
                    }
                }
                SyncPathTarget::TextDoc(
                    SyncTextDocTarget::Chapter { .. }
                    | SyncTextDocTarget::Outline { .. }
                    | SyncTextDocTarget::Entity { .. }
                    | SyncTextDocTarget::Note { .. }
                    | SyncTextDocTarget::DailyStats { .. }
                    | SyncTextDocTarget::AuthorProfile,
                )
                | SyncPathTarget::BinaryAsset(_) => {}
            }

            // Case 0: Local and Remote are identical (same content hash or both absent).
            if same_as_entry(local_snap, remote_entry) {
                if let Some(l) = local_snap {
                    let base_stale = !same_as_entry(local_snap, base_entry);
                    match &path_target {
                        SyncPathTarget::TextDoc(SyncTextDocTarget::WorkspaceIndex) => {
                            if base_stale || store.read_sync_workspace_base().is_none() {
                                if let Ok(Some(bytes)) = with_rel_path_lock(store, &rel_path, || {
                                    read_file_if_exists(&l.abs_path)
                                }) {
                                    if sha256_hex(&bytes) == l.sha256 {
                                        pending_bases.stage_from_bytes(&rel_path, &bytes);
                                    }
                                }
                            }
                        }
                        SyncPathTarget::TextDoc(SyncTextDocTarget::BookMeta { book_id }) => {
                            if base_stale || store.read_sync_book_base(book_id).is_none() {
                                if let Ok(Some(bytes)) = with_rel_path_lock(store, &rel_path, || {
                                    read_file_if_exists(&l.abs_path)
                                }) {
                                    if sha256_hex(&bytes) == l.sha256 {
                                        pending_bases.stage_from_bytes(&rel_path, &bytes);
                                    }
                                }
                            }
                        }
                        SyncPathTarget::TextDoc(
                            SyncTextDocTarget::Chapter { .. }
                            | SyncTextDocTarget::Outline { .. }
                            | SyncTextDocTarget::Entity { .. }
                            | SyncTextDocTarget::Note { .. }
                            | SyncTextDocTarget::DailyStats { .. }
                            | SyncTextDocTarget::AuthorProfile,
                        )
                        | SyncPathTarget::BinaryAsset(_) => {}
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
                        staged_local_ops.push(StagedLocalOp::WriteFile {
                            rel_path: rel_path.clone(),
                            abs,
                            expected_local_sha: local_snap.map(|l| l.sha256.clone()),
                            bytes: bytes.clone(),
                            snapshot_before_overwrite: local_snap.is_some(),
                            base_entry: base_entry.cloned(),
                            stage_base_on_write: true,
                            count_as_download: true,
                        });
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
                    }
                    None => {
                        // P0-1 linkage check: if the owning book/volume/chapter/outline survived merge,
                        // do NOT delete the local copy; re-upload it to restore consistency.
                        if let Some(ls) = local_snap {
                            if linkage.should_reupload_from_local_instead_of_delete_local(
                                &path_target,
                            ) {
                                let Some((bytes, actual_updated_at)) =
                                    read_bytes_for_upload(store, &rel_path, &ls.abs_path)?
                                else {
                                    skipped_base_overrides
                                        .insert(rel_path.clone(), base_entry.cloned());
                                    continue;
                                };
                                pending_uploads.push(PendingUpload {
                                    rel_path: rel_path.clone(),
                                    bytes,
                                    updated_at: actual_updated_at,
                                    stage_base_on_upload: true,
                                    count_as_upload: true,
                                });
                                remote_mutated = true;
                                continue;
                            }
                        }

                        // Deleted remotely -> stage local removal after CAS commit.
                        let abs = rel_to_abs(store.root(), &rel_path)?;
                        staged_local_ops.push(StagedLocalOp::RemoveFile {
                            rel_path: rel_path.clone(),
                            abs,
                            expected_local_sha: local_snap.map(|l| l.sha256.clone()),
                            base_entry: base_entry.cloned(),
                            had_local: local_snap.is_some(),
                        });
                        if let Some(re) = remote_entry {
                            next_files.insert(rel_path.clone(), re.clone());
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
                        pending_uploads.push(PendingUpload {
                            rel_path: rel_path.clone(),
                            bytes,
                            updated_at: actual_updated_at,
                            stage_base_on_upload: true,
                            count_as_upload: true,
                        });
                        remote_mutated = true;
                    }
                    None => {
                        // P0-1 linkage check: if the owning book/volume/chapter/outline survived merge,
                        // do NOT mark remote deleted; download the remote copy back to local.
                        if let Some(re) = entry_exists(remote_entry) {
                            if linkage.should_restore_from_remote_instead_of_delete_remote(
                                &path_target,
                            ) {
                                let bytes = match prefetched_remote.remove(&rel_path) {
                                    Some(pre) => pre,
                                    None => {
                                        let remote_key =
                                            resolve_download_remote_key(&rel_path, re)?;
                                        let raw = provider.download_file(&remote_key)?;
                                        verify_downloaded_sha256(&rel_path, &raw, &re.sha256)?;
                                        validate_downloaded_json_if_applicable(&rel_path, &raw)?;
                                        raw
                                    }
                                };
                                let actual_sha = sha256_hex(&bytes);
                                let abs = rel_to_abs(store.root(), &rel_path)?;
                                staged_local_ops.push(StagedLocalOp::WriteFile {
                                    rel_path: rel_path.clone(),
                                    abs,
                                    expected_local_sha: None,
                                    bytes: bytes.clone(),
                                    snapshot_before_overwrite: false,
                                    base_entry: base_entry.cloned(),
                                    stage_base_on_write: true,
                                    count_as_download: true,
                                });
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
                                continue;
                            }
                        }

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

                    // 3A-3D: Exhaustive dispatch on strongly-typed target.
                    match &path_target {
                        // 3A. Three-way structural merge for workspace.json (compute in memory; write after CAS)
                        SyncPathTarget::TextDoc(SyncTextDocTarget::WorkspaceIndex) => {
                            let remote_ws = read_json_bytes::<WorkspaceIndex>(&remote_bytes)
                                .map_err(|err| match err {
                                    PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                    other => PaperkiteError::Sync(format!(
                                        "远端 workspace.json 结构损坏，已中止同步以保护本地数据: {other}"
                                    )),
                                })?;
                            let outcome = with_rel_path_lock(store, &rel_path, || {
                                let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)?
                                else {
                                    return Ok(StructuralComputeOutcome::SkippedLocalChanged);
                                };
                                let latest_sha = sha256_hex(&latest_local_bytes);
                                if latest_sha == remote_sha {
                                    return Ok(StructuralComputeOutcome::Converged(
                                        latest_local_bytes,
                                    ));
                                }
                                let local_ws =
                                    read_json_bytes::<WorkspaceIndex>(&latest_local_bytes)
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
                                Ok(StructuralComputeOutcome::Merged(
                                    merged_ws,
                                    merged_bytes,
                                    latest_sha,
                                ))
                            })?;
                            match outcome {
                                StructuralComputeOutcome::Merged(
                                    _,
                                    merged_bytes,
                                    expected_sha,
                                ) => {
                                    pending_uploads.push(PendingUpload {
                                        rel_path: rel_path.clone(),
                                        bytes: merged_bytes.clone(),
                                        updated_at: Utc::now(),
                                        stage_base_on_upload: false,
                                        count_as_upload: false,
                                    });
                                    staged_local_ops.push(StagedLocalOp::WriteFile {
                                        rel_path: rel_path.clone(),
                                        abs: ls.abs_path.clone(),
                                        expected_local_sha: Some(expected_sha),
                                        bytes: merged_bytes,
                                        snapshot_before_overwrite: false,
                                        base_entry: base_entry.cloned(),
                                        stage_base_on_write: true,
                                        count_as_download: false,
                                    });
                                    merged += 1;
                                    remote_mutated = true;
                                }
                                StructuralComputeOutcome::Converged(latest) => {
                                    pending_bases.stage_from_bytes(&rel_path, &latest);
                                    next_files.insert(rel_path.clone(), re.clone());
                                }
                                StructuralComputeOutcome::SkippedLocalChanged => {
                                    skipped_base_overrides
                                        .insert(rel_path.clone(), base_entry.cloned());
                                }
                            }
                            continue;
                        }
                        // 3B. Three-way structural field-level merge for books/<bookId>/book.json
                        SyncPathTarget::TextDoc(SyncTextDocTarget::BookMeta { book_id }) => {
                            let remote_book = read_json_bytes::<BookMeta>(&remote_bytes).map_err(
                                |err| match err {
                                    PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                    other => PaperkiteError::Sync(format!(
                                        "远端 {rel_path} 结构损坏，已中止同步以保护本地目录: {other}"
                                    )),
                                },
                            )?;
                            if remote_book.id != *book_id {
                                return Err(PaperkiteError::Sync(format!(
                                    "远端 {rel_path} 作品 ID ({}) 与路径 ({book_id}) 不一致，已中止同步",
                                    remote_book.id
                                )));
                            }
                            let outcome = with_rel_path_lock(store, &rel_path, || {
                                let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)?
                                else {
                                    return Ok(StructuralComputeOutcome::SkippedLocalChanged);
                                };
                                let latest_sha = sha256_hex(&latest_local_bytes);
                                if latest_sha == remote_sha {
                                    return Ok(StructuralComputeOutcome::Converged(
                                        latest_local_bytes,
                                    ));
                                }
                                let local_book = read_json_bytes::<BookMeta>(&latest_local_bytes)
                                    .map_err(|err| match err {
                                        PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                        other => PaperkiteError::Sync(format!(
                                            "本地 {rel_path} 结构损坏，已中止同步: {other}"
                                        )),
                                    })?;
                                let base_book = store.read_sync_book_base(book_id);
                                let merged_book =
                                    merge_book_meta(&local_book, base_book.as_ref(), &remote_book);
                                let merged_bytes = serde_json::to_vec_pretty(&merged_book)?;
                                Ok(StructuralComputeOutcome::Merged(
                                    merged_book,
                                    merged_bytes,
                                    latest_sha,
                                ))
                            })?;
                            match outcome {
                                StructuralComputeOutcome::Merged(
                                    _,
                                    merged_bytes,
                                    expected_sha,
                                ) => {
                                    pending_uploads.push(PendingUpload {
                                        rel_path: rel_path.clone(),
                                        bytes: merged_bytes.clone(),
                                        updated_at: Utc::now(),
                                        stage_base_on_upload: false,
                                        count_as_upload: false,
                                    });
                                    staged_local_ops.push(StagedLocalOp::WriteFile {
                                        rel_path: rel_path.clone(),
                                        abs: ls.abs_path.clone(),
                                        expected_local_sha: Some(expected_sha),
                                        bytes: merged_bytes,
                                        snapshot_before_overwrite: false,
                                        base_entry: base_entry.cloned(),
                                        stage_base_on_write: true,
                                        count_as_download: false,
                                    });
                                    merged += 1;
                                    remote_mutated = true;
                                }
                                StructuralComputeOutcome::Converged(latest) => {
                                    pending_bases.stage_from_bytes(&rel_path, &latest);
                                    next_files.insert(rel_path.clone(), re.clone());
                                }
                                StructuralComputeOutcome::SkippedLocalChanged => {
                                    skipped_base_overrides
                                        .insert(rel_path.clone(), base_entry.cloned());
                                }
                            }
                            continue;
                        }
                        // 3C. Structural merge for daily-stats.json
                        SyncPathTarget::TextDoc(SyncTextDocTarget::DailyStats { .. }) => {
                            let remote_stats = read_json_bytes::<DailyStatsLog>(&remote_bytes)
                                .map_err(|err| match err {
                                    PaperkiteError::UnsupportedSchemaVersion { .. } => err,
                                    other => PaperkiteError::Sync(format!(
                                        "远端 {rel_path} 结构损坏，已中止同步: {other}"
                                    )),
                                })?;
                            let outcome = with_rel_path_lock(store, &rel_path, || {
                                let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)?
                                else {
                                    return Ok(StructuralComputeOutcome::SkippedLocalChanged);
                                };
                                let latest_sha = sha256_hex(&latest_local_bytes);
                                if latest_sha == remote_sha {
                                    return Ok(StructuralComputeOutcome::Converged(
                                        latest_local_bytes,
                                    ));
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
                                Ok(StructuralComputeOutcome::Merged((), merged_bytes, latest_sha))
                            })?;
                            match outcome {
                                StructuralComputeOutcome::Merged(
                                    _,
                                    merged_bytes,
                                    expected_sha,
                                ) => {
                                    pending_uploads.push(PendingUpload {
                                        rel_path: rel_path.clone(),
                                        bytes: merged_bytes.clone(),
                                        updated_at: Utc::now(),
                                        stage_base_on_upload: false,
                                        count_as_upload: false,
                                    });
                                    staged_local_ops.push(StagedLocalOp::WriteFile {
                                        rel_path: rel_path.clone(),
                                        abs: ls.abs_path.clone(),
                                        expected_local_sha: Some(expected_sha),
                                        bytes: merged_bytes,
                                        snapshot_before_overwrite: false,
                                        base_entry: base_entry.cloned(),
                                        stage_base_on_write: false,
                                        count_as_download: false,
                                    });
                                    merged += 1;
                                    remote_mutated = true;
                                }
                                StructuralComputeOutcome::Converged(_) => {
                                    next_files.insert(rel_path.clone(), re.clone());
                                }
                                StructuralComputeOutcome::SkippedLocalChanged => {
                                    skipped_base_overrides
                                        .insert(rel_path.clone(), base_entry.cloned());
                                }
                            }
                            continue;
                        }
                        // 3D-1. Binary assets (cover/avatar) resolve via LWW without creating text conflict files.
                        SyncPathTarget::BinaryAsset(_) => {
                            enum BinaryOutcome {
                                Skipped,
                                Converged,
                                RemoteWins(String),
                                LocalWins(Vec<u8>, DateTime<Utc>),
                            }
                            let outcome = with_rel_path_lock(store, &rel_path, || {
                                let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)?
                                else {
                                    return Ok(BinaryOutcome::Skipped);
                                };
                                let latest_local_sha = sha256_hex(&latest_local_bytes);
                                if latest_local_sha == remote_sha {
                                    return Ok(BinaryOutcome::Converged);
                                }
                                let latest_local_updated = fs::metadata(&ls.abs_path)
                                    .and_then(|m| m.modified())
                                    .map(DateTime::<Utc>::from)
                                    .unwrap_or_else(|_| Utc::now());
                                let local_changed_mid_sync = latest_local_sha != ls.sha256;
                                let remote_is_newer =
                                    !local_changed_mid_sync && re.updated_at > ls.updated_at;
                                if remote_is_newer {
                                    Ok(BinaryOutcome::RemoteWins(latest_local_sha))
                                } else {
                                    Ok(BinaryOutcome::LocalWins(
                                        latest_local_bytes,
                                        latest_local_updated,
                                    ))
                                }
                            })?;
                            match outcome {
                                BinaryOutcome::Skipped => {
                                    skipped_base_overrides
                                        .insert(rel_path.clone(), base_entry.cloned());
                                }
                                BinaryOutcome::Converged => {
                                    next_files.insert(rel_path.clone(), re.clone());
                                }
                                BinaryOutcome::RemoteWins(expected_sha) => {
                                    staged_local_ops.push(StagedLocalOp::WriteFile {
                                        rel_path: rel_path.clone(),
                                        abs: ls.abs_path.clone(),
                                        expected_local_sha: Some(expected_sha),
                                        bytes: remote_bytes.clone(),
                                        snapshot_before_overwrite: false,
                                        base_entry: base_entry.cloned(),
                                        stage_base_on_write: false,
                                        count_as_download: true,
                                    });
                                    next_files.insert(
                                        rel_path.clone(),
                                        SyncFileEntry {
                                            sha256: remote_sha,
                                            updated_at: re.updated_at,
                                            size: remote_bytes.len() as u64,
                                            deleted: false,
                                            remote_key: re.remote_key.clone(),
                                        },
                                    );
                                }
                                BinaryOutcome::LocalWins(primary_bytes, updated_at) => {
                                    pending_uploads.push(PendingUpload {
                                        rel_path: rel_path.clone(),
                                        bytes: primary_bytes,
                                        updated_at,
                                        stage_base_on_upload: false,
                                        count_as_upload: true,
                                    });
                                    remote_mutated = true;
                                }
                            }
                            continue;
                        }
                        // 3D-2. Text content conflict (chapters, outlines, entities, notes, profile):
                        SyncPathTarget::TextDoc(
                            SyncTextDocTarget::Chapter { .. }
                            | SyncTextDocTarget::Outline { .. }
                            | SyncTextDocTarget::Entity { .. }
                            | SyncTextDocTarget::Note { .. }
                            | SyncTextDocTarget::AuthorProfile,
                        ) => {
                            validate_downloaded_json_if_applicable(&rel_path, &remote_bytes)?;
                        }
                    }

                    // Strict Conflict Freeze (P1-2):
                    // Keep local primary file untouched, leave remote manifest entry untouched
                    // (do NOT push over cloud), and stage `.conflict.remote.<ts>.*` copy after CAS commit.
                    let local_check = with_rel_path_lock(store, &rel_path, || {
                        let Some(latest_local_bytes) = read_file_if_exists(&ls.abs_path)? else {
                            return Ok(None);
                        };
                        Ok(Some(sha256_hex(&latest_local_bytes)))
                    })?;
                    match local_check {
                        None => {
                            skipped_base_overrides.insert(rel_path.clone(), base_entry.cloned());
                        }
                        Some(latest_sha) if latest_sha == remote_sha => {
                            next_files.insert(rel_path.clone(), re.clone());
                        }
                        Some(_) => {
                            // Keep cloud manifest entry intact; never mutate cloud for an unresolved conflict.
                            next_files.insert(rel_path.clone(), re.clone());
                            staged_local_ops.push(StagedLocalOp::WriteConflictCopy {
                                rel_path: rel_path.clone(),
                                abs: ls.abs_path.clone(),
                                remote_bytes,
                                remote_entry: re.clone(),
                                base_entry: base_entry.cloned(),
                            });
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
                    pending_uploads.push(PendingUpload {
                        rel_path: rel_path.clone(),
                        bytes,
                        updated_at: actual_updated_at,
                        stage_base_on_upload: true,
                        count_as_upload: true,
                    });
                    remote_mutated = true;
                }
                // Local was deleted, remote was modified -> restore remote copy after CAS commit.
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
                    staged_local_ops.push(StagedLocalOp::WriteFile {
                        rel_path: rel_path.clone(),
                        abs,
                        expected_local_sha: None,
                        bytes: bytes.clone(),
                        snapshot_before_overwrite: false,
                        base_entry: base_entry.cloned(),
                        stage_base_on_write: true,
                        count_as_download: true,
                    });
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
                }
                (None, None) => {}
            }
        }

        // Phase B (H2): Strictly pre-create `pre-sync` protection snapshots & enforce
        // newer-`schemaVersion` fail-closed guards BEFORE any remote upload or `put_manifest` commit.
        // Deduplicates by `(rel_path, expected_sha)` across 412 CAS retries and NEVER writes
        // `.corrupt.*.bak` files into the workspace prior to CAS success.
        for op in &staged_local_ops {
            match op {
                StagedLocalOp::WriteFile {
                    rel_path,
                    abs,
                    expected_local_sha: Some(expected_sha),
                    snapshot_before_overwrite: true,
                    ..
                }
                | StagedLocalOp::RemoveFile {
                    rel_path,
                    abs,
                    expected_local_sha: Some(expected_sha),
                    ..
                } => {
                    let dedupe_key = (rel_path.clone(), expected_sha.clone());
                    if snapshotted.contains(&dedupe_key) {
                        continue;
                    }
                    let created = with_rel_path_lock(store, rel_path, || {
                        if let Some(current_bytes) = read_file_if_exists(abs)? {
                            if sha256_hex(&current_bytes) == *expected_sha {
                                return prepare_pre_sync_snapshot_phase_b(
                                    store,
                                    rel_path,
                                    &current_bytes,
                                );
                            }
                        }
                        Ok(false)
                    })?;
                    if created {
                        snapshotted.insert(dedupe_key);
                    }
                }
                StagedLocalOp::WriteFile { .. }
                | StagedLocalOp::RemoveFile { .. }
                | StagedLocalOp::WriteConflictCopy { .. } => {}
            }
        }

        // Phase C: Upload immutable blobs and CAS-commit `sync-manifest.json` BEFORE mutating local disk (P0-2).
        for upload in pending_uploads {
            let actual_size = upload.bytes.len() as u64;
            let (actual_sha, blob_key) = upload_immutable_blob(provider, &upload.bytes)?;
            if upload.stage_base_on_upload {
                pending_bases.stage_from_bytes(&upload.rel_path, &upload.bytes);
            }
            next_files.insert(
                upload.rel_path,
                SyncFileEntry {
                    sha256: actual_sha,
                    updated_at: upload.updated_at,
                    size: actual_size,
                    deleted: false,
                    remote_key: Some(blob_key),
                },
            );
            if upload.count_as_upload {
                uploaded += 1;
            }
        }

        let now = Utc::now();
        let should_put_manifest =
            remote_mutated || manifest_missing_remotely || remote_manifest.rev == 0;
        let next_rev = if should_put_manifest {
            remote_manifest.rev.saturating_add(1)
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

        // Phase D: `put_manifest` succeeded (or pure pull) -> atomically apply all local writes,
        // removals, strict conflict copies, sync-bases, and `sync-state.json`.
        // Corrupt local JSON `.corrupt.*.bak` backups happen here right before mutation (H2).
        staged_local_ops.sort_by_key(|op| op.apply_order());
        let mut downloaded = 0usize;
        let mut deleted_local = 0usize;
        let mut conflicts_created = 0usize;
        let mut reserved_conflict_paths: HashSet<String> = HashSet::new();
        let mut new_pending_conflicts: BTreeMap<String, SyncFileEntry> = BTreeMap::new();

        let phase_d_res: PaperkiteResult<()> = (|| {
            for op in staged_local_ops {
                match op {
                    StagedLocalOp::WriteFile {
                        rel_path,
                        abs,
                        expected_local_sha,
                        bytes,
                        snapshot_before_overwrite,
                        base_entry,
                        stage_base_on_write,
                        count_as_download,
                    } => {
                        match write_synced_file_if_unchanged(
                            store,
                            &rel_path,
                            &abs,
                            expected_local_sha.as_deref(),
                            &bytes,
                            snapshot_before_overwrite,
                        )? {
                            SyncWriteOutcome::Written => {
                                if stage_base_on_write {
                                    pending_bases.stage_from_bytes(&rel_path, &bytes);
                                }
                                if count_as_download {
                                    downloaded += 1;
                                }
                            }
                            SyncWriteOutcome::SkippedLocalChanged => {
                                skipped_base_overrides.insert(rel_path, base_entry);
                            }
                        }
                    }
                    StagedLocalOp::RemoveFile {
                        rel_path,
                        abs,
                        expected_local_sha,
                        base_entry,
                        had_local,
                    } => {
                        match remove_synced_file_if_unchanged(
                            store,
                            &rel_path,
                            &abs,
                            expected_local_sha.as_deref(),
                            had_local,
                        )? {
                            SyncWriteOutcome::Written => {
                                if had_local {
                                    deleted_local += 1;
                                }
                                pending_bases.stage_remove_book(&rel_path);
                            }
                            SyncWriteOutcome::SkippedLocalChanged => {
                                skipped_base_overrides.insert(rel_path, base_entry);
                            }
                        }
                    }
                    StagedLocalOp::WriteConflictCopy {
                        rel_path,
                        abs,
                        remote_bytes,
                        remote_entry,
                        base_entry,
                    } => {
                        let remote_sha = sha256_hex(&remote_bytes);
                        let conflict_written = with_rel_path_lock(store, &rel_path, || {
                            let Some(latest_local_bytes) = read_file_if_exists(&abs)? else {
                                return Ok(None);
                            };
                            if sha256_hex(&latest_local_bytes) == remote_sha {
                                return Ok(Some(None));
                            }
                            let conflict_rel = make_unique_conflict_rel_path(
                                store.root(),
                                &rel_path,
                                "remote",
                                now,
                                &reserved_conflict_paths,
                            )?;
                            let conflict_abs = rel_to_abs(store.root(), &conflict_rel)?;
                            atomic_write_bytes(&conflict_abs, &remote_bytes)?;
                            Ok(Some(Some(conflict_rel)))
                        })?;

                        match conflict_written {
                            None => {
                                skipped_base_overrides.insert(rel_path, base_entry);
                            }
                            Some(None) => {
                                // Local converged to identical content as remote before disk write; no conflict needed.
                            }
                            Some(Some(conflict_rel)) => {
                                reserved_conflict_paths.insert(conflict_rel.clone());
                                new_pending_conflicts.insert(conflict_rel, remote_entry);
                                // Keep this file's baseline frozen at `base_entry` until user resolves the conflict.
                                skipped_base_overrides.insert(rel_path, base_entry);
                                conflicts_created += 1;
                            }
                        }
                    }
                }
            }
            Ok(())
        })();

        if let Err(err) = phase_d_res {
            // M3: Best-effort persist any already-written conflict mappings so remote metadata is never lost.
            if !new_pending_conflicts.is_empty() {
                for (k, v) in new_pending_conflicts {
                    local_state.pending_conflicts.insert(k, v);
                }
                if let Err(save_err) = store.save_sync_state(&local_state) {
                    crate::logging::log_backend_warn(
                        "sync:engine",
                        &format!("Phase D 中途失败后保底持久化冲突映射失败: {save_err}"),
                    );
                }
            }
            return Err(err);
        }

        pending_bases.commit(store)?;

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
        for (k, v) in new_pending_conflicts {
            local_state.pending_conflicts.insert(k, v);
        }
        if let Err(err) = store.save_sync_state(&local_state) {
            crate::logging::log_backend_warn(
                "sync:engine",
                &format!("同步基线已提交，但写回 sync-state.json 失败: {err}"),
            );
            return Err(err);
        }

        let status = if conflicts_created > 0 {
            "conflict"
        } else {
            "synced"
        };
        let message = format_sync_completion_message(
            downloaded,
            uploaded,
            deleted_local,
            deleted_remote,
            merged,
            conflicts_created,
        );

        return Ok(SyncReport {
            status: status.to_string(),
            downloaded,
            uploaded,
            deleted_local,
            deleted_remote,
            merged,
            conflicts_created,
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
