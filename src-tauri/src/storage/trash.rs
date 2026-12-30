use std::fs;
use std::path::{Path, PathBuf};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{ChapterMeta, OutlineScope};
use crate::models::entity::EntityCard;
use crate::models::note::{NoteItem, NoteScope};
use crate::models::workspace::BookSummary;
use crate::models::{default_schema_version, SCHEMA_VERSION};
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{
    atomic_write_bytes, atomic_write_json, new_prefixed_id, read_json_file, validate_id,
    WorkspaceStore,
};

pub const DEFAULT_TRASH_AUTO_PURGE_DAYS: u32 = 30;
pub const ALLOWED_TRASH_AUTO_PURGE_DAYS: &[u32] = &[0, 7, 15, 30, 90];

fn default_auto_purge_days() -> u32 {
    DEFAULT_TRASH_AUTO_PURGE_DAYS
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrashConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_auto_purge_days")]
    pub auto_purge_days: u32,
}

impl Default for TrashConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            auto_purge_days: DEFAULT_TRASH_AUTO_PURGE_DAYS,
        }
    }
}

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

pub(crate) struct StagedTrashEntry {
    pub(crate) item: TrashItem,
    pub(crate) trash_dir: PathBuf,
    pub(crate) source_files: Vec<PathBuf>,
}

pub(crate) fn cleanup_source_files(paths: &[PathBuf]) {
    for path in paths {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }
}

impl WorkspaceStore {
    pub(crate) fn stage_chapter_trash_entry(
        &self,
        book_id: &str,
        book_title: &str,
        ch: ChapterMeta,
    ) -> PaperkiteResult<StagedTrashEntry> {
        let trash_id = new_prefixed_id("tr");
        let item_dir = self.trash_dir().join(&trash_id);
        let res = (|| -> PaperkiteResult<StagedTrashEntry> {
            fs::create_dir_all(&item_dir)?;

            let mut source_files = Vec::new();
            let ch_path = self.chapter_path(book_id, &ch.id)?;
            let content = if ch_path.exists() {
                source_files.push(ch_path.clone());
                fs::read(&ch_path)?
            } else {
                Vec::new()
            };
            atomic_write_bytes(&item_dir.join("content.txt"), &content)?;

            let outline_path = self.outline_path(
                book_id,
                &OutlineScope::Chapter {
                    chapter_id: ch.id.clone(),
                },
            )?;
            if outline_path.exists() {
                let outline_bytes = fs::read(&outline_path)?;
                atomic_write_bytes(&item_dir.join("outline.md"), &outline_bytes)?;
                source_files.push(outline_path);
            }

            let item = TrashItem {
                schema_version: SCHEMA_VERSION,
                id: trash_id,
                kind: TrashItemKind::Chapter,
                title: ch.title.clone(),
                book_id: Some(book_id.to_string()),
                book_title: Some(book_title.to_string()),
                deleted_at: Utc::now(),
                chapter_meta: Some(ch),
                book_summary: None,
            };
            atomic_write_json(&item_dir.join("meta.json"), &item)?;
            Ok(StagedTrashEntry {
                item,
                trash_dir: item_dir.clone(),
                source_files,
            })
        })();
        if res.is_err() {
            let _ = fs::remove_dir_all(&item_dir);
        }
        res
    }

    pub fn move_book_to_trash(&self, book_id: &str) -> PaperkiteResult<TrashItem> {
        let book_lock = self.book_mutex(book_id)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ws_guard = self.lock_workspace();

        crate::sync::conflict::ensure_no_conflict_in_book(self.root(), book_id)?;

        let book = self.get_book_tree(book_id)?;
        let mut ws: crate::models::workspace::WorkspaceIndex =
            read_json_file(&self.workspace_index_path())?;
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
        let pending_meta_path = item_dir.join(".meta.pending.json");
        let final_meta_path = item_dir.join("meta.json");
        if let Err(err) = atomic_write_json(&pending_meta_path, &item) {
            let _ = fs::remove_dir_all(&item_dir);
            return Err(err);
        }

        let src_dir = self.book_dir(book_id)?;
        let dst_dir = item_dir.join("book");
        if let Err(err) = fs::rename(&src_dir, &dst_dir) {
            let _ = fs::remove_dir_all(&item_dir);
            return Err(err.into());
        }

        if let Err(err) = fs::rename(&pending_meta_path, &final_meta_path) {
            if fs::rename(&dst_dir, &src_dir).is_ok() {
                let _ = fs::remove_dir_all(&item_dir);
            }
            return Err(err.into());
        }

        ws.books.retain(|b| b.id != book_id);
        if let Err(err) = self.save_workspace_unlocked(&ws) {
            if fs::rename(&dst_dir, &src_dir).is_ok() {
                let _ = fs::remove_dir_all(&item_dir);
            }
            return Err(err);
        }

        Ok(item)
    }

