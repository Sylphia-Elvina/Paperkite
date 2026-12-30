use std::collections::HashSet;
use std::fs;
use std::path::Path;
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, OutlineScope};
use crate::models::entity::EntityCard;
use crate::models::note::NoteItem;
use crate::models::stats::DailyStatsLog;
use crate::models::sync::SyncFileEntry;
use crate::models::workspace::{AuthorProfile, WorkspaceIndex};
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{
    atomic_write_bytes, backup_corrupt_json_file, count_novel_words, read_json_bytes,
    read_json_file, WorkspaceStore,
};
use crate::sync::path_filter::{parse_sync_text_doc_target, SyncTextDocTarget};
use crate::util::{normalize_line_endings, safe_resolve_rel_path, sha256_hex};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConflictResolutionChoice {
    Local,
    Remote,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConflictKind {
    Chapter,
    Outline,
    Entity,
    Note,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictItem {
    /// Relative POSIX path of the conflict copy inside workspace root.
    pub id: String,
    /// Relative POSIX path of the primary file.
    pub target_path: String,
    pub kind: ConflictKind,
    pub book_id: Option<String>,
    pub book_title: Option<String>,
    pub chapter_id: Option<String>,
    pub chapter_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_title: Option<String>,
    pub conflict_file_name: String,
    pub created_at: DateTime<Utc>,
    pub current_content: String,
    pub conflict_content: String,
    pub current_word_count: usize,
    pub conflict_word_count: usize,
    #[serde(default)]
    pub target_missing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_error: Option<String>,
    #[serde(default)]
    pub can_adopt_local: bool,
    #[serde(default)]
    pub can_adopt_remote: bool,
}

/// Builds a conflict copy relative path:
/// e.g. `books/bk_1/chapters/ch_1.txt` -> `books/bk_1/chapters/ch_1.conflict.<tag>.<ts>.txt`
pub fn make_conflict_rel_path(target_rel_path: &str, tag: &str, ts: DateTime<Utc>) -> String {
    let clean_tag: String = tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(24)
        .collect();
    let tag_part = if clean_tag.is_empty() {
        "remote".to_string()
    } else {
        clean_tag
    };
    let ts_part = ts.format("%Y%m%dT%H%M%S%.3fZ").to_string();

    let (dir, filename) = match target_rel_path.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, target_rel_path),
    };

    let conflict_name = match filename.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}.conflict.{tag_part}.{ts_part}.{ext}"),
        None => format!("{filename}.conflict.{tag_part}.{ts_part}"),
    };

    match dir {
        Some(d) => format!("{d}/{conflict_name}"),
        None => conflict_name,
    }
}

/// Builds a collision-free conflict copy relative path by appending `-2`, `-3`, ... to `tag`
/// whenever the candidate already exists on disk or in `reserved`.
pub fn make_unique_conflict_rel_path(
    root: &Path,
    target_rel_path: &str,
    tag: &str,
    ts: DateTime<Utc>,
    reserved: &HashSet<String>,
) -> PaperkiteResult<String> {
    let base_tag: String = tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(18)
        .collect();
    let base_tag = if base_tag.is_empty() {
        "remote".to_string()
    } else {
        base_tag
    };

    let first = make_conflict_rel_path(target_rel_path, &base_tag, ts);
    if !reserved.contains(&first) && !safe_resolve_rel_path(root, &first)?.exists() {
        return Ok(first);
    }

    for seq in 2u32..1000 {
        let candidate_tag = format!("{base_tag}-{seq}");
        let candidate = make_conflict_rel_path(target_rel_path, &candidate_tag, ts);
        if !reserved.contains(&candidate) && !safe_resolve_rel_path(root, &candidate)?.exists() {
            return Ok(candidate);
        }
    }

    Err(PaperkiteError::Sync(format!(
        "冲突副本命名碰撞次数过多，无法为 {target_rel_path} 生成唯一冲突文件"
    )))
}

/// Parses a conflict filename timestamp in either millisecond precision
/// (`%Y%m%dT%H%M%S%.3fZ`) or legacy second precision (`%Y%m%dT%H%M%SZ`).
pub fn parse_conflict_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(raw, "%Y%m%dT%H%M%S%.3fZ")
        .or_else(|_| NaiveDateTime::parse_from_str(raw, "%Y%m%dT%H%M%SZ"))
        .ok()
        .map(|dt| dt.and_utc())
}

fn parse_conflict_suffix(after: &str) -> (Option<DateTime<Utc>>, Option<&str>) {
    let parts: Vec<&str> = after.split('.').collect();
    if parts.len() >= 4 {
        let maybe_ms_with_ext = format!("{}.{}", parts[parts.len() - 3], parts[parts.len() - 2]);
        if let Some(dt) = parse_conflict_timestamp(&maybe_ms_with_ext) {
            return (Some(dt), Some(parts[parts.len() - 1]));
        }
        let maybe_ms_no_ext = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
        if let Some(dt) = parse_conflict_timestamp(&maybe_ms_no_ext) {
            return (Some(dt), None);
        }
        let legacy_ts = parse_conflict_timestamp(parts[parts.len() - 2]);
        return (legacy_ts, Some(parts[parts.len() - 1]));
    }
    if parts.len() == 3 {
        let maybe_ms_no_ext = format!("{}.{}", parts[1], parts[2]);
        if let Some(dt) = parse_conflict_timestamp(&maybe_ms_no_ext) {
            return (Some(dt), None);
        }
        let legacy_ts = parse_conflict_timestamp(parts[1]);
        return (legacy_ts, Some(parts[2]));
    }
    if parts.len() == 2 {
        return (parse_conflict_timestamp(parts[1]), None);
    }
    (None, None)
}

/// Derives the primary target relative path from a conflict file relative path.
pub fn parse_target_from_conflict_rel_path(conflict_rel_path: &str) -> Option<String> {
    let (dir, filename) = match conflict_rel_path.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, conflict_rel_path),
    };
    let idx = filename.find(".conflict.")?;
    let stem = &filename[..idx];
    let after = &filename[idx + ".conflict.".len()..];
    // Expect `<tag>.<ts>.<ext>` or `<tag>.<ts>` where `<ts>` may contain milliseconds (`.123Z`).
    let (_, ext) = parse_conflict_suffix(after);
    let primary_name = match ext {
        Some(ext) => format!("{stem}.{ext}"),
        None => stem.to_string(),
    };

    Some(match dir {
        Some(d) => format!("{d}/{primary_name}"),
        None => primary_name,
    })
}

/// Parses the embedded creation timestamp from a conflict filename, if present.
pub fn parse_conflict_created_at(conflict_rel_path: &str) -> Option<DateTime<Utc>> {
    let filename = conflict_rel_path
        .rsplit_once('/')
        .map(|(_, f)| f)
        .unwrap_or(conflict_rel_path);
    let idx = filename.find(".conflict.")?;
    let after = &filename[idx + ".conflict.".len()..];
    let (ts, _) = parse_conflict_suffix(after);
    ts
}

