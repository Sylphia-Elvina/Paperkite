use std::fs;
use std::path::Path;
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::BookMeta;
use crate::models::entity::EntityCard;
use crate::models::note::NoteItem;
use crate::models::stats::DailyStatsLog;
use crate::models::workspace::{AuthorProfile, WorkspaceIndex};
use crate::storage::snapshot::{parse_outline_scope_key, SnapshotTarget};
use crate::storage::{
    atomic_write_bytes, count_novel_words, read_json_bytes, read_json_file, validate_id,
    WorkspaceStore,
};
use crate::sync::path_filter::{is_binary_asset_rel_path, is_syncable_rel_path};
use crate::util::{normalize_line_endings, safe_resolve_rel_path};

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
        if !is_syncable_rel_path(&target_path) || is_binary_asset_rel_path(&target_path) {
            continue;
        }
        let parts: Vec<&str> = target_path.split('/').collect();
        let book_id = if parts.len() == 4 && parts[0] == "books" {
            Some(parts[1])
        } else {
            None
        };
        if let Some(wanted) = filter_book_id {
            if book_id != Some(wanted) {
                continue;
            }
        }
        count += 1;
    }
    Ok(count)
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
        if !is_syncable_rel_path(&target_path) || is_binary_asset_rel_path(&target_path) {
            continue;
        }

        let parts: Vec<&str> = target_path.split('/').collect();
        let (kind, book_id, chapter_id) = if parts.len() == 4 && parts[0] == "books" {
            let bid = parts[1].to_string();
            match parts[2] {
                "chapters" => {
                    let cid = parts[3].strip_suffix(".txt").unwrap_or(parts[3]).to_string();
                    (ConflictKind::Chapter, Some(bid), Some(cid))
                }
                "outlines" => (ConflictKind::Outline, Some(bid), None),
                "entities" => (ConflictKind::Entity, Some(bid), None),
                "notes" => (ConflictKind::Note, Some(bid), None),
                _ => (ConflictKind::Other, Some(bid), None),
            }
        } else {
            (ConflictKind::Other, None, None)
        };

        if let Some(wanted) = filter_book_id {
            if book_id.as_deref() != Some(wanted) {
                continue;
            }
        }

        let (book_title, chapter_title) = if let Some(ref bid) = book_id {
            match store.get_book_tree(bid) {
                Ok(book) => {
                    let ch_title = chapter_id.as_ref().and_then(|cid| {
                        book.chapters
                            .iter()
                            .find(|c| &c.id == cid)
                            .map(|c| c.title.clone())
                    });
                    (Some(book.title), ch_title)
                }
                Err(_) => (None, None),
            }
        } else {
            (None, None)
        };

        let conflict_abs = safe_resolve_rel_path(store.root(), &rel)?;
        let target_abs = safe_resolve_rel_path(store.root(), &target_path)?;

        let (conflict_content, mut read_error) = match fs::read_to_string(&conflict_abs) {
            Ok(text) => (text, None),
            Err(err) => (String::new(), Some(format!("读取冲突副本失败: {err}"))),
        };
        let (current_content, target_file_missing) = match fs::read_to_string(&target_abs) {
            Ok(text) => (text, false),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (String::new(), true),
            Err(err) => {
                let msg = format!("读取当前文件失败: {err}");
                read_error = Some(match read_error {
                    Some(prev) => format!("{prev}；{msg}"),
                    None => msg,
                });
                (String::new(), false)
            }
        };
        let target_missing = target_file_missing
            || (book_id.is_some() && book_title.is_none())
            || (kind == ConflictKind::Chapter && chapter_title.is_none());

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
            conflict_file_name,
            created_at,
            current_word_count: count_novel_words(&current_content),
            conflict_word_count: count_novel_words(&conflict_content),
            current_content,
            conflict_content,
            target_missing,
            read_error,
        });
    }

    items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    Ok(items)
}

