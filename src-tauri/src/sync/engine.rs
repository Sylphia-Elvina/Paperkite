use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, BookOutlineMeta, ChapterMeta, VolumeMeta};
use crate::models::note::{NoteItem, NoteScope};
use crate::storage::snapshot::{parse_outline_scope_key, SnapshotTarget};
use crate::models::stats::{DailyStatsEntry, DailyStatsLog};
use crate::models::sync::{SyncFileEntry, SyncManifest};
use crate::models::workspace::{BookSummary, WorkspaceIndex};
use crate::models::SCHEMA_VERSION;
use crate::storage::{atomic_write_bytes, count_novel_words, WorkspaceStore};
use crate::sync::conflict::{is_conflict_filename, make_conflict_rel_path};
use crate::sync::SyncProvider;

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

#[derive(Debug, Clone)]
struct LocalFileSnapshot {
    abs_path: PathBuf,
    sha256: String,
    updated_at: DateTime<Utc>,
    size: u64,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn is_syncable_rel_path(rel_path: &str) -> bool {
    if rel_path.is_empty()
        || rel_path.starts_with(".paperkite/")
        || rel_path == ".paperkite"
        || rel_path.starts_with("trash/")
        || rel_path == "trash"
        || rel_path.ends_with(".tmp")
        || is_conflict_filename(rel_path)
    {
        return false;
    }

    if rel_path == "workspace.json" || rel_path == "profile.json" {
        return true;
    }

    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 2 && parts[0] == "assets" && is_allowed_image_filename(parts[1], "avatar.") {
        return true;
    }
    if parts.len() == 2 && parts[0] == "global-notes" && parts[1].ends_with(".json") {
        return true;
    }
    if parts.len() == 3 && parts[0] == "books" {
        if parts[2] == "book.json" || is_allowed_image_filename(parts[2], "cover.") {
            return true;
        }
    }
    if parts.len() == 4 && parts[0] == "books" {
        return match parts[2] {
            "chapters" => parts[3].ends_with(".txt"),
            "outlines" => parts[3].ends_with(".md"),
            "entities" => parts[3].ends_with(".json"),
            "notes" => parts[3].ends_with(".json"),
            "stats" => parts[3] == "daily-stats.json",
            _ => false,
        };
    }

    false
}

fn is_allowed_image_filename(name: &str, prefix: &str) -> bool {
    if !name.starts_with(prefix) {
        return false;
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp")
}

fn rel_to_abs(root: &Path, rel_path: &str) -> PaperkiteResult<PathBuf> {
    if rel_path.is_empty() || rel_path.starts_with('/') || rel_path.contains('\\') {
        return Err(PaperkiteError::InvalidInput(format!("非法同步路径: {rel_path}")));
    }
    let mut path = root.to_path_buf();
    for seg in rel_path.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PaperkiteError::InvalidInput(format!("非法同步路径片段: {rel_path}")));
        }
        path.push(seg);
    }
    Ok(path)
}

fn walk_sync_files(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, LocalFileSnapshot>,
) -> PaperkiteResult<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".paperkite" || name == "trash" || name.ends_with(".tmp") {
            continue;
        }
        if path.is_dir() {
            walk_sync_files(root, &path, out)?;
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                let rel_posix = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                if !is_syncable_rel_path(&rel_posix) {
                    continue;
                }
                let bytes = fs::read(&path)?;
                let meta = fs::metadata(&path)?;
                let updated_at = meta
                    .modified()
                    .map(DateTime::<Utc>::from)
                    .unwrap_or_else(|_| Utc::now());
                out.insert(
                    rel_posix,
                    LocalFileSnapshot {
                        abs_path: path,
                        sha256: sha256_hex(&bytes),
                        updated_at,
                        size: bytes.len() as u64,
                    },
                );
            }
        }
    }
    Ok(())
}

fn entry_exists(entry: Option<&SyncFileEntry>) -> Option<&SyncFileEntry> {
    entry.filter(|e| !e.deleted)
}

fn same_as_entry(local: Option<&LocalFileSnapshot>, entry: Option<&SyncFileEntry>) -> bool {
    match (local, entry_exists(entry)) {
        (None, None) => true,
        (Some(l), Some(e)) => l.sha256 == e.sha256,
        _ => false,
    }
}

fn entries_same(a: Option<&SyncFileEntry>, b: Option<&SyncFileEntry>) -> bool {
    match (entry_exists(a), entry_exists(b)) {
        (None, None) => true,
        (Some(ea), Some(eb)) => ea.sha256 == eb.sha256,
        _ => false,
    }
}