pub fn is_conflict_filename(name: &str) -> bool {
    name.contains(".conflict.")
}

fn collect_conflict_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> PaperkiteResult<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".paperkite" || name == "trash" || name.ends_with(".tmp") {
            continue;
        }
        if path.is_dir() {
            collect_conflict_files(root, &path, out)?;
        } else if path.is_file() && is_conflict_filename(&name) {
            if let Ok(rel) = path.strip_prefix(root) {
                let posix = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(posix);
            }
        }
    }
    Ok(())
}

fn collect_conflicts_for_rel_path(
    root: &Path,
    target_rel_path: &str,
) -> PaperkiteResult<Vec<String>> {
    let (dir_rel, _) = match target_rel_path.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, target_rel_path),
    };
    let dir_abs = match dir_rel {
        Some(d) => safe_resolve_rel_path(root, d)?,
        None => root.to_path_buf(),
    };
    if !dir_abs.exists() {
        return Ok(Vec::new());
    }
    let mut matches = Vec::new();
    for entry in fs::read_dir(&dir_abs)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".tmp") || !is_conflict_filename(&name) || !path.is_file() {
            continue;
        }
        let rel_posix = match dir_rel {
            Some(d) => format!("{d}/{name}"),
            None => name,
        };
        if parse_target_from_conflict_rel_path(&rel_posix).as_deref() == Some(target_rel_path) {
            matches.push(rel_posix);
        }
    }
    matches.sort();
    Ok(matches)
}

/// Checks whether at least one unresolved `.conflict.*` file exists for `target_rel_path`
/// by inspecting only the owning directory (O(directory entries), zero file reads).
pub(crate) fn has_conflict_for_rel_path(
    root: &Path,
    target_rel_path: &str,
) -> PaperkiteResult<bool> {
    Ok(!collect_conflicts_for_rel_path(root, target_rel_path)?.is_empty())
}

fn has_any_conflict_in_dir(root: &Path, dir: &Path) -> PaperkiteResult<bool> {
    if !dir.exists() {
        return Ok(false);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".paperkite" || name == "trash" || name.ends_with(".tmp") {
            continue;
        }
        if path.is_dir() {
            if has_any_conflict_in_dir(root, &path)? {
                return Ok(true);
            }
        } else if path.is_file() && is_conflict_filename(&name) {
            if let Ok(rel) = path.strip_prefix(root) {
                let posix = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                if let Some(target_path) = parse_target_from_conflict_rel_path(&posix) {
                    if parse_sync_text_doc_target(&target_path).is_some() {
                        return Ok(true);
                    }
                }
            }
        }
    }
    Ok(false)
}

/// Early-exit scan checking whether any unresolved text sync conflict exists under `books/<book_id>`.
pub(crate) fn has_any_conflict_in_book(root: &Path, book_id: &str) -> PaperkiteResult<bool> {
    let book_dir = safe_resolve_rel_path(root, &format!("books/{book_id}"))?;
    has_any_conflict_in_dir(root, &book_dir)
}

/// Uniform deletion guard (H4): blocks deleting a document/volume/chapter/outline/entity/note
/// while any of its target paths has an unresolved sync conflict copy.
pub(crate) fn ensure_no_conflict_for_paths(
    root: &Path,
    rel_paths: &[String],
    subject: &str,
) -> PaperkiteResult<()> {
    for rel in rel_paths {
        if has_conflict_for_rel_path(root, rel)? {
            return Err(PaperkiteError::SyncConflictsPending(format!(
                "{subject}存在未解决的同步冲突，请先在冲突窗口处理冲突后再删除"
            )));
        }
    }
    Ok(())
}

/// Uniform whole-book deletion guard (H4): blocks moving a book to trash while any file inside it
/// has an unresolved sync conflict copy.
pub(crate) fn ensure_no_conflict_in_book(root: &Path, book_id: &str) -> PaperkiteResult<()> {
    if has_any_conflict_in_book(root, book_id)? {
        return Err(PaperkiteError::SyncConflictsPending(
            "该作品内存在未解决的同步冲突，请先在冲突窗口处理冲突后再删除".into(),
        ));
    }
    Ok(())
}

/// Counts valid sync conflict copies without reading file contents, loading book trees,
/// or calculating word counts. Matches `list_conflicts(store, filter_book_id).len()`.
pub fn count_conflicts(
    store: &WorkspaceStore,
    filter_book_id: Option<&str>,
) -> PaperkiteResult<usize> {
    let mut rel_paths = Vec::new();
    collect_conflict_files(store.root(), store.root(), &mut rel_paths)?;
    let mut count = 0usize;
    for rel in rel_paths {
        let Some(target_path) = parse_target_from_conflict_rel_path(&rel) else {
            continue;
        };
        let Some(target) = parse_sync_text_doc_target(&target_path) else {
            continue;
        };
        if let Some(wanted) = filter_book_id {
            if target.book_id() != Some(wanted) {
                continue;
            }
        }
        count += 1;
    }
    Ok(count)
}

