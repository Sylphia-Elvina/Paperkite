use std::collections::HashMap;
use std::fs;
use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, ChapterFormat, ChapterMeta, OutlineScope, VolumeMeta};
use crate::models::stats::{DailyStatsEntry, DailyStatsLog};
use crate::models::{Extensions, SCHEMA_VERSION};
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{
    atomic_write_bytes, atomic_write_json, count_novel_words, new_prefixed_id, read_json_file,
    WorkspaceStore,
};
use crate::util::normalize_line_endings;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterContent {
    pub book_id: String,
    pub chapter_id: String,
    pub content: String,
    pub word_count: usize,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveChapterResult {
    pub chapter: ChapterMeta,
    pub total_book_words: usize,
    pub today_net_words: i64,
    pub snapshot_created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeOrderItem {
    pub id: String,
    pub order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterOrderItem {
    pub id: String,
    pub volume_id: Option<String>,
    pub order: i32,
}

impl WorkspaceStore {
    pub fn get_book_tree(&self, book_id: &str) -> PaperkiteResult<BookMeta> {
        read_json_file(&self.book_meta_path(book_id)?)
    }

    pub(crate) fn save_book_tree_unlocked(&self, book: &BookMeta) -> PaperkiteResult<()> {
        atomic_write_json(&self.book_meta_path(&book.id)?, book)
    }

    pub fn save_book_tree(&self, book: &BookMeta) -> PaperkiteResult<()> {
        let book_lock = self.book_mutex(&book.id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.save_book_tree_unlocked(book)
    }

    pub fn create_volume(&self, book_id: &str, title: String) -> PaperkiteResult<VolumeMeta> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(PaperkiteError::InvalidInput("分卷名不能为空".into()));
        }
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = self.get_book_tree(book_id)?;
        let next_order = book.volumes.iter().map(|v| v.order).max().unwrap_or(-1) + 1;
        let vol = VolumeMeta {
            id: new_prefixed_id("vol"),
            title: trimmed.to_string(),
            order: next_order,
            collapsed: false,
        };
        book.volumes.push(vol.clone());
        book.updated_at = Utc::now();
        self.save_book_tree_unlocked(&book)?;
        Ok(vol)
    }

    pub fn update_volume(
        &self,
        book_id: &str,
        volume_id: &str,
        title: Option<String>,
        collapsed: Option<bool>,
    ) -> PaperkiteResult<VolumeMeta> {
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = self.get_book_tree(book_id)?;
        let vol = book
            .volumes
            .iter_mut()
            .find(|v| v.id == volume_id)
            .ok_or_else(|| PaperkiteError::NotFound(format!("volume {volume_id}")))?;

        if let Some(t) = title {
            let trimmed = t.trim();
            if trimmed.is_empty() {
                return Err(PaperkiteError::InvalidInput("分卷名不能为空".into()));
            }
            vol.title = trimmed.to_string();
        }
        if let Some(c) = collapsed {
            vol.collapsed = c;
        }
        let updated = vol.clone();
        book.updated_at = Utc::now();
        self.save_book_tree_unlocked(&book)?;
        Ok(updated)
    }

    pub fn delete_volume(
        &self,
        book_id: &str,
        volume_id: &str,
        delete_chapters: bool,
    ) -> PaperkiteResult<BookMeta> {
        let (book, total_words) = {
            let book_lock = self.book_mutex(book_id);
            let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut book = self.get_book_tree(book_id)?;
            if !book.volumes.iter().any(|v| v.id == volume_id) {
                return Err(PaperkiteError::NotFound(format!("volume {volume_id}")));
            }

            if delete_chapters {
                let book_title = book.title.clone();
                let mut kept = Vec::with_capacity(book.chapters.len());
                for ch in book.chapters.drain(..) {
                    if ch.volume_id.as_deref() == Some(volume_id) {
                        self.write_chapter_trash_entry(book_id, &book_title, ch)?;
                    } else {
                        kept.push(ch);
                    }
                }
                book.chapters = kept;
            } else {
                let mut next_root_order = book
                    .chapters
                    .iter()
                    .filter(|c| c.volume_id.is_none())
                    .map(|c| c.order)
                    .max()
                    .unwrap_or(-1)
                    + 1;
                for ch in &mut book.chapters {
                    if ch.volume_id.as_deref() == Some(volume_id) {
                        ch.volume_id = None;
                        ch.order = next_root_order;
                        next_root_order += 1;
                    }
                }
            }

            book.volumes.retain(|v| v.id != volume_id);
            book.updated_at = Utc::now();
            self.save_book_tree_unlocked(&book)?;
            let vol_outline_scope = OutlineScope::Volume {
                volume_id: volume_id.to_string(),
            };
            if let Ok(outline_path) = self.outline_path(book_id, &vol_outline_scope) {
                if outline_path.exists() {
                    let _ = fs::remove_file(&outline_path);
                }
            }
            let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
            (book, total_words)
        };

        let _ = self.sync_book_summary_words(book_id, total_words);
        let vol_outline_scope = OutlineScope::Volume {
            volume_id: volume_id.to_string(),
        };
        let _ = self.remove_target_snapshots(
            book_id,
            &SnapshotTarget::outline_from_scope(&vol_outline_scope),
        );
        Ok(book)
    }

    pub fn create_chapter(
        &self,
        book_id: &str,
        volume_id: Option<String>,
        title: String,
        initial_content: Option<String>,
    ) -> PaperkiteResult<ChapterMeta> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(PaperkiteError::InvalidInput("章节名不能为空".into()));
        }
        let (ch, total_words) = {
            let book_lock = self.book_mutex(book_id);
            let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut book = self.get_book_tree(book_id)?;
            if let Some(ref vid) = volume_id {
                if !book.volumes.iter().any(|v| &v.id == vid) {
                    return Err(PaperkiteError::NotFound(format!("volume {vid}")));
                }
            }

            let next_order = book
                .chapters
                .iter()
                .filter(|c| c.volume_id == volume_id)
                .map(|c| c.order)
                .max()
                .unwrap_or(-1)
                + 1;

            let content = normalize_line_endings(&initial_content.unwrap_or_default());
            let word_count = count_novel_words(&content);
            let now = Utc::now();
            let ch = ChapterMeta {
                id: new_prefixed_id("ch"),
                volume_id,
                title: trimmed.to_string(),
                order: next_order,
                format: ChapterFormat::Plain,
                word_count,
                updated_at: now,
                has_conflict: false,
            };

            atomic_write_bytes(&self.chapter_path(book_id, &ch.id)?, content.as_bytes())?;
            book.chapters.push(ch.clone());
            book.updated_at = now;
            self.save_book_tree_unlocked(&book)?;

            let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
            if word_count > 0 {
                let _ = self.record_daily_delta_unlocked(book_id, word_count as i64, total_words, 0);
            }
            (ch, total_words)
        };
        let _ = self.sync_book_summary_words(book_id, total_words);

        Ok(ch)
    }

    pub fn update_chapter_meta(
        &self,
        book_id: &str,
        chapter_id: &str,
        title: Option<String>,
        volume_id: Option<Option<String>>,
    ) -> PaperkiteResult<ChapterMeta> {
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = self.get_book_tree(book_id)?;
        if let Some(Some(ref vid)) = volume_id {
            if !book.volumes.iter().any(|v| &v.id == vid) {
                return Err(PaperkiteError::NotFound(format!("volume {vid}")));
            }
        }

        let ch = book
            .chapters
            .iter_mut()
            .find(|c| c.id == chapter_id)
            .ok_or_else(|| PaperkiteError::NotFound(format!("chapter {chapter_id}")))?;

        if let Some(t) = title {
            let trimmed = t.trim();
            if trimmed.is_empty() {
                return Err(PaperkiteError::InvalidInput("章节名不能为空".into()));
            }
            ch.title = trimmed.to_string();
        }
        if let Some(vid) = volume_id {
            ch.volume_id = vid;
        }
        ch.updated_at = Utc::now();
        let updated = ch.clone();
        book.updated_at = Utc::now();
        self.save_book_tree_unlocked(&book)?;
        Ok(updated)
    }

    pub fn reorder_catalog(
        &self,
        book_id: &str,
        volumes: Vec<VolumeOrderItem>,
        chapters: Vec<ChapterOrderItem>,
    ) -> PaperkiteResult<BookMeta> {
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = self.get_book_tree(book_id)?;

        let vol_map: HashMap<String, i32> = volumes.into_iter().map(|v| (v.id, v.order)).collect();
        for vol in &mut book.volumes {
            if let Some(&ord) = vol_map.get(&vol.id) {
                vol.order = ord;
            }
        }
        book.volumes.sort_by_key(|v| v.order);

        let ch_map: HashMap<String, (Option<String>, i32)> = chapters
            .into_iter()
            .map(|c| (c.id, (c.volume_id, c.order)))
            .collect();
        for ch in &mut book.chapters {
            if let Some((vid, ord)) = ch_map.get(&ch.id) {
                ch.volume_id = vid.clone();
                ch.order = *ord;
            }
        }
        book.chapters.sort_by_key(|c| c.order);

        book.updated_at = Utc::now();
        self.save_book_tree_unlocked(&book)?;
        Ok(book)
    }

    pub fn read_chapter(&self, book_id: &str, chapter_id: &str) -> PaperkiteResult<ChapterContent> {
        let book = self.get_book_tree(book_id)?;
        let ch = book
            .chapters
            .iter()
            .find(|c| c.id == chapter_id)
            .ok_or_else(|| PaperkiteError::NotFound(format!("chapter {chapter_id}")))?;
        let path = self.chapter_path(book_id, chapter_id)?;
        let content = if path.exists() {
            fs::read_to_string(&path)?
        } else {
            String::new()
        };
        let word_count = count_novel_words(&content);
        Ok(ChapterContent {
            book_id: book_id.to_string(),
            chapter_id: chapter_id.to_string(),
            content,
            word_count,
            updated_at: ch.updated_at,
        })
    }

    pub fn save_chapter(
        &self,
        book_id: &str,
        chapter_id: &str,
        content: String,
    ) -> PaperkiteResult<SaveChapterResult> {
        self.save_chapter_internal(book_id, chapter_id, content, 0, true)
    }

    pub fn save_chapter_with_duration(
        &self,
        book_id: &str,
        chapter_id: &str,
        content: String,
        active_seconds_delta: u64,
    ) -> PaperkiteResult<SaveChapterResult> {
        self.save_chapter_internal(book_id, chapter_id, content, active_seconds_delta, true)
    }

    pub(crate) fn save_chapter_internal(
        &self,
        book_id: &str,
        chapter_id: &str,
        content: String,
        active_seconds_delta: u64,
        create_snapshot: bool,
    ) -> PaperkiteResult<SaveChapterResult> {
        let normalized = normalize_line_endings(&content);
        let new_words = count_novel_words(&normalized);
        let (chapter, total_book_words, today_net_words) = {
            let book_lock = self.book_mutex(book_id);
            let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut book = self.get_book_tree(book_id)?;

            let ch_index = book
                .chapters
                .iter()
                .position(|c| c.id == chapter_id)
                .ok_or_else(|| PaperkiteError::NotFound(format!("chapter {chapter_id}")))?;

            let old_words = book.chapters[ch_index].word_count;
            let path = self.chapter_path(book_id, chapter_id)?;
            atomic_write_bytes(&path, normalized.as_bytes())?;

            let now = Utc::now();
            book.chapters[ch_index].word_count = new_words;
            book.chapters[ch_index].updated_at = now;
            book.updated_at = now;
            self.save_book_tree_unlocked(&book)?;

            let total_book_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
            let delta = new_words as i64 - old_words as i64;
            let today_net_words = self.record_daily_delta_unlocked(
                book_id,
                delta,
                total_book_words,
                active_seconds_delta,
            )?;
            (book.chapters[ch_index].clone(), total_book_words, today_net_words)
        };

        let _ = self.sync_book_summary_words(book_id, total_book_words);

        let snapshot_created = if create_snapshot {
            self.maybe_create_snapshot(book_id, chapter_id, &normalized, false, "auto")
                .unwrap_or(false)
        } else {
            false
        };

        Ok(SaveChapterResult {
            chapter,
            total_book_words,
            today_net_words,
            snapshot_created,
        })
    }

    pub fn get_daily_stats(&self, book_id: &str) -> PaperkiteResult<DailyStatsLog> {
        let path = self.stats_path(book_id)?;
        if !path.exists() {
            return Ok(DailyStatsLog {
                schema_version: SCHEMA_VERSION,
                entries: Vec::new(),
                extensions: Extensions::new(),
            });
        }
        read_json_file(&path)
    }

    pub(crate) fn record_daily_delta_unlocked(
        &self,
        book_id: &str,
        delta: i64,
        total_words: usize,
        active_seconds_delta: u64,
    ) -> PaperkiteResult<i64> {
        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut log = self.get_daily_stats(book_id)?;
        let clamped_secs = active_seconds_delta.min(3600);

        let today_net = if let Some(entry) = log.entries.iter_mut().find(|e| e.date == today) {
            entry.net_words += delta;
            entry.total_words = total_words;
            entry.active_seconds = entry.active_seconds.saturating_add(clamped_secs);
            entry.net_words
        } else {
            log.entries.push(DailyStatsEntry {
                date: today,
                net_words: delta,
                total_words,
                active_seconds: clamped_secs,
            });
            delta
        };

        atomic_write_json(&self.stats_path(book_id)?, &log)?;
        Ok(today_net)
    }

    pub fn record_daily_delta(
        &self,
        book_id: &str,
        delta: i64,
        total_words: usize,
        active_seconds_delta: u64,
    ) -> PaperkiteResult<i64> {
        let book_lock = self.book_mutex(book_id);
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.record_daily_delta_unlocked(book_id, delta, total_words, active_seconds_delta)
    }
}
