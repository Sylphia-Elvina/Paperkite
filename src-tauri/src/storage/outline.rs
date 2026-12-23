use std::fs;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, BookOutlineMeta, OutlineScope};
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{atomic_write_bytes, new_prefixed_id, WorkspaceStore};
use crate::util::normalize_line_endings;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineDocument {
    pub book_id: String,
    pub scope: OutlineScope,
    pub content: String,
}

impl WorkspaceStore {
    pub fn read_outline(
        &self,
        book_id: &str,
        scope: OutlineScope,
    ) -> PaperkiteResult<OutlineDocument> {
        let path = self.outline_path(book_id, &scope)?;
        let content = if path.exists() {
            fs::read_to_string(&path)?
        } else {
            String::new()
        };
        Ok(OutlineDocument {
            book_id: book_id.to_string(),
            scope,
            content,
        })
    }

    pub fn save_outline(
        &self,
        book_id: &str,
        scope: OutlineScope,
        content: String,
    ) -> PaperkiteResult<OutlineDocument> {
        self.save_outline_internal(book_id, scope, content, true)
    }

    pub(crate) fn save_outline_internal(
        &self,
        book_id: &str,
        scope: OutlineScope,
        content: String,
        create_snapshot: bool,
    ) -> PaperkiteResult<OutlineDocument> {
        let normalized = normalize_line_endings(&content);
        let path = self.outline_path(book_id, &scope)?;
        atomic_write_bytes(&path, normalized.as_bytes())?;
        if let OutlineScope::Book { ref outline_id } = scope {
            let book_lock = self.book_mutex(book_id);
            let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Ok(mut book) = self.get_book_tree(book_id) {
                if let Some(meta) = book.book_outlines.iter_mut().find(|o| &o.id == outline_id) {
                    meta.updated_at = Utc::now();
                    book.updated_at = meta.updated_at;
                    let _ = self.save_book_tree_unlocked(&book);
                }
            }
        }
        if create_snapshot {
            let _ = self.maybe_create_snapshot_for_target(
                book_id,
                &SnapshotTarget::outline_from_scope(&scope),
                &normalized,
                false,
                "auto",
            );
        }
        Ok(OutlineDocument {
            book_id: book_id.to_string(),
            scope,
            content: normalized,
        })
    }

    pub fn create_book_outline(
        &self,
        book_id: &str,
        title: String,
    ) -> PaperkiteResult<BookOutlineMeta> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(PaperkiteError::InvalidInput("总纲名称不能为空".into()));
        }
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = self.get_book_tree(book_id)?;
        let now = Utc::now();
        let next_order = book.book_outlines.iter().map(|o| o.order).max().unwrap_or(-1) + 1;
        let meta = BookOutlineMeta {
            id: new_prefixed_id("bo"),
            title: trimmed.to_string(),
            order: next_order,
            updated_at: now,
        };
        let path = self.outline_path(
            book_id,
            &OutlineScope::Book {
                outline_id: meta.id.clone(),
            },
        )?;
        atomic_write_bytes(&path, b"")?;
        book.book_outlines.push(meta.clone());
        book.updated_at = now;
        self.save_book_tree_unlocked(&book)?;
        Ok(meta)
    }

    pub fn update_book_outline(
        &self,
        book_id: &str,
        outline_id: &str,
        title: String,
    ) -> PaperkiteResult<BookOutlineMeta> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(PaperkiteError::InvalidInput("总纲名称不能为空".into()));
        }
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = self.get_book_tree(book_id)?;
        let now = Utc::now();
        let updated = {
            let target = book
                .book_outlines
                .iter_mut()
                .find(|o| o.id == outline_id)
                .ok_or_else(|| PaperkiteError::NotFound(format!("book outline {outline_id}")))?;
            target.title = trimmed.to_string();
            target.updated_at = now;
            target.clone()
        };
        book.updated_at = now;
        self.save_book_tree_unlocked(&book)?;
        Ok(updated)
    }

    pub fn delete_book_outline(
        &self,
        book_id: &str,
        outline_id: &str,
    ) -> PaperkiteResult<BookMeta> {
        let scope = OutlineScope::Book {
            outline_id: outline_id.to_string(),
        };
        let book = {
            let book_lock = self.book_mutex(book_id);
            let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut book = self.get_book_tree(book_id)?;
            let orig_len = book.book_outlines.len();
            book.book_outlines.retain(|o| o.id != outline_id);
            if book.book_outlines.len() == orig_len {
                return Err(PaperkiteError::NotFound(format!("book outline {outline_id}")));
            }
            let path = self.outline_path(book_id, &scope)?;
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
            book.updated_at = Utc::now();
            self.save_book_tree_unlocked(&book)?;
            book
        };
        let _ = self.remove_target_snapshots(book_id, &SnapshotTarget::outline_from_scope(&scope));
        Ok(book)
    }

    pub fn reorder_book_outlines(
        &self,
        book_id: &str,
        outline_ids: &[String],
    ) -> PaperkiteResult<Vec<BookOutlineMeta>> {
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = self.get_book_tree(book_id)?;
        if book.book_outlines.is_empty() {
            return Ok(Vec::new());
        }

        let mut by_id: std::collections::HashMap<String, BookOutlineMeta> = book
            .book_outlines
            .drain(..)
            .map(|o| (o.id.clone(), o))
            .collect();
        let mut reordered = Vec::with_capacity(by_id.len());
        for id in outline_ids {
            if let Some(item) = by_id.remove(id) {
                reordered.push(item);
            }
        }
        let mut leftovers: Vec<BookOutlineMeta> = by_id.into_values().collect();
        leftovers.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        reordered.extend(leftovers);

        for (idx, item) in reordered.iter_mut().enumerate() {
            item.order = idx as i32;
        }
        book.book_outlines = reordered.clone();
        book.updated_at = Utc::now();
        self.save_book_tree_unlocked(&book)?;
        Ok(reordered)
    }
}
