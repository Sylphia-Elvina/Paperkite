use std::fs;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{ChapterMeta, OutlineScope};
use crate::models::entity::EntityCard;
use crate::models::note::{NoteItem, NoteScope};
use crate::models::workspace::BookSummary;
use crate::models::{default_schema_version, SCHEMA_VERSION};
use crate::storage::{
    atomic_write_bytes, atomic_write_json, new_prefixed_id, read_json_file, validate_id,
    WorkspaceStore,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TrashItemKind {
    Book,
    Chapter,
    Entity,
    Note,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub kind: TrashItemKind,
    pub title: String,
    pub book_id: Option<String>,
    pub book_title: Option<String>,
    pub deleted_at: DateTime<Utc>,
    #[serde(default)]
    pub chapter_meta: Option<ChapterMeta>,
    #[serde(default)]
    pub book_summary: Option<BookSummary>,
}

impl WorkspaceStore {
    pub fn move_book_to_trash(&self, book_id: &str) -> PaperkiteResult<TrashItem> {
        let book = self.get_book_tree(book_id)?;
        let mut ws = self.get_workspace()?;
        let summary = ws
            .books
            .iter()
            .find(|b| b.id == book_id)
            .cloned()
            .unwrap_or(BookSummary {
                id: book.id.clone(),
                title: book.title.clone(),
                status: book.status.clone(),
                updated_at: book.updated_at,
                order: 0,
                total_words: book.chapters.iter().map(|c| c.word_count).sum(),
                cover_path: None,
            });

        let trash_id = new_prefixed_id("tr");
        let item_dir = self.trash_dir().join(&trash_id);
        fs::create_dir_all(&item_dir)?;

        let src_dir = self.book_dir(book_id)?;
        let dst_dir = item_dir.join("book");
        fs::rename(&src_dir, &dst_dir)?;

        ws.books.retain(|b| b.id != book_id);
        self.save_workspace(&ws)?;

        let item = TrashItem {
            schema_version: SCHEMA_VERSION,
            id: trash_id,
            kind: TrashItemKind::Book,
            title: book.title.clone(),
            book_id: Some(book.id),
            book_title: Some(book.title),
            deleted_at: Utc::now(),
            chapter_meta: None,
            book_summary: Some(summary),
        };
        atomic_write_json(&item_dir.join("meta.json"), &item)?;
        Ok(item)
    }

    pub fn move_chapter_to_trash(
        &self,
        book_id: &str,
        chapter_id: &str,
    ) -> PaperkiteResult<TrashItem> {
        let mut book = self.get_book_tree(book_id)?;
        let idx = book
            .chapters
            .iter()
            .position(|c| c.id == chapter_id)
            .ok_or_else(|| PaperkiteError::NotFound(format!("chapter {chapter_id}")))?;
        let ch = book.chapters.remove(idx);

        let trash_id = new_prefixed_id("tr");
        let item_dir = self.trash_dir().join(&trash_id);
        fs::create_dir_all(&item_dir)?;

        let ch_path = self.chapter_path(book_id, chapter_id)?;
        let content = if ch_path.exists() {
            fs::read(&ch_path)?
        } else {
            Vec::new()
        };
        atomic_write_bytes(&item_dir.join("content.txt"), &content)?;
        let _ = fs::remove_file(&ch_path);

        let outline_path = self.outline_path(
            book_id,
            &OutlineScope::Chapter {
                chapter_id: chapter_id.to_string(),
            },
        )?;
        if outline_path.exists() {
            let outline_bytes = fs::read(&outline_path)?;
            atomic_write_bytes(&item_dir.join("outline.md"), &outline_bytes)?;
            let _ = fs::remove_file(&outline_path);
        }

        book.updated_at = Utc::now();
        self.save_book_tree(&book)?;
        let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
        let _ = self.sync_book_summary_words(book_id, total_words);

        let item = TrashItem {
            schema_version: SCHEMA_VERSION,
            id: trash_id,
            kind: TrashItemKind::Chapter,
            title: ch.title.clone(),
            book_id: Some(book_id.to_string()),
            book_title: Some(book.title),
            deleted_at: Utc::now(),
            chapter_meta: Some(ch),
            book_summary: None,
        };
        atomic_write_json(&item_dir.join("meta.json"), &item)?;
        Ok(item)
    }

    pub fn move_entity_to_trash(
        &self,
        book_id: &str,
        entity_id: &str,
    ) -> PaperkiteResult<TrashItem> {
        let book = self.get_book_tree(book_id)?;
        let entity_path = self.entity_path(book_id, entity_id)?;
        let card: EntityCard = read_json_file(&entity_path)?;

        let trash_id = new_prefixed_id("tr");
        let item_dir = self.trash_dir().join(&trash_id);
        fs::create_dir_all(&item_dir)?;
        atomic_write_json(&item_dir.join("entity.json"), &card)?;
        let _ = fs::remove_file(&entity_path);

        let item = TrashItem {
            schema_version: SCHEMA_VERSION,
            id: trash_id,
            kind: TrashItemKind::Entity,
            title: card.name,
            book_id: Some(book_id.to_string()),
            book_title: Some(book.title),
            deleted_at: Utc::now(),
            chapter_meta: None,
            book_summary: None,
        };
        atomic_write_json(&item_dir.join("meta.json"), &item)?;
        Ok(item)
    }

    pub fn move_note_to_trash(
        &self,
        scope: &NoteScope,
        book_id: Option<&str>,
        note_id: &str,
    ) -> PaperkiteResult<TrashItem> {
        let (path, book_title) = match scope {
            NoteScope::Global => (self.global_note_path(note_id)?, None),
            NoteScope::Book => {
                let bid = book_id.ok_or_else(|| {
                    PaperkiteError::InvalidInput("删除本书笔记时缺少 bookId".into())
                })?;
                let book = self.get_book_tree(bid)?;
                (self.book_note_path(bid, note_id)?, Some(book.title))
            }
        };

        let note: NoteItem = read_json_file(&path)?;
        let trash_id = new_prefixed_id("tr");
        let item_dir = self.trash_dir().join(&trash_id);
        fs::create_dir_all(&item_dir)?;
        atomic_write_json(&item_dir.join("note.json"), &note)?;
        let _ = fs::remove_file(&path);

        let item = TrashItem {
            schema_version: SCHEMA_VERSION,
            id: trash_id,
            kind: TrashItemKind::Note,
            title: if note.title.trim().is_empty() {
                "无标题笔记".to_string()
            } else {
                note.title
            },
            book_id: book_id.map(|s| s.to_string()),
            book_title,
            deleted_at: Utc::now(),
            chapter_meta: None,
            book_summary: None,
        };
        atomic_write_json(&item_dir.join("meta.json"), &item)?;
        Ok(item)
    }

    pub fn list_trash(&self) -> PaperkiteResult<Vec<TrashItem>> {
        let dir = self.trash_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let meta_path = entry.path().join("meta.json");
            if meta_path.exists() {
                if let Ok(item) = read_json_file::<TrashItem>(&meta_path) {
                    items.push(item);
                }
            }
        }
        items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
        Ok(items)
    }

    pub fn restore_trash_item(&self, trash_id: &str) -> PaperkiteResult<TrashItem> {
        validate_id(trash_id)?;
        let item_dir = self.trash_dir().join(trash_id);
        let item: TrashItem = read_json_file(&item_dir.join("meta.json"))?;

        match item.kind {
            TrashItemKind::Book => {
                let bid = item
                    .book_id
                    .as_deref()
                    .ok_or_else(|| PaperkiteError::InvalidInput("损坏的书籍回收站条目".into()))?;
                let dst = self.book_dir(bid)?;
                if dst.exists() {
                    return Err(PaperkiteError::InvalidInput("目标书籍目录已存在".into()));
                }
                fs::rename(item_dir.join("book"), &dst)?;

                let book = self.get_book_tree(bid)?;
                let mut ws = self.get_workspace()?;
                if !ws.books.iter().any(|b| b.id == bid) {
                    let next_order = ws.books.iter().map(|b| b.order).max().unwrap_or(-1) + 1;
                    let total_words = book.chapters.iter().map(|c| c.word_count).sum();
                    ws.books.push(item.book_summary.clone().unwrap_or(BookSummary {
                        id: book.id,
                        title: book.title,
                        status: book.status,
                        updated_at: Utc::now(),
                        order: next_order,
                        total_words,
                        cover_path: None,
                    }));
                    self.save_workspace(&ws)?;
                }
            }
            TrashItemKind::Chapter => {
                let bid = item
                    .book_id
                    .as_deref()
                    .ok_or_else(|| PaperkiteError::InvalidInput("缺少所属书籍 ID".into()))?;
                let mut ch = item
                    .chapter_meta
                    .clone()
                    .ok_or_else(|| PaperkiteError::InvalidInput("缺少章节元数据".into()))?;
                let mut book = self.get_book_tree(bid)?;

                // Fall back to root chapter if the original volume was deleted.
                if let Some(ref vid) = ch.volume_id {
                    if !book.volumes.iter().any(|v| &v.id == vid) {
                        ch.volume_id = None;
                    }
                }
                let content = fs::read(item_dir.join("content.txt")).unwrap_or_default();
                atomic_write_bytes(&self.chapter_path(bid, &ch.id)?, &content)?;

                let outline_src = item_dir.join("outline.md");
                if outline_src.exists() {
                    let outline_bytes = fs::read(&outline_src)?;
                    let outline_dst = self.outline_path(
                        bid,
                        &OutlineScope::Chapter {
                            chapter_id: ch.id.clone(),
                        },
                    )?;
                    atomic_write_bytes(&outline_dst, &outline_bytes)?;
                }

                ch.updated_at = Utc::now();
                book.chapters.push(ch);
                book.updated_at = Utc::now();
                self.save_book_tree(&book)?;
                let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
                let _ = self.sync_book_summary_words(bid, total_words);
            }
            TrashItemKind::Entity => {
                let bid = item
                    .book_id
                    .as_deref()
                    .ok_or_else(|| PaperkiteError::InvalidInput("缺少所属书籍 ID".into()))?;
                let card: EntityCard = read_json_file(&item_dir.join("entity.json"))?;
                let dst = self.entity_path(bid, &card.id)?;
                atomic_write_json(&dst, &card)?;
            }
            TrashItemKind::Note => {
                let note: NoteItem = read_json_file(&item_dir.join("note.json"))?;
                let dst = match note.scope {
                    NoteScope::Global => self.global_note_path(&note.id)?,
                    NoteScope::Book => {
                        let bid = note.book_id.as_deref().ok_or_else(|| {
                            PaperkiteError::InvalidInput("笔记缺少所属书籍 ID".into())
                        })?;
                        self.book_note_path(bid, &note.id)?
                    }
                };
                atomic_write_json(&dst, &note)?;
            }
        }

        let _ = fs::remove_dir_all(&item_dir);
        Ok(item)
    }

    pub fn purge_trash_item(&self, trash_id: &str) -> PaperkiteResult<()> {
        validate_id(trash_id)?;
        let item_dir = self.trash_dir().join(trash_id);
        if item_dir.exists() {
            fs::remove_dir_all(&item_dir)?;
        }
        Ok(())
    }

    pub fn empty_trash(&self) -> PaperkiteResult<()> {
        let dir = self.trash_dir();
        if dir.exists() {
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.is_dir() {
                    let _ = fs::remove_dir_all(path);
                } else {
                    let _ = fs::remove_file(path);
                }
            }
        }
        Ok(())
    }
}
