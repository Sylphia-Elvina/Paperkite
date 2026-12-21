use std::fs;
use std::path::{Path, PathBuf};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::storage::{atomic_write_bytes, count_novel_words, WorkspaceStore};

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
    let ts_part = ts.format("%Y%m%dT%H%M%SZ").to_string();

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

/// Derives the primary target relative path from a conflict file relative path.
pub fn parse_target_from_conflict_rel_path(conflict_rel_path: &str) -> Option<String> {
    let (dir, filename) = match conflict_rel_path.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, conflict_rel_path),
    };
    let idx = filename.find(".conflict.")?;
    let stem = &filename[..idx];
    let after = &filename[idx + ".conflict.".len()..];
    // Expect `<tag>.<ts>.<ext>` or `<tag>.<ts>`
    let parts: Vec<&str> = after.split('.').collect();
    let primary_name = if parts.len() >= 3 {
        let ext = parts[parts.len() - 1];
        format!("{stem}.{ext}")
    } else {
        stem.to_string()
    };

    Some(match dir {
        Some(d) => format!("{d}/{primary_name}"),
        None => primary_name,
    })
}

pub fn is_conflict_filename(name: &str) -> bool {
    name.contains(".conflict.")
}

fn safe_resolve_rel_path(root: &Path, rel_posix: &str) -> PaperkiteResult<PathBuf> {
    if rel_posix.is_empty() || rel_posix.starts_with('/') || rel_posix.contains('\\') {
        return Err(PaperkiteError::InvalidInput(format!("非法相对路径: {rel_posix}")));
    }
    let mut path = root.to_path_buf();
    for seg in rel_posix.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PaperkiteError::InvalidInput(format!("非法路径片段: {rel_posix}")));
        }
        path.push(seg);
    }
    Ok(path)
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
        } else if parts.len() == 2 && parts[0] == "global-notes" {
            (ConflictKind::Note, None, None)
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

        let conflict_content = fs::read_to_string(&conflict_abs).unwrap_or_default();
        let current_content = if target_abs.exists() {
            fs::read_to_string(&target_abs).unwrap_or_default()
        } else {
            String::new()
        };

        let created_at = fs::metadata(&conflict_abs)
            .and_then(|m| m.modified())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(|_| Utc::now());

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
        });
    }

    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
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

    let conflict_abs = safe_resolve_rel_path(store.root(), conflict_id)?;
    if !conflict_abs.exists() {
        return Err(PaperkiteError::NotFound(conflict_id.to_string()));
    }
    let target_abs = safe_resolve_rel_path(store.root(), &target_rel)?;

    let parts: Vec<&str> = target_rel.split('/').collect();
    let chapter_target = if parts.len() == 4 && parts[0] == "books" && parts[2] == "chapters" {
        let bid = parts[1].to_string();
        let cid = parts[3].strip_suffix(".txt").unwrap_or(parts[3]).to_string();
        Some((bid, cid))
    } else {
        None
    };

    if let Some((ref bid, ref cid)) = chapter_target {
        if target_abs.exists() {
            let old = fs::read_to_string(&target_abs).unwrap_or_default();
            let _ = store.maybe_create_snapshot(bid, cid, &old, true, "pre-conflict-resolve");
        }
        let normalized = resolved_content.replace("\r\n", "\n");
        let _ = store.save_chapter(bid, cid, normalized)?;
    } else {
        let normalized = resolved_content.replace("\r\n", "\n");
        atomic_write_bytes(&target_abs, normalized.as_bytes())?;
    }

    // Remove the resolved conflict copy.
    if conflict_abs.exists() {
        fs::remove_file(&conflict_abs)?;
    }

    // Recompute hasConflict flag on the chapter metadata if applicable.
    if let Some((bid, cid)) = chapter_target {
        let remaining = list_conflicts(store, Some(&bid))?;
        let still_has_conflict = remaining
            .iter()
            .any(|item| item.chapter_id.as_deref() == Some(cid.as_str()));
        if let Ok(mut book) = store.get_book_tree(&bid) {
            if let Some(ch) = book.chapters.iter_mut().find(|c| c.id == cid) {
                if ch.has_conflict != still_has_conflict {
                    ch.has_conflict = still_has_conflict;
                    book.updated_at = Utc::now();
                    store.save_book_tree(&book)?;
                }
            }
        }
    }

    Ok(())
}
