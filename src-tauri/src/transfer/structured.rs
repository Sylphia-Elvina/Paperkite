use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::OutlineScope;
use crate::models::entity::{EntityCard, SummaryField};
use crate::models::note::{NoteItem, NoteScope};
use crate::models::Extensions;
use crate::storage::catalog::normalize_line_endings;
use crate::storage::entity::SaveEntityInput;
use crate::storage::note::SaveNoteInput;
use crate::storage::{count_novel_words, WorkspaceStore};

use super::ImportConflictStrategy;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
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

fn strip_filename_ext(filename: Option<&str>, fallback: &str) -> String {
    let Some(raw) = filename.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback.to_string();
    };
    let name = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .trim();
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

fn split_csv_values(raw: &str) -> Vec<String> {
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

fn split_header_and_body(block: &str) -> (Vec<(String, String)>, String) {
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

fn extract_section_blocks(raw_text: &str, marker_prefix: &str) -> Vec<(String, String)> {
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

fn unique_title(base: &str, existing: &mut HashSet<String>) -> String {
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

// ---------- Entities ----------

pub fn render_entities_text(entities: &[EntityCard], _as_markdown: bool) -> String {
    let mut blocks = Vec::with_capacity(entities.len());
    for card in entities {
        let mut lines = Vec::new();
        lines.push(format!("=== 设定：{} ===", card.name));
        lines.push(format!("名称: {}", card.name));
        if !card.aliases.is_empty() {
            lines.push(format!("别名: {}", card.aliases.join(", ")));
        }
        if !card.tags.is_empty() {
            lines.push(format!("标签: {}", card.tags.join(", ")));
        }
        if !card.icon.trim().is_empty() {
            lines.push(format!("图标: {}", card.icon.trim()));
        }
        if !card.color_token.trim().is_empty() {
            lines.push(format!("高亮色: {}", card.color_token.trim()));
        }
        lines.push(format!(
            "词库高亮: {}",
            if card.highlight_enabled { "开启" } else { "关闭" }
        ));
        for field in &card.summary_fields {
            if !field.label.trim().is_empty() || !field.value.trim().is_empty() {
                lines.push(format!("属性.{}: {}", field.label.trim(), field.value.trim()));
            }
        }
        lines.push("---".to_string());
        if !card.detail_markdown.trim().is_empty() {
            lines.push(normalize_line_endings(&card.detail_markdown).trim().to_string());
        }
        blocks.push(lines.join("\n"));
    }
    blocks.join("\n\n\n")
}

pub fn parse_entities_text(
    raw_text: &str,
    filename: Option<&str>,
) -> PaperkiteResult<Vec<ParsedEntity>> {
    let normalized = normalize_line_endings(raw_text);
    let cleaned = normalized.trim_start_matches('\u{feff}').trim();
    if cleaned.is_empty() {
        return Err(PaperkiteError::InvalidInput("导入内容不能为空".into()));
    }

    let blocks = extract_section_blocks(cleaned, "设定");
    if !blocks.is_empty() {
        return Ok(blocks
            .into_iter()
            .map(|(banner_name, body)| parse_single_entity_block(&banner_name, &body))
            .collect());
    }

    let fallback_name = strip_filename_ext(filename, "导入设定");
    let (headers, body) = split_header_and_body(cleaned);
    let has_entity_key = headers.iter().any(|(k, _)| {
        matches!(
            k.as_str(),
            "名称" | "别名" | "标签" | "图标" | "高亮色" | "词库高亮"
        ) || k.starts_with("属性.")
    });
    if has_entity_key {
        Ok(vec![build_entity_from_headers(&fallback_name, headers, body)])
    } else {
        Ok(vec![ParsedEntity {
            name: fallback_name,
            aliases: Vec::new(),
            tags: Vec::new(),
            icon: "sparkles".to_string(),
            color_token: "character".to_string(),
            highlight_enabled: true,
            summary_fields: Vec::new(),
            detail_markdown: cleaned.to_string(),
        }])
    }
}

fn parse_single_entity_block(banner_name: &str, raw_block: &str) -> ParsedEntity {
    let (headers, body) = split_header_and_body(raw_block);
    build_entity_from_headers(banner_name, headers, body)
}

fn build_entity_from_headers(
    fallback_name: &str,
    headers: Vec<(String, String)>,
    body: String,
) -> ParsedEntity {
    let mut name = fallback_name.trim().to_string();
    let mut aliases = Vec::new();
    let mut tags = Vec::new();
    let mut icon = "sparkles".to_string();
    let mut color_token = "character".to_string();
    let mut highlight_enabled = true;
    let mut summary_fields = Vec::new();

    for (key, value) in headers {
        if let Some(attr_label) = key.strip_prefix("属性.") {
            let label = attr_label.trim();
            if !label.is_empty() {
                summary_fields.push(SummaryField {
                    label: label.to_string(),
                    value,
                });
            }
            continue;
        }
        match key.as_str() {
            "名称" if !value.is_empty() => name = value,
            "别名" => aliases = split_csv_values(&value),
            "标签" => tags = split_csv_values(&value),
            "图标" if !value.is_empty() => icon = value,
            "高亮色" if !value.is_empty() => color_token = value,
            "词库高亮" => {
                highlight_enabled = !matches!(
                    value.to_lowercase().as_str(),
                    "关闭" | "否" | "false" | "0" | "off"
                );
            }
            _ => {}
        }
    }

    if name.is_empty() {
        name = "导入设定".to_string();
    }

    ParsedEntity {
        name,
        aliases,
        tags,
        icon,
        color_token,
        highlight_enabled,
        summary_fields,
        detail_markdown: body,
    }
}

pub fn preview_import_entities(
    store: &WorkspaceStore,
    book_id: &str,
    raw_text: &str,
    filename: Option<&str>,
) -> PaperkiteResult<Vec<ImportEntityPreview>> {
    let parsed = parse_entities_text(raw_text, filename)?;
    let existing = store.list_entities(book_id)?;
    let existing_names: HashSet<String> = existing.into_iter().map(|e| e.name).collect();

    Ok(parsed
        .into_iter()
        .map(|item| {
            let has_conflict = existing_names.contains(&item.name);
            let word_count = count_novel_words(&item.detail_markdown);
            ImportEntityPreview {
                name: item.name,
                aliases: item.aliases,
                tags: item.tags,
                field_count: item.summary_fields.len(),
                word_count,
                has_conflict,
            }
        })
        .collect())
}

pub fn execute_import_entities(
    store: &WorkspaceStore,
    book_id: &str,
    raw_text: &str,
    filename: Option<&str>,
    strategy: ImportConflictStrategy,
) -> PaperkiteResult<ImportBatchResult> {
    let parsed = parse_entities_text(raw_text, filename)?;
    let existing = store.list_entities(book_id)?;
    let mut existing_by_name: HashMap<String, String> = HashMap::new();
    let mut used_names: HashSet<String> = HashSet::new();
    for card in existing {
        used_names.insert(card.name.clone());
        existing_by_name.entry(card.name).or_insert(card.id);
    }

    let mut imported_count = 0usize;
    let mut overwritten_count = 0usize;
    let mut skipped_count = 0usize;

    for item in parsed {
        if let Some(existing_id) = existing_by_name.get(&item.name).cloned() {
            match strategy {
                ImportConflictStrategy::Skip => {
                    skipped_count += 1;
                    continue;
                }
                ImportConflictStrategy::Overwrite => {
                    store.save_entity(
                        book_id,
                        SaveEntityInput {
                            id: Some(existing_id),
                            name: item.name,
                            icon: item.icon,
                            aliases: item.aliases,
                            highlight_enabled: item.highlight_enabled,
                            color_token: item.color_token,
                            summary_fields: item.summary_fields,
                            detail_markdown: item.detail_markdown,
                            tags: item.tags,
                            extensions: Extensions::new(),
                        },
                    )?;
                    overwritten_count += 1;
                    continue;
                }
                ImportConflictStrategy::KeepBoth => {
                    let final_name = unique_title(&item.name, &mut used_names);
                    let created = store.save_entity(
                        book_id,
                        SaveEntityInput {
                            id: None,
                            name: final_name.clone(),
                            icon: item.icon,
                            aliases: item.aliases,
                            highlight_enabled: item.highlight_enabled,
                            color_token: item.color_token,
                            summary_fields: item.summary_fields,
                            detail_markdown: item.detail_markdown,
                            tags: item.tags,
                            extensions: Extensions::new(),
                        },
                    )?;
                    existing_by_name.insert(final_name, created.id);
                    imported_count += 1;
                    continue;
                }
            }
        }

        let final_name = unique_title(&item.name, &mut used_names);
        let created = store.save_entity(
            book_id,
            SaveEntityInput {
                id: None,
                name: final_name.clone(),
                icon: item.icon,
                aliases: item.aliases,
                highlight_enabled: item.highlight_enabled,
                color_token: item.color_token,
                summary_fields: item.summary_fields,
                detail_markdown: item.detail_markdown,
                tags: item.tags,
                extensions: Extensions::new(),
            },
        )?;
        existing_by_name.insert(final_name, created.id);
        imported_count += 1;
    }

    Ok(ImportBatchResult {
        imported_count,
        overwritten_count,
        skipped_count,
    })
}

// ---------- Outlines ----------

pub fn render_outlines_text(
    store: &WorkspaceStore,
    book_id: &str,
    scopes: Option<&[OutlineScope]>,
    _as_markdown: bool,
) -> PaperkiteResult<(String, usize, usize, String)> {
    let book = store.get_book_tree(book_id)?;
    let vol_map: HashMap<&str, &str> = book
        .volumes
        .iter()
        .map(|v| (v.id.as_str(), v.title.as_str()))
        .collect();
    let ch_map: HashMap<&str, &str> = book
        .chapters
        .iter()
        .map(|c| (c.id.as_str(), c.title.as_str()))
        .collect();
    let bo_map: HashMap<&str, &str> = book
        .book_outlines
        .iter()
        .map(|o| (o.id.as_str(), o.title.as_str()))
        .collect();

    let target_scopes: Vec<(OutlineScope, bool)> = match scopes {
        Some(list) => list.iter().cloned().map(|s| (s, true)).collect(),
        None => {
            let mut all = Vec::new();
            let mut book_outlines = book.book_outlines.clone();
            book_outlines.sort_by_key(|o| o.order);
            for o in book_outlines {
                all.push((OutlineScope::Book { outline_id: o.id }, true));
            }
            let mut vols = book.volumes.clone();
            vols.sort_by_key(|v| v.order);
            for v in vols {
                all.push((OutlineScope::Volume { volume_id: v.id }, false));
            }
            for ch in super::chapters::ordered_book_chapters(&book) {
                all.push((
                    OutlineScope::Chapter {
                        chapter_id: ch.id.clone(),
                    },
                    false,
                ));
            }
            all
        }
    };

    let mut blocks = Vec::new();
    let mut total_words = 0usize;
    let mut last_single_title = String::new();

    for (scope, include_empty) in target_scopes {
        let doc = store.read_outline(book_id, scope.clone())?;
        let trimmed = normalize_line_endings(&doc.content).trim().to_string();
        if !include_empty && trimmed.is_empty() {
            continue;
        }
        total_words += count_novel_words(&trimmed);
        let (kind_label, key_label, title) = match &scope {
            OutlineScope::Book { outline_id } => (
                "总纲",
                "标题",
                bo_map
                    .get(outline_id.as_str())
                    .copied()
                    .unwrap_or("未命名总纲")
                    .to_string(),
            ),
            OutlineScope::Volume { volume_id } => (
                "卷纲",
                "归属分卷",
                vol_map
                    .get(volume_id.as_str())
                    .copied()
                    .unwrap_or("未命名分卷")
                    .to_string(),
            ),
            OutlineScope::Chapter { chapter_id } => (
                "章纲",
                "归属章节",
                ch_map
                    .get(chapter_id.as_str())
                    .copied()
                    .unwrap_or("未命名章节")
                    .to_string(),
            ),
        };
        last_single_title = title.clone();
        let mut lines = vec![
            format!("=== 大纲：{title} ==="),
            format!("类型: {kind_label}"),
            format!("{key_label}: {title}"),
            "---".to_string(),
        ];
        if !trimmed.is_empty() {
            lines.push(trimmed);
        }
        blocks.push(lines.join("\n"));
    }

    let count = blocks.len();
    let suggested = if count == 1 && !last_single_title.is_empty() {
        format!("{last_single_title}_大纲")
    } else {
        format!("{}_大纲", book.title)
    };
    Ok((blocks.join("\n\n\n"), count, total_words, suggested))
}

pub fn parse_outlines_text(
    raw_text: &str,
    filename: Option<&str>,
) -> PaperkiteResult<Vec<ParsedOutline>> {
    let normalized = normalize_line_endings(raw_text);
    let cleaned = normalized.trim_start_matches('\u{feff}').trim();
    if cleaned.is_empty() {
        return Err(PaperkiteError::InvalidInput("导入内容不能为空".into()));
    }

    let blocks = extract_section_blocks(cleaned, "大纲");
    if !blocks.is_empty() {
        return Ok(blocks
            .into_iter()
            .map(|(banner_title, body)| parse_single_outline_block(&banner_title, &body))
            .collect());
    }

    let fallback_title = strip_filename_ext(filename, "导入总纲");
    let (headers, body) = split_header_and_body(cleaned);
    let has_outline_key = headers
        .iter()
        .any(|(k, _)| matches!(k.as_str(), "类型" | "标题" | "归属分卷" | "归属章节"));
    if has_outline_key {
        Ok(vec![build_outline_from_headers(&fallback_title, headers, body)])
    } else {
        Ok(vec![ParsedOutline {
            kind: ParsedOutlineKind::Book,
            title: fallback_title,
            content: cleaned.to_string(),
        }])
    }
}

fn parse_single_outline_block(banner_title: &str, raw_block: &str) -> ParsedOutline {
    let (headers, body) = split_header_and_body(raw_block);
    build_outline_from_headers(banner_title, headers, body)
}

fn build_outline_from_headers(
    fallback_title: &str,
    headers: Vec<(String, String)>,
    body: String,
) -> ParsedOutline {
    let mut kind = ParsedOutlineKind::Book;
    let mut title = fallback_title.trim().to_string();

    for (key, value) in headers {
        match key.as_str() {
            "类型" => {
                kind = match value.trim() {
                    "卷纲" | "volume" => ParsedOutlineKind::Volume,
                    "章纲" | "chapter" => ParsedOutlineKind::Chapter,
                    _ => ParsedOutlineKind::Book,
                };
            }
            "标题" | "归属分卷" | "归属章节" if !value.is_empty() => {
                title = value;
            }
            _ => {}
        }
    }

    if title.is_empty() {
        title = "导入大纲".to_string();
    }

    ParsedOutline {
        kind,
        title,
        content: body,
    }
}

pub fn preview_import_outlines(
    store: &WorkspaceStore,
    book_id: &str,
    raw_text: &str,
    filename: Option<&str>,
) -> PaperkiteResult<Vec<ImportOutlinePreview>> {
    let parsed = parse_outlines_text(raw_text, filename)?;
    let book = store.get_book_tree(book_id)?;
    let bo_titles: HashSet<&str> = book.book_outlines.iter().map(|o| o.title.as_str()).collect();
    let vol_by_title: HashMap<&str, &str> = book
        .volumes
        .iter()
        .map(|v| (v.title.as_str(), v.id.as_str()))
        .collect();
    let ch_by_title: HashMap<&str, &str> = book
        .chapters
        .iter()
        .map(|c| (c.title.as_str(), c.id.as_str()))
        .collect();

    let mut previews = Vec::with_capacity(parsed.len());
    for item in parsed {
        let word_count = count_novel_words(&item.content);
        match item.kind {
            ParsedOutlineKind::Book => {
                let has_conflict = bo_titles.contains(item.title.as_str());
                previews.push(ImportOutlinePreview {
                    kind: "book".to_string(),
                    title: item.title,
                    target_label: "总纲".to_string(),
                    word_count,
                    has_conflict,
                    fallback_to_book: false,
                    note: None,
                });
            }
            ParsedOutlineKind::Volume => {
                if let Some(vol_id) = vol_by_title.get(item.title.as_str()) {
                    let existing = store.read_outline(
                        book_id,
                        OutlineScope::Volume {
                            volume_id: (*vol_id).to_string(),
                        },
                    )?;
                    let has_conflict = !existing.content.trim().is_empty();
                    previews.push(ImportOutlinePreview {
                        kind: "volume".to_string(),
                        title: item.title.clone(),
                        target_label: format!("卷纲 · {}", item.title),
                        word_count,
                        has_conflict,
                        fallback_to_book: false,
                        note: None,
                    });
                } else {
                    let fallback_title = format!("卷纲·{}", item.title);
                    let has_conflict = bo_titles.contains(fallback_title.as_str());
                    previews.push(ImportOutlinePreview {
                        kind: "volume".to_string(),
                        title: item.title,
                        target_label: "转为总纲".to_string(),
                        word_count,
                        has_conflict,
                        fallback_to_book: true,
                        note: Some("未匹配到同名分卷，将自动收归为总纲保留".to_string()),
                    });
                }
            }
            ParsedOutlineKind::Chapter => {
                if let Some(ch_id) = ch_by_title.get(item.title.as_str()) {
                    let existing = store.read_outline(
                        book_id,
                        OutlineScope::Chapter {
                            chapter_id: (*ch_id).to_string(),
                        },
                    )?;
                    let has_conflict = !existing.content.trim().is_empty();
                    previews.push(ImportOutlinePreview {
                        kind: "chapter".to_string(),
                        title: item.title.clone(),
                        target_label: format!("章纲 · {}", item.title),
                        word_count,
                        has_conflict,
                        fallback_to_book: false,
                        note: None,
                    });
                } else {
                    let fallback_title = format!("章纲·{}", item.title);
                    let has_conflict = bo_titles.contains(fallback_title.as_str());
                    previews.push(ImportOutlinePreview {
                        kind: "chapter".to_string(),
                        title: item.title,
                        target_label: "转为总纲".to_string(),
                        word_count,
                        has_conflict,
                        fallback_to_book: true,
                        note: Some("未匹配到同名章节，将自动收归为总纲保留".to_string()),
                    });
                }
            }
        }
    }

    Ok(previews)
}

pub fn execute_import_outlines(
    store: &WorkspaceStore,
    book_id: &str,
    raw_text: &str,
    filename: Option<&str>,
    strategy: ImportConflictStrategy,
) -> PaperkiteResult<ImportBatchResult> {
    let parsed = parse_outlines_text(raw_text, filename)?;
    let book = store.get_book_tree(book_id)?;
    let mut bo_by_title: HashMap<String, String> = HashMap::new();
    let mut used_bo_titles: HashSet<String> = HashSet::new();
    for bo in &book.book_outlines {
        used_bo_titles.insert(bo.title.clone());
        bo_by_title.entry(bo.title.clone()).or_insert(bo.id.clone());
    }
    let vol_by_title: HashMap<String, String> = book
        .volumes
        .iter()
        .map(|v| (v.title.clone(), v.id.clone()))
        .collect();
    let ch_by_title: HashMap<String, String> = book
        .chapters
        .iter()
        .map(|c| (c.title.clone(), c.id.clone()))
        .collect();

    let mut imported_count = 0usize;
    let mut overwritten_count = 0usize;
    let mut skipped_count = 0usize;

    for item in parsed {
        match item.kind {
            ParsedOutlineKind::Book => {
                import_book_outline_item(
                    store,
                    book_id,
                    &item.title,
                    item.content,
                    strategy,
                    &mut bo_by_title,
                    &mut used_bo_titles,
                    &mut imported_count,
                    &mut overwritten_count,
                    &mut skipped_count,
                )?;
            }
            ParsedOutlineKind::Volume => {
                if let Some(vol_id) = vol_by_title.get(&item.title).cloned() {
                    let scope = OutlineScope::Volume { volume_id: vol_id };
                    let existing = store.read_outline(book_id, scope.clone())?;
                    if existing.content.trim().is_empty() {
                        store.save_outline(book_id, scope, item.content)?;
                        imported_count += 1;
                    } else {
                        match strategy {
                            ImportConflictStrategy::Skip => skipped_count += 1,
                            ImportConflictStrategy::Overwrite => {
                                store.save_outline(book_id, scope, item.content)?;
                                overwritten_count += 1;
                            }
                            ImportConflictStrategy::KeepBoth => {
                                let fallback_name = format!("卷纲·{}（导入副本）", item.title);
                                import_book_outline_item(
                                    store,
                                    book_id,
                                    &fallback_name,
                                    item.content,
                                    ImportConflictStrategy::KeepBoth,
                                    &mut bo_by_title,
                                    &mut used_bo_titles,
                                    &mut imported_count,
                                    &mut overwritten_count,
                                    &mut skipped_count,
                                )?;
                            }
                        }
                    }
                } else {
                    let fallback_name = format!("卷纲·{}", item.title);
                    import_book_outline_item(
                        store,
                        book_id,
                        &fallback_name,
                        item.content,
                        strategy,
                        &mut bo_by_title,
                        &mut used_bo_titles,
                        &mut imported_count,
                        &mut overwritten_count,
                        &mut skipped_count,
                    )?;
                }
            }
            ParsedOutlineKind::Chapter => {
                if let Some(ch_id) = ch_by_title.get(&item.title).cloned() {
                    let scope = OutlineScope::Chapter { chapter_id: ch_id };
                    let existing = store.read_outline(book_id, scope.clone())?;
                    if existing.content.trim().is_empty() {
                        store.save_outline(book_id, scope, item.content)?;
                        imported_count += 1;
                    } else {
                        match strategy {
                            ImportConflictStrategy::Skip => skipped_count += 1,
                            ImportConflictStrategy::Overwrite => {
                                store.save_outline(book_id, scope, item.content)?;
                                overwritten_count += 1;
                            }
                            ImportConflictStrategy::KeepBoth => {
                                let fallback_name = format!("章纲·{}（导入副本）", item.title);
                                import_book_outline_item(
                                    store,
                                    book_id,
                                    &fallback_name,
                                    item.content,
                                    ImportConflictStrategy::KeepBoth,
                                    &mut bo_by_title,
                                    &mut used_bo_titles,
                                    &mut imported_count,
                                    &mut overwritten_count,
                                    &mut skipped_count,
                                )?;
                            }
                        }
                    }
                } else {
                    let fallback_name = format!("章纲·{}", item.title);
                    import_book_outline_item(
                        store,
                        book_id,
                        &fallback_name,
                        item.content,
                        strategy,
                        &mut bo_by_title,
                        &mut used_bo_titles,
                        &mut imported_count,
                        &mut overwritten_count,
                        &mut skipped_count,
                    )?;
                }
            }
        }
    }

    Ok(ImportBatchResult {
        imported_count,
        overwritten_count,
        skipped_count,
    })
}

#[allow(clippy::too_many_arguments)]
fn import_book_outline_item(
    store: &WorkspaceStore,
    book_id: &str,
    title: &str,
    content: String,
    strategy: ImportConflictStrategy,
    bo_by_title: &mut HashMap<String, String>,
    used_bo_titles: &mut HashSet<String>,
    imported_count: &mut usize,
    overwritten_count: &mut usize,
    skipped_count: &mut usize,
) -> PaperkiteResult<()> {
    if let Some(existing_id) = bo_by_title.get(title).cloned() {
        match strategy {
            ImportConflictStrategy::Skip => {
                *skipped_count += 1;
                return Ok(());
            }
            ImportConflictStrategy::Overwrite => {
                store.save_outline(
                    book_id,
                    OutlineScope::Book {
                        outline_id: existing_id,
                    },
                    content,
                )?;
                *overwritten_count += 1;
                return Ok(());
            }
            ImportConflictStrategy::KeepBoth => {}
        }
    }
    let final_title = unique_title(title, used_bo_titles);
    let created = store.create_book_outline(book_id, final_title.clone())?;
    store.save_outline(
        book_id,
        OutlineScope::Book {
            outline_id: created.id.clone(),
        },
        content,
    )?;
    bo_by_title.insert(final_title, created.id);
    *imported_count += 1;
    Ok(())
}

// ---------- Notes ----------

pub fn render_notes_text(notes: &[NoteItem], _as_markdown: bool) -> String {
    let mut blocks = Vec::with_capacity(notes.len());
    for note in notes {
        let title = if note.title.trim().is_empty() {
            "无标题笔记"
        } else {
            note.title.trim()
        };
        let mut lines = vec![
            format!("=== 笔记：{title} ==="),
            format!("标题: {title}"),
        ];
        if !note.tags.is_empty() {
            lines.push(format!("标签: {}", note.tags.join(", ")));
        }
        lines.push("---".to_string());
        if !note.content.trim().is_empty() {
            lines.push(normalize_line_endings(&note.content).trim().to_string());
        }
        blocks.push(lines.join("\n"));
    }
    blocks.join("\n\n\n")
}

pub fn parse_notes_text(
    raw_text: &str,
    filename: Option<&str>,
) -> PaperkiteResult<Vec<ParsedNote>> {
    let normalized = normalize_line_endings(raw_text);
    let cleaned = normalized.trim_start_matches('\u{feff}').trim();
    if cleaned.is_empty() {
        return Err(PaperkiteError::InvalidInput("导入内容不能为空".into()));
    }

    let blocks = extract_section_blocks(cleaned, "笔记");
    if !blocks.is_empty() {
        return Ok(blocks
            .into_iter()
            .map(|(banner_title, body)| parse_single_note_block(&banner_title, &body))
            .collect());
    }

    let fallback_title = strip_filename_ext(filename, "导入笔记");
    let (headers, body) = split_header_and_body(cleaned);
    let has_note_key = headers
        .iter()
        .any(|(k, _)| matches!(k.as_str(), "标题" | "标签"));
    if has_note_key {
        Ok(vec![build_note_from_headers(&fallback_title, headers, body)])
    } else {
        Ok(vec![ParsedNote {
            title: fallback_title,
            tags: Vec::new(),
            content: cleaned.to_string(),
        }])
    }
}

fn parse_single_note_block(banner_title: &str, raw_block: &str) -> ParsedNote {
    let (headers, body) = split_header_and_body(raw_block);
    build_note_from_headers(banner_title, headers, body)
}

fn build_note_from_headers(
    fallback_title: &str,
    headers: Vec<(String, String)>,
    body: String,
) -> ParsedNote {
    let mut title = fallback_title.trim().to_string();
    let mut tags = Vec::new();
    for (key, value) in headers {
        match key.as_str() {
            "标题" if !value.is_empty() => title = value,
            "标签" => tags = split_csv_values(&value),
            _ => {}
        }
    }
    if title.is_empty() {
        title = "导入笔记".to_string();
    }
    ParsedNote {
        title,
        tags,
        content: body,
    }
}

pub fn preview_import_notes(
    store: &WorkspaceStore,
    book_id: &str,
    raw_text: &str,
    filename: Option<&str>,
) -> PaperkiteResult<Vec<ImportNotePreview>> {
    let parsed = parse_notes_text(raw_text, filename)?;
    let existing = store.list_notes(NoteScope::Book, Some(book_id))?;
    let existing_titles: HashSet<String> = existing.into_iter().map(|n| n.title).collect();

    Ok(parsed
        .into_iter()
        .map(|item| {
            let has_conflict = existing_titles.contains(&item.title);
            let word_count = count_novel_words(&item.content);
            ImportNotePreview {
                title: item.title,
                tags: item.tags,
                word_count,
                has_conflict,
            }
        })
        .collect())
}

pub fn execute_import_notes(
    store: &WorkspaceStore,
    book_id: &str,
    raw_text: &str,
    filename: Option<&str>,
    strategy: ImportConflictStrategy,
) -> PaperkiteResult<ImportBatchResult> {
    let parsed = parse_notes_text(raw_text, filename)?;
    let existing = store.list_notes(NoteScope::Book, Some(book_id))?;
    let mut existing_by_title: HashMap<String, String> = HashMap::new();
    let mut used_titles: HashSet<String> = HashSet::new();
    for note in existing {
        used_titles.insert(note.title.clone());
        existing_by_title.entry(note.title).or_insert(note.id);
    }

    let mut imported_count = 0usize;
    let mut overwritten_count = 0usize;
    let mut skipped_count = 0usize;

    for item in parsed {
        if let Some(existing_id) = existing_by_title.get(&item.title).cloned() {
            match strategy {
                ImportConflictStrategy::Skip => {
                    skipped_count += 1;
                    continue;
                }
                ImportConflictStrategy::Overwrite => {
                    store.save_note(SaveNoteInput {
                        id: Some(existing_id),
                        scope: NoteScope::Book,
                        book_id: Some(book_id.to_string()),
                        title: item.title,
                        tags: item.tags,
                        content: item.content,
                        extensions: Extensions::new(),
                    })?;
                    overwritten_count += 1;
                    continue;
                }
                ImportConflictStrategy::KeepBoth => {
                    let final_title = unique_title(&item.title, &mut used_titles);
                    let created = store.save_note(SaveNoteInput {
                        id: None,
                        scope: NoteScope::Book,
                        book_id: Some(book_id.to_string()),
                        title: final_title.clone(),
                        tags: item.tags,
                        content: item.content,
                        extensions: Extensions::new(),
                    })?;
                    existing_by_title.insert(final_title, created.id);
                    imported_count += 1;
                    continue;
                }
            }
        }

        let final_title = unique_title(&item.title, &mut used_titles);
        let created = store.save_note(SaveNoteInput {
            id: None,
            scope: NoteScope::Book,
            book_id: Some(book_id.to_string()),
            title: final_title.clone(),
            tags: item.tags,
            content: item.content,
            extensions: Extensions::new(),
        })?;
        existing_by_title.insert(final_title, created.id);
        imported_count += 1;
    }

    Ok(ImportBatchResult {
        imported_count,
        overwritten_count,
        skipped_count,
    })
}
