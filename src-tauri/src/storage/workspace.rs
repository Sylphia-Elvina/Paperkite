use std::collections::{BTreeMap, HashMap};
use std::fs;
use chrono::{Local, Utc};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::BookMeta;
use crate::models::stats::{
    BookStatsSummary, DailyStatsLog, WorkspaceDailyStatsPoint, WorkspaceStatsOverview,
};
use crate::models::workspace::{
    AuthorProfile, AuthorProfileView, BookStatus, BookSummary, WorkspaceIndex,
};
use crate::models::{Extensions, SCHEMA_VERSION};
use crate::storage::{
    atomic_write_bytes, atomic_write_json, new_prefixed_id, parse_image_data_url, read_json_file,
    validate_id, WorkspaceStore,
};
use crate::util::safe_resolve_rel_path;

#[derive(Debug, Clone, Default)]
pub struct BookUpdatePatch {
    pub title: Option<String>,
    pub author: Option<String>,
    pub summary: Option<String>,
    pub status: Option<BookStatus>,
    pub entity_tag_order: Option<Vec<String>>,
    pub note_tag_order: Option<Vec<String>>,
    pub extensions: Option<Extensions>,
}

impl WorkspaceStore {
    fn ensure_initialized_unlocked(&self) -> PaperkiteResult<WorkspaceIndex> {
        fs::create_dir_all(self.books_dir())?;
        fs::create_dir_all(self.trash_dir())?;

        let index_path = self.workspace_index_path();
        if index_path.exists() {
            return read_json_file(&index_path);
        }

        let empty = WorkspaceIndex {
            schema_version: SCHEMA_VERSION,
            books: Vec::new(),
            extensions: Extensions::new(),
        };
        atomic_write_json(&index_path, &empty)?;
        Ok(empty)
    }

    /// Initializes the workspace root directory and creates an empty workspace index on first launch.
    pub fn ensure_initialized(&self) -> PaperkiteResult<WorkspaceIndex> {
        let _guard = self.lock_workspace();
        self.ensure_initialized_unlocked()
    }

    /// Rebuilds `workspace.json` from `books/*/book.json` after backing up a corrupted index.
    /// Refuses to overwrite newer schema versions so future data is never downgraded.
    pub fn rebuild_workspace_index_from_books(&self) -> PaperkiteResult<WorkspaceIndex> {
        let _ws_guard = self.lock_workspace();
        fs::create_dir_all(self.books_dir())?;
        fs::create_dir_all(self.trash_dir())?;

        let index_path = self.workspace_index_path();
        if index_path.exists() {
            if let Err(PaperkiteError::UnsupportedSchemaVersion { found, supported }) =
                read_json_file::<WorkspaceIndex>(&index_path)
            {
                return Err(PaperkiteError::UnsupportedSchemaVersion { found, supported });
            }
        }

        // Phase 1: Scan and validate all books in memory before touching existing workspace.json,
        // so encountering a newer schemaVersion in any book.json never removes the current index.
        let mut books: Vec<BookSummary> = Vec::new();
        let books_dir = self.books_dir();
        if books_dir.exists() {
            for entry in fs::read_dir(&books_dir)? {
                let entry = entry?;
                let dir_path = entry.path();
                if !dir_path.is_dir() {
                    continue;
                }
                let Some(dir_name) = entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                if validate_id(&dir_name).is_err() {
                    continue;
                }
                let meta_path = dir_path.join("book.json");
                if !meta_path.exists() {
                    continue;
                }
                let book = match read_json_file::<BookMeta>(&meta_path) {
                    Ok(b) => b,
                    Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => return Err(err),
                    Err(err) => {
                        crate::logging::log_backend_warn(
                            "storage:workspace",
                            &format!(
                                "重建工作区索引时跳过损坏的作品元数据 books/{dir_name}/book.json: {err}"
                            ),
                        );
                        continue;
                    }
                };
                if validate_id(&book.id).is_err() || book.id != dir_name {
                    crate::logging::log_backend_warn(
                        "storage:workspace",
                        &format!(
                            "重建工作区索引时跳过 ID 不一致的作品目录 books/{dir_name} (book.id={})",
                            book.id
                        ),
                    );
                    continue;
                }
                let cover_path = ["png", "jpg", "jpeg", "webp"].iter().find_map(|ext| {
                    let candidate = dir_path.join(format!("cover.{ext}"));
                    if candidate.is_file() {
                        Some(format!("books/{dir_name}/cover.{ext}"))
                    } else {
                        None
                    }
                });
                let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
                books.push(BookSummary {
                    id: book.id,
                    title: book.title,
                    status: book.status,
                    updated_at: book.updated_at,
                    order: 0,
                    total_words,
                    cover_path,
                });
            }
        }

        books.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
        for (idx, item) in books.iter_mut().enumerate() {
            item.order = idx as i32;
        }

        let rebuilt = WorkspaceIndex {
            schema_version: SCHEMA_VERSION,
            books,
            extensions: Extensions::new(),
        };

        // Phase 2: Copy-backup the corrupted index first (keeping original workspace.json intact),
        // then atomically write the rebuilt index so write failures never leave workspace.json missing.
        let backup_path = if index_path.exists() {
            let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
            let suffix = new_prefixed_id("bak");
            let backup = self
                .root()
                .join(format!("workspace.json.corrupt.{ts}-{suffix}.bak"));
            fs::copy(&index_path, &backup)?;
            Some(backup)
        } else {
            None
        };

        if let Err(err) = self.save_workspace_unlocked(&rebuilt) {
            if let Some(backup) = backup_path {
                let _ = fs::remove_file(&backup);
            }
            return Err(err);
        }
        Ok(rebuilt)
    }

