use std::collections::{BTreeMap, BTreeSet};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, OutlineScope};
use crate::models::sync::SyncManifest;
use crate::models::workspace::{BookSummary, WorkspaceIndex};
use crate::storage::{read_json_bytes, WorkspaceStore};
use crate::sync::engine::{
    entries_same, entry_exists, read_file_if_exists, same_as_entry, with_rel_path_lock,
};
use crate::sync::merge::{merge_book_meta, merge_workspace_index};
use crate::sync::path_filter::{
    parse_sync_path_target, LocalFileSnapshot, SyncBinaryAssetTarget, SyncPathTarget,
    SyncTextDocTarget,
};

/// Pre-computed index merge and child-file survival constraints (P0-1).
/// Shared between `engine.rs` and `preview.rs` so preview actions and actual sync
/// execution stay 100% aligned.
#[derive(Debug, Default, Clone)]
pub(crate) struct SyncLinkagePlan {
    pub preserved_books: BTreeSet<String>,
    pub preserved_volumes: BTreeSet<(String, String)>,
    pub preserved_chapters: BTreeSet<(String, String)>,
    pub preserved_book_outlines: BTreeSet<(String, String)>,
    /// Books deleted locally (missing local `book.json`) but kept alive by remote changes;
    /// all unchanged child files of these books must be restored from remote instead of deleted remotely.
    pub revived_books_from_remote: BTreeSet<String>,
    /// Books deleted remotely (missing/tombstoned remote `book.json`) but kept alive by local changes;
    /// all unchanged child files of these books must be re-uploaded from local instead of deleted locally.
    pub revived_books_from_local: BTreeSet<String>,
    /// When `workspace.json` itself needs a survival adjustment (e.g. a book had only entity/note/outline
    /// edits while the other side deleted the whole book), this holds the reconciled target index.
    pub reconciled_workspace: Option<WorkspaceIndex>,
    /// Per-book reconciled `BookMeta` when a book's index needs volume/chapter/outline survival restoration.
    pub reconciled_books: BTreeMap<String, BookMeta>,
}

impl SyncLinkagePlan {
    fn is_target_protected_for_revived(
        &self,
        target: &SyncPathTarget,
        revived_books: &BTreeSet<String>,
    ) -> bool {
        match target {
            SyncPathTarget::TextDoc(doc) => match doc {
                SyncTextDocTarget::BookMeta { book_id } => self.preserved_books.contains(book_id),
                SyncTextDocTarget::Chapter {
                    book_id,
                    chapter_id,
                } => {
                    revived_books.contains(book_id)
                        || self
                            .preserved_chapters
                            .contains(&(book_id.clone(), chapter_id.clone()))
                }
                SyncTextDocTarget::Outline { book_id, scope } => {
                    if revived_books.contains(book_id) {
                        return true;
                    }
                    match scope {
                        OutlineScope::Book { outline_id } => self
                            .preserved_book_outlines
                            .contains(&(book_id.clone(), outline_id.clone())),
                        OutlineScope::Volume { volume_id } => self
                            .preserved_volumes
                            .contains(&(book_id.clone(), volume_id.clone())),
                        OutlineScope::Chapter { chapter_id } => self
                            .preserved_chapters
                            .contains(&(book_id.clone(), chapter_id.clone())),
                    }
                }
                SyncTextDocTarget::Entity { book_id, .. }
                | SyncTextDocTarget::Note { book_id, .. }
                | SyncTextDocTarget::DailyStats { book_id } => revived_books.contains(book_id),
                SyncTextDocTarget::WorkspaceIndex | SyncTextDocTarget::AuthorProfile => false,
            },
            SyncPathTarget::BinaryAsset(asset) => match asset {
                SyncBinaryAssetTarget::Cover { book_id, .. } => revived_books.contains(book_id),
                SyncBinaryAssetTarget::Avatar { .. } => false,
            },
        }
    }

    /// Returns `true` when a locally-missing path (`local = None, remote = Some, remote_unchanged`)
    /// MUST NOT delete the remote copy and should instead be downloaded back from remote.
    pub fn should_restore_from_remote_instead_of_delete_remote(
        &self,
        target: &SyncPathTarget,
    ) -> bool {
        self.is_target_protected_for_revived(target, &self.revived_books_from_remote)
    }

