use std::fs;
use std::sync::MutexGuard;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::note::{NoteItem, NoteScope};
use crate::models::{Extensions, SCHEMA_VERSION};
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{atomic_write_json, new_prefixed_id, read_json_file, WorkspaceStore};
use crate::util::normalize_line_endings;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveNoteInput {
    pub id: Option<String>,
    #[serde(default)]
    pub scope: NoteScope,
    pub book_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub extensions: Extensions,
}

impl WorkspaceStore {
    pub fn list_notes(
        &self,
        _scope: NoteScope,
        book_id: Option<&str>,
    ) -> PaperkiteResult<Vec<NoteItem>> {
        let bid = book_id
            .ok_or_else(|| PaperkiteError::InvalidInput("读取本书笔记需要提供 bookId".into()))?;
        let dir = self.book_notes_dir(bid)?;

        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut notes = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(note) = read_json_file::<NoteItem>(&path) {
                    notes.push(note);
                }
            }
        }
        notes.sort_by(cmp_note_order);
        Ok(notes)
    }

    pub fn save_note(&self, input: SaveNoteInput) -> PaperkiteResult<NoteItem> {
        self.save_note_internal(input, true)
    }

    pub(crate) fn save_note_locked(
        &self,
        _book_guard: &MutexGuard<'_, ()>,
        input: SaveNoteInput,
        protect_before_drop: bool,
    ) -> PaperkiteResult<NoteItem> {
        let bid = input
            .book_id
            .as_deref()
            .ok_or_else(|| PaperkiteError::InvalidInput("保存本书笔记需要提供 bookId".into()))?
            .to_string();
        let _ = self.get_book_tree(&bid)?;

        let now = Utc::now();
        let (id, existing_path) = match input.id {
            Some(ref eid) if !eid.trim().is_empty() => {
                let p = self.book_note_path(&bid, eid)?;
                if !p.exists() {
                    return Err(PaperkiteError::NotFound(format!("note {eid}")));
                }
                (eid.clone(), Some(p))
            }
            _ => (new_prefixed_id("nt"), None),
        };

        let existing_note = match existing_path.as_ref().filter(|p| p.exists()) {
            Some(p) => match read_json_file::<NoteItem>(p) {
                Ok(note) => Some(note),
                Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => return Err(err),
                Err(err) => {
                    crate::storage::backup_corrupt_json_file(p, "storage:note", &err)?;
                    None
                }
            },
            None => None,
        };

        let (created_at, order, old_content) = match existing_note {
            Some(existing) => (existing.created_at, existing.order, Some(existing.content)),
            None => {
                let next_top = self
                    .list_notes(NoteScope::Book, Some(&bid))?
                    .iter()
                    .filter_map(|n| n.order)
                    .min()
                    .map(|m| m - 1)
                    .unwrap_or(-1);
                (now, Some(next_top), None)
            }
        };

        let path = self.book_note_path(&bid, &id)?;
        let normalized_content = normalize_line_endings(&input.content);
        if protect_before_drop {
            if let Some(ref prev_content) = old_content {
                if crate::storage::snapshot::should_protect_before_drop(
                    prev_content,
                    &normalized_content,
                ) {
                    self.maybe_create_snapshot_for_target(
                        &bid,
                        &SnapshotTarget::note(&id),
                        prev_content,
                        true,
                        "before_drop",
                    )?;
                }
            }
        }

        let tags: Vec<String> = input
            .tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();

        let note = NoteItem {
            schema_version: SCHEMA_VERSION,
            id,
            scope: NoteScope::Book,
            book_id: Some(bid),
            title: input.title.trim().to_string(),
            tags,
            order,
            content: normalized_content,
            created_at,
            updated_at: now,
            extensions: input.extensions,
        };

        atomic_write_json(&path, &note)?;
        Ok(note)
    }

    pub(crate) fn save_note_internal(
        &self,
        input: SaveNoteInput,
        create_snapshot: bool,
    ) -> PaperkiteResult<NoteItem> {
        let bid = input
            .book_id
            .as_deref()
            .ok_or_else(|| PaperkiteError::InvalidInput("保存本书笔记需要提供 bookId".into()))?
            .to_string();

        let book_lock = self.book_mutex(&bid)?;
        let guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let note = self.save_note_locked(&guard, input, true)?;

        if create_snapshot {
            let _ = self.maybe_create_snapshot_for_target(
                &bid,
                &SnapshotTarget::note(&note.id),
                &note.content,
                false,
                "auto",
            );
        }
        Ok(note)
    }

    pub fn reorder_notes(
        &self,
        _scope: NoteScope,
        book_id: Option<&str>,
        ordered_ids: &[String],
    ) -> PaperkiteResult<Vec<NoteItem>> {
        let bid = book_id
            .ok_or_else(|| PaperkiteError::InvalidInput("重排本书笔记需要提供 bookId".into()))?;
        let book_lock = self.book_mutex(bid)?;
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let current = self.list_notes(NoteScope::Book, Some(bid))?;
        if current.is_empty() {
            return Ok(current);
        }

        let mut by_id: std::collections::HashMap<String, NoteItem> =
            current.into_iter().map(|n| (n.id.clone(), n)).collect();
        let mut reordered = Vec::with_capacity(by_id.len());
        for id in ordered_ids {
            if let Some(note) = by_id.remove(id) {
                reordered.push(note);
            }
        }
        let mut leftovers: Vec<NoteItem> = by_id.into_values().collect();
        leftovers.sort_by(cmp_note_order);
        reordered.extend(leftovers);

        for (idx, note) in reordered.iter_mut().enumerate() {
            let next_order = Some(idx as i32);
            if note.order != next_order {
                note.order = next_order;
                let path = self.book_note_path(bid, &note.id)?;
                atomic_write_json(&path, note)?;
            }
        }

        Ok(reordered)
    }
}

fn cmp_note_order(a: &NoteItem, b: &NoteItem) -> std::cmp::Ordering {
    match (a.order, b.order) {
        (Some(oa), Some(ob)) => oa
            .cmp(&ob)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b
            .updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.id.cmp(&b.id)),
    }
}