fn validate_target_doc_bytes(
    target: &SyncTextDocTarget,
    raw: &[u8],
) -> PaperkiteResult<Option<String>> {
    let text = std::str::from_utf8(raw)
        .map_err(|e| PaperkiteError::InvalidInput(format!("文件不是有效的 UTF-8 文本: {e}")))?;

    match target {
        SyncTextDocTarget::Chapter { .. } | SyncTextDocTarget::Outline { .. } => Ok(None),
        SyncTextDocTarget::Entity { entity_id, .. } => {
            let card: EntityCard = read_json_bytes(text.as_bytes()).map_err(|e| match e {
                PaperkiteError::UnsupportedSchemaVersion { .. } => e,
                other => PaperkiteError::InvalidInput(format!("设定卡 JSON 格式无效: {other}")),
            })?;
            if card.id != *entity_id {
                return Err(PaperkiteError::InvalidInput(format!(
                    "设定 ID ({}) 与目标文件 ({entity_id}) 不一致",
                    card.id
                )));
            }
            Ok(Some(card.name))
        }
        SyncTextDocTarget::Note { book_id, note_id } => {
            let note: NoteItem = read_json_bytes(text.as_bytes()).map_err(|e| match e {
                PaperkiteError::UnsupportedSchemaVersion { .. } => e,
                other => PaperkiteError::InvalidInput(format!("笔记 JSON 格式无效: {other}")),
            })?;
            if note.id != *note_id || note.book_id.as_deref() != Some(book_id.as_str()) {
                return Err(PaperkiteError::InvalidInput(format!(
                    "笔记标识 ({}, book={:?}) 与目标路径 ({note_id}, book={book_id}) 不一致",
                    note.id, note.book_id
                )));
            }
            Ok(Some(if note.title.trim().is_empty() {
                "无标题笔记".to_string()
            } else {
                note.title
            }))
        }
        SyncTextDocTarget::WorkspaceIndex => {
            let _: WorkspaceIndex = read_json_bytes(text.as_bytes()).map_err(|e| match e {
                PaperkiteError::UnsupportedSchemaVersion { .. } => e,
                other => PaperkiteError::InvalidInput(format!("工作区索引 JSON 格式无效: {other}")),
            })?;
            Ok(Some("书库索引".to_string()))
        }
        SyncTextDocTarget::AuthorProfile => {
            let profile: AuthorProfile = read_json_bytes(text.as_bytes()).map_err(|e| match e {
                PaperkiteError::UnsupportedSchemaVersion { .. } => e,
                other => PaperkiteError::InvalidInput(format!("作者资料 JSON 格式无效: {other}")),
            })?;
            let label = if profile.nickname.trim().is_empty() {
                "作者名片".to_string()
            } else {
                format!("作者名片 · {}", profile.nickname.trim())
            };
            Ok(Some(label))
        }
        SyncTextDocTarget::BookMeta { book_id } => {
            let book: BookMeta = read_json_bytes(text.as_bytes()).map_err(|e| match e {
                PaperkiteError::UnsupportedSchemaVersion { .. } => e,
                other => PaperkiteError::InvalidInput(format!("作品元数据 JSON 格式无效: {other}")),
            })?;
            if book.id != *book_id {
                return Err(PaperkiteError::InvalidInput(format!(
                    "作品 ID ({}) 与目标作品目录 ({book_id}) 不一致",
                    book.id
                )));
            }
            Ok(Some(book.title))
        }
        SyncTextDocTarget::DailyStats { .. } => {
            let _: DailyStatsLog = read_json_bytes(text.as_bytes()).map_err(|e| match e {
                PaperkiteError::UnsupportedSchemaVersion { .. } => e,
                other => PaperkiteError::InvalidInput(format!("字数统计 JSON 格式无效: {other}")),
            })?;
            Ok(Some("每日字数统计".to_string()))
        }
    }
}

fn resolve_outline_title(book: &BookMeta, scope: &OutlineScope) -> String {
    match scope {
        OutlineScope::Book { outline_id } => book
            .book_outlines
            .iter()
            .find(|o| &o.id == outline_id)
            .map(|o| format!("总纲 · {}", o.title))
            .unwrap_or_else(|| "作品总纲".to_string()),
        OutlineScope::Volume { volume_id } => book
            .volumes
            .iter()
            .find(|v| &v.id == volume_id)
            .map(|v| format!("卷纲 · {}", v.title))
            .unwrap_or_else(|| "分卷大纲".to_string()),
        OutlineScope::Chapter { chapter_id } => book
            .chapters
            .iter()
            .find(|c| &c.id == chapter_id)
            .map(|c| format!("章纲 · {}", c.title))
            .unwrap_or_else(|| "章节大纲".to_string()),
    }
}

fn check_target_catalog_exists(
    store: &WorkspaceStore,
    target: &SyncTextDocTarget,
) -> (Option<BookMeta>, bool) {
    match target {
        SyncTextDocTarget::WorkspaceIndex | SyncTextDocTarget::AuthorProfile => (None, true),
        SyncTextDocTarget::BookMeta { book_id } => {
            let book = store.get_book_tree(book_id).ok();
            if book.is_some() {
                return (book, true);
            }
            // Allow recovering a corrupt local `book.json` as long as the book file still exists
            // or the book is registered in workspace.json; still reject trashed/deleted books.
            let file_exists = store.book_meta_path(book_id).is_ok_and(|p| p.exists());
            let in_workspace = read_json_file::<WorkspaceIndex>(&store.workspace_index_path())
                .ok()
                .is_some_and(|ws| ws.books.iter().any(|b| &b.id == book_id));
            (None, file_exists || in_workspace)
        }
        SyncTextDocTarget::Entity { book_id, .. }
        | SyncTextDocTarget::Note { book_id, .. }
        | SyncTextDocTarget::DailyStats { book_id } => {
            let book = store.get_book_tree(book_id).ok();
            let exists = book.is_some();
            (book, exists)
        }
        SyncTextDocTarget::Chapter {
            book_id,
            chapter_id,
        } => {
            let book = store.get_book_tree(book_id).ok();
            let exists = book
                .as_ref()
                .is_some_and(|b| b.chapters.iter().any(|c| &c.id == chapter_id));
            (book, exists)
        }
        SyncTextDocTarget::Outline { book_id, scope } => {
            let book = store.get_book_tree(book_id).ok();
            let exists = book
                .as_ref()
                .is_some_and(|b| WorkspaceStore::verify_outline_target_exists(b, scope).is_ok());
            (book, exists)
        }
    }
}

fn classify_conflict_kind(target: &SyncTextDocTarget) -> ConflictKind {
    match target {
        SyncTextDocTarget::Chapter { .. } => ConflictKind::Chapter,
        SyncTextDocTarget::Outline { .. } => ConflictKind::Outline,
        SyncTextDocTarget::Entity { .. } => ConflictKind::Entity,
        SyncTextDocTarget::Note { .. } => ConflictKind::Note,
        SyncTextDocTarget::BookMeta { .. }
        | SyncTextDocTarget::DailyStats { .. }
        | SyncTextDocTarget::WorkspaceIndex
        | SyncTextDocTarget::AuthorProfile => ConflictKind::Other,
    }
}

fn join_errors(local_err: Option<&str>, remote_err: Option<&str>) -> Option<String> {
    match (local_err, remote_err) {
        (Some(l), Some(r)) => Some(format!("本地：{l}；云端：{r}")),
        (Some(l), None) => Some(format!("本地：{l}")),
        (None, Some(r)) => Some(format!("云端：{r}")),
        (None, None) => None,
    }
}

struct ConflictAssessment {
    target_rel: String,
    can_adopt_local: bool,
    can_adopt_remote: bool,
}

