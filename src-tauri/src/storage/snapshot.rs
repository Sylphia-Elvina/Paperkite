use std::fs;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::{default_schema_version, SCHEMA_VERSION};
use crate::storage::{
    atomic_write_bytes, atomic_write_json, count_novel_words, new_prefixed_id, read_json_file,
    validate_id, WorkspaceStore,
};

const MAX_SNAPSHOTS_PER_CHAPTER: usize = 50;
const AUTO_SNAPSHOT_INTERVAL_SECS: i64 = 300;
const AUTO_SNAPSHOT_WORD_DELTA: usize = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMeta {
    pub id: String,
    pub book_id: String,
    pub chapter_id: String,
    pub created_at: DateTime<Utc>,
    pub word_count: usize,
    pub reason: String,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotRecord {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub book_id: String,
    pub chapter_id: String,
    pub created_at: DateTime<Utc>,
    pub word_count: usize,
    pub reason: String,
    pub content: String,
}

impl SnapshotRecord {
    pub fn to_meta(&self) -> SnapshotMeta {
        let excerpt: String = self
            .content
            .chars()
            .filter(|c| *c != '\r')
            .take(80)
            .collect::<String>()
            .replace('\n', " ");
        SnapshotMeta {
            id: self.id.clone(),
            book_id: self.book_id.clone(),
            chapter_id: self.chapter_id.clone(),
            created_at: self.created_at,
            word_count: self.word_count,
            reason: self.reason.clone(),
            excerpt,
        }
    }
}

impl WorkspaceStore {
    pub fn maybe_create_snapshot(
        &self,
        book_id: &str,
        chapter_id: &str,
        content: &str,
        force: bool,
        reason: &str,
    ) -> PaperkiteResult<bool> {
        let dir = self.snapshots_dir(book_id, chapter_id)?;
        fs::create_dir_all(&dir)?;

        let existing = self.load_snapshot_records(book_id, chapter_id)?;
        let word_count = count_novel_words(content);

        if !force {
            if content.trim().is_empty() && existing.is_empty() {
                return Ok(false);
            }
            if let Some(latest) = existing.first() {
                if latest.content == content {
                    return Ok(false);
                }
                let elapsed = Utc::now().signed_duration_since(latest.created_at);
                let delta = word_count.abs_diff(latest.word_count);
                if elapsed < Duration::seconds(AUTO_SNAPSHOT_INTERVAL_SECS)
                    && delta < AUTO_SNAPSHOT_WORD_DELTA
                {
                    return Ok(false);
                }
            }
        }

        let record = SnapshotRecord {
            schema_version: SCHEMA_VERSION,
            id: new_prefixed_id("snap"),
            book_id: book_id.to_string(),
            chapter_id: chapter_id.to_string(),
            created_at: Utc::now(),
            word_count,
            reason: reason.to_string(),
            content: content.to_string(),
        };

        let path = dir.join(format!("{}.json", record.id));
        atomic_write_json(&path, &record)?;
        self.prune_snapshots(book_id, chapter_id)?;
        Ok(true)
    }

    pub fn list_snapshots(
        &self,
        book_id: &str,
        chapter_id: &str,
    ) -> PaperkiteResult<Vec<SnapshotMeta>> {
        let records = self.load_snapshot_records(book_id, chapter_id)?;
        Ok(records.into_iter().map(|r| r.to_meta()).collect())
    }

    pub fn read_snapshot(
        &self,
        book_id: &str,
        chapter_id: &str,
        snapshot_id: &str,
    ) -> PaperkiteResult<SnapshotRecord> {
        validate_id(snapshot_id)?;
        let path = self
            .snapshots_dir(book_id, chapter_id)?
            .join(format!("{snapshot_id}.json"));
        read_json_file(&path)
    }

    pub fn restore_snapshot(
        &self,
        book_id: &str,
        chapter_id: &str,
        snapshot_id: &str,
    ) -> PaperkiteResult<String> {
        let target_snap = self.read_snapshot(book_id, chapter_id, snapshot_id)?;

        // Always guard current content with a safety snapshot before restoring.
        let current = self.read_chapter(book_id, chapter_id)?;
        if current.content != target_snap.content {
            let _ = self.maybe_create_snapshot(
                book_id,
                chapter_id,
                &current.content,
                true,
                "before_restore",
            );
        }

        let path = self.chapter_path(book_id, chapter_id)?;
        atomic_write_bytes(&path, target_snap.content.as_bytes())?;

        let mut book = self.get_book_tree(book_id)?;
        let ch = book
            .chapters
            .iter_mut()
            .find(|c| c.id == chapter_id)
            .ok_or_else(|| PaperkiteError::NotFound(format!("chapter {chapter_id}")))?;
        let old_words = ch.word_count;
        let new_words = count_novel_words(&target_snap.content);
        ch.word_count = new_words;
        ch.updated_at = Utc::now();
        book.updated_at = Utc::now();
        let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
        self.save_book_tree(&book)?;

        let delta = new_words as i64 - old_words as i64;
        let _ = self.record_daily_delta(book_id, delta, total_words, 0);
        let _ = self.sync_book_summary_words(book_id, total_words);

        Ok(target_snap.content)
    }

    fn load_snapshot_records(
        &self,
        book_id: &str,
        chapter_id: &str,
    ) -> PaperkiteResult<Vec<SnapshotRecord>> {
        let dir = self.snapshots_dir(book_id, chapter_id)?;
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut records = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(rec) = read_json_file::<SnapshotRecord>(&path) {
                    records.push(rec);
                }
            }
        }
        records.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
        Ok(records)
    }

    fn prune_snapshots(&self, book_id: &str, chapter_id: &str) -> PaperkiteResult<()> {
        let records = self.load_snapshot_records(book_id, chapter_id)?;
        if records.len() <= MAX_SNAPSHOTS_PER_CHAPTER {
            return Ok(());
        }
        let dir = self.snapshots_dir(book_id, chapter_id)?;
        for stale in &records[MAX_SNAPSHOTS_PER_CHAPTER..] {
            let _ = fs::remove_file(dir.join(format!("{}.json", stale.id)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ulid::Ulid;
    use super::*;

    #[test]
    fn snapshot_throttling_pruning_and_safe_restore_work() {
        let root = std::env::temp_dir().join(format!("paperkite_snap_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("快照测试".into(), "".into(), "".into())
            .unwrap();
        let bid = book.id.clone();
        let cid = store
            .create_chapter(&bid, None, "第一章".into(), None)
            .unwrap()
            .id;

        // Empty initial content should not create an auto-snapshot.
        assert!(!store.maybe_create_snapshot(&bid, &cid, "   ", false, "auto").unwrap());

        // First non-empty content creates snapshot #1.
        assert!(store.maybe_create_snapshot(&bid, &cid, "第一版内容", false, "auto").unwrap());

        // Identical content or small delta within interval is throttled.
        assert!(!store.maybe_create_snapshot(&bid, &cid, "第一版内容", false, "auto").unwrap());
        assert!(!store.maybe_create_snapshot(&bid, &cid, "第一版内容小改", false, "auto").unwrap());

        // Large delta (>= 300 words) triggers auto-snapshot immediately.
        let large_text = "文".repeat(320);
        assert!(store.maybe_create_snapshot(&bid, &cid, &large_text, false, "auto").unwrap());

        // Exceeding MAX_SNAPSHOTS_PER_CHAPTER prunes oldest snapshots.
        for i in 0..55 {
            assert!(store
                .maybe_create_snapshot(&bid, &cid, &format!("版本 {i}"), true, "manual")
                .unwrap());
        }
        let list = store.list_snapshots(&bid, &cid).unwrap();
        assert_eq!(list.len(), MAX_SNAPSHOTS_PER_CHAPTER);

        // Save current chapter content and restore an older snapshot -> creates before_restore backup.
        store.save_chapter(&bid, &cid, "恢复前最新稿件".into()).unwrap();
        let target_id = list.last().unwrap().id.clone();
        let restored = store.restore_snapshot(&bid, &cid, &target_id).unwrap();
        assert_eq!(store.read_chapter(&bid, &cid).unwrap().content, restored);
        let after_list = store.list_snapshots(&bid, &cid).unwrap();
        assert!(after_list.iter().any(|s| s.reason == "before_restore"));

        let _ = fs::remove_dir_all(&root);
    }
}