fn parse_chapter_rel_path(rel_path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 4 && parts[0] == "books" && parts[2] == "chapters" {
        let ch_id = parts[3].strip_suffix(".txt")?;
        return Some((parts[1].to_string(), ch_id.to_string()));
    }
    None
}

fn parse_outline_rel_path(rel_path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 4 && parts[0] == "books" && parts[2] == "outlines" {
        let scope_key = parts[3].strip_suffix(".md")?;
        if parse_outline_scope_key(scope_key).is_ok() {
            return Some((parts[1].to_string(), scope_key.to_string()));
        }
    }
    None
}

fn parse_book_note_rel_path(rel_path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 4 && parts[0] == "books" && parts[2] == "notes" {
        let note_id = parts[3].strip_suffix(".json")?;
        if crate::storage::validate_id(note_id).is_ok() {
            return Some((parts[1].to_string(), note_id.to_string()));
        }
    }
    None
}

fn is_book_meta_path(rel_path: &str) -> Option<String> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 3 && parts[0] == "books" && parts[2] == "book.json" {
        return Some(parts[1].to_string());
    }
    None
}

fn is_daily_stats_path(rel_path: &str) -> bool {
    let parts: Vec<&str> = rel_path.split('/').collect();
    parts.len() == 4 && parts[0] == "books" && parts[2] == "stats" && parts[3] == "daily-stats.json"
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
            if note.scope == NoteScope::Book {
                let _ = store.maybe_create_snapshot_for_target(
                    &book_id,
                    &SnapshotTarget::note(&note_id),
                    &note.content,
                    true,
                    "pre-sync",
                );
            }
        }
    }
}

