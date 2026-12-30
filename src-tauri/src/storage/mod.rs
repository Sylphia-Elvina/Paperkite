pub mod catalog;
pub mod entity;
pub mod font;
pub mod note;
pub mod outline;
pub mod snapshot;
pub mod trash;
pub mod workspace;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use serde::de::DeserializeOwned;
use serde::Serialize;
use ulid::Ulid;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, OutlineScope};
use crate::models::workspace::WorkspaceIndex;
use crate::models::SCHEMA_VERSION;
use crate::storage::snapshot::{SnapshotTarget, SnapshotTargetKind};
use crate::util::safe_resolve_rel_path;

pub const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;

/// Backs up an unreadable/corrupt local JSON file beside its original path as
/// `<filename>.corrupt.<ts>.bak` (excluded from sync whitelist) before overwriting.
pub(crate) fn backup_corrupt_json_file(
    path: &Path,
    log_scope: &str,
    cause: &PaperkiteError,
) -> PaperkiteResult<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read(path)?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("corrupt.json");
    let ts = chrono::Utc::now().format("%Y%m%dT%H%M%S%.3fZ").to_string();
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut backup_path = parent.join(format!("{file_name}.corrupt.{ts}.bak"));
    let mut seq = 2u32;
    while backup_path.exists() && seq < 1000 {
        backup_path = parent.join(format!("{file_name}.corrupt.{ts}-{seq}.bak"));
        seq += 1;
    }
    atomic_write_bytes(&backup_path, &raw)?;
    crate::logging::log_backend_warn(
        log_scope,
        &format!(
            "检测到损坏的本地 JSON 文件，已备份至 {} 后继续保存新内容（原错误: {}）",
            backup_path.display(),
            cause
        ),
    );
    Ok(Some(backup_path))
}

/// Root manager for all local-first Paperkite files.
/// Lock hierarchy (strict DAG, never re-enter same lock):
/// `book_lock(book_id)` -> `workspace_lock` -> `snapshot_lock`.
#[derive(Debug, Clone)]
pub struct WorkspaceStore {
    root: PathBuf,
    workspace_lock: Arc<Mutex<()>>,
    book_locks: Arc<Mutex<HashMap<String, Weak<Mutex<()>>>>>,
    snapshot_lock: Arc<Mutex<()>>,
}

