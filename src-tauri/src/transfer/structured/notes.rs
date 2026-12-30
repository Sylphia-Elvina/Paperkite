use std::collections::{HashMap, HashSet};

use crate::error::PaperkiteResult;
use crate::models::note::{NoteItem, NoteScope};
use crate::models::Extensions;
use crate::storage::note::SaveNoteInput;
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{count_novel_words, WorkspaceStore};
use crate::transfer::ImportConflictStrategy;
use crate::util::normalize_line_endings;

use super::{
    extract_section_blocks, normalize_non_empty_text, run_named_import, split_csv_values,
    split_header_and_body, strip_filename_ext, ImportBatchResult, ImportNotePreview, ParsedNote,
};

pub fn render_notes_text(notes: &[NoteItem]) -> String {
    let mut blocks = Vec::with_capacity(notes.len());
    for note in notes {
        let title = if note.title.trim().is_empty() {
            "无标题笔记"
        } else {
            note.title.trim()
        };
        let mut lines = vec![format!("=== 笔记：{title} ==="), format!("标题: {title}")];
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
    let cleaned = normalize_non_empty_text(raw_text)?;

    let blocks = extract_section_blocks(&cleaned, "笔记");
    if !blocks.is_empty() {
        return Ok(blocks
            .into_iter()
            .map(|(banner_title, body)| parse_single_note_block(&banner_title, &body))
            .collect());
    }

    let fallback_title = strip_filename_ext(filename, "导入笔记");
    let (headers, body) = split_header_and_body(&cleaned);
    let has_note_key = headers
        .iter()
        .any(|(k, _)| matches!(k.as_str(), "标题" | "标签"));
    if has_note_key {
        Ok(vec![build_note_from_headers(&fallback_title, headers, body)])
    } else {
        Ok(vec![ParsedNote {
            title: fallback_title,
            tags: Vec::new(),
            content: cleaned,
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

    run_named_import(
        parsed,
        strategy,
        &mut existing_by_title,
        &mut used_titles,
        |item| &item.title,
        |id, title, item| {
            let input = SaveNoteInput {
                id: id.clone(),
                scope: NoteScope::Book,
                book_id: Some(book_id.to_string()),
                title,
                tags: item.tags,
                content: item.content,
                extensions: Extensions::new(),
            };
            if let Some(ref existing_id) = id {
                let book_lock = store.book_mutex(book_id)?;
                let guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                let prev_path = store.book_note_path(book_id, existing_id)?;
                let prev_note: NoteItem = crate::storage::read_json_file(&prev_path)?;
                if !prev_note.content.trim().is_empty() {
                    store.maybe_create_snapshot_for_target(
                        book_id,
                        &SnapshotTarget::note(existing_id),
                        &prev_note.content,
                        true,
                        "before_replace",
                    )?;
                }
                let saved = store.save_note_locked(&guard, input, false)?;
                return Ok(saved.id);
            }
            let saved = store.save_note(input)?;
            Ok(saved.id)
        },
    )
}