pub fn resolve_conflict(
    store: &WorkspaceStore,
    conflict_id: &str,
    resolved_content: String,
) -> PaperkiteResult<()> {
    if !is_conflict_filename(conflict_id) {
        return Err(PaperkiteError::InvalidInput("无效的冲突文件标识".into()));
    }
    let target_rel = parse_target_from_conflict_rel_path(conflict_id)
        .ok_or_else(|| PaperkiteError::InvalidInput("无法解析冲突对应的主文件路径".into()))?;
    if !is_syncable_rel_path(&target_rel) {
        return Err(PaperkiteError::InvalidInput(format!(
            "冲突对应的主文件路径不在同步白名单内: {target_rel}"
        )));
    }

    let conflict_abs = safe_resolve_rel_path(store.root(), conflict_id)?;
    if !conflict_abs.exists() {
        return Err(PaperkiteError::NotFound(conflict_id.to_string()));
    }
    let target_abs = safe_resolve_rel_path(store.root(), &target_rel)?;

    let normalized = normalize_line_endings(&resolved_content);
    let parts: Vec<&str> = target_rel.split('/').collect();

    if parts.len() == 4 && parts[0] == "books" && parts[2] == "chapters" {
        let bid = parts[1];
        let cid = parts[3]
            .strip_suffix(".txt")
            .ok_or_else(|| PaperkiteError::InvalidInput("无效的章节冲突路径".into()))?;
        let total_words = {
            let book_lock = store.book_mutex(bid)?;
            let book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
            if target_abs.exists() {
                let old = fs::read_to_string(&target_abs)?;
                store.maybe_create_snapshot(bid, cid, &old, true, "pre-conflict-resolve")?;
            }
            let (_, total_words, _, _) =
                store.save_chapter_locked(&book_guard, bid, cid, normalized, 0, false)?;
            total_words
        };
        let _ = store.sync_book_summary_words(bid, total_words);
    } else if parts.len() == 4 && parts[0] == "books" && parts[2] == "outlines" {
        let bid = parts[1];
        let book_lock = store.book_mutex(bid)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = store.get_book_tree(bid)?;
        if let Some(scope_key) = parts[3].strip_suffix(".md") {
            if parse_outline_scope_key(scope_key).is_ok() && target_abs.exists() {
                let old = fs::read_to_string(&target_abs)?;
                store.maybe_create_snapshot_for_target(
                    bid,
                    &SnapshotTarget::outline(scope_key),
                    &old,
                    true,
                    "pre-conflict-resolve",
                )?;
            }
        }
        atomic_write_bytes(&target_abs, normalized.as_bytes())?;
    } else if parts.len() == 4 && parts[0] == "books" && parts[2] == "entities" {
        let bid = parts[1];
        let file_stem = parts[3]
            .strip_suffix(".json")
            .ok_or_else(|| PaperkiteError::InvalidInput("无效的设定冲突路径".into()))?;
        let card: EntityCard = read_json_bytes(normalized.as_bytes()).map_err(|e| match e {
            PaperkiteError::UnsupportedSchemaVersion { .. } => e,
            other => PaperkiteError::InvalidInput(format!("合并后的设定 JSON 格式无效: {other}")),
        })?;
        if card.id != file_stem {
            return Err(PaperkiteError::InvalidInput(format!(
                "合并后的设定 ID ({}) 与目标文件 ({file_stem}) 不一致",
                card.id
            )));
        }
        let book_lock = store.book_mutex(bid)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = store.get_book_tree(bid)?;
        if validate_id(file_stem).is_ok() && target_abs.exists() {
            let old_card: EntityCard = read_json_file(&target_abs)?;
            let old_json = crate::storage::snapshot::entity_to_snapshot_json(&old_card)?;
            store.maybe_create_snapshot_for_target(
                bid,
                &SnapshotTarget::entity(file_stem),
                &old_json,
                true,
                "pre-conflict-resolve",
            )?;
        }
        atomic_write_bytes(&target_abs, normalized.as_bytes())?;
    } else if parts.len() == 4 && parts[0] == "books" && parts[2] == "notes" {
        let bid = parts[1];
        let file_stem = parts[3]
            .strip_suffix(".json")
            .ok_or_else(|| PaperkiteError::InvalidInput("无效的笔记冲突路径".into()))?;
        let note: NoteItem = read_json_bytes(normalized.as_bytes()).map_err(|e| match e {
            PaperkiteError::UnsupportedSchemaVersion { .. } => e,
            other => PaperkiteError::InvalidInput(format!("合并后的笔记 JSON 格式无效: {other}")),
        })?;
        if note.id != file_stem || note.book_id.as_deref() != Some(bid) {
            return Err(PaperkiteError::InvalidInput(format!(
                "合并后的笔记标识 ({}, book={:?}) 与目标路径 ({file_stem}, book={bid}) 不一致",
                note.id, note.book_id
            )));
        }
        let book_lock = store.book_mutex(bid)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = store.get_book_tree(bid)?;
        if validate_id(file_stem).is_ok() && target_abs.exists() {
            let old_note: NoteItem = read_json_file(&target_abs)?;
            store.maybe_create_snapshot_for_target(
                bid,
                &SnapshotTarget::note(file_stem),
                &old_note.content,
                true,
                "pre-conflict-resolve",
            )?;
        }
        atomic_write_bytes(&target_abs, normalized.as_bytes())?;
    } else if target_rel == "workspace.json" {
        let _: WorkspaceIndex = read_json_bytes(normalized.as_bytes()).map_err(|e| match e {
            PaperkiteError::UnsupportedSchemaVersion { .. } => e,
            other => {
                PaperkiteError::InvalidInput(format!("合并后的工作区索引 JSON 格式无效: {other}"))
            }
        })?;
        let _ws_guard = store.lock_workspace();
        atomic_write_bytes(&target_abs, normalized.as_bytes())?;
    } else if target_rel == "profile.json" {
        let _: AuthorProfile = read_json_bytes(normalized.as_bytes()).map_err(|e| match e {
            PaperkiteError::UnsupportedSchemaVersion { .. } => e,
            other => {
                PaperkiteError::InvalidInput(format!("合并后的作者资料 JSON 格式无效: {other}"))
            }
        })?;
        let _ws_guard = store.lock_workspace();
        atomic_write_bytes(&target_abs, normalized.as_bytes())?;
    } else if parts.len() == 3 && parts[0] == "books" && parts[2] == "book.json" {
        let bid = parts[1];
        let mut book: BookMeta = read_json_bytes(normalized.as_bytes()).map_err(|e| match e {
            PaperkiteError::UnsupportedSchemaVersion { .. } => e,
            other => {
                PaperkiteError::InvalidInput(format!("合并后的作品元数据 JSON 格式无效: {other}"))
            }
        })?;
        if book.id != bid {
            return Err(PaperkiteError::InvalidInput(format!(
                "合并后的作品 ID ({}) 与目标作品目录 ({bid}) 不一致",
                book.id
            )));
        }
        for ch in &mut book.chapters {
            ch.has_conflict = false;
        }
        let book_lock = store.book_mutex(bid)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        store.save_book_tree_unlocked(&book)?;
    } else if parts.len() == 4
        && parts[0] == "books"
        && parts[2] == "stats"
        && parts[3] == "daily-stats.json"
    {
        let bid = parts[1];
        let _: DailyStatsLog = read_json_bytes(normalized.as_bytes()).map_err(|e| match e {
            PaperkiteError::UnsupportedSchemaVersion { .. } => e,
            other => {
                PaperkiteError::InvalidInput(format!("合并后的字数统计 JSON 格式无效: {other}"))
            }
        })?;
        let book_lock = store.book_mutex(bid)?;
        let _book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = store.get_book_tree(bid)?;
        atomic_write_bytes(&target_abs, normalized.as_bytes())?;
    } else if is_binary_asset_rel_path(&target_rel) {
        return Err(PaperkiteError::InvalidInput(
            "图片等二进制资源冲突不支持纯文本合并，请直接保留原文件或重新上传".into(),
        ));
    } else {
        return Err(PaperkiteError::InvalidInput(format!(
            "不支持纯文本冲突合并的目标路径: {target_rel}"
        )));
    }

    // Remove the resolved conflict copy.
    if conflict_abs.exists() {
        fs::remove_file(&conflict_abs)?;
    }

    Ok(())
}