fn assess_conflict_health(
    store: &WorkspaceStore,
    conflict_id: &str,
) -> PaperkiteResult<ConflictAssessment> {
    if !is_conflict_filename(conflict_id) {
        return Err(PaperkiteError::InvalidInput("无效的冲突文件标识".into()));
    }
    let target_rel = parse_target_from_conflict_rel_path(conflict_id)
        .ok_or_else(|| PaperkiteError::InvalidInput("无法解析冲突对应的主文件路径".into()))?;
    let target = parse_sync_text_doc_target(&target_rel).ok_or_else(|| {
        PaperkiteError::InvalidInput(format!(
            "冲突对应的主文件路径不在支持的文本同步白名单内: {target_rel}"
        ))
    })?;
    let conflict_abs = safe_resolve_rel_path(store.root(), conflict_id)?;
    if !conflict_abs.exists() {
        return Err(PaperkiteError::NotFound(conflict_id.to_string()));
    }
    let target_abs = safe_resolve_rel_path(store.root(), &target_rel)?;

    let (_, catalog_exists) = check_target_catalog_exists(store, &target);
    let book_or_catalog_missing = !catalog_exists;

    let remote_error = match fs::read(&conflict_abs) {
        Ok(bytes) => validate_target_doc_bytes(&target, &bytes)
            .err()
            .map(|e| e.to_string()),
        Err(err) => Some(format!("读取云端冲突副本失败: {err}")),
    };

    let (target_file_missing, local_error, local_unsupported_schema) = match fs::read(&target_abs) {
        Ok(bytes) => match validate_target_doc_bytes(&target, &bytes) {
            Ok(_) => (false, None, false),
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => {
                (false, Some(err.to_string()), true)
            }
            Err(err) => (false, Some(err.to_string()), false),
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (true, None, false),
        Err(err) => (false, Some(format!("读取本地主文件失败: {err}")), false),
    };

    let target_missing = target_file_missing || book_or_catalog_missing;
    let can_adopt_local = !target_missing && local_error.is_none();
    // Never allow downgrading a newer-schemaVersion local primary file via `Remote` overwrite;
    // marking both sides unadoptable unlocks the safe cleanup escape hatch without touching local/cloud data.
    let can_adopt_remote =
        !book_or_catalog_missing && remote_error.is_none() && !local_unsupported_schema;

    Ok(ConflictAssessment {
        target_rel,
        can_adopt_local,
        can_adopt_remote,
    })
}

pub fn list_conflicts(
    store: &WorkspaceStore,
    filter_book_id: Option<&str>,
) -> PaperkiteResult<Vec<ConflictItem>> {
    let mut rel_paths = Vec::new();
    collect_conflict_files(store.root(), store.root(), &mut rel_paths)?;
    rel_paths.sort();

    let mut items = Vec::new();
    for rel in rel_paths {
        let Some(target_path) = parse_target_from_conflict_rel_path(&rel) else {
            continue;
        };
        let Some(target) = parse_sync_text_doc_target(&target_path) else {
            continue;
        };

        let book_id = target.book_id().map(|s| s.to_string());
        if let Some(wanted) = filter_book_id {
            if book_id.as_deref() != Some(wanted) {
                continue;
            }
        }

        let kind = classify_conflict_kind(&target);
        let chapter_id = match &target {
            SyncTextDocTarget::Chapter { chapter_id, .. } => Some(chapter_id.clone()),
            SyncTextDocTarget::Outline { .. }
            | SyncTextDocTarget::Entity { .. }
            | SyncTextDocTarget::Note { .. }
            | SyncTextDocTarget::BookMeta { .. }
            | SyncTextDocTarget::DailyStats { .. }
            | SyncTextDocTarget::WorkspaceIndex
            | SyncTextDocTarget::AuthorProfile => None,
        };

        let (book_tree, catalog_exists) = check_target_catalog_exists(store, &target);
        let book_title = book_tree.as_ref().map(|b| b.title.clone());
        let chapter_title = chapter_id.as_ref().and_then(|cid| {
            book_tree.as_ref().and_then(|b| {
                b.chapters
                    .iter()
                    .find(|c| &c.id == cid)
                    .map(|c| c.title.clone())
            })
        });

        let conflict_abs = safe_resolve_rel_path(store.root(), &rel)?;
        let target_abs = safe_resolve_rel_path(store.root(), &target_path)?;

        let (conflict_content, remote_title, remote_error) = match fs::read(&conflict_abs) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                match validate_target_doc_bytes(&target, &bytes) {
                    Ok(title) => (text, title, None),
                    Err(err) => (text, None, Some(err.to_string())),
                }
            }
            Err(err) => (
                String::new(),
                None,
                Some(format!("读取云端冲突副本失败: {err}")),
            ),
        };

        let (
            current_content,
            local_title,
            target_file_missing,
            local_error,
            local_unsupported_schema,
        ) = match fs::read(&target_abs) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                match validate_target_doc_bytes(&target, &bytes) {
                    Ok(title) => (text, title, false, None, false),
                    Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => {
                        (text, None, false, Some(err.to_string()), true)
                    }
                    Err(err) => (text, None, false, Some(err.to_string()), false),
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                (String::new(), None, true, None, false)
            }
            Err(err) => (
                String::new(),
                None,
                false,
                Some(format!("读取本地主文件失败: {err}")),
                false,
            ),
        };

        let book_or_catalog_missing = !catalog_exists;
        let target_missing = target_file_missing || book_or_catalog_missing;
        let can_adopt_local = !target_missing && local_error.is_none();
        let can_adopt_remote =
            !book_or_catalog_missing && remote_error.is_none() && !local_unsupported_schema;
        let read_error = join_errors(local_error.as_deref(), remote_error.as_deref());

        let item_title = match &target {
            SyncTextDocTarget::Outline { scope, .. } => book_tree
                .as_ref()
                .map(|b| resolve_outline_title(b, scope)),
            SyncTextDocTarget::Chapter { .. }
            | SyncTextDocTarget::Entity { .. }
            | SyncTextDocTarget::Note { .. }
            | SyncTextDocTarget::BookMeta { .. }
            | SyncTextDocTarget::DailyStats { .. }
            | SyncTextDocTarget::WorkspaceIndex
            | SyncTextDocTarget::AuthorProfile => chapter_title
                .clone()
                .or(local_title)
                .or(remote_title),
        };

        let created_at = parse_conflict_created_at(&rel)
            .or_else(|| {
                fs::metadata(&conflict_abs)
                    .and_then(|m| m.modified())
                    .map(DateTime::<Utc>::from)
                    .ok()
            })
            .unwrap_or_else(Utc::now);

        let conflict_file_name = rel.rsplit('/').next().unwrap_or(&rel).to_string();

        items.push(ConflictItem {
            id: rel,
            target_path,
            kind,
            book_id,
            book_title,
            chapter_id,
            chapter_title,
            item_title,
            conflict_file_name,
            created_at,
            current_word_count: count_novel_words(&current_content),
            conflict_word_count: count_novel_words(&conflict_content),
            current_content,
            conflict_content,
            target_missing,
            read_error,
            local_error,
            remote_error,
            can_adopt_local,
            can_adopt_remote,
        });
    }

    items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    Ok(items)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiscardCorruptPolicy {
    /// Local primary file is corrupt before overwrite: preserve `.corrupt.*.bak`.
    BackupLocalMain,
    /// Discarded remote `.conflict.*` copy is corrupt or newer schema: log warning and skip snapshot without creating `.bak`.
    LogOnlyRemoteCopy,
    /// Strict mode: propagate parse/schema error.
    StrictFail,
}