    pub fn move_chapter_to_trash(
        &self,
        book_id: &str,
        chapter_id: &str,
    ) -> PaperkiteResult<TrashItem> {
        let (item, total_words) = {
            let book_lock = self.book_mutex(book_id)?;
            let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::sync::conflict::ensure_no_conflict_for_paths(
                self.root(),
                &[
                    format!("books/{book_id}/chapters/{chapter_id}.txt"),
                    format!("books/{book_id}/outlines/chap_{chapter_id}.md"),
                ],
                "该章节（含章纲）",
            )?;
            let mut book = self.get_book_tree(book_id)?;
            let idx = book
                .chapters
                .iter()
                .position(|c| c.id == chapter_id)
                .ok_or_else(|| PaperkiteError::NotFound(format!("chapter {chapter_id}")))?;
            let ch = book.chapters.remove(idx);
            let removed_words = ch.word_count;
            let book_title = book.title.clone();
            let staged = self.stage_chapter_trash_entry(book_id, &book_title, ch)?;

            book.updated_at = Utc::now();
            if let Err(err) = self.save_book_tree_unlocked(&book) {
                let _ = fs::remove_dir_all(&staged.trash_dir);
                return Err(err);
            }
            cleanup_source_files(&staged.source_files);
            let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
            if removed_words > 0 {
                if let Err(err) =
                    self.record_daily_delta_unlocked(book_id, -(removed_words as i64), total_words, 0)
                {
                    crate::logging::log_backend_warn(
                        "storage:trash",
                        &format!("章节移入回收站更新当日字数统计失败 ({book_id}): {err}"),
                    );
                }
            }
            (staged.item, total_words)
        };
        let _ = self.sync_book_summary_words(book_id, total_words);
        Ok(item)
    }

    pub fn move_entity_to_trash(
        &self,
        book_id: &str,
        entity_id: &str,
    ) -> PaperkiteResult<TrashItem> {
        let book_lock = self.book_mutex(book_id)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ws_guard = self.lock_workspace();

        crate::sync::conflict::ensure_no_conflict_for_paths(
            self.root(),
            &[format!("books/{book_id}/entities/{entity_id}.json")],
            "该设定卡",
        )?;

        let book = self.get_book_tree(book_id)?;
        let entity_path = self.entity_path(book_id, entity_id)?;
        let card: EntityCard = read_json_file(&entity_path)?;

        let trash_id = new_prefixed_id("tr");
        let item_dir = self.trash_dir().join(&trash_id);
        let item = TrashItem {
            schema_version: SCHEMA_VERSION,
            id: trash_id,
            kind: TrashItemKind::Entity,
            title: card.name.clone(),
            book_id: Some(book_id.to_string()),
            book_title: Some(book.title),
            deleted_at: Utc::now(),
            chapter_meta: None,
            book_summary: None,
        };
        let stage_res = (|| -> PaperkiteResult<()> {
            fs::create_dir_all(&item_dir)?;
            atomic_write_json(&item_dir.join("entity.json"), &card)?;
            atomic_write_json(&item_dir.join("meta.json"), &item)?;
            Ok(())
        })();
        if let Err(err) = stage_res {
            let _ = fs::remove_dir_all(&item_dir);
            return Err(err);
        }
        if let Err(err) = fs::remove_file(&entity_path) {
            let _ = fs::remove_dir_all(&item_dir);
            return Err(PaperkiteError::Io(err));
        }
        Ok(item)
    }

    pub fn move_note_to_trash(
        &self,
        _scope: &NoteScope,
        book_id: Option<&str>,
        note_id: &str,
    ) -> PaperkiteResult<TrashItem> {
        let bid = book_id
            .ok_or_else(|| PaperkiteError::InvalidInput("删除本书笔记时缺少 bookId".into()))?;
        let book_lock = self.book_mutex(bid)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ws_guard = self.lock_workspace();

        crate::sync::conflict::ensure_no_conflict_for_paths(
            self.root(),
            &[format!("books/{bid}/notes/{note_id}.json")],
            "该笔记",
        )?;

        let book = self.get_book_tree(bid)?;
        let path = self.book_note_path(bid, note_id)?;
        let book_title = Some(book.title);

        let note: NoteItem = read_json_file(&path)?;
        let trash_id = new_prefixed_id("tr");
        let item_dir = self.trash_dir().join(&trash_id);
        let item = TrashItem {
            schema_version: SCHEMA_VERSION,
            id: trash_id,
            kind: TrashItemKind::Note,
            title: if note.title.trim().is_empty() {
                "无标题笔记".to_string()
            } else {
                note.title.clone()
            },
            book_id: Some(bid.to_string()),
            book_title,
            deleted_at: Utc::now(),
            chapter_meta: None,
            book_summary: None,
        };
        let stage_res = (|| -> PaperkiteResult<()> {
            fs::create_dir_all(&item_dir)?;
            atomic_write_json(&item_dir.join("note.json"), &note)?;
            atomic_write_json(&item_dir.join("meta.json"), &item)?;
            Ok(())
        })();
        if let Err(err) = stage_res {
            let _ = fs::remove_dir_all(&item_dir);
            return Err(err);
        }
        if let Err(err) = fs::remove_file(&path) {
            let _ = fs::remove_dir_all(&item_dir);
            return Err(PaperkiteError::Io(err));
        }
        Ok(item)
    }

    pub fn get_trash_config(&self) -> PaperkiteResult<TrashConfig> {
        let path = self.trash_config_path();
        if !path.exists() {
            return Ok(TrashConfig::default());
        }
        match read_json_file::<TrashConfig>(&path) {
            Ok(cfg) => Ok(cfg),
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
            Err(_) => Ok(TrashConfig::default()),
        }
    }