    fn get_workspace_unlocked(&self) -> PaperkiteResult<WorkspaceIndex> {
        let mut ws = self.ensure_initialized_unlocked()?;
        let mut mutated = false;
        let all_zero_orders = ws.books.len() > 1 && ws.books.iter().all(|b| b.order == 0);
        for (idx, summary) in ws.books.iter_mut().enumerate() {
            if all_zero_orders {
                summary.order = idx as i32;
                mutated = true;
            }
            if let Ok(book) = self.get_book_tree(&summary.id) {
                let words: usize = book.chapters.iter().map(|c| c.word_count).sum();
                if summary.total_words != words {
                    summary.total_words = words;
                    mutated = true;
                }
            }
            if let Some(ref cover) = summary.cover_path {
                let valid = safe_resolve_rel_path(self.root(), cover)
                    .ok()
                    .is_some_and(|abs| abs.exists());
                if !valid {
                    summary.cover_path = None;
                    mutated = true;
                }
            }
        }
        ws.books
            .sort_by(|a, b| a.order.cmp(&b.order).then_with(|| b.updated_at.cmp(&a.updated_at)));
        if mutated {
            let _ = atomic_write_json(&self.workspace_index_path(), &ws);
        }
        Ok(ws)
    }

    pub fn get_workspace(&self) -> PaperkiteResult<WorkspaceIndex> {
        let _guard = self.lock_workspace();
        self.get_workspace_unlocked()
    }

    pub fn save_workspace(&self, index: &WorkspaceIndex) -> PaperkiteResult<()> {
        let _guard = self.lock_workspace();
        atomic_write_json(&self.workspace_index_path(), index)
    }

    pub(crate) fn save_workspace_unlocked(&self, index: &WorkspaceIndex) -> PaperkiteResult<()> {
        atomic_write_json(&self.workspace_index_path(), index)
    }