fn snapshot_discarded_side(
    store: &WorkspaceStore,
    target: &SyncTextDocTarget,
    discarded_abs: &Path,
    discarded_bytes: &[u8],
    policy: DiscardCorruptPolicy,
) -> PaperkiteResult<()> {
    match target {
        SyncTextDocTarget::Chapter {
            book_id,
            chapter_id,
        } => {
            match std::str::from_utf8(discarded_bytes) {
                Ok(text) => {
                    let normalized = normalize_line_endings(text);
                    store.maybe_create_snapshot(
                        book_id,
                        chapter_id,
                        &normalized,
                        true,
                        "pre-conflict-resolve",
                    )?;
                }
                Err(err) => match policy {
                    DiscardCorruptPolicy::BackupLocalMain => {
                        backup_corrupt_json_file(
                            discarded_abs,
                            "sync:conflict",
                            &PaperkiteError::InvalidInput(format!("UTF-8 解码失败: {err}")),
                        )?;
                    }
                    DiscardCorruptPolicy::LogOnlyRemoteCopy => {
                        crate::logging::log_backend_warn(
                            "sync:conflict",
                            &format!(
                                "放弃的云端章节冲突副本编码异常，跳过留底快照并移除副本 ({}): {err}",
                                discarded_abs.display()
                            ),
                        );
                    }
                    DiscardCorruptPolicy::StrictFail => {
                        return Err(PaperkiteError::InvalidInput(format!(
                            "待留底章节文件编码损坏: {err}"
                        )));
                    }
                },
            }
            Ok(())
        }
        SyncTextDocTarget::Outline { book_id, scope } => {
            match std::str::from_utf8(discarded_bytes) {
                Ok(text) => {
                    let normalized = normalize_line_endings(text);
                    store.maybe_create_snapshot_for_target(
                        book_id,
                        &SnapshotTarget::outline_from_scope(scope),
                        &normalized,
                        true,
                        "pre-conflict-resolve",
                    )?;
                }
                Err(err) => match policy {
                    DiscardCorruptPolicy::BackupLocalMain => {
                        backup_corrupt_json_file(
                            discarded_abs,
                            "sync:conflict",
                            &PaperkiteError::InvalidInput(format!("UTF-8 解码失败: {err}")),
                        )?;
                    }
                    DiscardCorruptPolicy::LogOnlyRemoteCopy => {
                        crate::logging::log_backend_warn(
                            "sync:conflict",
                            &format!(
                                "放弃的云端大纲冲突副本编码异常，跳过留底快照并移除副本 ({}): {err}",
                                discarded_abs.display()
                            ),
                        );
                    }
                    DiscardCorruptPolicy::StrictFail => {
                        return Err(PaperkiteError::InvalidInput(format!(
                            "待留底大纲文件编码损坏: {err}"
                        )));
                    }
                },
            }
            Ok(())
        }
        SyncTextDocTarget::Entity { book_id, entity_id } => {
            match read_json_bytes::<EntityCard>(discarded_bytes) {
                Ok(card) => {
                    let snap_json = crate::storage::snapshot::entity_to_snapshot_json(&card)?;
                    store.maybe_create_snapshot_for_target(
                        book_id,
                        &SnapshotTarget::entity(entity_id),
                        &snap_json,
                        true,
                        "pre-conflict-resolve",
                    )?;
                }
                Err(err) => match policy {
                    DiscardCorruptPolicy::LogOnlyRemoteCopy => {
                        crate::logging::log_backend_warn(
                            "sync:conflict",
                            &format!(
                                "放弃的云端设定冲突副本不可解析或版本更高，跳过留底快照并移除副本 ({}): {err}",
                                discarded_abs.display()
                            ),
                        );
                    }
                    DiscardCorruptPolicy::BackupLocalMain => match err {
                        err @ PaperkiteError::UnsupportedSchemaVersion { .. } => return Err(err),
                        other => {
                            backup_corrupt_json_file(discarded_abs, "sync:conflict", &other)?;
                        }
                    },
                    DiscardCorruptPolicy::StrictFail => return Err(err),
                },
            }
            Ok(())
        }
        SyncTextDocTarget::Note { book_id, note_id } => {
            match read_json_bytes::<NoteItem>(discarded_bytes) {
                Ok(note) => {
                    store.maybe_create_snapshot_for_target(
                        book_id,
                        &SnapshotTarget::note(note_id),
                        &note.content,
                        true,
                        "pre-conflict-resolve",
                    )?;
                }
                Err(err) => match policy {
                    DiscardCorruptPolicy::LogOnlyRemoteCopy => {
                        crate::logging::log_backend_warn(
                            "sync:conflict",
                            &format!(
                                "放弃的云端笔记冲突副本不可解析或版本更高，跳过留底快照并移除副本 ({}): {err}",
                                discarded_abs.display()
                            ),
                        );
                    }
                    DiscardCorruptPolicy::BackupLocalMain => match err {
                        err @ PaperkiteError::UnsupportedSchemaVersion { .. } => return Err(err),
                        other => {
                            backup_corrupt_json_file(discarded_abs, "sync:conflict", &other)?;
                        }
                    },
                    DiscardCorruptPolicy::StrictFail => return Err(err),
                },
            }
            Ok(())
        }
        SyncTextDocTarget::BookMeta { .. }
        | SyncTextDocTarget::DailyStats { .. }
        | SyncTextDocTarget::WorkspaceIndex
        | SyncTextDocTarget::AuthorProfile => Ok(()),
    }
}

/// Pre-checks an existing local JSON primary file before `resolve_conflict(Remote)` overwrites it:
/// - Rejects downgrading a newer `schemaVersion` file (fail-closed);
/// - Backs up corrupt JSON as `.corrupt.*.bak` before returning `Ok(false)`;
/// - Returns `Ok(true)` when the existing local JSON is valid and eligible for snapshotting.
fn guard_existing_json_before_remote_overwrite<T: serde::de::DeserializeOwned>(
    target_abs: &Path,
) -> PaperkiteResult<bool> {
    if !target_abs.exists() {
        return Ok(false);
    }
    match read_json_file::<T>(target_abs) {
        Ok(_) => Ok(true),
        Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
        Err(err) => {
            backup_corrupt_json_file(target_abs, "sync:conflict", &err)?;
            Ok(false)
        }
    }
}