    pub fn set_trash_config(&self, auto_purge_days: u32) -> PaperkiteResult<TrashConfig> {
        if !ALLOWED_TRASH_AUTO_PURGE_DAYS.contains(&auto_purge_days) {
            return Err(PaperkiteError::InvalidInput(format!(
                "不支持的回收站保留时长：{auto_purge_days} 天"
            )));
        }
        let cfg = TrashConfig {
            schema_version: SCHEMA_VERSION,
            auto_purge_days,
        };
        {
            let _ws_guard = self.lock_workspace();
            atomic_write_json(&self.trash_config_path(), &cfg)?;
        }
        let _ = self.purge_expired_trash();
        Ok(cfg)
    }

    fn purge_trash_dir_unlocked(&self, item_dir: &Path) -> PaperkiteResult<bool> {
        if !item_dir.exists() {
            return Ok(false);
        }
        let meta_path = item_dir.join("meta.json");
        let meta = if meta_path.exists() {
            match read_json_file::<TrashItem>(&meta_path) {
                Ok(item) => Some(item),
                Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => {
                    return Err(err);
                }
                Err(_) => {
                    // Protect trash directories containing any payload when metadata is corrupted.
                    if has_trash_payload(item_dir) {
                        return Ok(false);
                    }
                    None
                }
            }
        } else {
            // Protect orphaned rollback-preserved directories lacking finalized meta.json.
            if has_trash_payload(item_dir) {
                return Ok(false);
            }
            None
        };
        let note_ref = meta
            .as_ref()
            .and_then(|item| read_trash_note_ref(item_dir, item));
        let entity_ref = meta
            .as_ref()
            .and_then(|item| read_trash_entity_ref(item_dir, item));
        fs::remove_dir_all(item_dir)?;
        if let Some(item) = meta {
            self.cleanup_artifacts_for_trash_item(&item, note_ref, entity_ref);
        }
        Ok(true)
    }

    /// Acquires locks in strict `book -> workspace` order (retrying if `meta.json` changes
    /// before locking) and purges a single trash directory.
    fn purge_trash_item_dir(
        &self,
        item_dir: &Path,
        cutoff: Option<DateTime<Utc>>,
    ) -> PaperkiteResult<bool> {
        const MAX_LOCK_RETRIES: usize = 3;
        for _ in 0..MAX_LOCK_RETRIES {
            if !item_dir.exists() {
                return Ok(false);
            }
            let peeked_book_id = peek_trash_book_id(item_dir);
            let book_lock = match peeked_book_id.as_deref() {
                Some(bid) => Some(self.book_mutex(bid)?),
                None => None,
            };
            let _book_guard = book_lock
                .as_ref()
                .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
            let _ws_guard = self.lock_workspace();

            if !item_dir.exists() {
                return Ok(false);
            }
            if peek_trash_book_id(item_dir) != peeked_book_id {
                continue;
            }
            if let Some(cutoff_ts) = cutoff {
                let meta_path = item_dir.join("meta.json");
                if !meta_path.exists() {
                    return Ok(false);
                }
                let Ok(item) = read_json_file::<TrashItem>(&meta_path) else {
                    return Ok(false);
                };
                if item.deleted_at > cutoff_ts {
                    return Ok(false);
                }
            }
            return self.purge_trash_dir_unlocked(item_dir);
        }
        Ok(false)
    }

    pub fn purge_expired_trash(&self) -> PaperkiteResult<usize> {
        let cfg = self.get_trash_config()?;
        if cfg.auto_purge_days == 0 {
            return Ok(0);
        }
        let cutoff = Utc::now() - Duration::days(i64::from(cfg.auto_purge_days));
        let candidate_dirs = {
            let _ws_guard = self.lock_workspace();
            let dir = self.trash_dir();
            if !dir.exists() {
                return Ok(0);
            }
            let mut dirs = Vec::new();
            for entry in fs::read_dir(&dir)? {
                let path = entry?.path();
                if path.is_dir() && path.join("meta.json").exists() {
                    dirs.push(path);
                }
            }
            dirs
        };
        let mut purged = 0usize;
        for path in candidate_dirs {
            if self.purge_trash_item_dir(&path, Some(cutoff)).unwrap_or(false) {
                purged += 1;
            }
        }
        Ok(purged)
    }

    pub fn list_trash(&self) -> PaperkiteResult<Vec<TrashItem>> {
        let _ = self.purge_expired_trash();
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
        items.sort_by_key(|a| std::cmp::Reverse(a.deleted_at));
        Ok(items)
    }