/// Discards a conflict copy directly (for example when its primary file or parent book was deleted).
pub fn discard_conflict(store: &WorkspaceStore, conflict_id: &str) -> PaperkiteResult<()> {
    if !is_conflict_filename(conflict_id) {
        return Err(PaperkiteError::InvalidInput("无效的冲突文件标识".into()));
    }
    let target_rel = parse_target_from_conflict_rel_path(conflict_id)
        .ok_or_else(|| PaperkiteError::InvalidInput("无法解析冲突对应的主文件路径".into()))?;
    if !is_syncable_rel_path(&target_rel) {
        return Err(PaperkiteError::InvalidInput(format!(
            "冲突对应的主文件路径不在同步白名单内: {target_rel}"
        )));
    }
    let conflict_abs = safe_resolve_rel_path(store.root(), conflict_id)?;
    if !conflict_abs.exists() {
        return Err(PaperkiteError::NotFound(conflict_id.to_string()));
    }
    fs::remove_file(&conflict_abs)?;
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
        let entity_conflict = make_conflict_rel_path(&entity_rel, "dev", ts);
        let entity_conflict_abs = safe_resolve_rel_path(store.root(), &entity_conflict).unwrap();
        fs::write(&entity_conflict_abs, "{}").unwrap();

        // Corrupt target entity file must fail instead of silently skipping backup snapshot and overwriting.
        let entity_abs = store.entity_path(&book.id, &card.id).unwrap();
        fs::write(&entity_abs, "{corrupt-json").unwrap();
        let valid_entity = EntityCard {
            schema_version: SCHEMA_VERSION,
            detail_markdown: "合并后设定".into(),
            ..card.clone()
        };
        let err = resolve_conflict(
            &store,
            &entity_conflict,
            serde_json::to_string(&valid_entity).unwrap(),
        )
        .unwrap_err();
        assert!(!matches!(err, PaperkiteError::NotFound(_)));
        assert_eq!(fs::read_to_string(&entity_abs).unwrap(), "{corrupt-json");

        // Unsupported schemaVersion target note must also be rejected without overwriting.
        let note_rel = format!("books/{}/notes/{}.json", book.id, note.id);
        let note_conflict = make_conflict_rel_path(&note_rel, "dev", ts);
        let note_conflict_abs = safe_resolve_rel_path(store.root(), &note_conflict).unwrap();
        fs::write(&note_conflict_abs, "{}").unwrap();

        let note_abs = store.book_note_path(&book.id, &note.id).unwrap();
        let future_note = NoteItem {
            schema_version: SCHEMA_VERSION + 1,
            ..note.clone()
        };
        fs::write(&note_abs, serde_json::to_string(&future_note).unwrap()).unwrap();
        let valid_note = NoteItem {
            schema_version: SCHEMA_VERSION,
            content: "合并后笔记".into(),
            ..note.clone()
        };
        let note_err = resolve_conflict(
            &store,
            &note_conflict,
            serde_json::to_string(&valid_note).unwrap(),
        )
        .unwrap_err();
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