fn align_baseline_after_conflict(
    store: &WorkspaceStore,
    conflict_id: &str,
    target_rel: &str,
    fallback_remote_bytes: Option<&[u8]>,
    update_base_manifest: bool,
) -> PaperkiteResult<()> {
    let _ws_guard = store.lock_workspace();
    let mut state = store.load_sync_state()?;
    let recorded_remote = state.pending_conflicts.remove(conflict_id);
    let mut changed = recorded_remote.is_some();

    let remaining_conflicts = collect_conflicts_for_rel_path(store.root(), target_rel)?;
    if update_base_manifest {
        if remaining_conflicts.is_empty() {
            // Advance `base_manifest[target_rel]` only after the LAST conflict copy for this target
            // has been removed, preventing earlier resolutions from clobbering sibling conflict copies.
            let next_entry = recorded_remote.or_else(|| {
                fallback_remote_bytes.map(|bytes| SyncFileEntry {
                    sha256: sha256_hex(bytes),
                    updated_at: Utc::now(),
                    size: bytes.len() as u64,
                    deleted: false,
                    remote_key: None,
                })
            });
            if let Some(entry) = next_entry {
                state
                    .base_manifest
                    .files
                    .insert(target_rel.to_string(), entry);
                changed = true;
            }
        } else if let Some(removed_entry) = recorded_remote {
            // Carry forward the highest-watermark remote entry to remaining sibling conflict copies
            // so resolving newest-first (default UI order) never regresses `base_manifest` to an older rev.
            let mut updated_any_sibling = false;
            for sibling_id in &remaining_conflicts {
                if let Some(existing) = state.pending_conflicts.get_mut(sibling_id) {
                    updated_any_sibling = true;
                    if removed_entry.updated_at > existing.updated_at {
                        *existing = removed_entry.clone();
                        changed = true;
                    }
                }
            }
            if !updated_any_sibling {
                if let Some(first_sibling) = remaining_conflicts.first() {
                    state
                        .pending_conflicts
                        .insert(first_sibling.clone(), removed_entry);
                    changed = true;
                }
            }
        }
    }

    if changed {
        store.save_sync_state(&state)?;
    }
    Ok(())
}

pub fn resolve_conflict(
    store: &WorkspaceStore,
    conflict_id: &str,
    choice: ConflictResolutionChoice,
) -> PaperkiteResult<()> {
    if !is_conflict_filename(conflict_id) {
        return Err(PaperkiteError::InvalidInput("无效的冲突文件标识".into()));
    }
    let target_rel = parse_target_from_conflict_rel_path(conflict_id)
        .ok_or_else(|| PaperkiteError::InvalidInput("无法解析冲突对应的主文件路径".into()))?;
    let target = parse_sync_text_doc_target(&target_rel).ok_or_else(|| {
        PaperkiteError::InvalidInput(format!(
            "冲突对应的主文件路径不在支持的文本同步白名单内: {target_rel}"
        ))
    })?;

    let conflict_abs = safe_resolve_rel_path(store.root(), conflict_id)?;
    if !conflict_abs.exists() {
        return Err(PaperkiteError::NotFound(conflict_id.to_string()));
    }
    let target_abs = safe_resolve_rel_path(store.root(), &target_rel)?;

    match choice {
        ConflictResolutionChoice::Local => {
            if !target_abs.exists() {
                return Err(PaperkiteError::InvalidInput(
                    "本地主文件已缺失，无法采用本地版本".into(),
                ));
            }
            let local_bytes = fs::read(&target_abs)?;
            validate_target_doc_bytes(&target, &local_bytes)?;
            let conflict_bytes = fs::read(&conflict_abs)?;

            match &target {
                SyncTextDocTarget::Chapter {
                    book_id,
                    chapter_id,
                } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let book = store.get_book_tree(book_id)?;
                    if !book.chapters.iter().any(|c| &c.id == chapter_id) {
                        return Err(PaperkiteError::NotFound(format!("chapter {chapter_id}")));
                    }
                    snapshot_discarded_side(
                        store,
                        &target,
                        &conflict_abs,
                        &conflict_bytes,
                        DiscardCorruptPolicy::LogOnlyRemoteCopy,
                    )?;
                }
                SyncTextDocTarget::Outline { book_id, scope } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let book = store.get_book_tree(book_id)?;
                    WorkspaceStore::verify_outline_target_exists(&book, scope)?;
                    snapshot_discarded_side(
                        store,
                        &target,
                        &conflict_abs,
                        &conflict_bytes,
                        DiscardCorruptPolicy::LogOnlyRemoteCopy,
                    )?;
                }
                SyncTextDocTarget::Entity { book_id, .. }
                | SyncTextDocTarget::Note { book_id, .. } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = store.get_book_tree(book_id)?;
                    snapshot_discarded_side(
                        store,
                        &target,
                        &conflict_abs,
                        &conflict_bytes,
                        DiscardCorruptPolicy::LogOnlyRemoteCopy,
                    )?;
                }
                SyncTextDocTarget::BookMeta { book_id }
                | SyncTextDocTarget::DailyStats { book_id } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = store.get_book_tree(book_id)?;
                }
                SyncTextDocTarget::WorkspaceIndex | SyncTextDocTarget::AuthorProfile => {}
            }

            // Order: remove `.conflict.*` first, then persist `sync-state.json` so a remove failure
            // never drops `pending_conflicts` metadata prematurely (M6-2).
            if conflict_abs.exists() {
                fs::remove_file(&conflict_abs)?;
            }
            align_baseline_after_conflict(
                store,
                conflict_id,
                &target_rel,
                Some(&conflict_bytes),
                true,
            )?;
            Ok(())
        }
        ConflictResolutionChoice::Remote => {
            let conflict_bytes = fs::read(&conflict_abs)?;
            validate_target_doc_bytes(&target, &conflict_bytes)?;
            let remote_text = std::str::from_utf8(&conflict_bytes)
                .map_err(|e| PaperkiteError::InvalidInput(format!("云端冲突副本不是有效 UTF-8: {e}")))?;
            // Note: CRLF normalization and `book.json` re-serialization may yield slightly different
            // bytes than the raw remote blob; the next sync cycle will cleanly converge them.
            let normalized = normalize_line_endings(remote_text);

            match &target {
                SyncTextDocTarget::Chapter {
                    book_id,
                    chapter_id,
                } => {
                    let total_words = {
                        let book_lock = store.book_mutex(book_id)?;
                        let book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                        if target_abs.exists() {
                            let old_bytes = fs::read(&target_abs)?;
                            snapshot_discarded_side(
                                store,
                                &target,
                                &target_abs,
                                &old_bytes,
                                DiscardCorruptPolicy::BackupLocalMain,
                            )?;
                        }
                        let (_, total_words, _, _) = store.save_chapter_locked(
                            &book_guard,
                            book_id,
                            chapter_id,
                            normalized,
                            0,
                            false,
                        )?;
                        total_words
                    };
                    if let Err(err) = store.sync_book_summary_words(book_id, total_words) {
                        crate::logging::log_backend_warn(
                            "sync:conflict",
                            &format!("采用云端章节后同步作品总字数失败 ({book_id}): {err}"),
                        );
                    }
                }
                SyncTextDocTarget::Outline { book_id, scope } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let book = store.get_book_tree(book_id)?;
                    WorkspaceStore::verify_outline_target_exists(&book, scope)?;
                    if target_abs.exists() {
                        let old_bytes = fs::read(&target_abs)?;
                        snapshot_discarded_side(
                            store,
                            &target,
                            &target_abs,
                            &old_bytes,
                            DiscardCorruptPolicy::BackupLocalMain,
                        )?;
                    }
                    atomic_write_bytes(&target_abs, normalized.as_bytes())?;
                }
                SyncTextDocTarget::Entity { book_id, .. } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = store.get_book_tree(book_id)?;
                    if guard_existing_json_before_remote_overwrite::<EntityCard>(&target_abs)? {
                        let old_bytes = fs::read(&target_abs)?;
                        snapshot_discarded_side(
                            store,
                            &target,
                            &target_abs,
                            &old_bytes,
                            DiscardCorruptPolicy::StrictFail,
                        )?;
                    }
                    atomic_write_bytes(&target_abs, normalized.as_bytes())?;
                }
                SyncTextDocTarget::Note { book_id, .. } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = store.get_book_tree(book_id)?;
                    if guard_existing_json_before_remote_overwrite::<NoteItem>(&target_abs)? {
                        let old_bytes = fs::read(&target_abs)?;
                        snapshot_discarded_side(
                            store,
                            &target,
                            &target_abs,
                            &old_bytes,
                            DiscardCorruptPolicy::StrictFail,
                        )?;
                    }
                    atomic_write_bytes(&target_abs, normalized.as_bytes())?;
                }
                SyncTextDocTarget::WorkspaceIndex => {
                    let _ws_guard = store.lock_workspace();
                    let _ = guard_existing_json_before_remote_overwrite::<WorkspaceIndex>(
                        &target_abs,
                    )?;
                    let ws: WorkspaceIndex = read_json_bytes(normalized.as_bytes())?;
                    atomic_write_bytes(&target_abs, normalized.as_bytes())?;
                    store.write_sync_workspace_base(&ws)?;
                }
                SyncTextDocTarget::AuthorProfile => {
                    let _ws_guard = store.lock_workspace();
                    let _ = guard_existing_json_before_remote_overwrite::<AuthorProfile>(
                        &target_abs,
                    )?;
                    atomic_write_bytes(&target_abs, normalized.as_bytes())?;
                }
                SyncTextDocTarget::BookMeta { book_id } => {
                    let mut book: BookMeta = read_json_bytes(normalized.as_bytes())?;
                    for ch in &mut book.chapters {
                        ch.has_conflict = false;
                    }
                    let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
                    {
                        let book_lock = store.book_mutex(book_id)?;
                        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                        let _ =
                            guard_existing_json_before_remote_overwrite::<BookMeta>(&target_abs)?;
                        store.save_book_tree_unlocked(&book)?;
                        store.write_sync_book_base(&book)?;
                    }
                    if let Err(err) = store.sync_book_summary_words(book_id, total_words) {
                        crate::logging::log_backend_warn(
                            "sync:conflict",
                            &format!("采用云端作品元数据后同步总字数失败 ({book_id}): {err}"),
                        );
                    }
                }
                SyncTextDocTarget::DailyStats { book_id } => {
                    let book_lock = store.book_mutex(book_id)?;
                    let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = store.get_book_tree(book_id)?;
                    let _ = guard_existing_json_before_remote_overwrite::<DailyStatsLog>(
                        &target_abs,
                    )?;
                    atomic_write_bytes(&target_abs, normalized.as_bytes())?;
                }
            }

            if conflict_abs.exists() {
                fs::remove_file(&conflict_abs)?;
            }
            align_baseline_after_conflict(
                store,
                conflict_id,
                &target_rel,
                Some(&conflict_bytes),
                true,
            )?;
            Ok(())
        }
    }
}