    pub fn restore_trash_item(&self, trash_id: &str) -> PaperkiteResult<TrashItem> {
        validate_id(trash_id)?;
        let item_dir = self.trash_dir().join(trash_id);
        let meta_path = item_dir.join("meta.json");
        let peek: TrashItem = read_json_file(&meta_path)?;
        let target_book_id = match peek.kind {
            TrashItemKind::Note => peek
                .book_id
                .clone()
                .or_else(|| read_trash_note_ref(&item_dir, &peek).and_then(|(bid, _)| bid))
                .ok_or_else(|| PaperkiteError::InvalidInput("笔记缺少所属书籍 ID".into()))?,
            TrashItemKind::Book => peek
                .book_id
                .clone()
                .ok_or_else(|| PaperkiteError::InvalidInput("损坏的书籍回收站条目".into()))?,
            TrashItemKind::Chapter | TrashItemKind::Entity => peek
                .book_id
                .clone()
                .ok_or_else(|| PaperkiteError::InvalidInput("缺少所属书籍 ID".into()))?,
        };

        let book_lock = self.book_mutex(&target_book_id)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ws_guard = self.lock_workspace();

        // Re-check inside lock to avoid racing with `purge_expired_trash` / `empty_trash`.
        if !meta_path.exists() {
            return Err(PaperkiteError::NotFound(format!("trash item {trash_id}")));
        }
        let item: TrashItem = read_json_file(&meta_path)?;

        match item.kind {
            TrashItemKind::Book => {
                let bid = target_book_id.as_str();
                let dst = self.book_dir(bid)?;
                if dst.exists() {
                    return Err(PaperkiteError::InvalidInput("目标书籍目录已存在".into()));
                }
                let src_book_dir = item_dir.join("book");
                fs::rename(&src_book_dir, &dst)?;

                let restore_ws_res = (|| -> PaperkiteResult<()> {
                    let book = self.get_book_tree(bid)?;
                    let mut ws: crate::models::workspace::WorkspaceIndex =
                        read_json_file(&self.workspace_index_path())?;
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
                        self.save_workspace_unlocked(&ws)?;
                    }
                    Ok(())
                })();
                if let Err(err) = restore_ws_res {
                    let _ = fs::rename(&dst, &src_book_dir);
                    return Err(err);
                }
            }
            TrashItemKind::Chapter => {
                let bid = target_book_id.as_str();
                let mut ch = item
                    .chapter_meta
                    .clone()
                    .ok_or_else(|| PaperkiteError::InvalidInput("缺少章节元数据".into()))?;
                let mut book = self.get_book_tree(bid)?;
                if book.chapters.iter().any(|c| c.id == ch.id) {
                    return Err(PaperkiteError::InvalidInput(
                        "该章节已存在，无需重复恢复".into(),
                    ));
                }

                // Fall back to root chapter if the original volume was deleted.
                if let Some(ref vid) = ch.volume_id {
                    if !book.volumes.iter().any(|v| &v.id == vid) {
                        ch.volume_id = None;
                    }
                }
                let content_path = item_dir.join("content.txt");
                let content = fs::read(&content_path).map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        PaperkiteError::NotFound(format!(
                            "回收站章节正文文件缺失：{}",
                            ch.title
                        ))
                    } else {
                        PaperkiteError::Io(e)
                    }
                })?;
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

                let restored_words = ch.word_count;
                ch.updated_at = Utc::now();
                book.chapters.push(ch);
                book.updated_at = Utc::now();
                self.save_book_tree_unlocked(&book)?;
                let total_words = book.chapters.iter().map(|c| c.word_count).sum();
                if restored_words > 0 {
                    if let Err(err) =
                        self.record_daily_delta_unlocked(bid, restored_words as i64, total_words, 0)
                    {
                        crate::logging::log_backend_warn(
                            "storage:trash",
                            &format!("恢复章节更新当日字数统计失败 ({bid}): {err}"),
                        );
                    }
                }
                let _ = self.sync_book_summary_words_unlocked(bid, total_words);
            }
            TrashItemKind::Entity => {
                let bid = target_book_id.as_str();
                let _ = self.get_book_tree(bid)?;
                let card: EntityCard = read_json_file(&item_dir.join("entity.json"))?;
                let dst = self.entity_path(bid, &card.id)?;
                if dst.exists() {
                    return Err(PaperkiteError::InvalidInput(
                        "该设定已存在，无法直接覆盖恢复".into(),
                    ));
                }
                atomic_write_json(&dst, &card)?;
            }
            TrashItemKind::Note => {
                let bid = target_book_id.as_str();
                let _ = self.get_book_tree(bid)?;
                let note: NoteItem = read_json_file(&item_dir.join("note.json"))?;
                let dst = self.book_note_path(bid, &note.id)?;
                if dst.exists() {
                    return Err(PaperkiteError::InvalidInput(
                        "该笔记已存在，无法直接覆盖恢复".into(),
                    ));
                }
                atomic_write_json(&dst, &note)?;
            }
        }

        // Delete meta.json before removing the directory so a partial cleanup failure
        // never leaves stale metadata that could later purge the restored item's live artifacts.
        let _ = fs::remove_file(&meta_path);
        let _ = fs::remove_dir_all(&item_dir);
        Ok(item)
    }

    pub fn purge_trash_item(&self, trash_id: &str) -> PaperkiteResult<()> {
        validate_id(trash_id)?;
        let item_dir = self.trash_dir().join(trash_id);
        let _ = self.purge_trash_item_dir(&item_dir, None)?;
        Ok(())
    }

    pub fn empty_trash(&self) -> PaperkiteResult<()> {
        let entries = {
            let _ws_guard = self.lock_workspace();
            let dir = self.trash_dir();
            if !dir.exists() {
                return Ok(());
            }
            let mut list = Vec::new();
            for entry in fs::read_dir(&dir)? {
                let path = entry?.path();
                list.push((path.is_dir(), path));
            }
            list
        };
        for (is_dir, path) in entries {
            if is_dir {
                let _ = self.purge_trash_item_dir(&path, None);
            } else {
                let _ws_guard = self.lock_workspace();
                if path.is_file() {
                    let _ = fs::remove_file(path);
                }
            }
        }
        Ok(())
    }

    fn cleanup_artifacts_for_trash_item(
        &self,
        item: &TrashItem,
        note_ref: Option<(Option<String>, String)>,
        entity_ref: Option<String>,
    ) {
        match item.kind {
            TrashItemKind::Book => {
                if let Some(ref bid) = item.book_id {
                    let live_exists = self.book_dir(bid).map(|p| p.exists()).unwrap_or(true);
                    if !live_exists {
                        let _ = self.remove_book_snapshots(bid);
                        let _ = self.remove_sync_book_base(bid);
                    }
                }
            }
            TrashItemKind::Chapter => {
                if let (Some(ref bid), Some(ref ch)) = (&item.book_id, &item.chapter_meta) {
                    let book_exists = self.book_dir(bid).map(|p| p.exists()).unwrap_or(true);
                    let live_chapter_exists = if !book_exists {
                        false
                    } else {
                        match self.get_book_tree(bid) {
                            Ok(book) => book.chapters.iter().any(|c| c.id == ch.id),
                            Err(_) => true, // Fail-closed when book.json cannot be read.
                        }
                    };
                    if !live_chapter_exists {
                        let _ = self.remove_target_snapshots(bid, &SnapshotTarget::chapter(&ch.id));
                        let _ = self.remove_target_snapshots(
                            bid,
                            &SnapshotTarget::outline_from_scope(&OutlineScope::Chapter {
                                chapter_id: ch.id.clone(),
                            }),
                        );
                    }
                }
            }
            TrashItemKind::Note => {
                if let Some((note_book_id, note_id)) = note_ref {
                    if let Some(bid) = note_book_id.as_deref().or(item.book_id.as_deref()) {
                        let live_exists = self
                            .book_note_path(bid, &note_id)
                            .map(|p| p.exists())
                            .unwrap_or(true);
                        if !live_exists {
                            let _ =
                                self.remove_target_snapshots(bid, &SnapshotTarget::note(&note_id));
                        }
                    }
                }
            }
            TrashItemKind::Entity => {
                if let (Some(ref bid), Some(entity_id)) = (&item.book_id, entity_ref) {
                    let live_exists = self
                        .entity_path(bid, &entity_id)
                        .map(|p| p.exists())
                        .unwrap_or(true);
                    if !live_exists {
                        let _ =
                            self.remove_target_snapshots(bid, &SnapshotTarget::entity(&entity_id));
                    }
                }
            }
        }
    }
}

