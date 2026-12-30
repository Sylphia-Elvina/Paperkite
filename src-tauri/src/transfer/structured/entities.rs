use std::collections::{HashMap, HashSet};

use crate::error::PaperkiteResult;
use crate::models::entity::{EntityCard, SummaryField};
use crate::models::Extensions;
use crate::storage::entity::SaveEntityInput;
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{count_novel_words, WorkspaceStore};
use crate::transfer::ImportConflictStrategy;
use crate::util::normalize_line_endings;

use super::{
    extract_section_blocks, normalize_non_empty_text, run_named_import, split_csv_values,
    split_header_and_body, strip_filename_ext, ImportBatchResult, ImportEntityPreview,
    ParsedEntity,
};

pub fn render_entities_text(entities: &[EntityCard]) -> String {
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
            if card.highlight_enabled {
                "开启"
            } else {
                "关闭"
            }
        ));
        for field in &card.summary_fields {
            if !field.label.trim().is_empty() || !field.value.trim().is_empty() {
                lines.push(format!(
                    "属性.{}: {}",
                    field.label.trim(),
                    field.value.trim()
                ));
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
    let cleaned = normalize_non_empty_text(raw_text)?;

    let blocks = extract_section_blocks(&cleaned, "设定");
    if !blocks.is_empty() {
        return Ok(blocks
            .into_iter()
            .map(|(banner_name, body)| parse_single_entity_block(&banner_name, &body))
            .collect());
    }

    let fallback_name = strip_filename_ext(filename, "导入设定");
    let (headers, body) = split_header_and_body(&cleaned);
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
            detail_markdown: cleaned,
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

    run_named_import(
        parsed,
        strategy,
        &mut existing_by_name,
        &mut used_names,
        |item| &item.name,
        |id, name, item| {
            let input = SaveEntityInput {
                id: id.clone(),
                name,
                icon: item.icon,
                aliases: item.aliases,
                highlight_enabled: item.highlight_enabled,
                color_token: item.color_token,
                summary_fields: item.summary_fields,
                detail_markdown: item.detail_markdown,
                tags: item.tags,
                extensions: Extensions::new(),
            };
            if let Some(ref existing_id) = id {
                let book_lock = store.book_mutex(book_id)?;
                let guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                let prev_path = store.entity_path(book_id, existing_id)?;
                let prev_card: EntityCard = crate::storage::read_json_file(&prev_path)?;
                let prev_json = crate::storage::snapshot::entity_to_snapshot_json(&prev_card)?;
                store.maybe_create_snapshot_for_target(
                    book_id,
                    &SnapshotTarget::entity(existing_id),
                    &prev_json,
                    true,
                    "before_replace",
                )?;
                let saved = store.save_entity_locked(&guard, book_id, input, false)?;
                return Ok(saved.id);
            }
            let saved = store.save_entity(book_id, input)?;
            Ok(saved.id)
        },
    )
}