/// Three-way structural merge for `books/<bookId>/book.json`.
/// Preserves newly added volumes/chapters from both devices and avoids silent catalog loss.
pub fn merge_book_meta(
    local: &BookMeta,
    base: Option<&BookMeta>,
    remote: &BookMeta,
) -> BookMeta {
    let remote_newer = remote.updated_at > local.updated_at;
    let mut merged = if remote_newer {
        remote.clone()
    } else {
        local.clone()
    };
    merged.created_at = local.created_at.min(remote.created_at);
    merged.updated_at = local.updated_at.max(remote.updated_at).max(Utc::now());

    // Merge volumes by ID
    let base_vols: HashMap<&str, &VolumeMeta> = base
        .map(|b| b.volumes.iter().map(|v| (v.id.as_str(), v)).collect())
        .unwrap_or_default();
    let local_vols: HashMap<&str, &VolumeMeta> =
        local.volumes.iter().map(|v| (v.id.as_str(), v)).collect();
    let remote_vols: HashMap<&str, &VolumeMeta> =
        remote.volumes.iter().map(|v| (v.id.as_str(), v)).collect();

    let mut all_vol_ids: BTreeSet<String> = BTreeSet::new();
    for v in &local.volumes {
        all_vol_ids.insert(v.id.clone());
    }
    for v in &remote.volumes {
        all_vol_ids.insert(v.id.clone());
    }

    let mut volumes: Vec<VolumeMeta> = Vec::new();
    for vid in all_vol_ids {
        let l = local_vols.get(vid.as_str()).copied();
        let r = remote_vols.get(vid.as_str()).copied();
        let b = base_vols.get(vid.as_str()).copied();
        match (l, r, b) {
            (Some(lv), Some(rv), Some(bv)) => {
                if lv == bv && rv != bv {
                    volumes.push(rv.clone());
                } else if rv == bv && lv != bv {
                    volumes.push(lv.clone());
                } else if remote_newer {
                    volumes.push(rv.clone());
                } else {
                    volumes.push(lv.clone());
                }
            }
            (Some(lv), Some(rv), None) => {
                volumes.push(if remote_newer { rv.clone() } else { lv.clone() });
            }
            (Some(lv), None, Some(bv)) => {
                // Deleted on remote; keep only if modified locally.
                if lv != bv {
                    volumes.push(lv.clone());
                }
            }
            (None, Some(rv), Some(bv)) => {
                // Deleted locally; keep only if modified remotely.
                if rv != bv {
                    volumes.push(rv.clone());
                }
            }
            (Some(lv), None, None) => volumes.push(lv.clone()),
            (None, Some(rv), None) => volumes.push(rv.clone()),
            (None, None, _) => {}
        }
    }
    volumes.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    for (idx, v) in volumes.iter_mut().enumerate() {
        v.order = idx as i32;
    }

    // Merge chapters by ID
    let base_chs: HashMap<&str, &ChapterMeta> = base
        .map(|b| b.chapters.iter().map(|c| (c.id.as_str(), c)).collect())
        .unwrap_or_default();
    let local_chs: HashMap<&str, &ChapterMeta> =
        local.chapters.iter().map(|c| (c.id.as_str(), c)).collect();
    let remote_chs: HashMap<&str, &ChapterMeta> =
        remote.chapters.iter().map(|c| (c.id.as_str(), c)).collect();

    let mut all_ch_ids: BTreeSet<String> = BTreeSet::new();
    for c in &local.chapters {
        all_ch_ids.insert(c.id.clone());
    }
    for c in &remote.chapters {
        all_ch_ids.insert(c.id.clone());
    }

    let valid_vol_ids: BTreeSet<String> = volumes.iter().map(|v| v.id.clone()).collect();
    let mut chapters: Vec<ChapterMeta> = Vec::new();
    for cid in all_ch_ids {
        let l = local_chs.get(cid.as_str()).copied();
        let r = remote_chs.get(cid.as_str()).copied();
        let b = base_chs.get(cid.as_str()).copied();
        let picked = match (l, r, b) {
            (Some(lc), Some(rc), _) => {
                let mut chosen = if rc.updated_at > lc.updated_at {
                    rc.clone()
                } else {
                    lc.clone()
                };
                chosen.has_conflict = lc.has_conflict || rc.has_conflict;
                Some(chosen)
            }
            (Some(lc), None, Some(bc)) => {
                if lc.updated_at > bc.updated_at || lc.title != bc.title {
                    Some(lc.clone())
                } else {
                    None
                }
            }
            (None, Some(rc), Some(bc)) => {
                if rc.updated_at > bc.updated_at || rc.title != bc.title {
                    Some(rc.clone())
                } else {
                    None
                }
            }
            (Some(lc), None, None) => Some(lc.clone()),
            (None, Some(rc), None) => Some(rc.clone()),
            (None, None, _) => None,
        };
        if let Some(mut ch) = picked {
            if let Some(ref vid) = ch.volume_id {
                if !valid_vol_ids.contains(vid) {
                    ch.volume_id = None;
                }
            }
            chapters.push(ch);
        }
    }

    // Normalize chapter orders within each volume group (including root volume_id = None)
    let mut grouped: BTreeMap<Option<String>, Vec<ChapterMeta>> = BTreeMap::new();
    for ch in chapters {
        grouped.entry(ch.volume_id.clone()).or_default().push(ch);
    }
    let mut normalized_chapters = Vec::new();
    for (_, mut list) in grouped {
        list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        for (idx, ch) in list.iter_mut().enumerate() {
            ch.order = idx as i32;
        }
        normalized_chapters.extend(list);
    }

    merged.volumes = volumes;
    merged.chapters = normalized_chapters;

    // Merge multi-book outlines by ID
    let mut bo_map: BTreeMap<String, BookOutlineMeta> = BTreeMap::new();
    for bo in &local.book_outlines {
        bo_map.insert(bo.id.clone(), bo.clone());
    }
    for rbo in &remote.book_outlines {
        bo_map
            .entry(rbo.id.clone())
            .and_modify(|lbo| {
                if rbo.updated_at > lbo.updated_at {
                    *lbo = rbo.clone();
                }
            })
            .or_insert_with(|| rbo.clone());
    }
    let mut book_outlines: Vec<BookOutlineMeta> = bo_map.into_values().collect();
    book_outlines.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    for (idx, bo) in book_outlines.iter_mut().enumerate() {
        bo.order = idx as i32;
    }
    merged.book_outlines = book_outlines;
    merged.entity_tag_order = if remote_newer {
        remote.entity_tag_order.clone()
    } else {
        local.entity_tag_order.clone()
    };
    merged.note_tag_order = if remote_newer {
        remote.note_tag_order.clone()
    } else {
        local.note_tag_order.clone()
    };
    merged
}

pub fn merge_workspace_index(local: &WorkspaceIndex, remote: &WorkspaceIndex) -> WorkspaceIndex {
    let mut map: BTreeMap<String, BookSummary> = BTreeMap::new();
    for b in &local.books {
        map.insert(b.id.clone(), b.clone());
    }
    for rb in &remote.books {
        map.entry(rb.id.clone())
            .and_modify(|lb| {
                if rb.updated_at > lb.updated_at {
                    *lb = rb.clone();
                }
            })
            .or_insert_with(|| rb.clone());
    }
    let mut books: Vec<BookSummary> = map.into_values().collect();
    books.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| b.updated_at.cmp(&a.updated_at)));
    WorkspaceIndex {
        schema_version: SCHEMA_VERSION,
        books,
        extensions: local.extensions.clone(),
    }
}