fn has_trash_payload(item_dir: &Path) -> bool {
    const KNOWN_PAYLOADS: &[&str] = &["book", "content.txt", "outline.md", "entity.json", "note.json"];
    if KNOWN_PAYLOADS.iter().any(|name| item_dir.join(name).exists()) {
        return true;
    }
    if let Ok(entries) = fs::read_dir(item_dir) {
        for entry in entries.flatten() {
            if entry.file_name() == "meta.json" {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() || meta.len() > 0 {
                    return true;
                }
            }
        }
    }
    false
}

fn peek_trash_book_id(item_dir: &Path) -> Option<String> {
    let meta_path = item_dir.join("meta.json");
    if !meta_path.exists() {
        return None;
    }
    let item = read_json_file::<TrashItem>(&meta_path).ok()?;
    let bid = if item.kind == TrashItemKind::Note {
        read_trash_note_ref(item_dir, &item)
            .and_then(|(note_bid, _)| note_bid)
            .or(item.book_id)
    } else {
        item.book_id
    };
    bid.filter(|id| validate_id(id).is_ok())
}

fn read_trash_note_ref(
    item_dir: &Path,
    item: &TrashItem,
) -> Option<(Option<String>, String)> {
    if item.kind != TrashItemKind::Note {
        return None;
    }
    read_json_file::<NoteItem>(&item_dir.join("note.json"))
        .ok()
        .map(|note| (note.book_id, note.id))
}