impl WorkspaceStore {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            workspace_lock: Arc::new(Mutex::new(())),
            book_locks: Arc::new(Mutex::new(HashMap::new())),
            snapshot_lock: Arc::new(Mutex::new(())),
        }
    }

    pub(crate) fn lock_workspace(&self) -> MutexGuard<'_, ()> {
        self.workspace_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn lock_snapshot(&self) -> MutexGuard<'_, ()> {
        self.snapshot_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn book_mutex(&self, book_id: &str) -> PaperkiteResult<Arc<Mutex<()>>> {
        validate_id(book_id)?;
        let mut map = self.book_locks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(arc) = map.get(book_id).and_then(Weak::upgrade) {
            return Ok(arc);
        }
        let arc = Arc::new(Mutex::new(()));
        map.insert(book_id.to_string(), Arc::downgrade(&arc));
        if map.len() > 64 {
            map.retain(|_, w| w.strong_count() > 0);
        }
        Ok(arc)
    }

    #[cfg(test)]
    pub(crate) fn book_locks_len(&self) -> usize {
        let map = self.book_locks.lock().unwrap_or_else(|e| e.into_inner());
        map.len()
    }

    /// Recursively removes stale dot-prefixed `.tmp` files (e.g. `.*.tmp`) left behind
    /// by interrupted atomic writes inside the workspace root and local fonts directory.
    pub fn sweep_stale_temp_files(&self, max_age: std::time::Duration) -> usize {
        let now = std::time::SystemTime::now();
        let mut removed = sweep_stale_temp_files_in_dir(&self.root, 0, now, max_age);
        let fonts_dir = self.fonts_dir();
        if fonts_dir != self.root && fonts_dir.is_dir() {
            removed += sweep_stale_temp_files_in_dir(&fonts_dir, 0, now, max_age);
            removed += font::cleanup_orphan_font_files(&fonts_dir);
        }
        removed
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolves `<appDataRoot>` (parent of `<appDataRoot>/workspace`).
    pub fn app_data_root(&self) -> PathBuf {
        self.root
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.clone())
    }

    /// Local-only custom font directory `<appDataRoot>/fonts/` (strictly isolated from workspace sync).
    pub fn fonts_dir(&self) -> PathBuf {
        self.app_data_root().join("fonts")
    }

    pub fn workspace_index_path(&self) -> PathBuf {
        self.root.join("workspace.json")
    }

    pub fn profile_path(&self) -> PathBuf {
        self.root.join("profile.json")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn read_asset_data_url(&self, rel_path: &str) -> PaperkiteResult<Option<String>> {
        let Some(mime) = allowed_image_mime_for_rel_path(rel_path) else {
            return Err(PaperkiteError::InvalidInput(format!(
                "不允许读取该资源路径: {rel_path}"
            )));
        };
        let full = safe_resolve_rel_path(&self.root, rel_path)?;
        let meta = match fs::metadata(&full) {
            Ok(m) => m,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(PaperkiteError::Io(err)),
        };
        if !meta.is_file() {
            return Ok(None);
        }
        if meta.len() > MAX_IMAGE_BYTES as u64 {
            return Err(PaperkiteError::InvalidInput(
                "图片资源体积超过 2 MB 安全上限".into(),
            ));
        }
        let file = File::open(&full)?;
        let mut bytes = Vec::with_capacity((meta.len() as usize).min(MAX_IMAGE_BYTES));
        file.take(MAX_IMAGE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(PaperkiteError::InvalidInput(
                "图片资源体积超过 2 MB 安全上限".into(),
            ));
        }
        Ok(Some(format!("data:{mime};base64,{}", base64_encode(&bytes))))
    }

    pub fn books_dir(&self) -> PathBuf {
        self.root.join("books")
    }

    pub fn book_dir(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        validate_id(book_id)?;
        Ok(self.books_dir().join(book_id))
    }

    pub fn book_meta_path(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        Ok(self.book_dir(book_id)?.join("book.json"))
    }

    pub fn chapters_dir(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        Ok(self.book_dir(book_id)?.join("chapters"))
    }

    pub fn chapter_path(&self, book_id: &str, chapter_id: &str) -> PaperkiteResult<PathBuf> {
        validate_id(chapter_id)?;
        Ok(self.chapters_dir(book_id)?.join(format!("{chapter_id}.txt")))
    }

    pub fn outlines_dir(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        Ok(self.book_dir(book_id)?.join("outlines"))
    }

    pub fn outline_path(&self, book_id: &str, scope: &OutlineScope) -> PaperkiteResult<PathBuf> {
        let dir = self.outlines_dir(book_id)?;
        let file = match scope {
            OutlineScope::Book { outline_id } => {
                validate_id(outline_id)?;
                format!("book_{outline_id}.md")
            }
            OutlineScope::Volume { volume_id } => {
                validate_id(volume_id)?;
                format!("vol_{volume_id}.md")
            }
            OutlineScope::Chapter { chapter_id } => {
                validate_id(chapter_id)?;
                format!("chap_{chapter_id}.md")
            }
        };
        Ok(dir.join(file))
    }

    pub fn entities_dir(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        Ok(self.book_dir(book_id)?.join("entities"))
    }

    pub fn entity_path(&self, book_id: &str, entity_id: &str) -> PaperkiteResult<PathBuf> {
        validate_id(entity_id)?;
        Ok(self.entities_dir(book_id)?.join(format!("{entity_id}.json")))
    }

    pub fn book_notes_dir(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        Ok(self.book_dir(book_id)?.join("notes"))
    }

    pub fn book_note_path(&self, book_id: &str, note_id: &str) -> PaperkiteResult<PathBuf> {
        validate_id(note_id)?;
        Ok(self.book_notes_dir(book_id)?.join(format!("{note_id}.json")))
    }

    pub fn stats_path(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        Ok(self.book_dir(book_id)?.join("stats").join("daily-stats.json"))
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.root.join("trash")
    }

    pub fn trash_config_path(&self) -> PathBuf {
        self.root.join(".paperkite").join("trash-config.json")
    }

    pub fn snapshot_config_path(&self) -> PathBuf {
        self.root
            .join(".paperkite")
            .join("snapshots")
            .join("config.json")
    }

    pub fn book_snapshots_dir(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        validate_id(book_id)?;
        Ok(self.root.join(".paperkite").join("snapshots").join(book_id))
    }

    pub fn target_snapshots_dir(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
    ) -> PaperkiteResult<PathBuf> {
        validate_snapshot_target_id(&target.id)?;
        let base = self.book_snapshots_dir(book_id)?;
        let dir = match target.kind {
            SnapshotTargetKind::Chapter => base.join(&target.id),
            SnapshotTargetKind::Outline => base.join("outlines").join(&target.id),
            SnapshotTargetKind::Note => base.join("notes").join(&target.id),
            SnapshotTargetKind::Entity => base.join("entities").join(&target.id),
        };
        Ok(dir)
    }

    pub fn snapshots_dir(&self, book_id: &str, chapter_id: &str) -> PaperkiteResult<PathBuf> {
        self.target_snapshots_dir(book_id, &SnapshotTarget::chapter(chapter_id))
    }

    pub fn sync_bases_dir(&self) -> PathBuf {
        self.root.join(".paperkite").join("sync-bases")
    }

    pub fn sync_workspace_base_path(&self) -> PathBuf {
        self.sync_bases_dir().join("workspace.json")
    }

    pub fn read_sync_workspace_base(&self) -> Option<WorkspaceIndex> {
        let path = self.sync_workspace_base_path();
        if !path.exists() {
            return None;
        }
        read_json_file::<WorkspaceIndex>(&path).ok()
    }

    pub fn write_sync_workspace_base(&self, ws: &WorkspaceIndex) -> PaperkiteResult<()> {
        atomic_write_json(&self.sync_workspace_base_path(), ws)
    }

    pub fn sync_book_base_path(&self, book_id: &str) -> PaperkiteResult<PathBuf> {
        validate_id(book_id)?;
        Ok(self.sync_bases_dir().join(format!("{book_id}.json")))
    }

    pub fn read_sync_book_base(&self, book_id: &str) -> Option<BookMeta> {
        let path = self.sync_book_base_path(book_id).ok()?;
        if !path.exists() {
            return None;
        }
        read_json_file::<BookMeta>(&path).ok()
    }

    pub fn write_sync_book_base(&self, book: &BookMeta) -> PaperkiteResult<()> {
        let path = self.sync_book_base_path(&book.id)?;
        atomic_write_json(&path, book)
    }

    pub fn remove_sync_book_base(&self, book_id: &str) -> PaperkiteResult<()> {
        let path = self.sync_book_base_path(book_id)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(PaperkiteError::Io(err)),
        }
    }

    /// Hard-removes a newly created book (bypassing trash) when a multi-step import fails midway.
    /// Follows strict lock hierarchy: `book_lock -> workspace_lock -> snapshot_lock`.
    pub(crate) fn rollback_created_book(&self, book_id: &str) -> PaperkiteResult<()> {
        validate_id(book_id)?;
        let book_lock = self.book_mutex(book_id)?;
        let _bg = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _wg = self.lock_workspace();

        let ws_path = self.workspace_index_path();
        if ws_path.exists() {
            match read_json_file::<WorkspaceIndex>(&ws_path) {
                Ok(mut ws) => {
                    ws.books.retain(|b| b.id != book_id);
                    if let Err(err) = atomic_write_json(&ws_path, &ws) {
                        crate::logging::log_backend_warn(
                            "storage",
                            &format!("回滚新建作品索引写盘失败 ({book_id}): {err}"),
                        );
                    }
                }
                Err(err) => {
                    crate::logging::log_backend_warn(
                        "storage",
                        &format!("回滚新建作品读取工作区索引失败 ({book_id}): {err}"),
                    );
                }
            }
        }

        let book_dir = self.book_dir(book_id)?;
        if book_dir.exists() {
            if let Err(err) = fs::remove_dir_all(&book_dir) {
                crate::logging::log_backend_warn(
                    "storage",
                    &format!("回滚清理新建作品目录失败 ({book_id}): {err}"),
                );
            }
        }
        if let Err(err) = self.remove_sync_book_base(book_id) {
            crate::logging::log_backend_warn(
                "storage",
                &format!("回滚清理作品同步基线失败 ({book_id}): {err}"),
            );
        }

        let _sg = self.lock_snapshot();
        if let Ok(snap_dir) = self.book_snapshots_dir(book_id) {
            if snap_dir.exists() {
                if let Err(err) = fs::remove_dir_all(&snap_dir) {
                    crate::logging::log_backend_warn(
                        "storage",
                        &format!("回滚清理作品快照目录失败 ({book_id}): {err}"),
                    );
                }
            }
        }
        Ok(())
    }

    /// Hard-removes newly created chapters from an existing book (bypassing trash) when a batch
    /// TXT import fails midway, restoring `book.json`, `daily-stats.json`, and `workspace.json`
    /// word counts cleanly.
    pub(crate) fn rollback_created_chapters(
        &self,
        book_id: &str,
        chapter_ids: &[String],
    ) -> PaperkiteResult<()> {
        if chapter_ids.is_empty() {
            return Ok(());
        }
        validate_id(book_id)?;
        let book_lock = self.book_mutex(book_id)?;
        let _bg = book_lock.lock().unwrap_or_else(|e| e.into_inner());

        let meta_path = self.book_meta_path(book_id)?;
        let mut total_words: Option<usize> = None;
        if meta_path.exists() {
            let mut book = read_json_file::<BookMeta>(&meta_path)?;
            let removed_words: usize = book
                .chapters
                .iter()
                .filter(|ch| chapter_ids.iter().any(|id| id == &ch.id))
                .map(|ch| ch.word_count)
                .sum();
            book.chapters
                .retain(|ch| !chapter_ids.iter().any(|id| id == &ch.id));
            let words: usize = book.chapters.iter().map(|ch| ch.word_count).sum();
            atomic_write_json(&meta_path, &book)?;
            if removed_words > 0 {
                if let Err(err) =
                    self.record_daily_delta_unlocked(book_id, -(removed_words as i64), words, 0)
                {
                    crate::logging::log_backend_warn(
                        "storage",
                        &format!("回滚章节当日字数统计失败 ({book_id}): {err}"),
                    );
                }
            }
            total_words = Some(words);
        }

        for ch_id in chapter_ids {
            if let Ok(ch_path) = self.chapter_path(book_id, ch_id) {
                if ch_path.exists() {
                    if let Err(err) = fs::remove_file(&ch_path) {
                        crate::logging::log_backend_warn(
                            "storage",
                            &format!("回滚删除章节正文失败 ({book_id}/{ch_id}): {err}"),
                        );
                    }
                }
            }
            if let Ok(ol_path) = self.outline_path(
                book_id,
                &OutlineScope::Chapter {
                    chapter_id: ch_id.clone(),
                },
            ) {
                if ol_path.exists() {
                    if let Err(err) = fs::remove_file(&ol_path) {
                        crate::logging::log_backend_warn(
                            "storage",
                            &format!("回滚删除章纲文件失败 ({book_id}/{ch_id}): {err}"),
                        );
                    }
                }
            }
        }

        if let Some(words) = total_words {
            let _wg = self.lock_workspace();
            let ws_path = self.workspace_index_path();
            if ws_path.exists() {
                match read_json_file::<WorkspaceIndex>(&ws_path) {
                    Ok(mut ws) => {
                        if let Some(summary) = ws.books.iter_mut().find(|b| b.id == book_id) {
                            summary.total_words = words;
                            if let Err(err) = atomic_write_json(&ws_path, &ws) {
                                crate::logging::log_backend_warn(
                                    "storage",
                                    &format!("回滚刷新工作区字数索引失败 ({book_id}): {err}"),
                                );
                            }
                        }
                    }
                    Err(err) => {
                        crate::logging::log_backend_warn(
                            "storage",
                            &format!("回滚读取工作区字数索引失败 ({book_id}): {err}"),
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn validate_id(id: &str) -> PaperkiteResult<()> {
    if id.is_empty()
        || id.len() > 96
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(PaperkiteError::InvalidInput(format!("Invalid identifier: {id}")));
    }
    Ok(())
}

pub fn validate_snapshot_target_id(id: &str) -> PaperkiteResult<()> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(PaperkiteError::InvalidInput(format!(
            "Invalid snapshot target identifier: {id}"
        )));
    }
    Ok(())
}

pub fn new_prefixed_id(prefix: &str) -> String {
    format!("{prefix}_{}", Ulid::new().to_string().to_lowercase())
}

/// Counts visible non-whitespace characters for Chinese novel writing conventions.
pub fn count_novel_words(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// Replaces `dst` with `src` using `fs::rename`, retrying briefly on Windows when
/// transient sharing/access violations (OS errors 5 / 32) occur from antivirus or indexers.
pub(crate) fn rename_replace_with_retry(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        const BACKOFF_MS: [u64; 5] = [10, 20, 30, 40, 50];
        for &delay_ms in &BACKOFF_MS {
            match fs::rename(src, dst) {
                Ok(()) => return Ok(()),
                Err(err)
                    if err.kind() == std::io::ErrorKind::PermissionDenied
                        || matches!(err.raw_os_error(), Some(5) | Some(32)) =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                }
                Err(err) => return Err(err),
            }
        }
        fs::rename(src, dst)
    }
    #[cfg(not(windows))]
    {
        fs::rename(src, dst)
    }
}

fn sweep_stale_temp_files_in_dir(
    dir: &Path,
    depth: usize,
    now: std::time::SystemTime,
    max_age: std::time::Duration,
) -> usize {
    if depth > 10 {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if ft.is_dir() {
            if name == ".git" || name == "snapshots" {
                continue;
            }
            removed += sweep_stale_temp_files_in_dir(&path, depth + 1, now, max_age);
        } else if ft.is_file() && name.starts_with('.') && name.ends_with(".tmp") {
            let is_stale = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age >= max_age);
            if is_stale && fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

#[cfg(unix)]
pub(crate) fn sync_parent_dir(target: &Path) {
    if let Some(parent) = target.parent() {
        let dir_path = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        match File::open(dir_path) {
            Ok(dir) => {
                if let Err(err) = dir.sync_all() {
                    crate::logging::log_backend_warn(
                        "storage:fsync",
                        &format!("父目录 fsync 失败（已忽略，不影响文件写入）: {err}"),
                    );
                }
            }
            Err(err) => {
                crate::logging::log_backend_warn(
                    "storage:fsync",
                    &format!("打开父目录用于 fsync 失败（已忽略）: {err}"),
                );
            }
        }
    }
}

#[cfg(not(unix))]
pub(crate) fn sync_parent_dir(_target: &Path) {}

/// Atomically writes bytes to `target` using temp file + sync_all + rename
/// so sudden power loss or crashes cannot leave a half-written manuscript.
pub fn atomic_write_bytes(target: &Path, data: &[u8]) -> PaperkiteResult<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("paperkite");
    let tmp_name = format!(".{}.{}.tmp", file_name, Ulid::new());
    let tmp_path = target.with_file_name(tmp_name);

    let write_res = (|| -> PaperkiteResult<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        rename_replace_with_retry(&tmp_path, target)?;
        sync_parent_dir(target);
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }

    write_res
}

pub fn atomic_write_json<T: Serialize>(target: &Path, value: &T) -> PaperkiteResult<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write_bytes(target, &bytes)
}

pub fn read_json_bytes<T: DeserializeOwned>(bytes: &[u8]) -> PaperkiteResult<T> {
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    if let Some(ver) = value.get("schemaVersion").and_then(|v| v.as_u64()) {
        if ver > u64::from(SCHEMA_VERSION) {
            return Err(PaperkiteError::UnsupportedSchemaVersion {
                found: u32::try_from(ver).unwrap_or(u32::MAX),
                supported: SCHEMA_VERSION,
            });
        }
    }
    Ok(serde_json::from_value(value)?)
}

pub fn read_json_file<T: DeserializeOwned>(path: &Path) -> PaperkiteResult<T> {
    if !path.exists() {
        return Err(PaperkiteError::NotFound(path.display().to_string()));
    }
    let bytes = fs::read(path)?;
    read_json_bytes(&bytes)
}

pub fn allowed_image_mime_for_rel_path(rel_path: &str) -> Option<&'static str> {
    if rel_path.contains('\\') || rel_path.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = rel_path.split('/').collect();
    let filename = if parts.len() == 2 && parts[0] == "assets" {
        parts[1]
    } else if parts.len() == 3 && parts[0] == "books" && validate_id(parts[1]).is_ok() {
        parts[2]
    } else {
        return None;
    };
    let lower = filename.to_ascii_lowercase();
    let is_avatar = parts.len() == 2;
    match (is_avatar, lower.as_str()) {
        (true, "avatar.png") | (false, "cover.png") => Some("image/png"),
        (true, "avatar.jpg")
        | (true, "avatar.jpeg")
        | (false, "cover.jpg")
        | (false, "cover.jpeg") => Some("image/jpeg"),
        (true, "avatar.webp") | (false, "cover.webp") => Some("image/webp"),
        _ => None,
    }
}

pub fn parse_image_data_url(data_url: &str) -> PaperkiteResult<(&'static str, Vec<u8>)> {
    let trimmed = data_url.trim();
    let (ext, b64) = if let Some(rest) = trimmed.strip_prefix("data:") {
        let Some((header, body)) = rest.split_once(',') else {
            return Err(PaperkiteError::InvalidInput("无效的图片 Data URL 格式".into()));
        };
        let mime = header.split(';').next().unwrap_or("").to_ascii_lowercase();
        let ext = match mime.as_str() {
            "image/png" => "png",
            "image/jpeg" | "image/jpg" => "jpg",
            "image/webp" => "webp",
            _ => {
                return Err(PaperkiteError::InvalidInput(
                    "仅支持 PNG / JPG / WebP 格式图片".into(),
                ))
            }
        };
        (ext, body)
    } else {
        ("jpg", trimmed)
    };
    let bytes = base64_decode(b64)?;
    if bytes.is_empty() {
        return Err(PaperkiteError::InvalidInput("图片内容不能为空".into()));
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(PaperkiteError::InvalidInput("图片体积不能超过 2 MB".into()));
    }
    Ok((ext, bytes))
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> PaperkiteResult<Vec<u8>> {
    let mut vals: Vec<u8> = Vec::with_capacity(input.len());
    let mut pad = 0usize;
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' => vals.push(b - b'A'),
            b'a'..=b'z' => vals.push(b - b'a' + 26),
            b'0'..=b'9' => vals.push(b - b'0' + 52),
            b'+' => vals.push(62),
            b'/' => vals.push(63),
            b'=' => {
                vals.push(0);
                pad += 1;
            }
            b' ' | b'\n' | b'\r' | b'\t' => {}
            _ => return Err(PaperkiteError::InvalidInput("无效的 Base64 字符".into())),
        }
    }
    if vals.len() % 4 != 0 {
        return Err(PaperkiteError::InvalidInput("无效的 Base64 长度".into()));
    }
    let mut out = Vec::with_capacity((vals.len() / 4) * 3);
    for chunk in vals.chunks(4) {
        let n = ((chunk[0] as u32) << 18)
            | ((chunk[1] as u32) << 12)
            | ((chunk[2] as u32) << 6)
            | (chunk[3] as u32);
        out.push(((n >> 16) & 0xff) as u8);
        out.push(((n >> 8) & 0xff) as u8);
        out.push((n & 0xff) as u8);
    }
    for _ in 0..pad.min(2) {
        out.pop();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_creates_and_replaces_safely() {
        let dir = std::env::temp_dir().join(format!("paperkite_test_{}", Ulid::new()));
        let target = dir.join("chapters").join("ch_01.txt");

        atomic_write_bytes(&target, "初稿内容".as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "初稿内容");

        atomic_write_bytes(&target, "修订后正文内容".as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "修订后正文内容");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_path_traversal_ids() {
        assert!(validate_id("../secret").is_err());
        assert!(validate_id("bk/01").is_err());
        assert!(validate_id("").is_err());
        assert!(validate_id("bk_01abc-XYZ").is_ok());

        assert!(validate_snapshot_target_id("../secret").is_err());
        assert!(validate_snapshot_target_id("book_1/../../x").is_err());
        assert!(validate_snapshot_target_id("book.01").is_err());
        assert!(validate_snapshot_target_id("").is_err());
        assert!(validate_snapshot_target_id("book_bo_01abc-XYZ").is_ok());
        assert!(validate_snapshot_target_id("vol_vol_01abc").is_ok());
        assert!(validate_snapshot_target_id("chap_ch_01abc").is_ok());
    }

    #[test]
    fn concurrent_chapter_writes_preserve_all_updates_without_deadlock() {
        let dir = std::env::temp_dir().join(format!("paperkite_lock_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("并发锁测试".into(), "".into(), "".into())
            .unwrap();
        let mut ch_ids = Vec::new();
        for idx in 0..6 {
            let ch = store
                .create_chapter(&book.id, None, format!("第{}章", idx + 1), None)
                .unwrap();
            ch_ids.push(ch.id);
        }

        let mut handles = Vec::new();
        for (idx, cid) in ch_ids.iter().cloned().enumerate() {
            let s = store.clone();
            let bid = book.id.clone();
            handles.push(std::thread::spawn(move || {
                let text = "字".repeat((idx + 1) * 20);
                s.save_chapter_with_duration(&bid, &cid, text, 10).unwrap();
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let updated = store.get_book_tree(&book.id).unwrap();
        let total: usize = updated.chapters.iter().map(|c| c.word_count).sum();
        assert_eq!(total, (1..=6).map(|n| n * 20).sum::<usize>());
        let stats = store.get_daily_stats(&book.id).unwrap();
        assert_eq!(stats.entries.len(), 1);
        assert_eq!(stats.entries[0].active_seconds, 60);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_entity_outline_note_snapshot_trash_and_replace_are_deadlock_free() {
        let dir = std::env::temp_dir().join(format!("paperkite_stress_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("综合并发测试".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("关键词一初始正文".into()))
            .unwrap();
        let bo = store.create_book_outline(&book.id, "总纲一".into()).unwrap();
        let bo_scope = OutlineScope::Book {
            outline_id: bo.id.clone(),
        };
        store
            .save_outline(&book.id, bo_scope.clone(), "关键词一总纲".into())
            .unwrap();
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "关键词一笔记".into(),
                extensions: Default::default(),
            })
            .unwrap();
        let snap_id = {
            store
                .maybe_create_snapshot(&book.id, &ch.id, "快照内容", true, "manual")
                .unwrap();
            store.list_snapshots(&book.id, &ch.id).unwrap()[0].id.clone()
        };

        let s1 = store.clone();
        let b1 = book.id.clone();
        let t1 = std::thread::spawn(move || {
            for i in 0..8 {
                let ent = s1
                    .save_entity(
                        &b1,
                        crate::storage::entity::SaveEntityInput {
                            id: None,
                            name: format!("角色{i}"),
                            icon: "user".into(),
                            aliases: vec![],
                            highlight_enabled: true,
                            color_token: "character".into(),
                            summary_fields: vec![],
                            detail_markdown: "关键词一设定".into(),
                            tags: vec![],
                            extensions: Default::default(),
                        },
                    )
                    .unwrap();
                let ids: Vec<String> = s1.list_entities(&b1).unwrap().into_iter().map(|e| e.id).collect();
                s1.reorder_entities(&b1, &ids).unwrap();
                if i % 2 == 0 {
                    let tr = s1.move_entity_to_trash(&b1, &ent.id).unwrap();
                    s1.restore_trash_item(&tr.id).unwrap();
                }
            }
        });

        let s2 = store.clone();
        let b2 = book.id.clone();
        let scope2 = bo_scope.clone();
        let t2 = std::thread::spawn(move || {
            for i in 0..8 {
                s2.save_outline(&b2, scope2.clone(), format!("关键词一总纲第{i}次"))
                    .unwrap();
            }
        });

        let s3 = store.clone();
        let b3 = book.id.clone();
        let note_id3 = note.id.clone();
        let t3 = std::thread::spawn(move || {
            for i in 0..8 {
                s3.save_note(crate::storage::note::SaveNoteInput {
                    id: Some(note_id3.clone()),
                    scope: crate::models::note::NoteScope::Book,
                    book_id: Some(b3.clone()),
                    title: "笔记甲".into(),
                    tags: vec![],
                    content: format!("关键词一笔记第{i}次"),
                    extensions: Default::default(),
                })
                .unwrap();
            }
        });

        let s4 = store.clone();
        let b4 = book.id.clone();
        let ch_id4 = ch.id.clone();
        let t4 = std::thread::spawn(move || {
            for _ in 0..4 {
                let _ = crate::search::replace_in_book(
                    &s4,
                    &b4,
                    "关键词一",
                    "关键词二",
                    crate::search::SearchScope::All,
                    true,
                    None,
                )
                .unwrap();
                let _ = s4
                    .restore_snapshot_for_target(
                        &b4,
                        &SnapshotTarget::chapter(&ch_id4),
                        &snap_id,
                    )
                    .unwrap();
            }
        });

        t1.join().unwrap();
        t2.join().unwrap();
        t3.join().unwrap();
        t4.join().unwrap();

        assert_eq!(store.list_entities(&book.id).unwrap().len(), 8);
        assert!(store.read_chapter(&book.id, &ch.id).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_cover_or_avatar_preserves_existing_images() {
        let dir = std::env::temp_dir().join(format!("paperkite_img_tx_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store.create_book("封面测试".into(), "".into(), "".into()).unwrap();

        let valid_png = format!("data:image/png;base64,{}", base64_encode(b"fake-png-bytes"));
        let summary = store
            .set_book_cover(&book.id, Some(valid_png.clone()), false)
            .unwrap();
        assert_eq!(
            summary.cover_path.as_deref(),
            Some(format!("books/{}/cover.png", book.id).as_str())
        );

        // Invalid MIME must error and NOT delete the existing cover.png!
        assert!(store
            .set_book_cover(&book.id, Some("data:image/svg+xml;base64,PHN2Zz4=".into()), false)
            .is_err());
        assert!(store.book_dir(&book.id).unwrap().join("cover.png").exists());

        // Same for author avatar.
        let prof = store
            .save_author_profile("作者".into(), "".into(), Some(valid_png), false)
            .unwrap();
        assert_eq!(prof.avatar_path.as_deref(), Some("assets/avatar.png"));
        assert!(store
            .save_author_profile("作者".into(), "".into(), Some("data:text/plain;base64,abc".into()), false)
            .is_err());
        assert!(store.assets_dir().join("avatar.png").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_chapter_file_errors_instead_of_empty_and_can_restore_from_snapshot() {
        let dir = std::env::temp_dir().join(format!("paperkite_missing_ch_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store.create_book("缺文件测试".into(), "".into(), "".into()).unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("原始重要稿件".into()))
            .unwrap();
        store
            .maybe_create_snapshot(&book.id, &ch.id, "原始重要稿件", true, "manual")
            .unwrap();
        let snap_id = store.list_snapshots(&book.id, &ch.id).unwrap()[0].id.clone();

        // Simulate missing .txt file on disk.
        fs::remove_file(store.chapter_path(&book.id, &ch.id).unwrap()).unwrap();
        let err = store.read_chapter(&book.id, &ch.id).unwrap_err();
        assert_eq!(err.code(), "NOT_FOUND");
        assert!(err.to_string().contains("章节正文文件缺失"));

        // Restoring from snapshot still works and recreates the .txt file!
        let restored = store
            .restore_snapshot_for_target(&book.id, &SnapshotTarget::chapter(&ch.id), &snap_id)
            .unwrap();
        assert_eq!(restored, "原始重要稿件");
        assert_eq!(
            store.read_chapter(&book.id, &ch.id).unwrap().content,
            "原始重要稿件"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_workspace_index_rebuilds_from_books_and_protects_future_schema() {
        let dir = std::env::temp_dir().join(format!("paperkite_rebuild_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store.create_book("待恢复作品".into(), "".into(), "".into()).unwrap();
        store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文内容十个字啊".into()))
            .unwrap();

        // 1. Corrupt workspace.json -> ensure_initialized returns Err; rebuild backs up & recovers.
        fs::write(store.workspace_index_path(), "{ corrupted json").unwrap();
        assert!(store.ensure_initialized().is_err());

        let rebuilt = store.rebuild_workspace_index_from_books().unwrap();
        assert_eq!(rebuilt.books.len(), 1);
        assert_eq!(rebuilt.books[0].id, book.id);
        assert_eq!(rebuilt.books[0].title, "待恢复作品");
        let has_backup = fs::read_dir(store.root())
            .unwrap()
            .flatten()
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("workspace.json.corrupt.")
            });
        assert!(has_backup);

        // 2. Future schemaVersion must refuse rebuild so newer data is never downgraded.
        fs::write(
            store.workspace_index_path(),
            r#"{"schemaVersion": 999, "books": []}"#,
        )
        .unwrap();
        let err = store.rebuild_workspace_index_from_books().unwrap_err();
        assert_eq!(err.code(), "UNSUPPORTED_SCHEMA");

        // 3. Future schemaVersion in a child book.json must fail BEFORE moving workspace.json.
        fs::write(store.workspace_index_path(), "{ corrupted json").unwrap();
        let future_book_dir = store.books_dir().join("bk_future");
        fs::create_dir_all(&future_book_dir).unwrap();
        fs::write(
            future_book_dir.join("book.json"),
            r#"{"schemaVersion": 99, "id": "bk_future", "title": "高版本书"}"#,
        )
        .unwrap();
        let err = store.rebuild_workspace_index_from_books().unwrap_err();
        assert_eq!(err.code(), "UNSUPPORTED_SCHEMA");
        assert!(
            store.workspace_index_path().exists(),
            "workspace.json must stay untouched when a child book has newer schemaVersion"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_json_bytes_blocks_u32_truncation_schema_version_and_trash_restore_requires_content() {
        // 2^32 would truncate to 0 under `as u32`; must still be rejected as unsupported schema.
        let huge_schema = br#"{"schemaVersion": 4294967296, "books": []}"#;
        let err = read_json_bytes::<crate::models::workspace::WorkspaceIndex>(huge_schema)
            .unwrap_err();
        assert_eq!(err.code(), "UNSUPPORTED_SCHEMA");

        // Restoring a chapter whose trash content.txt is missing must error and keep the trash dir.
        let dir = std::env::temp_dir().join(format!("paperkite_trash_missing_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store.create_book("测试作品".into(), "".into(), "".into()).unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文内容".into()))
            .unwrap();
        let trashed = store.move_chapter_to_trash(&book.id, &ch.id).unwrap();
        let trash_dir = store.trash_dir().join(&trashed.id);
        fs::remove_file(trash_dir.join("content.txt")).unwrap();

        let err = store.restore_trash_item(&trashed.id).unwrap_err();
        assert_eq!(err.code(), "NOT_FOUND");
        assert!(
            trash_dir.exists(),
            "trash entry must be preserved when content.txt is missing"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_entity_and_note_reject_nonexistent_id_and_deleted_book() {
        let dir = std::env::temp_dir().join(format!("paperkite_no_resurrect_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();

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
                    detail_markdown: "设定内容".into(),
                    tags: vec![],
                    extensions: Default::default(),
                },
            )
            .unwrap();
        let note = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "笔记内容".into(),
                extensions: Default::default(),
            })
            .unwrap();

        store.move_entity_to_trash(&book.id, &ent.id).unwrap();
        store
            .move_note_to_trash(&crate::models::note::NoteScope::Book, Some(&book.id), &note.id)
            .unwrap();

        let ent_err = store
            .save_entity(
                &book.id,
                crate::storage::entity::SaveEntityInput {
                    id: Some(ent.id.clone()),
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "尝试复活".into(),
                    tags: vec![],
                    extensions: Default::default(),
                },
            )
            .unwrap_err();
        assert!(matches!(ent_err, PaperkiteError::NotFound(_)), "got {ent_err:?}");
        assert!(!store.entity_path(&book.id, &ent.id).unwrap().exists());

        let note_err = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: Some(note.id.clone()),
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "尝试复活".into(),
                extensions: Default::default(),
            })
            .unwrap_err();
        assert!(matches!(note_err, PaperkiteError::NotFound(_)), "got {note_err:?}");
        assert!(!store.book_note_path(&book.id, &note.id).unwrap().exists());

        store.move_book_to_trash(&book.id).unwrap();
        let book_dir = store.book_dir(&book.id).unwrap();
        assert!(!book_dir.exists());

        let del_book_ent_err = store
            .save_entity(
                &book.id,
                crate::storage::entity::SaveEntityInput {
                    id: None,
                    name: "角色乙".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "幽灵设定".into(),
                    tags: vec![],
                    extensions: Default::default(),
                },
            )
            .unwrap_err();
        assert!(
            matches!(del_book_ent_err, PaperkiteError::NotFound(_)),
            "got {del_book_ent_err:?}"
        );
        assert!(!book_dir.exists(), "must not recreate deleted book dir");

        let del_book_note_err = store
            .save_note(crate::storage::note::SaveNoteInput {
                id: None,
                scope: crate::models::note::NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记乙".into(),
                tags: vec![],
                content: "幽灵笔记".into(),
                extensions: Default::default(),
            })
            .unwrap_err();
        assert!(
            matches!(del_book_note_err, PaperkiteError::NotFound(_)),
            "got {del_book_note_err:?}"
        );
        assert!(!book_dir.exists(), "must not recreate deleted book dir");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reorder_catalog_rejects_nonexistent_volume_id() {
        let dir = std::env::temp_dir().join(format!("paperkite_reorder_vol_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文".into()))
            .unwrap();

        let err = store
            .reorder_catalog(
                &book.id,
                vec![],
                vec![crate::storage::catalog::ChapterOrderItem {
                    id: ch.id.clone(),
                    volume_id: Some("vol_nonexistent".into()),
                    order: 0,
                }],
            )
            .unwrap_err();
        assert!(matches!(err, PaperkiteError::NotFound(_)), "got {err:?}");

        let tree = store.get_book_tree(&book.id).unwrap();
        assert_eq!(tree.chapters[0].volume_id, None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_rel_path_allowlist_and_read_asset_size_cap() {
        assert_eq!(
            allowed_image_mime_for_rel_path("assets/avatar.png"),
            Some("image/png")
        );
        assert_eq!(
            allowed_image_mime_for_rel_path("books/bk_test123/cover.webp"),
            Some("image/webp")
        );
        assert_eq!(allowed_image_mime_for_rel_path("assets/avatar.evil.png"), None);
        assert_eq!(
            allowed_image_mime_for_rel_path("books/bk_test123/cover.extra.jpg"),
            None
        );
        assert_eq!(allowed_image_mime_for_rel_path("books/bk_test123/book.json"), None);
        assert_eq!(allowed_image_mime_for_rel_path("../assets/avatar.png"), None);

        let dir = std::env::temp_dir().join(format!("pk_asset_cap_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        fs::create_dir_all(store.assets_dir()).unwrap();
        let oversized = vec![0x89u8; MAX_IMAGE_BYTES + 16];
        fs::write(store.assets_dir().join("avatar.png"), oversized).unwrap();

        let err = store.read_asset_data_url("assets/avatar.png").unwrap_err();
        assert!(err.to_string().contains("安全上限"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn book_locks_provide_mutual_exclusion_and_reclaim_dropped_entries() {
        let dir = std::env::temp_dir().join(format!("pk_weak_locks_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());

        let lock_a1 = store.book_mutex("bk_a").unwrap();
        let lock_a2 = store.book_mutex("bk_a").unwrap();
        assert!(Arc::ptr_eq(&lock_a1, &lock_a2));

        let guard = lock_a1.lock().unwrap();
        assert!(matches!(
            lock_a2.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        ));
        drop(guard);
        drop(lock_a2);
        drop(lock_a1);

        // At this point `bk_a` is 1 dead Weak entry; inserting 64 more triggers `map.len() > 64`
        // pruning on the 64th insert, reclaiming all previously dropped entries and leaving only 1.
        for i in 0..64 {
            let l = store.book_mutex(&format!("bk_tmp_{i}")).unwrap();
            drop(l);
        }
        assert_eq!(
            store.book_locks_len(),
            1,
            "expected dead weak lock entries to be reclaimed when map.len() > 64"
        );

        // Re-acquiring an active lock keeps the exact same Arc across churn/pruning.
        let held = store.book_mutex("bk_active").unwrap();
        for i in 0..80 {
            let _ = store.book_mutex(&format!("bk_churn_{i}")).unwrap();
        }
        assert!(store.book_locks_len() <= 64);
        let held_again = store.book_mutex("bk_active").unwrap();
        assert!(Arc::ptr_eq(&held, &held_again));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sweep_stale_temp_files_removes_only_expired_dot_tmp_files() {
        let dir = std::env::temp_dir().join(format!("pk_sweep_tmp_{}", Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        fs::create_dir_all(store.root().join(".paperkite").join("snapshots")).unwrap();
        fs::create_dir_all(store.root().join(".git")).unwrap();
        fs::create_dir_all(store.root().join("books").join("bk_1").join("chapters")).unwrap();

        let stale_root = store.root().join(".workspace.json.01ABC.tmp");
        let stale_nested = store
            .root()
            .join("books")
            .join("bk_1")
            .join("chapters")
            .join(".ch_1.txt.01DEF.tmp");
        let fresh_tmp = store.root().join(".fresh.tmp");
        let normal_tmp = store.root().join("normal.tmp");
        let dot_non_tmp = store.root().join(".paperkite").join(".config");
        let snap_tmp = store
            .root()
            .join(".paperkite")
            .join("snapshots")
            .join(".snap.tmp");
        let git_tmp = store.root().join(".git").join(".git.tmp");

        for p in [
            &stale_root,
            &stale_nested,
            &normal_tmp,
            &dot_non_tmp,
            &snap_tmp,
            &git_tmp,
        ] {
            fs::write(p, b"tmp").unwrap();
        }

        // Sweep with future `now` so existing dot-tmp files outside skipped dirs are expired.
        let future_now = std::time::SystemTime::now() + std::time::Duration::from_secs(7200);
        let removed =
            sweep_stale_temp_files_in_dir(store.root(), 0, future_now, std::time::Duration::from_secs(3600));
        assert_eq!(removed, 2);
        assert!(!stale_root.exists());
        assert!(!stale_nested.exists());
        assert!(normal_tmp.exists());
        assert!(dot_non_tmp.exists());
        assert!(snap_tmp.exists());
        assert!(git_tmp.exists());

        // Fresh dot-tmp file must be preserved when using real wall-clock `now` and 1h TTL.
        fs::write(&fresh_tmp, b"fresh").unwrap();
        assert_eq!(
            store.sweep_stale_temp_files(std::time::Duration::from_secs(3600)),
            0
        );
        assert!(fresh_tmp.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