/// Escape hatch for deadlocked conflicts where NEITHER local NOR remote can be adopted
/// (`!can_adopt_local && !can_adopt_remote`). Removes only the local `.conflict.*` copy
/// without creating hidden `.bak` files or advancing `base_manifest` (so cloud data is never wiped).
pub fn discard_conflict(store: &WorkspaceStore, conflict_id: &str) -> PaperkiteResult<()> {
    let health = assess_conflict_health(store, conflict_id)?;
    if health.can_adopt_local || health.can_adopt_remote {
        return Err(PaperkiteError::InvalidInput(
            "当前仍有健康版本可采用，不支持直接清理异常副本，请使用「采用本地版本」或「采用云端版本」"
                .into(),
        ));
    }

    let conflict_abs = safe_resolve_rel_path(store.root(), conflict_id)?;
    if conflict_abs.exists() {
        fs::remove_file(&conflict_abs)?;
    }

    // Never advance `base_manifest`: only drop the deadlocked `pending_conflicts` entry.
    align_baseline_after_conflict(store, conflict_id, &health.target_rel, None, false)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn conflict_filename_uses_milliseconds_and_parses_both_formats() {
        let ts_ms = Utc.with_ymd_and_hms(2026, 12, 28, 7, 30, 15).unwrap()
            + chrono::Duration::milliseconds(456);
        let rel_txt = make_conflict_rel_path("books/bk_1/chapters/ch_1.txt", "dev_a", ts_ms);
        assert_eq!(
            rel_txt,
            "books/bk_1/chapters/ch_1.conflict.dev_a.20261228T073015.456Z.txt"
        );
        assert_eq!(
            parse_target_from_conflict_rel_path(&rel_txt).as_deref(),
            Some("books/bk_1/chapters/ch_1.txt")
        );
        assert_eq!(parse_conflict_created_at(&rel_txt), Some(ts_ms));

        // Same-second conflicts with distinct milliseconds must not collide.
        let ts_ms_2 = ts_ms + chrono::Duration::milliseconds(1);
        let rel_txt_2 = make_conflict_rel_path("books/bk_1/chapters/ch_1.txt", "dev_a", ts_ms_2);
        assert_ne!(rel_txt, rel_txt_2);

        // No-extension file with millisecond timestamp must not treat "456Z" as an extension.
        let rel_no_ext = make_conflict_rel_path("books/bk_1/README", "remote", ts_ms);
        assert_eq!(
            rel_no_ext,
            "books/bk_1/README.conflict.remote.20261228T073015.456Z"
        );
        assert_eq!(
            parse_target_from_conflict_rel_path(&rel_no_ext).as_deref(),
            Some("books/bk_1/README")
        );
        assert_eq!(parse_conflict_created_at(&rel_no_ext), Some(ts_ms));

        // Backward compatibility with legacy second-precision filenames.
        let ts_sec = Utc.with_ymd_and_hms(2026, 12, 28, 7, 30, 15).unwrap();
        let legacy_txt = "books/bk_1/chapters/ch_1.conflict.remote.20261228T073015Z.txt";
        assert_eq!(
            parse_target_from_conflict_rel_path(legacy_txt).as_deref(),
            Some("books/bk_1/chapters/ch_1.txt")
        );
        assert_eq!(parse_conflict_created_at(legacy_txt), Some(ts_sec));

        let legacy_no_ext = "books/bk_1/README.conflict.remote.20261228T073015Z";
        assert_eq!(
            parse_target_from_conflict_rel_path(legacy_no_ext).as_deref(),
            Some("books/bk_1/README")
        );
        assert_eq!(parse_conflict_created_at(legacy_no_ext), Some(ts_sec));
    }

    #[test]
    fn count_conflicts_matches_list_conflicts_including_filters_and_exclusions() {
        let root = std::env::temp_dir().join(format!("pk_conflict_cnt_{}", ulid::Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book1 = store.create_book("测试作品甲".into(), "".into(), "".into()).unwrap();
        let book2 = store.create_book("测试作品乙".into(), "".into(), "".into()).unwrap();
        let ch1 = store
            .create_chapter(&book1.id, None, "第一章".into(), Some("正文".into()))
            .unwrap();
        let ch2 = store
            .create_chapter(&book2.id, None, "第一章".into(), Some("正文".into()))
            .unwrap();

        let ts = Utc.with_ymd_and_hms(2026, 12, 28, 8, 0, 0).unwrap();
        let c1 = make_conflict_rel_path(&format!("books/{}/chapters/{}.txt", book1.id, ch1.id), "dev", ts);
        let c2 = make_conflict_rel_path(&format!("books/{}/chapters/{}.txt", book2.id, ch2.id), "dev", ts);
        let c_ws = make_conflict_rel_path("workspace.json", "dev", ts);
        // Excluded: binary asset conflict & non-syncable file conflict.
        let c_bin = make_conflict_rel_path(&format!("books/{}/cover.png", book1.id), "dev", ts);
        let c_non_sync = make_conflict_rel_path("notes/random.bin", "dev", ts);

        for (rel, body) in [
            (&c1, "冲突1"),
            (&c2, "冲突2"),
            (&c_ws, "{}"),
            (&c_bin, "png"),
            (&c_non_sync, "bin"),
        ] {
            let abs = safe_resolve_rel_path(store.root(), rel).unwrap();
            if let Some(parent) = abs.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(abs, body).unwrap();
        }

        assert_eq!(
            count_conflicts(&store, None).unwrap(),
            list_conflicts(&store, None).unwrap().len()
        );
        assert_eq!(count_conflicts(&store, None).unwrap(), 3);
        assert_eq!(
            count_conflicts(&store, Some(&book1.id)).unwrap(),
            list_conflicts(&store, Some(&book1.id)).unwrap().len()
        );
        assert_eq!(count_conflicts(&store, Some(&book1.id)).unwrap(), 1);
        assert_eq!(
            count_conflicts(&store, Some(&book2.id)).unwrap(),
            list_conflicts(&store, Some(&book2.id)).unwrap().len()
        );
        assert_eq!(count_conflicts(&store, Some(&book2.id)).unwrap(), 1);
        assert_eq!(count_conflicts(&store, Some("bk_missing")).unwrap(), 0);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_conflict_rejects_corrupt_or_newer_schema_target_entity_and_note() {
        use crate::models::entity::EntityCard;
        use crate::models::note::{NoteItem, NoteScope};
        use crate::models::{Extensions, SCHEMA_VERSION};
        use crate::storage::entity::SaveEntityInput;
        use crate::storage::note::SaveNoteInput;
        use chrono::TimeZone;
        use ulid::Ulid;

        let root = std::env::temp_dir().join(format!("paperkite_conflict_guard_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();

        let card = store
            .save_entity(
                &book.id,
                SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "旧设定".into(),
                    tags: vec![],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        let note = store
            .save_note(SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(book.id.clone()),
                title: "笔记甲".into(),
                tags: vec![],
                content: "旧笔记".into(),
                extensions: Extensions::new(),
            })
            .unwrap();

        let ts = Utc.with_ymd_and_hms(2026, 12, 28, 9, 0, 0).unwrap();
        let entity_rel = format!("books/{}/entities/{}.json", book.id, card.id);
        let entity_conflict = make_conflict_rel_path(&entity_rel, "remote", ts);
        let entity_conflict_abs = safe_resolve_rel_path(store.root(), &entity_conflict).unwrap();
        let valid_entity = EntityCard {
            schema_version: SCHEMA_VERSION,
            detail_markdown: "云端恢复设定".into(),
            ..card.clone()
        };
        fs::write(
            &entity_conflict_abs,
            serde_json::to_string(&valid_entity).unwrap(),
        )
        .unwrap();

        // Corrupt target entity JSON: adopting Remote backs up `.corrupt.*.bak` and recovers with healthy remote!
        let entity_abs = store.entity_path(&book.id, &card.id).unwrap();
        fs::write(&entity_abs, "{corrupt-json").unwrap();
        resolve_conflict(&store, &entity_conflict, ConflictResolutionChoice::Remote).unwrap();
        let recovered: EntityCard = read_json_file(&entity_abs).unwrap();
        assert_eq!(recovered.detail_markdown, "云端恢复设定");
        assert!(!entity_conflict_abs.exists());
        let has_corrupt_bak = fs::read_dir(entity_abs.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(has_corrupt_bak);

        // Unsupported schemaVersion target note must still be rejected without overwriting.
        let note_rel = format!("books/{}/notes/{}.json", book.id, note.id);
        let note_conflict = make_conflict_rel_path(&note_rel, "remote", ts);
        let note_conflict_abs = safe_resolve_rel_path(store.root(), &note_conflict).unwrap();
        let valid_note = NoteItem {
            schema_version: SCHEMA_VERSION,
            content: "云端笔记".into(),
            ..note.clone()
        };
        fs::write(
            &note_conflict_abs,
            serde_json::to_string(&valid_note).unwrap(),
        )
        .unwrap();

        let note_abs = store.book_note_path(&book.id, &note.id).unwrap();
        let future_note = NoteItem {
            schema_version: SCHEMA_VERSION + 1,
            ..note.clone()
        };
        fs::write(&note_abs, serde_json::to_string(&future_note).unwrap()).unwrap();
        let note_err =
            resolve_conflict(&store, &note_conflict, ConflictResolutionChoice::Remote).unwrap_err();
        assert!(matches!(
            note_err,
            PaperkiteError::UnsupportedSchemaVersion { .. }
        ));
        assert!(fs::read_to_string(&note_abs)
            .unwrap()
            .contains(&format!("\"schemaVersion\":{}", SCHEMA_VERSION + 1)));

        let _ = fs::remove_dir_all(&root);
    }
}
