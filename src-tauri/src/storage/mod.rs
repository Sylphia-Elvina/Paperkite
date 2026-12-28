pub mod catalog;
pub mod entity;
pub mod note;
pub mod outline;
pub mod snapshot;
pub mod trash;
pub mod workspace;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use serde::de::DeserializeOwned;
use serde::Serialize;
use ulid::Ulid;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, OutlineScope};
use crate::models::workspace::WorkspaceIndex;
use crate::models::SCHEMA_VERSION;
use crate::storage::snapshot::{SnapshotTarget, SnapshotTargetKind};
use crate::util::safe_resolve_rel_path;

/// Root manager for all local-first Paperkite files.
/// Lock hierarchy (strict DAG, never re-enter same lock):
/// `book_lock(book_id)` -> `workspace_lock` -> `snapshot_lock`.
#[derive(Debug, Clone)]
pub struct WorkspaceStore {
    root: PathBuf,
    workspace_lock: Arc<Mutex<()>>,
    book_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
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
        Ok(map
            .entry(book_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone())
    }

    pub fn root(&self) -> &Path {
        &self.root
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
        if !full.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&full)?;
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
        if path.exists() {
            let _ = fs::remove_file(&path);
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
        fs::rename(&tmp_path, target)?;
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
    let is_valid_loc = (parts.len() == 2 && parts[0] == "assets" && parts[1].starts_with("avatar."))
        || (parts.len() == 3
            && parts[0] == "books"
            && validate_id(parts[1]).is_ok()
            && parts[2].starts_with("cover."));
    if !is_valid_loc {
        return None;
    }
    let ext = rel_path.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

pub fn parse_image_data_url(data_url: &str) -> PaperkiteResult<(&'static str, Vec<u8>)> {
    const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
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
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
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
}