    /// Returns `true` when a remotely-missing path (`local = Some, remote = None, local_unchanged`)
    /// MUST NOT delete the local copy and should instead be re-uploaded to remote.
    pub fn should_reupload_from_local_instead_of_delete_local(
        &self,
        target: &SyncPathTarget,
    ) -> bool {
        self.is_target_protected_for_revived(target, &self.revived_books_from_local)
    }
}

fn read_local_json_checked<T: serde::de::DeserializeOwned>(
    store: &WorkspaceStore,
    rel_path: &str,
    local_files: &BTreeMap<String, LocalFileSnapshot>,
) -> PaperkiteResult<Option<T>> {
    let Some(snap) = local_files.get(rel_path) else {
        return Ok(None);
    };
    let Some(bytes) = with_rel_path_lock(store, rel_path, || read_file_if_exists(&snap.abs_path))?
    else {
        return Ok(None);
    };
    match read_json_bytes::<T>(&bytes) {
        Ok(val) => Ok(Some(val)),
        Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
        Err(_) => Ok(None),
    }
}

fn read_remote_json_opt<T: serde::de::DeserializeOwned>(
    rel_path: &str,
    prefetched_remote: &BTreeMap<String, Vec<u8>>,
) -> Option<T> {
    let bytes = prefetched_remote.get(rel_path)?;
    read_json_bytes::<T>(bytes).ok()
}

fn summary_from_book_meta(book: &BookMeta, fallback_order: i32) -> BookSummary {
    let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
    BookSummary {
        id: book.id.clone(),
        title: book.title.clone(),
        status: book.status.clone(),
        updated_at: book.updated_at,
        order: fallback_order,
        total_words,
        cover_path: None,
    }
}

fn ensure_book_in_workspace(
    ws: &mut WorkspaceIndex,
    book_id: &str,
    donor_ws: Option<&WorkspaceIndex>,
    donor_book: Option<&BookMeta>,
) -> bool {
    if ws.books.iter().any(|b| b.id == book_id) {
        return false;
    }
    let summary = donor_ws
        .and_then(|d| d.books.iter().find(|b| b.id == book_id).cloned())
        .or_else(|| donor_book.map(|b| summary_from_book_meta(b, ws.books.len() as i32)));
    if let Some(s) = summary {
        ws.books.push(s);
        for (idx, b) in ws.books.iter_mut().enumerate() {
            b.order = idx as i32;
        }
        return true;
    }
    false
}

fn ensure_book_entries_alive(
    target: &mut BookMeta,
    donor: &BookMeta,
    required_volumes: &BTreeSet<(String, String)>,
    required_chapters: &BTreeSet<(String, String)>,
    required_outlines: &BTreeSet<(String, String)>,
) -> bool {
    let mut changed = false;
    for vol in &donor.volumes {
        if required_volumes.contains(&(target.id.clone(), vol.id.clone()))
            && !target.volumes.iter().any(|existing| existing.id == vol.id)
        {
            target.volumes.push(vol.clone());
            changed = true;
        }
    }
    for ch in &donor.chapters {
        if required_chapters.contains(&(target.id.clone(), ch.id.clone()))
            && !target.chapters.iter().any(|existing| existing.id == ch.id)
        {
            let mut restored = ch.clone();
            if let Some(ref vid) = restored.volume_id {
                if !target.volumes.iter().any(|v| &v.id == vid) {
                    if let Some(vol) = donor.volumes.iter().find(|v| &v.id == vid) {
                        target.volumes.push(vol.clone());
                    } else {
                        restored.volume_id = None;
                    }
                }
            }
            restored.has_conflict = false;
            target.chapters.push(restored);
            changed = true;
        }
    }
    for bo in &donor.book_outlines {
        if required_outlines.contains(&(target.id.clone(), bo.id.clone()))
            && !target.book_outlines.iter().any(|existing| existing.id == bo.id)
        {
            target.book_outlines.push(bo.clone());
            changed = true;
        }
    }
    if changed {
        target
            .volumes
            .sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        for (idx, vol) in target.volumes.iter_mut().enumerate() {
            vol.order = idx as i32;
        }
        for (idx, ch) in target.chapters.iter_mut().enumerate() {
            ch.order = idx as i32;
        }
        for (idx, bo) in target.book_outlines.iter_mut().enumerate() {
            bo.order = idx as i32;
        }
        target.updated_at = target.updated_at.max(donor.updated_at);
    }
    changed
}