fn read_trash_entity_ref(item_dir: &Path, item: &TrashItem) -> Option<String> {
    if item.kind != TrashItemKind::Entity {
        return None;
    }
    read_json_file::<EntityCard>(&item_dir.join("entity.json"))
        .ok()
        .map(|card| card.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ulid::Ulid;

    fn write_dummy_trash_item(store: &WorkspaceStore, id: &str, deleted_at: DateTime<Utc>) {
        let item_dir = store.trash_dir().join(id);
        fs::create_dir_all(&item_dir).unwrap();
        let item = TrashItem {
            schema_version: SCHEMA_VERSION,
            id: id.to_string(),
            kind: TrashItemKind::Note,
            title: format!("测试条目 {id}"),
            book_id: None,
            book_title: None,
            deleted_at,
            chapter_meta: None,
            book_summary: None,
        };
        atomic_write_json(&item_dir.join("meta.json"), &item).unwrap();
    }

    #[test]
    fn trash_config_defaults_and_auto_purge_respect_retention_days() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_cfg_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let default_cfg = store.get_trash_config().unwrap();
        assert_eq!(default_cfg.auto_purge_days, DEFAULT_TRASH_AUTO_PURGE_DAYS);

        let now = Utc::now();
        write_dummy_trash_item(&store, "tr_old40", now - Duration::days(40));
        write_dummy_trash_item(&store, "tr_mid10", now - Duration::days(10));
        write_dummy_trash_item(&store, "tr_new02", now - Duration::days(2));

        // Default 30 days: tr_old40 is purged on list_trash, others stay
        let remaining = store.list_trash().unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().all(|i| i.id != "tr_old40"));

        // Shorten to 7 days: tr_mid10 is immediately purged, tr_new02 remains
        let cfg7 = store.set_trash_config(7).unwrap();
        assert_eq!(cfg7.auto_purge_days, 7);
        let remaining7 = store.list_trash().unwrap();
        assert_eq!(remaining7.len(), 1);
        assert_eq!(remaining7[0].id, "tr_new02");

        // Disable auto-purge (0 days): even 200-day-old items are preserved
        let cfg0 = store.set_trash_config(0).unwrap();
        assert_eq!(cfg0.auto_purge_days, 0);
        write_dummy_trash_item(&store, "tr_ancient", now - Duration::days(200));
        assert_eq!(store.purge_expired_trash().unwrap(), 0);
        assert_eq!(store.list_trash().unwrap().len(), 2);

        // Reject unsupported retention option
        assert!(store.set_trash_config(5).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn purging_trash_items_cleans_orphan_snapshots() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_snap_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let book1 = store
            .create_book("测试作品甲".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book1.id, None, "第一章".into(), Some("正文内容".into()))
            .unwrap();
        let ch_outline_scope = OutlineScope::Chapter {
            chapter_id: ch.id.clone(),
        };
        store
            .save_outline(&book1.id, ch_outline_scope.clone(), "章纲内容".into())
            .unwrap();
        store
            .maybe_create_snapshot(&book1.id, &ch.id, "正文快照", true, "manual")
            .unwrap();
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(book1.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "笔记正文".into(),
                extensions: crate::models::Extensions::new(),
            })
            .unwrap();

        let ch_snap_dir = store.snapshots_dir(&book1.id, &ch.id).unwrap();
        let ch_outline_snap_dir = store
            .target_snapshots_dir(&book1.id, &SnapshotTarget::outline_from_scope(&ch_outline_scope))
            .unwrap();
        let note_snap_dir = store
            .target_snapshots_dir(&book1.id, &SnapshotTarget::note(&note.id))
            .unwrap();
        assert!(ch_snap_dir.exists());
        assert!(ch_outline_snap_dir.exists());
        assert!(note_snap_dir.exists());

        // Purge chapter -> removes chapter + chapter outline snapshots, keeps note snapshots.
        let tr_ch = store.move_chapter_to_trash(&book1.id, &ch.id).unwrap();
        store.purge_trash_item(&tr_ch.id).unwrap();
        assert!(!ch_snap_dir.exists());
        assert!(!ch_outline_snap_dir.exists());
        assert!(note_snap_dir.exists());

        // Empty trash removes note snapshots.
        let _tr_note = store
            .move_note_to_trash(&NoteScope::Book, Some(&book1.id), &note.id)
            .unwrap();
        store.empty_trash().unwrap();
        assert!(!note_snap_dir.exists());

        // Purge expired book removes entire book snapshots directory.
        let book2 = store
            .create_book("测试作品乙".into(), "".into(), "".into())
            .unwrap();
        let ch2 = store
            .create_chapter(&book2.id, None, "第一章".into(), Some("乙正文".into()))
            .unwrap();
        store
            .maybe_create_snapshot(&book2.id, &ch2.id, "乙正文快照", true, "manual")
            .unwrap();
        let book2_snap_dir = store.book_snapshots_dir(&book2.id).unwrap();
        assert!(book2_snap_dir.exists());

        let tr_book = store.move_book_to_trash(&book2.id).unwrap();
        let meta_path = store.trash_dir().join(&tr_book.id).join("meta.json");
        let mut meta: TrashItem = read_json_file(&meta_path).unwrap();
        meta.deleted_at = Utc::now() - Duration::days(60);
        atomic_write_json(&meta_path, &meta).unwrap();

        let purged = store.purge_expired_trash().unwrap();
        assert_eq!(purged, 1);
        assert!(!book2_snap_dir.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_trash_entity_and_note_refuse_overwrite_and_empty_trash_protects_orphan_book() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_guard_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();

        // 1. Entity restore refuses to overwrite an existing live entity with the same ID.
        let ent = store
            .save_entity(
                &book.id,
                crate::storage::entity::SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "旧设定".into(),
                    tags: vec![],
                    extensions: crate::models::Extensions::new(),
                },
            )
            .unwrap();
        let tr_ent = store.move_entity_to_trash(&book.id, &ent.id).unwrap();
        let mut live_ent = ent.clone();
        live_ent.detail_markdown = "线上新设定".into();
        atomic_write_json(&store.entity_path(&book.id, &ent.id).unwrap(), &live_ent).unwrap();
        let ent_err = store.restore_trash_item(&tr_ent.id).unwrap_err();
        assert!(matches!(ent_err, PaperkiteError::InvalidInput(_)));
        assert_eq!(
            store.list_entities(&book.id).unwrap()[0].detail_markdown,
            "线上新设定"
        );
        assert!(store.trash_dir().join(&tr_ent.id).exists());

        // 2. Note restore refuses to overwrite an existing live note with the same ID.
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "旧笔记".into(),
                extensions: crate::models::Extensions::new(),
            })
            .unwrap();
        let tr_note = store
            .move_note_to_trash(&NoteScope::Book, Some(&book.id), &note.id)
            .unwrap();
        let mut live_note = note.clone();
        live_note.content = "线上新笔记".into();
        atomic_write_json(&store.book_note_path(&book.id, &note.id).unwrap(), &live_note).unwrap();
        let note_err = store.restore_trash_item(&tr_note.id).unwrap_err();
        assert!(matches!(note_err, PaperkiteError::InvalidInput(_)));
        assert_eq!(
            store.list_notes(NoteScope::Book, Some(&book.id)).unwrap()[0].content,
            "线上新笔记"
        );
        assert!(store.trash_dir().join(&tr_note.id).exists());

        // 3. empty_trash skips an orphaned rollback-preserved book directory lacking meta.json.
        let orphan_book_dir = store.trash_dir().join("tr_orphan_book").join("book");
        fs::create_dir_all(&orphan_book_dir).unwrap();
        fs::write(orphan_book_dir.join("book.json"), b"{}").unwrap();
        store.empty_trash().unwrap();
        assert!(
            orphan_book_dir.join("book.json").exists(),
            "orphaned book directory without meta.json must be protected"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn purge_and_empty_trash_protect_future_schema_and_corrupt_meta_book_dirs() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_future_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let future_dir = store.trash_dir().join("tr_future");
        fs::create_dir_all(&future_dir).unwrap();
        fs::write(
            future_dir.join("meta.json"),
            r#"{"schemaVersion": 999, "id": "tr_future", "kind": "note", "title": "高版本条目", "deletedAt": "2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();

        let corrupt_book_dir = store.trash_dir().join("tr_corrupt_book");
        fs::create_dir_all(corrupt_book_dir.join("book")).unwrap();
        fs::write(corrupt_book_dir.join("meta.json"), "{corrupt-json").unwrap();
        fs::write(corrupt_book_dir.join("book").join("book.json"), b"{}").unwrap();

        let err = store.purge_trash_item("tr_future").unwrap_err();
        assert!(
            matches!(err, PaperkiteError::UnsupportedSchemaVersion { found: 999, .. }),
            "got {err:?}"
        );
        assert!(future_dir.exists(), "future schema trash dir must be preserved");

        store.purge_trash_item("tr_corrupt_book").unwrap();
        assert!(
            corrupt_book_dir.join("book").join("book.json").exists(),
            "corrupt meta book dir must be preserved"
        );

        store.empty_trash().unwrap();
        assert!(future_dir.exists(), "empty_trash must skip future schema dir");
        assert!(
            corrupt_book_dir.join("book").join("book.json").exists(),
            "empty_trash must skip corrupt meta book dir"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_artifacts_preserves_live_same_id_snapshots_and_sync_base() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_same_id_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文内容".into()))
            .unwrap();
        let ch_outline_scope = OutlineScope::Chapter {
            chapter_id: ch.id.clone(),
        };
        store
            .save_outline(&book.id, ch_outline_scope.clone(), "章纲内容".into())
            .unwrap();
        store
            .maybe_create_snapshot(&book.id, &ch.id, "正文快照", true, "manual")
            .unwrap();
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "笔记正文".into(),
                extensions: crate::models::Extensions::new(),
            })
            .unwrap();

        let ch_snap_dir = store.snapshots_dir(&book.id, &ch.id).unwrap();
        let ch_outline_snap_dir = store
            .target_snapshots_dir(&book.id, &SnapshotTarget::outline_from_scope(&ch_outline_scope))
            .unwrap();
        let note_snap_dir = store
            .target_snapshots_dir(&book.id, &SnapshotTarget::note(&note.id))
            .unwrap();
        let sync_base_path = store.sync_book_base_path(&book.id).unwrap();
        atomic_write_json(&sync_base_path, &store.get_book_tree(&book.id).unwrap()).unwrap();

        // 1. Trash note, recreate live note with the same ID, then purge trash -> snapshot preserved.
        let tr_note = store
            .move_note_to_trash(&NoteScope::Book, Some(&book.id), &note.id)
            .unwrap();
        let mut live_note = note.clone();
        live_note.content = "线上同ID笔记".into();
        atomic_write_json(&store.book_note_path(&book.id, &note.id).unwrap(), &live_note).unwrap();
        store.purge_trash_item(&tr_note.id).unwrap();
        assert!(note_snap_dir.exists(), "live note snapshot must be preserved");

        // 2. Trash chapter, recreate live chapter entry with same ID, then purge trash -> snapshots preserved.
        let tr_ch = store.move_chapter_to_trash(&book.id, &ch.id).unwrap();
        let mut live_book = store.get_book_tree(&book.id).unwrap();
        live_book.chapters.push(ch.clone());
        atomic_write_json(&store.book_meta_path(&book.id).unwrap(), &live_book).unwrap();
        store.purge_trash_item(&tr_ch.id).unwrap();
        assert!(ch_snap_dir.exists(), "live chapter snapshot must be preserved");
        assert!(
            ch_outline_snap_dir.exists(),
            "live chapter outline snapshot must be preserved"
        );

        // 3. Trash book, recreate live book dir with same ID, then purge trash -> book snapshots & sync base preserved.
        let tr_book = store.move_book_to_trash(&book.id).unwrap();
        fs::create_dir_all(store.book_dir(&book.id).unwrap()).unwrap();
        store.purge_trash_item(&tr_book.id).unwrap();
        assert!(
            store.book_snapshots_dir(&book.id).unwrap().exists(),
            "live book snapshots must be preserved"
        );
        assert!(
            sync_base_path.exists(),
            "live book sync base must be preserved"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_or_missing_meta_protects_all_trash_payload_types_and_allows_empty_shell_cleanup() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_payload_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let cases = [
            ("tr_miss_book", false, "book/book.json", b"{}".as_slice()),
            ("tr_miss_ch", false, "content.txt", b"".as_slice()),
            ("tr_corrupt_outline", true, "outline.md", b"# outline".as_slice()),
            ("tr_corrupt_entity", true, "entity.json", b"{}".as_slice()),
            ("tr_corrupt_note", true, "note.json", b"{}".as_slice()),
            ("tr_corrupt_other", true, "extra.bin", b"data".as_slice()),
        ];

        for (id, write_corrupt_meta, rel_file, content) in cases {
            let dir = store.trash_dir().join(id);
            let file_path = dir.join(rel_file);
            fs::create_dir_all(file_path.parent().unwrap()).unwrap();
            fs::write(&file_path, content).unwrap();
            if write_corrupt_meta {
                fs::write(dir.join("meta.json"), "{bad-json").unwrap();
            }
            store.purge_trash_item(id).unwrap();
            assert!(
                file_path.exists(),
                "payload {rel_file} in {id} must be protected when meta is missing/corrupt"
            );
        }

        // Empty shell dir with corrupt meta.json and no payload can be purged cleanly.
        let shell_dir = store.trash_dir().join("tr_empty_shell");
        fs::create_dir_all(&shell_dir).unwrap();
        fs::write(shell_dir.join("meta.json"), "{bad-json").unwrap();
        store.purge_trash_item("tr_empty_shell").unwrap();
        assert!(!shell_dir.exists());

        // empty_trash also protects all payload-bearing dirs.
        store.empty_trash().unwrap();
        for (id, _, rel_file, _) in cases {
            assert!(
                store.trash_dir().join(id).join(rel_file).exists(),
                "empty_trash must preserve {id}/{rel_file}"
            );
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn purge_and_empty_trash_respect_book_lock_order() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_lock_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文".into()))
            .unwrap();
        store
            .maybe_create_snapshot(&book.id, &ch.id, "快照", true, "manual")
            .unwrap();
        let tr_ch = store.move_chapter_to_trash(&book.id, &ch.id).unwrap();

        // Hold workspace lock is NOT allowed while purging with book_lock,
        // and holding book_lock blocks purge until released (proving purge acquires book_lock first).
        let book_mutex = store.book_mutex(&book.id).unwrap();
        let guard = book_mutex.lock().unwrap();
        let store_clone = store.clone();
        let tr_id = tr_ch.id.clone();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done_clone = done.clone();

        let handle = std::thread::spawn(move || {
            store_clone.purge_trash_item(&tr_id).unwrap();
            done_clone.store(true, std::sync::atomic::Ordering::SeqCst);
        });

        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(
            !done.load(std::sync::atomic::Ordering::SeqCst),
            "purge_trash_item must wait for book_lock before proceeding"
        );
        drop(guard);
        handle.join().unwrap();
        assert!(done.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!store.trash_dir().join(&tr_ch.id).exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn daily_stats_update_on_chapter_trash_volume_delete_and_restore() {
        let root = std::env::temp_dir().join(format!("paperkite_trash_stats_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let book = store
            .create_book("统计测试作品".into(), "".into(), "".into())
            .unwrap();
        let vol_keep = store.create_volume(&book.id, "保留分卷".into()).unwrap();
        let vol_del = store.create_volume(&book.id, "删除分卷".into()).unwrap();

        // 10 chars, 20 chars, 30 chars
        let ch1 = store
            .create_chapter(&book.id, None, "第一章".into(), Some("字".repeat(10)))
            .unwrap();
        let _ch2 = store
            .create_chapter(
                &book.id,
                Some(vol_keep.id.clone()),
                "第二章".into(),
                Some("字".repeat(20)),
            )
            .unwrap();
        let _ch3 = store
            .create_chapter(
                &book.id,
                Some(vol_del.id.clone()),
                "第三章".into(),
                Some("字".repeat(30)),
            )
            .unwrap();

        let stats = store.get_daily_stats(&book.id).unwrap();
        assert_eq!(stats.entries[0].total_words, 60);
        assert_eq!(stats.entries[0].net_words, 60);

        // Move chapter 1 (10 words) to trash -> both total_words and net_words drop by 10.
        let tr_ch1 = store.move_chapter_to_trash(&book.id, &ch1.id).unwrap();
        let stats = store.get_daily_stats(&book.id).unwrap();
        assert_eq!(stats.entries[0].total_words, 50);
        assert_eq!(stats.entries[0].net_words, 50);

        // Delete volume without deleting chapters -> stats unchanged.
        store.delete_volume(&book.id, &vol_keep.id, false).unwrap();
        let stats = store.get_daily_stats(&book.id).unwrap();
        assert_eq!(stats.entries[0].total_words, 50);
        assert_eq!(stats.entries[0].net_words, 50);

        // Delete volume with chapters (30 words) -> both total_words and net_words drop by 30.
        store.delete_volume(&book.id, &vol_del.id, true).unwrap();
        let stats = store.get_daily_stats(&book.id).unwrap();
        assert_eq!(stats.entries[0].total_words, 20);
        assert_eq!(stats.entries[0].net_words, 20);

        // Restore chapter 1 (10 words) -> both total_words and net_words rise by 10.
        store.restore_trash_item(&tr_ch1.id).unwrap();
        let stats = store.get_daily_stats(&book.id).unwrap();
        assert_eq!(stats.entries[0].total_words, 30);
        assert_eq!(stats.entries[0].net_words, 30);

        let _ = fs::remove_dir_all(&root);
    }
}
