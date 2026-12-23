mod entities;
mod notes;
mod outlines;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::entity::SummaryField;
use crate::transfer::ImportConflictStrategy;
use crate::util::normalize_line_endings;

pub use entities::{
    execute_import_entities, parse_entities_text, preview_import_entities, render_entities_text,
};
pub use notes::{
    execute_import_notes, parse_notes_text, preview_import_notes, render_notes_text,
};
pub use outlines::{
    execute_import_outlines, parse_outlines_text, preview_import_outlines, render_outlines_text,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportEntityPreview {
    pub name: String,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub field_count: usize,
    pub word_count: usize,
    pub has_conflict: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutlinePreview {
    pub kind: String,
    pub title: String,
    pub target_label: String,
    pub word_count: usize,
    pub has_conflict: bool,
    pub fallback_to_book: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportNotePreview {
    pub title: String,
    pub tags: Vec<String>,
    pub word_count: usize,
    pub has_conflict: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBatchResult {
    pub imported_count: usize,
    pub overwritten_count: usize,
    pub skipped_count: usize,
}

#[derive(Debug, Clone)]
pub struct ParsedEntity {
    pub name: String,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub icon: String,
    pub color_token: String,
    pub highlight_enabled: bool,
    pub summary_fields: Vec<SummaryField>,
    pub detail_markdown: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedOutlineKind {
    Book,
    Volume,
    Chapter,
}

#[derive(Debug, Clone)]
pub struct ParsedOutline {
    pub kind: ParsedOutlineKind,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ParsedNote {
    pub title: String,
    pub tags: Vec<String>,
    pub content: String,
}

pub(super) fn normalize_non_empty_text(raw_text: &str) -> PaperkiteResult<String> {
    let normalized = normalize_line_endings(raw_text);
    let cleaned = normalized.trim_start_matches('\u{feff}').trim();
    if cleaned.is_empty() {
        return Err(PaperkiteError::InvalidInput("导入内容不能为空".into()));
    }
    Ok(cleaned.to_string())
}

pub(super) fn strip_filename_ext(filename: Option<&str>, fallback: &str) -> String {
    let Some(raw) = filename.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback.to_string();
    };
    let name = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let stem = name
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(name)
        .trim();
    if stem.is_empty() {
        fallback.to_string()
    } else {
        stem.to_string()
    }
}

pub(super) fn split_csv_values(raw: &str) -> Vec<String> {
    raw.split([',', '，', '、'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn parse_kv_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let idx = trimmed.find(':').or_else(|| trimmed.find('：'))?;
    let key = trimmed[..idx].trim();
    let sep_len = trimmed[idx..].chars().next()?.len_utf8();
    let value = trimmed[idx + sep_len..].trim();
    if key.is_empty() {
        return None;
    }
    Some((key.to_string(), value.to_string()))
}

pub(super) fn split_header_and_body(block: &str) -> (Vec<(String, String)>, String) {
    let lines: Vec<&str> = block.lines().collect();
    if let Some(sep_idx) = lines.iter().position(|line| line.trim() == "---") {
        let mut headers = Vec::new();
        let mut all_valid = true;
        for line in &lines[..sep_idx] {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(kv) = parse_kv_line(trimmed) {
                headers.push(kv);
            } else {
                all_valid = false;
                break;
            }
        }
        if all_valid && !headers.is_empty() {
            let body = lines[sep_idx + 1..].join("\n").trim().to_string();
            return (headers, body);
        }
    }
    (Vec::new(), block.trim().to_string())
}

pub(super) fn extract_section_blocks(raw_text: &str, marker_prefix: &str) -> Vec<(String, String)> {
    let normalized = normalize_line_endings(raw_text);
    let cleaned = normalized.trim_start_matches('\u{feff}');
    let mut blocks: Vec<(String, Vec<&str>)> = Vec::new();

    for line in cleaned.lines() {
        let trimmed = line.trim();
        if let Some(title) = parse_section_banner(trimmed, marker_prefix) {
            blocks.push((title, Vec::new()));
        } else if let Some((_, lines)) = blocks.last_mut() {
            lines.push(line);
        }
    }

    blocks
        .into_iter()
        .map(|(title, lines)| (title, lines.join("\n").trim().to_string()))
        .collect()
}

fn parse_section_banner(trimmed: &str, marker_prefix: &str) -> Option<String> {
    let inner = trimmed.strip_prefix("===")?.strip_suffix("===")?.trim();
    let rest = inner.strip_prefix(marker_prefix)?;
    let rest = rest
        .strip_prefix('：')
        .or_else(|| rest.strip_prefix(':'))?
        .trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

pub(super) fn unique_title(base: &str, existing: &mut HashSet<String>) -> String {
    if !existing.contains(base) {
        existing.insert(base.to_string());
        return base.to_string();
    }
    let mut seq = 2usize;
    loop {
        let candidate = format!("{base} ({seq})");
        if !existing.contains(&candidate) {
            existing.insert(candidate.clone());
            return candidate;
        }
        seq += 1;
    }
}

pub(super) fn run_named_import<T, K, S>(
    items: Vec<T>,
    strategy: ImportConflictStrategy,
    existing_by_key: &mut HashMap<String, String>,
    used_keys: &mut HashSet<String>,
    key_of: K,
    mut save_fn: S,
) -> PaperkiteResult<ImportBatchResult>
where
    K: Fn(&T) -> &str,
    S: FnMut(Option<String>, String, T) -> PaperkiteResult<String>,
{
    let mut result = ImportBatchResult::default();
    for item in items {
        let key = key_of(&item).to_string();
        if let Some(existing_id) = existing_by_key.get(&key).cloned() {
            match strategy {
                ImportConflictStrategy::Skip => {
                    result.skipped_count += 1;
                    continue;
                }
                ImportConflictStrategy::Overwrite => {
                    save_fn(Some(existing_id), key, item)?;
                    result.overwritten_count += 1;
                    continue;
                }
                ImportConflictStrategy::KeepBoth => {}
            }
        }
        let final_key = unique_title(&key, used_keys);
        let created_id = save_fn(None, final_key.clone(), item)?;
        existing_by_key.insert(final_key, created_id);
        result.imported_count += 1;
    }
    Ok(result)
}