fn record_modified_target(
    target: &SyncPathTarget,
    modified_books: &mut BTreeSet<String>,
    modified_volumes: &mut BTreeSet<(String, String)>,
    modified_chapters: &mut BTreeSet<(String, String)>,
    modified_book_outlines: &mut BTreeSet<(String, String)>,
) {
    if let Some(book_id) = target.book_id() {
        modified_books.insert(book_id.to_string());
    }
    match target {
        SyncPathTarget::TextDoc(doc) => match doc {
            SyncTextDocTarget::Chapter {
                book_id,
                chapter_id,
            } => {
                modified_chapters.insert((book_id.clone(), chapter_id.clone()));
            }
            SyncTextDocTarget::Outline { book_id, scope } => match scope {
                OutlineScope::Book { outline_id } => {
                    modified_book_outlines.insert((book_id.clone(), outline_id.clone()));
                }
                OutlineScope::Volume { volume_id } => {
                    modified_volumes.insert((book_id.clone(), volume_id.clone()));
                }
                OutlineScope::Chapter { chapter_id } => {
                    modified_chapters.insert((book_id.clone(), chapter_id.clone()));
                }
            },
            SyncTextDocTarget::Entity { .. }
            | SyncTextDocTarget::Note { .. }
            | SyncTextDocTarget::BookMeta { .. }
            | SyncTextDocTarget::DailyStats { .. }
            | SyncTextDocTarget::WorkspaceIndex
            | SyncTextDocTarget::AuthorProfile => {}
        },
        SyncPathTarget::BinaryAsset(asset) => match asset {
            SyncBinaryAssetTarget::Cover { .. } | SyncBinaryAssetTarget::Avatar { .. } => {}
        },
    }
}

