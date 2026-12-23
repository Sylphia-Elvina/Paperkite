use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::PaperkiteResult;
use crate::models::book::BookMeta;
use crate::models::note::NoteItem;
use crate::storage::snapshot::SnapshotTarget;
use crate::models::stats::DailyStatsLog;
use crate::models::sync::{SyncFileEntry, SyncManifest};
use crate::models::workspace::WorkspaceIndex;
use crate::models::SCHEMA_VERSION;
use crate::storage::{atomic_write_bytes, count_novel_words, WorkspaceStore};
use crate::sync::conflict::make_conflict_rel_path;
pub use crate::sync::merge::{merge_book_meta, merge_daily_stats, merge_workspace_index};
use crate::sync::path_filter::{
    is_book_meta_path, is_daily_stats_path, is_syncable_rel_path, parse_book_note_rel_path,
    parse_chapter_rel_path, parse_outline_rel_path, walk_sync_files, LocalFileSnapshot,
};
use crate::sync::SyncProvider;
use crate::util::{safe_resolve_rel_path as rel_to_abs, sha256_hex};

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
    }
}

fn persist_book_base_from_bytes(store: &WorkspaceStore, rel_path: &str, bytes: &[u8]) {
    if is_book_meta_path(rel_path).is_some() {
        if let Ok(book) = serde_json::from_slice::<BookMeta>(bytes) {
            let _ = store.write_sync_book_base(&book);
        }
    }
}

fn remove_book_base_if_applicable(store: &WorkspaceStore, rel_path: &str) {
    if let Some(book_id) = is_book_meta_path(rel_path) {
        let _ = store.remove_sync_book_base(&book_id);
    }
}

fn atomic_write_synced_file(
    store: &WorkspaceStore,
    rel_path: &str,
    abs: &Path,
    bytes: &[u8],
) -> PaperkiteResult<()> {
    if rel_path == "workspace.json" || rel_path == "profile.json" {
        let _ws_guard = store.lock_workspace();
        return atomic_write_bytes(abs, bytes);
    }
    if let Some(book_id) = is_book_meta_path(rel_path) {
        let book_lock = store.book_mutex(&book_id);
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        return atomic_write_bytes(abs, bytes);
    }
    if is_daily_stats_path(rel_path) {
        let parts: Vec<&str> = rel_path.split('/').collect();
        if parts.len() == 4 && parts[0] == "books" {
            let book_lock = store.book_mutex(parts[1]);
            let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            return atomic_write_bytes(abs, bytes);
        }
    }
    atomic_write_bytes(abs, bytes)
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
                if let Some(book_id) = is_book_meta_path(&rel_path) {
                    if store.read_sync_book_base(&book_id).is_none() {
                        if let Ok(bytes) = fs::read(&l.abs_path) {
                            persist_book_base_from_bytes(store, &rel_path, &bytes);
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
                    atomic_write_synced_file(store, &rel_path, &abs, &bytes)?;
                    persist_book_base_from_bytes(store, &rel_path, &bytes);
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
                    remove_book_base_if_applicable(store, &rel_path);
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
                    persist_book_base_from_bytes(store, &rel_path, &bytes);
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
                    remove_book_base_if_applicable(store, &rel_path);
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
                    persist_book_base_from_bytes(store, &rel_path, &local_bytes);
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
                        atomic_write_synced_file(store, &rel_path, &ls.abs_path, &merged_bytes)?;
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

                // 3B. Three-way structural field-level merge for books/<bookId>/book.json
                if let Some(book_id) = is_book_meta_path(&rel_path) {
                    if let (Ok(local_book), Ok(remote_book)) = (
                        serde_json::from_slice::<BookMeta>(&local_bytes),
                        serde_json::from_slice::<BookMeta>(&remote_bytes),
                    ) {
                        let base_book = store.read_sync_book_base(&book_id);
                        let merged_book =
                            merge_book_meta(&local_book, base_book.as_ref(), &remote_book);
                        let merged_bytes = serde_json::to_vec_pretty(&merged_book)?;
                        atomic_write_synced_file(store, &rel_path, &ls.abs_path, &merged_bytes)?;
                        provider.upload_file(&rel_path, &merged_bytes)?;
                        let _ = store.write_sync_book_base(&merged_book);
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
                        atomic_write_synced_file(store, &rel_path, &ls.abs_path, &merged_bytes)?;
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
                persist_book_base_from_bytes(store, &rel_path, &bytes);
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
                atomic_write_synced_file(store, &rel_path, &abs, &bytes)?;
                persist_book_base_from_bytes(store, &rel_path, &bytes);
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
            let updated_book = {
                let book_lock = store.book_mutex(&bid);
                let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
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
                        store.save_book_tree_unlocked(&book)?;
                        Some(book)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(book) = updated_book {
                let rel = format!("books/{bid}/book.json");
                let abs = rel_to_abs(store.root(), &rel)?;
                let bytes = fs::read(&abs)?;
                provider.upload_file(&rel, &bytes)?;
                let _ = store.write_sync_book_base(&book);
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