pub fn merge_daily_stats(local: &DailyStatsLog, remote: &DailyStatsLog) -> DailyStatsLog {
    let mut map: BTreeMap<String, DailyStatsEntry> = BTreeMap::new();
    for e in &local.entries {
        map.insert(e.date.clone(), e.clone());
    }
    for re in &remote.entries {
        map.entry(re.date.clone())
            .and_modify(|le| {
                le.net_words = le.net_words.max(re.net_words);
                le.total_words = le.total_words.max(re.total_words);
                le.active_seconds = le.active_seconds.max(re.active_seconds);
            })
            .or_insert_with(|| re.clone());
    }
    DailyStatsLog {
        schema_version: SCHEMA_VERSION,
        entries: map.into_values().collect(),
        extensions: local.extensions.clone(),
    }
}

/// Runs one full incremental three-way sync cycle using `SyncProvider`.
pub fn run_incremental_sync(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    device_id: &str,
) -> PaperkiteResult<SyncReport> {
    let mut local_state = store.load_sync_state()?;
    let base_manifest = local_state.base_manifest.clone();

    let mut local_files: BTreeMap<String, LocalFileSnapshot> = BTreeMap::new();
    walk_sync_files(store.root(), store.root(), &mut local_files)?;

    let (remote_manifest_opt, remote_etag) = match provider.fetch_manifest()? {
        Some((m, etag)) => (Some(m), etag),
        None => (None, None),
    };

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
    let mut downloaded = 0usize;
    let mut uploaded = 0usize;
    let mut deleted_local = 0usize;
    let mut deleted_remote = 0usize;
    let mut merged = 0usize;
    let mut conflicts_created = 0usize;
    let mut remote_mutated = false;

    // Track chapter conflict flags to apply onto `book.json` after all chapters finish.
    let mut conflicted_chapters: Vec<(String, String, usize)> = Vec::new();

    // Process regular files first, then `book.json` and `workspace.json` so chapter conflict flags stick cleanly.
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

    for rel_path in ordered_paths {
        let local_snap = local_files.get(&rel_path);
        let base_entry = base_manifest.files.get(&rel_path);
        let remote_entry = remote_manifest.files.get(&rel_path);

        // Case 0: Local and Remote are identical (same content hash or both absent).
        if same_as_entry(local_snap, remote_entry) {
            if let Some(l) = local_snap {
                next_files.insert(
                    rel_path.clone(),
                    SyncFileEntry {
                        sha256: l.sha256.clone(),
                        updated_at: remote_entry.map(|e| e.updated_at).unwrap_or(l.updated_at),
                        size: l.size,
                        deleted: false,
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
                    let bytes = provider.download_file(&rel_path)?;
                    let abs = rel_to_abs(store.root(), &rel_path)?;
                    if abs.exists() {
                        if let Ok(old_bytes) = fs::read(&abs) {
                            snapshot_chapter_if_applicable(store, &rel_path, &old_bytes);
                        }
                    }
                    atomic_write_bytes(&abs, &bytes)?;
                    next_files.insert(
                        rel_path.clone(),
                        SyncFileEntry {
                            sha256: sha256_hex(&bytes),
                            updated_at: re.updated_at,
                            size: bytes.len() as u64,
                            deleted: false,
                        },
                    );
                    downloaded += 1;
                }
                None => {
                    // Deleted remotely -> remove locally (snapshot chapter first if exists).
                    let abs = rel_to_abs(store.root(), &rel_path)?;
                    if abs.exists() {
                        if let Ok(old_bytes) = fs::read(&abs) {
                            snapshot_chapter_if_applicable(store, &rel_path, &old_bytes);
                        }
                        let _ = fs::remove_file(&abs);
                        deleted_local += 1;
                    }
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
                    let bytes = fs::read(&ls.abs_path)?;
                    provider.upload_file(&rel_path, &bytes)?;
                    next_files.insert(
                        rel_path.clone(),
                        SyncFileEntry {
                            sha256: ls.sha256.clone(),
                            updated_at: ls.updated_at,
                            size: ls.size,
                            deleted: false,
                        },
                    );
                    uploaded += 1;
                    remote_mutated = true;
                }
                None => {
                    // Deleted locally -> delete remotely and record tombstone.
                    provider.delete_file(&rel_path)?;
                    next_files.insert(
                        rel_path.clone(),
                        SyncFileEntry {
                            sha256: String::new(),
                            updated_at: Utc::now(),
                            size: 0,
                            deleted: true,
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
                let local_bytes = fs::read(&ls.abs_path)?;
                let remote_bytes = provider.download_file(&rel_path)?;

                // Fast check if actual bytes turned out equal.
                if sha256_hex(&remote_bytes) == ls.sha256 {
                    next_files.insert(rel_path.clone(), re.clone());
                    continue;
                }

                // 3A. Structural merge for workspace.json
                if rel_path == "workspace.json" {
                    if let (Ok(local_ws), Ok(remote_ws)) = (
                        serde_json::from_slice::<WorkspaceIndex>(&local_bytes),
                        serde_json::from_slice::<WorkspaceIndex>(&remote_bytes),
                    ) {
                        let merged_ws = merge_workspace_index(&local_ws, &remote_ws);
                        let merged_bytes = serde_json::to_vec_pretty(&merged_ws)?;
                        atomic_write_bytes(&ls.abs_path, &merged_bytes)?;
                        provider.upload_file(&rel_path, &merged_bytes)?;
                        next_files.insert(
                            rel_path.clone(),
                            SyncFileEntry {
                                sha256: sha256_hex(&merged_bytes),
                                updated_at: Utc::now(),
                                size: merged_bytes.len() as u64,
                                deleted: false,
                            },
                        );
                        merged += 1;
                        remote_mutated = true;
                        continue;
                    }
                }

                // 3B. Structural field-level merge for books/<bookId>/book.json
                if is_book_meta_path(&rel_path).is_some() {
                    if let (Ok(local_book), Ok(remote_book)) = (
                        serde_json::from_slice::<BookMeta>(&local_bytes),
                        serde_json::from_slice::<BookMeta>(&remote_bytes),
                    ) {
                        let merged_book = merge_book_meta(&local_book, None, &remote_book);
                        let merged_bytes = serde_json::to_vec_pretty(&merged_book)?;
                        atomic_write_bytes(&ls.abs_path, &merged_bytes)?;
                        provider.upload_file(&rel_path, &merged_bytes)?;
                        next_files.insert(
                            rel_path.clone(),
                            SyncFileEntry {
                                sha256: sha256_hex(&merged_bytes),
                                updated_at: Utc::now(),
                                size: merged_bytes.len() as u64,
                                deleted: false,
                            },
                        );
                        merged += 1;
                        remote_mutated = true;
                        continue;
                    }
                }

                // 3C. Structural merge for daily-stats.json
                if is_daily_stats_path(&rel_path) {
                    if let (Ok(local_stats), Ok(remote_stats)) = (
                        serde_json::from_slice::<DailyStatsLog>(&local_bytes),
                        serde_json::from_slice::<DailyStatsLog>(&remote_bytes),
                    ) {
                        let merged_stats = merge_daily_stats(&local_stats, &remote_stats);
                        let merged_bytes = serde_json::to_vec_pretty(&merged_stats)?;
                        atomic_write_bytes(&ls.abs_path, &merged_bytes)?;
                        provider.upload_file(&rel_path, &merged_bytes)?;
                        next_files.insert(
                            rel_path.clone(),
                            SyncFileEntry {
                                sha256: sha256_hex(&merged_bytes),
                                updated_at: Utc::now(),
                                size: merged_bytes.len() as u64,
                                deleted: false,
                            },
                        );
                        merged += 1;
                        remote_mutated = true;
                        continue;
                    }
                }

                // 3D. Content conflict (chapters, outlines, entities, notes):
                // Never silently overwrite! Keep newer version as primary and write the other as `.conflict.<tag>.<ts>.<ext>`.
                snapshot_chapter_if_applicable(store, &rel_path, &local_bytes);
                let now = Utc::now();
                let remote_is_newer = re.updated_at > ls.updated_at;

                let (primary_bytes, conflict_bytes, conflict_tag) = if remote_is_newer {
                    (remote_bytes.clone(), local_bytes.clone(), device_id.to_string())
                } else {
                    (local_bytes.clone(), remote_bytes.clone(), "remote".to_string())
                };

                let conflict_rel = make_conflict_rel_path(&rel_path, &conflict_tag, now);
                let conflict_abs = rel_to_abs(store.root(), &conflict_rel)?;
                atomic_write_bytes(&conflict_abs, &conflict_bytes)?;

                if remote_is_newer {
                    atomic_write_bytes(&ls.abs_path, &primary_bytes)?;
                    next_files.insert(
                        rel_path.clone(),
                        SyncFileEntry {
                            sha256: sha256_hex(&primary_bytes),
                            updated_at: re.updated_at,
                            size: primary_bytes.len() as u64,
                            deleted: false,
                        },
                    );
                } else {
                    // Local is newer -> keep local as primary and push it to remote.
                    provider.upload_file(&rel_path, &primary_bytes)?;
                    next_files.insert(
                        rel_path.clone(),
                        SyncFileEntry {
                            sha256: sha256_hex(&primary_bytes),
                            updated_at: ls.updated_at,
                            size: primary_bytes.len() as u64,
                            deleted: false,
                        },
                    );
                    remote_mutated = true;
                }

                if let Some((bid, cid)) = parse_chapter_rel_path(&rel_path) {
                    let wc = std::str::from_utf8(&primary_bytes)
                        .map(count_novel_words)
                        .unwrap_or(0);
                    conflicted_chapters.push((bid, cid, wc));
                }
                conflicts_created += 1;
            }
            // Local exists, remote was deleted -> preserve local copy (never silently delete user work) and re-upload.
            (Some(ls), None) => {
                let bytes = fs::read(&ls.abs_path)?;
                provider.upload_file(&rel_path, &bytes)?;
                next_files.insert(
                    rel_path.clone(),
                    SyncFileEntry {
                        sha256: ls.sha256.clone(),
                        updated_at: ls.updated_at,
                        size: ls.size,
                        deleted: false,
                    },
                );
                uploaded += 1;
                remote_mutated = true;
            }
            // Local was deleted, remote was modified -> restore remote copy locally so no remote edits are lost.
            (None, Some(re)) => {
                let bytes = provider.download_file(&rel_path)?;
                let abs = rel_to_abs(store.root(), &rel_path)?;
                atomic_write_bytes(&abs, &bytes)?;
                next_files.insert(
                    rel_path.clone(),
                    SyncFileEntry {
                        sha256: sha256_hex(&bytes),
                        updated_at: re.updated_at,
                        size: bytes.len() as u64,
                        deleted: false,
                    },
                );
                downloaded += 1;
            }
            (None, None) => {}
        }
    }

    // Apply `has_conflict = true` onto affected book.json files and sync those metadata updates too.
    if !conflicted_chapters.is_empty() {
        let mut by_book: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
        for (bid, cid, wc) in conflicted_chapters {
            by_book.entry(bid).or_default().push((cid, wc));
        }
        for (bid, ch_updates) in by_book {
            if let Ok(mut book) = store.get_book_tree(&bid) {
                let mut changed = false;
                for (cid, wc) in ch_updates {
                    if let Some(ch) = book.chapters.iter_mut().find(|c| c.id == cid) {
                        ch.has_conflict = true;
                        ch.word_count = wc;
                        changed = true;
                    }
                }
                if changed {
                    book.updated_at = Utc::now();
                    store.save_book_tree(&book)?;
                    let rel = format!("books/{bid}/book.json");
                    let abs = rel_to_abs(store.root(), &rel)?;
                    let bytes = fs::read(&abs)?;
                    provider.upload_file(&rel, &bytes)?;
                    next_files.insert(
                        rel,
                        SyncFileEntry {
                            sha256: sha256_hex(&bytes),
                            updated_at: book.updated_at,
                            size: bytes.len() as u64,
                            deleted: false,
                        },
                    );
                    remote_mutated = true;
                }
            }
        }
    }

    let now = Utc::now();
    let next_rev = if remote_mutated || remote_manifest.rev == 0 {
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

    if remote_mutated || remote_manifest.rev == 0 {
        provider.put_manifest(&next_manifest)?;
    }

    local_state.base_manifest = next_manifest;
    local_state.last_remote_etag = remote_etag;
    local_state.last_synced_at = Some(now);
    local_state.consecutive_failures = 0;
    local_state.next_retry_after = None;
    store.save_sync_state(&local_state)?;

    let status = if conflicts_created > 0 {
        "conflict"
    } else {
        "synced"
    };
    let message = if conflicts_created > 0 {
        format!("同步完成，检测到 {conflicts_created} 处冲突已保留副本")
    } else if downloaded == 0 && uploaded == 0 && merged == 0 && deleted_local == 0 && deleted_remote == 0 {
        "已是最新".to_string()
    } else {
        format!("同步完成：拉取 {downloaded}、推送 {uploaded}、合并 {merged}")
    };

    Ok(SyncReport {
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
    })
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use super::*;
    use crate::models::book::ChapterFormat;
    use crate::models::workspace::BookStatus;

    fn sample_volume(id: &str, title: &str, order: i32) -> VolumeMeta {
        VolumeMeta {
            id: id.into(),
            title: title.into(),
            order,
            collapsed: false,
        }
    }

    fn sample_chapter(
        id: &str,
        volume_id: Option<&str>,
        title: &str,
        order: i32,
        updated_at: DateTime<Utc>,
        has_conflict: bool,
    ) -> ChapterMeta {
        ChapterMeta {
            id: id.into(),
            volume_id: volume_id.map(str::to_string),
            title: title.into(),
            order,
            format: ChapterFormat::Plain,
            word_count: 100,
            updated_at,
            has_conflict,
        }
    }

    fn sample_book(
        volumes: Vec<VolumeMeta>,
        chapters: Vec<ChapterMeta>,
        updated_at: DateTime<Utc>,
    ) -> BookMeta {
        BookMeta {
            schema_version: SCHEMA_VERSION,
            id: "bk_1".into(),
            title: "测试书".into(),
            author: "".into(),
            summary: "".into(),
            status: BookStatus::Ongoing,
            created_at: updated_at - Duration::hours(1),
            updated_at,
            volumes,
            chapters,
            book_outlines: Vec::new(),
            entity_tag_order: Vec::new(),
            note_tag_order: Vec::new(),
            extensions: Default::default(),
        }
    }

    #[test]
    fn sync_path_filter_and_rel_to_abs_enforce_whitelist_and_safety() {
        assert!(is_syncable_rel_path("workspace.json"));
        assert!(is_syncable_rel_path("profile.json"));
        assert!(is_syncable_rel_path("assets/avatar.png"));
        assert!(is_syncable_rel_path("books/bk_1/book.json"));
        assert!(is_syncable_rel_path("books/bk_1/cover.webp"));
        assert!(is_syncable_rel_path("books/bk_1/chapters/ch_1.txt"));
        assert!(is_syncable_rel_path("books/bk_1/outlines/book_bo_01.md"));
        assert!(is_syncable_rel_path("books/bk_1/entities/ent_1.json"));
        assert!(is_syncable_rel_path("books/bk_1/notes/nt_1.json"));
        assert!(is_syncable_rel_path("books/bk_1/stats/daily-stats.json"));

        assert!(!is_syncable_rel_path(".paperkite/sync-config.json"));
        assert!(!is_syncable_rel_path("trash/tr_1/meta.json"));
        assert!(!is_syncable_rel_path("books/bk_1/chapters/ch_1.txt.tmp"));
        assert!(!is_syncable_rel_path(
            "books/bk_1/chapters/ch_1.conflict.dev1.20261221.txt"
        ));
        assert!(!is_syncable_rel_path("assets/avatar.exe"));

        let root = Path::new("tmp_root");
        assert!(rel_to_abs(root, "books/bk_1/book.json").is_ok());
        assert!(rel_to_abs(root, "../escape.txt").is_err());
        assert!(rel_to_abs(root, "/abs.txt").is_err());
        assert!(rel_to_abs(root, "books\\bk_1\\book.json").is_err());
    }

    #[test]
    fn merge_book_meta_preserves_concurrent_additions_and_orphans_deleted_volume_chapters() {
        let t0 = Utc::now() - Duration::minutes(10);
        let t1 = t0 + Duration::minutes(5);
        let t2 = t0 + Duration::minutes(8);

        let base = sample_book(
            vec![sample_volume("v1", "第一卷", 0), sample_volume("v2", "第二卷", 1)],
            vec![
                sample_chapter("c1", Some("v1"), "第一章", 0, t0, false),
                sample_chapter("c2", Some("v2"), "第二章", 0, t0, false),
                sample_chapter("c3", Some("v1"), "第三章", 1, t0, false),
            ],
            t0,
        );

        // Local deletes v2 (unmodified remotely), edits c2's title, adds c_local, keeps c3 unmodified.
        let local = sample_book(
            vec![sample_volume("v1", "第一卷", 0)],
            vec![
                sample_chapter("c1", Some("v1"), "第一章", 0, t0, true),
                sample_chapter("c2", Some("v2"), "第二章 改", 0, t1, false),
                sample_chapter("c3", Some("v1"), "第三章", 1, t0, false),
                sample_chapter("c_local", Some("v1"), "本地新章", 2, t1, false),
            ],
            t1,
        );

        // Remote deletes c3, adds v_remote & c_remote, updates c1 timestamp.
        let remote = sample_book(
            vec![
                sample_volume("v1", "第一卷", 0),
                sample_volume("v2", "第二卷", 1),
                sample_volume("v_remote", "远端新卷", 2),
            ],
            vec![
                sample_chapter("c1", Some("v1"), "第一章 远端", 0, t2, false),
                sample_chapter("c2", Some("v2"), "第二章", 0, t0, false),
                sample_chapter("c_remote", Some("v_remote"), "远端新章", 0, t2, false),
            ],
            t2,
        );

        let merged = merge_book_meta(&local, Some(&base), &remote);

        let vol_ids: Vec<&str> = merged.volumes.iter().map(|v| v.id.as_str()).collect();
        assert!(vol_ids.contains(&"v1"));
        assert!(vol_ids.contains(&"v_remote"));
        assert!(!vol_ids.contains(&"v2"));

        let ch_by_id: HashMap<&str, &ChapterMeta> =
            merged.chapters.iter().map(|c| (c.id.as_str(), c)).collect();
        assert!(ch_by_id.contains_key("c_local"));
        assert!(ch_by_id.contains_key("c_remote"));
        assert!(!ch_by_id.contains_key("c3"));

        // c1 takes newer title from remote while preserving local conflict flag.
        assert_eq!(ch_by_id["c1"].title, "第一章 远端");
        assert!(ch_by_id["c1"].has_conflict);

        // c2 belonged to deleted v2, so it safely falls back to root (volume_id = None).
        assert_eq!(ch_by_id["c2"].title, "第二章 改");
        assert_eq!(ch_by_id["c2"].volume_id, None);
    }

    #[test]
    fn merge_workspace_index_and_daily_stats_combine_disjoint_and_newer_records() {
        let t1 = Utc::now() - Duration::minutes(5);
        let t2 = Utc::now();

        let local_ws = WorkspaceIndex {
            schema_version: SCHEMA_VERSION,
            books: vec![
                BookSummary {
                    id: "b1".into(),
                    title: "旧名".into(),
                    status: BookStatus::Ongoing,
                    updated_at: t1,
                    order: 0,
                    total_words: 100,
                    cover_path: None,
                },
                BookSummary {
                    id: "b2".into(),
                    title: "本地书".into(),
                    status: BookStatus::Ongoing,
                    updated_at: t1,
                    order: 1,
                    total_words: 200,
                    cover_path: None,
                },
            ],
            extensions: Default::default(),
        };
        let remote_ws = WorkspaceIndex {
            schema_version: SCHEMA_VERSION,
            books: vec![
                BookSummary {
                    id: "b1".into(),
                    title: "新名".into(),
                    status: BookStatus::Completed,
                    updated_at: t2,
                    order: 0,
                    total_words: 500,
                    cover_path: None,
                },
                BookSummary {
                    id: "b3".into(),
                    title: "远端书".into(),
                    status: BookStatus::Ongoing,
                    updated_at: t2,
                    order: 2,
                    total_words: 300,
                    cover_path: None,
                },
            ],
            extensions: Default::default(),
        };

        let merged_ws = merge_workspace_index(&local_ws, &remote_ws);
        assert_eq!(merged_ws.books.len(), 3);
        assert_eq!(
            merged_ws.books.iter().find(|b| b.id == "b1").unwrap().title,
            "新名"
        );

        let local_stats = DailyStatsLog {
            schema_version: SCHEMA_VERSION,
            entries: vec![DailyStatsEntry {
                date: "2026-12-20".into(),
                net_words: 1200,
                total_words: 5000,
                active_seconds: 1800,
            }],
            extensions: Default::default(),
        };
        let remote_stats = DailyStatsLog {
            schema_version: SCHEMA_VERSION,
            entries: vec![
                DailyStatsEntry {
                    date: "2026-12-20".into(),
                    net_words: 1500,
                    total_words: 4800,
                    active_seconds: 2100,
                },
                DailyStatsEntry {
                    date: "2026-12-21".into(),
                    net_words: 800,
                    total_words: 5800,
                    active_seconds: 900,
                },
            ],
            extensions: Default::default(),
        };

        let merged_stats = merge_daily_stats(&local_stats, &remote_stats);
        assert_eq!(merged_stats.entries.len(), 2);
        let d20 = merged_stats
            .entries
            .iter()
            .find(|e| e.date == "2026-12-20")
            .unwrap();
        assert_eq!(d20.net_words, 1500);
        assert_eq!(d20.total_words, 5000);
        assert_eq!(d20.active_seconds, 2100);
    }
}