    pub fn create_book(
        &self,
        title: String,
        author: String,
        summary: String,
    ) -> PaperkiteResult<BookMeta> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(PaperkiteError::InvalidInput("书名不能为空".into()));
        }

        let now = Utc::now();
        let book_id = new_prefixed_id("bk");

        fs::create_dir_all(self.chapters_dir(&book_id)?)?;
        fs::create_dir_all(self.outlines_dir(&book_id)?)?;
        fs::create_dir_all(self.entities_dir(&book_id)?)?;
        fs::create_dir_all(self.book_notes_dir(&book_id)?)?;

        let book = BookMeta {
            schema_version: SCHEMA_VERSION,
            id: book_id.clone(),
            title: trimmed.to_string(),
            author: author.trim().to_string(),
            summary,
            status: BookStatus::Ongoing,
            created_at: now,
            updated_at: now,
            volumes: Vec::new(),
            chapters: Vec::new(),
            book_outlines: Vec::new(),
            entity_tag_order: Vec::new(),
            note_tag_order: Vec::new(),
            extensions: Extensions::new(),
        };

        atomic_write_json(&self.book_meta_path(&book_id)?, &book)?;

        let empty_stats = DailyStatsLog {
            schema_version: SCHEMA_VERSION,
            entries: Vec::new(),
            extensions: Extensions::new(),
        };
        atomic_write_json(&self.stats_path(&book_id)?, &empty_stats)?;

        let _ws_guard = self.lock_workspace();
        let mut ws = if self.workspace_index_path().exists() {
            read_json_file::<WorkspaceIndex>(&self.workspace_index_path())?
        } else {
            WorkspaceIndex {
                schema_version: SCHEMA_VERSION,
                books: Vec::new(),
                extensions: Extensions::new(),
            }
        };

        let next_order = ws.books.iter().map(|b| b.order).max().unwrap_or(-1) + 1;
        ws.books.push(BookSummary {
            id: book.id.clone(),
            title: book.title.clone(),
            status: book.status.clone(),
            updated_at: now,
            order: next_order,
            total_words: 0,
            cover_path: None,
        });
        self.save_workspace_unlocked(&ws)?;

        Ok(book)
    }

    pub fn update_book(&self, book_id: &str, patch: BookUpdatePatch) -> PaperkiteResult<BookMeta> {
        let BookUpdatePatch {
            title,
            author,
            summary,
            status,
            entity_tag_order,
            note_tag_order,
            extensions,
        } = patch;
        let book = {
            let book_lock = self.book_mutex(book_id)?;
            let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut book = self.get_book_tree(book_id)?;
            if let Some(t) = title {
                let trimmed = t.trim();
                if trimmed.is_empty() {
                    return Err(PaperkiteError::InvalidInput("书名不能为空".into()));
                }
                book.title = trimmed.to_string();
            }
            if let Some(a) = author {
                book.author = a.trim().to_string();
            }
            if let Some(s) = summary {
                book.summary = s;
            }
            if let Some(st) = status {
                book.status = st;
            }
            if let Some(order) = entity_tag_order {
                book.entity_tag_order = order;
            }
            if let Some(order) = note_tag_order {
                book.note_tag_order = order;
            }
            if let Some(ext) = extensions {
                for (k, v) in ext {
                    book.extensions.insert(k, v);
                }
            }
            book.updated_at = Utc::now();
            self.save_book_tree_unlocked(&book)?;
            book
        };

        let _ws_guard = self.lock_workspace();
        let mut ws = self.get_workspace_unlocked()?;
        if let Some(item) = ws.books.iter_mut().find(|b| b.id == book_id) {
            item.title = book.title.clone();
            item.status = book.status.clone();
            item.updated_at = book.updated_at;
            self.save_workspace_unlocked(&ws)?;
        }
        Ok(book)
    }

    pub(crate) fn sync_book_summary_words_unlocked(
        &self,
        book_id: &str,
        total_words: usize,
    ) -> PaperkiteResult<()> {
        if !self.workspace_index_path().exists() {
            return Ok(());
        }
        let mut ws: WorkspaceIndex = read_json_file(&self.workspace_index_path())?;
        if let Some(item) = ws.books.iter_mut().find(|b| b.id == book_id) {
            let now = Utc::now();
            if item.total_words == total_words
                && (now - item.updated_at).num_seconds().abs() < 60
            {
                return Ok(());
            }
            item.total_words = total_words;
            item.updated_at = now;
            self.save_workspace_unlocked(&ws)?;
        }
        Ok(())
    }

    pub fn sync_book_summary_words(&self, book_id: &str, total_words: usize) -> PaperkiteResult<()> {
        let _ws_guard = self.lock_workspace();
        self.sync_book_summary_words_unlocked(book_id, total_words)
    }

    pub fn reorder_books(&self, book_ids: Vec<String>) -> PaperkiteResult<WorkspaceIndex> {
        let _ws_guard = self.lock_workspace();
        let mut ws = self.get_workspace_unlocked()?;
        let order_map: HashMap<String, i32> = book_ids
            .into_iter()
            .enumerate()
            .map(|(idx, id)| (id, idx as i32))
            .collect();
        let fallback_start = order_map.len() as i32;
        for (idx, item) in ws.books.iter_mut().enumerate() {
            item.order = order_map
                .get(&item.id)
                .copied()
                .unwrap_or(fallback_start + idx as i32);
        }
        ws.books.sort_by_key(|b| b.order);
        for (idx, item) in ws.books.iter_mut().enumerate() {
            item.order = idx as i32;
        }
        self.save_workspace_unlocked(&ws)?;
        Ok(ws)
    }

    pub fn set_book_cover(
        &self,
        book_id: &str,
        cover_data_url: Option<String>,
        clear_cover: bool,
    ) -> PaperkiteResult<BookSummary> {
        let _ws_guard = self.lock_workspace();
        let book_dir = self.book_dir(book_id)?;
        if !book_dir.exists() {
            return Err(PaperkiteError::NotFound(format!("book {book_id}")));
        }

        let mut ws = self.get_workspace_unlocked()?;
        if !ws.books.iter().any(|b| b.id == book_id) {
            return Err(PaperkiteError::NotFound(format!("book {book_id}")));
        }

        let (new_rel_path, kept_ext) = if clear_cover {
            (None, None)
        } else if let Some(ref data) = cover_data_url {
            let (ext, bytes) = parse_image_data_url(data)?;
            let target = book_dir.join(format!("cover.{ext}"));
            atomic_write_bytes(&target, &bytes)?;
            (Some(format!("books/{book_id}/cover.{ext}")), Some(ext))
        } else {
            return Err(PaperkiteError::InvalidInput("未提供封面图片数据".into()));
        };

        let summary = ws
            .books
            .iter_mut()
            .find(|b| b.id == book_id)
            .ok_or_else(|| PaperkiteError::NotFound(format!("book {book_id}")))?;
        summary.cover_path = new_rel_path;
        summary.updated_at = Utc::now();
        let updated = summary.clone();
        self.save_workspace_unlocked(&ws)?;

        for old_ext in ["png", "jpg", "jpeg", "webp"] {
            if kept_ext == Some(old_ext) {
                continue;
            }
            let p = book_dir.join(format!("cover.{old_ext}"));
            if p.exists() {
                let _ = fs::remove_file(p);
            }
        }
        Ok(updated)
    }

    pub fn get_author_profile(&self) -> PaperkiteResult<AuthorProfileView> {
        let path = self.profile_path();
        let profile = if path.exists() {
            read_json_file::<AuthorProfile>(&path)?
        } else {
            AuthorProfile {
                schema_version: SCHEMA_VERSION,
                nickname: "作者".to_string(),
                bio: String::new(),
                avatar_path: None,
                updated_at: Utc::now(),
                extensions: Extensions::new(),
            }
        };
        let avatar_data_url = match profile.avatar_path.as_deref() {
            Some(rel) => self.read_asset_data_url(rel).unwrap_or(None),
            None => None,
        };
        Ok(AuthorProfileView {
            nickname: if profile.nickname.trim().is_empty() {
                "作者".to_string()
            } else {
                profile.nickname
            },
            bio: profile.bio,
            avatar_path: profile.avatar_path,
            avatar_data_url,
            updated_at: profile.updated_at,
        })
    }

    pub fn save_author_profile(
        &self,
        nickname: String,
        bio: String,
        avatar_data_url: Option<String>,
        clear_avatar: bool,
    ) -> PaperkiteResult<AuthorProfileView> {
        let _ws_guard = self.lock_workspace();
        let trimmed = nickname.trim();
        let final_name = if trimmed.is_empty() {
            "作者".to_string()
        } else {
            trimmed.to_string()
        };

        let path = self.profile_path();
        let mut profile = if path.exists() {
            read_json_file::<AuthorProfile>(&path)?
        } else {
            AuthorProfile {
                schema_version: SCHEMA_VERSION,
                nickname: final_name.clone(),
                bio: String::new(),
                avatar_path: None,
                updated_at: Utc::now(),
                extensions: Extensions::new(),
            }
        };

        let mut cleanup_other_avatars: Option<Option<&'static str>> = None;
        if clear_avatar {
            profile.avatar_path = None;
            cleanup_other_avatars = Some(None);
        } else if let Some(ref data) = avatar_data_url {
            let (ext, bytes) = parse_image_data_url(data)?;
            let assets = self.assets_dir();
            fs::create_dir_all(&assets)?;
            let target = assets.join(format!("avatar.{ext}"));
            atomic_write_bytes(&target, &bytes)?;
            profile.avatar_path = Some(format!("assets/avatar.{ext}"));
            cleanup_other_avatars = Some(Some(ext));
        }

        profile.nickname = final_name;
        profile.bio = bio.trim().to_string();
        profile.updated_at = Utc::now();
        atomic_write_json(&path, &profile)?;

        if let Some(kept_ext) = cleanup_other_avatars {
            let assets = self.assets_dir();
            for old_ext in ["png", "jpg", "jpeg", "webp"] {
                if kept_ext == Some(old_ext) {
                    continue;
                }
                let p = assets.join(format!("avatar.{old_ext}"));
                if p.exists() {
                    let _ = fs::remove_file(p);
                }
            }
        }
        self.get_author_profile()
    }

    pub fn get_workspace_stats(&self) -> PaperkiteResult<WorkspaceStatsOverview> {
        let ws = self.get_workspace()?;
        let today = Local::now().format("%Y-%m-%d").to_string();

        let mut total_words = 0usize;
        let mut today_net_words = 0i64;
        let mut today_active_seconds = 0u64;
        let mut books = Vec::with_capacity(ws.books.len());
        let mut daily_map: BTreeMap<String, (i64, u64, usize)> = BTreeMap::new();

        for b in &ws.books {
            let log = self.get_daily_stats(&b.id).unwrap_or(DailyStatsLog {
                schema_version: SCHEMA_VERSION,
                entries: Vec::new(),
                extensions: Extensions::new(),
            });
            let mut b_today_net = 0i64;
            let mut b_today_secs = 0u64;
            for entry in &log.entries {
                if entry.date == today {
                    b_today_net += entry.net_words;
                    b_today_secs += entry.active_seconds;
                }
                let agg = daily_map.entry(entry.date.clone()).or_insert((0, 0, 0));
                agg.0 += entry.net_words;
                agg.1 += entry.active_seconds;
                agg.2 += entry.total_words;
            }
            total_words += b.total_words;
            today_net_words += b_today_net;
            today_active_seconds += b_today_secs;
            books.push(BookStatsSummary {
                book_id: b.id.clone(),
                title: b.title.clone(),
                total_words: b.total_words,
                today_net_words: b_today_net,
                today_active_seconds: b_today_secs,
            });
        }

        let mut daily_entries: Vec<WorkspaceDailyStatsPoint> = daily_map
            .into_iter()
            .map(|(date, (net_words, active_seconds, total_words))| WorkspaceDailyStatsPoint {
                date,
                net_words,
                active_seconds,
                total_words,
            })
            .collect();
        daily_entries.reverse();

        Ok(WorkspaceStatsOverview {
            today_net_words,
            today_active_seconds,
            total_words,
            books,
            daily_entries,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ulid::Ulid;

    #[test]
    fn rebuild_workspace_index_preserves_original_index_on_future_schema_and_write_failure() {
        let root = std::env::temp_dir().join(format!("paperkite_ws_rebuild_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store.create_book("测试作品".into(), "".into(), "".into()).unwrap();

        let index_path = root.join("workspace.json");
        let original = fs::read_to_string(&index_path).unwrap();

        // 1. Future schemaVersion in any book.json must fail without touching workspace.json.
        let future_dir = root.join("books").join("bk_future");
        fs::create_dir_all(&future_dir).unwrap();
        fs::write(
            future_dir.join("book.json"),
            r#"{"schemaVersion":999,"id":"bk_future","title":"未来书"}"#,
        )
        .unwrap();
        let schema_err = store.rebuild_workspace_index_from_books().unwrap_err();
        assert!(matches!(
            schema_err,
            PaperkiteError::UnsupportedSchemaVersion { found: 999, .. }
        ));
        assert_eq!(fs::read_to_string(&index_path).unwrap(), original);
        fs::remove_dir_all(&future_dir).unwrap();

        // 2. When replacing workspace.json fails (read-only target on Windows, or unwritable),
        //    original workspace.json remains intact instead of disappearing.
        let _ = book;
        let mut perms = fs::metadata(&index_path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&index_path, perms).unwrap();

        let res = store.rebuild_workspace_index_from_books();
        // Restore writable permission before assertions & cleanup.
        let mut writable = fs::metadata(&index_path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        writable.set_readonly(false);
        let _ = fs::set_permissions(&index_path, writable);

        assert!(index_path.exists(), "original workspace.json must remain intact");
        if cfg!(windows) {
            assert!(res.is_err(), "read-only workspace.json replace must fail on Windows");
            assert_eq!(fs::read_to_string(&index_path).unwrap(), original);
        }

        let _ = fs::remove_dir_all(&root);
    }
}