/// Computes the linked target state of `workspace.json` and every `books/<id>/book.json`
/// before deciding child-file actions, preventing whole-book partial resurrection wipeouts
/// and dangling volume/chapter/outline entries.
pub(crate) fn compute_sync_linkage_plan(
    store: &WorkspaceStore,
    all_paths: &BTreeSet<String>,
    local_files: &BTreeMap<String, LocalFileSnapshot>,
    base_manifest: &SyncManifest,
    remote_manifest: &SyncManifest,
    prefetched_remote: &BTreeMap<String, Vec<u8>>,
) -> PaperkiteResult<SyncLinkagePlan> {
    let mut plan = SyncLinkagePlan::default();

    // 1. Scan all book child files in memory to detect which books/volumes/chapters/outlines
    //    had substantive edits on either side (including entities, notes, outlines, chapters).
    let mut locally_modified_books: BTreeSet<String> = BTreeSet::new();
    let mut remotely_modified_books: BTreeSet<String> = BTreeSet::new();
    let mut locally_modified_volumes: BTreeSet<(String, String)> = BTreeSet::new();
    let mut remotely_modified_volumes: BTreeSet<(String, String)> = BTreeSet::new();
    let mut locally_modified_chapters: BTreeSet<(String, String)> = BTreeSet::new();
    let mut remotely_modified_chapters: BTreeSet<(String, String)> = BTreeSet::new();
    let mut locally_modified_book_outlines: BTreeSet<(String, String)> = BTreeSet::new();
    let mut remotely_modified_book_outlines: BTreeSet<(String, String)> = BTreeSet::new();

    for rel_path in all_paths {
        let Some(target) = parse_sync_path_target(rel_path) else {
            continue;
        };
        if target.book_id().is_none() {
            continue;
        }
        let local_snap = local_files.get(rel_path);
        let base_entry = base_manifest.files.get(rel_path);
        let remote_entry = remote_manifest.files.get(rel_path);

        let local_unchanged = same_as_entry(local_snap, base_entry);
        let remote_unchanged = entries_same(remote_entry, base_entry);

        let local_edited_present = local_snap.is_some() && !local_unchanged;
        let remote_edited_present = entry_exists(remote_entry).is_some() && !remote_unchanged;

        if local_edited_present {
            record_modified_target(
                &target,
                &mut locally_modified_books,
                &mut locally_modified_volumes,
                &mut locally_modified_chapters,
                &mut locally_modified_book_outlines,
            );
        }
        if remote_edited_present {
            record_modified_target(
                &target,
                &mut remotely_modified_books,
                &mut remotely_modified_volumes,
                &mut remotely_modified_chapters,
                &mut remotely_modified_book_outlines,
            );
        }
    }

    // 2. Determine target workspace.json and preserved book IDs.
    let local_ws: Option<WorkspaceIndex> =
        read_local_json_checked(store, "workspace.json", local_files)?;
    let remote_ws: Option<WorkspaceIndex> = read_remote_json_opt("workspace.json", prefetched_remote);
    let base_ws: Option<WorkspaceIndex> = store.read_sync_workspace_base();

    let ws_local_snap = local_files.get("workspace.json");
    let ws_base_entry = base_manifest.files.get("workspace.json");
    let ws_remote_entry = remote_manifest.files.get("workspace.json");
    let ws_local_unchanged = same_as_entry(ws_local_snap, ws_base_entry);
    let ws_remote_unchanged = entries_same(ws_remote_entry, ws_base_entry);

    let mut target_ws: Option<WorkspaceIndex> = match (local_ws.as_ref(), remote_ws.as_ref()) {
        (Some(l), Some(r)) => {
            if same_as_entry(ws_local_snap, ws_remote_entry) {
                Some(l.clone())
            } else if ws_local_unchanged && !ws_remote_unchanged {
                Some(r.clone())
            } else if ws_remote_unchanged && !ws_local_unchanged {
                Some(l.clone())
            } else {
                Some(merge_workspace_index(l, base_ws.as_ref(), r))
            }
        }
        (Some(l), None) => {
            if ws_local_unchanged && !ws_remote_unchanged && entry_exists(ws_remote_entry).is_none()
            {
                None
            } else {
                Some(l.clone())
            }
        }
        (None, Some(r)) => {
            if ws_remote_unchanged && !ws_local_unchanged && ws_local_snap.is_none() {
                None
            } else {
                Some(r.clone())
            }
        }
        (None, None) => None,
    };

    // Reconcile workspace.json if any book had substantive child edits (entity/note/outline/chapter)
    // on one side while the other side deleted that book from workspace.json.
    let mut ws_reconciled = false;
    if let Some(ref mut ws) = target_ws {
        for bid in &locally_modified_books {
            let book_rel = format!("books/{bid}/book.json");
            let local_book: Option<BookMeta> =
            read_local_json_checked(store, &book_rel, local_files)?;
            if ensure_book_in_workspace(ws, bid, local_ws.as_ref(), local_book.as_ref()) {
                ws_reconciled = true;
            }
        }
        for bid in &remotely_modified_books {
            let book_rel = format!("books/{bid}/book.json");
            let remote_book: Option<BookMeta> = read_remote_json_opt(&book_rel, prefetched_remote);
            if ensure_book_in_workspace(ws, bid, remote_ws.as_ref(), remote_book.as_ref()) {
                ws_reconciled = true;
            }
        }
        if ws_reconciled {
            plan.reconciled_workspace = Some(ws.clone());
        }
        for b in &ws.books {
            plan.preserved_books.insert(b.id.clone());
        }
    } else {
        // Fallback when workspace.json isn't pre-fetched (e.g. skip_pull_if_pending lightweight scan):
        // treat any book with active edits or existing on both sides as preserved.
        for bid in locally_modified_books.iter().chain(remotely_modified_books.iter()) {
            plan.preserved_books.insert(bid.clone());
        }
        for rel_path in all_paths {
            if let Some(SyncPathTarget::TextDoc(SyncTextDocTarget::BookMeta { book_id })) =
                parse_sync_path_target(rel_path)
            {
                if local_files.contains_key(rel_path)
                    && entry_exists(remote_manifest.files.get(rel_path)).is_some()
                {
                    plan.preserved_books.insert(book_id);
                }
            }
        }
    }

    // 3. For every preserved book, compute target book.json and identify whole-book revivals
    //    plus preserved volumes, chapters & book_outlines.
    for bid in &plan.preserved_books {
        let book_rel = format!("books/{bid}/book.json");
        let b_local_snap = local_files.get(&book_rel);
        let b_base_entry = base_manifest.files.get(&book_rel);
        let b_remote_entry = remote_manifest.files.get(&book_rel);

        let local_has_book = b_local_snap.is_some();
        let remote_has_book = entry_exists(b_remote_entry).is_some();

        if !local_has_book && remote_has_book {
            plan.revived_books_from_remote.insert(bid.clone());
        } else if local_has_book && !remote_has_book {
            plan.revived_books_from_local.insert(bid.clone());
        }

        let local_book: Option<BookMeta> =
            read_local_json_checked(store, &book_rel, local_files)?;
        let remote_book: Option<BookMeta> = read_remote_json_opt(&book_rel, prefetched_remote);
        let base_book: Option<BookMeta> = store.read_sync_book_base(bid);

        let b_local_unchanged = same_as_entry(b_local_snap, b_base_entry);
        let b_remote_unchanged = entries_same(b_remote_entry, b_base_entry);

        let mut target_book: Option<BookMeta> = match (local_book.as_ref(), remote_book.as_ref()) {
            (Some(l), Some(r)) => {
                if same_as_entry(b_local_snap, b_remote_entry) {
                    Some(l.clone())
                } else if b_local_unchanged && !b_remote_unchanged {
                    Some(r.clone())
                } else if b_remote_unchanged && !b_local_unchanged {
                    Some(l.clone())
                } else {
                    Some(merge_book_meta(l, base_book.as_ref(), r))
                }
            }
            (Some(l), None) => Some(l.clone()),
            (None, Some(r)) => Some(r.clone()),
            (None, None) => None,
        };

        if let Some(ref mut book) = target_book {
            let mut book_reconciled = false;
            if let Some(ref l) = local_book {
                if ensure_book_entries_alive(
                    book,
                    l,
                    &locally_modified_volumes,
                    &locally_modified_chapters,
                    &locally_modified_book_outlines,
                ) {
                    book_reconciled = true;
                }
            }
            if let Some(ref r) = remote_book {
                if ensure_book_entries_alive(
                    book,
                    r,
                    &remotely_modified_volumes,
                    &remotely_modified_chapters,
                    &remotely_modified_book_outlines,
                ) {
                    book_reconciled = true;
                }
            }
            if book_reconciled {
                plan.reconciled_books.insert(bid.clone(), book.clone());
            }
            for vol in &book.volumes {
                plan.preserved_volumes.insert((bid.clone(), vol.id.clone()));
            }
            for ch in &book.chapters {
                plan.preserved_chapters.insert((bid.clone(), ch.id.clone()));
            }
            for bo in &book.book_outlines {
                plan.preserved_book_outlines
                    .insert((bid.clone(), bo.id.clone()));
            }
        }
    }

    // Ensure modified volumes/chapters/outlines inside preserved books are always protected even when
    // book.json was not prefetched (lightweight skip_pull_if_pending scan).
    for (bid, vid) in locally_modified_volumes
        .iter()
        .chain(remotely_modified_volumes.iter())
    {
        if plan.preserved_books.contains(bid) {
            plan.preserved_volumes.insert((bid.clone(), vid.clone()));
        }
    }
    for (bid, cid) in locally_modified_chapters
        .iter()
        .chain(remotely_modified_chapters.iter())
    {
        if plan.preserved_books.contains(bid) {
            plan.preserved_chapters.insert((bid.clone(), cid.clone()));
        }
    }
    for (bid, oid) in locally_modified_book_outlines
        .iter()
        .chain(remotely_modified_book_outlines.iter())
    {
        if plan.preserved_books.contains(bid) {
            plan.preserved_book_outlines
                .insert((bid.clone(), oid.clone()));
        }
    }

    Ok(plan)
}
