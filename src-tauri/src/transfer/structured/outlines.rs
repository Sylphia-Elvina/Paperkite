use std::collections::{HashMap, HashSet};

use crate::error::PaperkiteResult;
use crate::models::book::OutlineScope;
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::{count_novel_words, WorkspaceStore};
use crate::transfer::chapters::ordered_book_chapters;
use crate::transfer::ImportConflictStrategy;
use crate::util::normalize_line_endings;

use super::{
    extract_section_blocks, normalize_non_empty_text, split_header_and_body, strip_filename_ext,
    unique_title, ImportBatchResult, ImportOutlinePreview, ParsedOutline, ParsedOutlineKind,
};

pub fn render_outlines_text(
    store: &WorkspaceStore,
    book_id: &str,
    scopes: Option<&[OutlineScope]>,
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
            for ch in ordered_book_chapters(&book) {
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
    let cleaned = normalize_non_empty_text(raw_text)?;

    let blocks = extract_section_blocks(&cleaned, "大纲");
    if !blocks.is_empty() {
        return Ok(blocks
            .into_iter()
            .map(|(banner_title, body)| parse_single_outline_block(&banner_title, &body))
            .collect());
    }

    let fallback_title = strip_filename_ext(filename, "导入总纲");
    let (headers, body) = split_header_and_body(&cleaned);
    let has_outline_key = headers
        .iter()
        .any(|(k, _)| matches!(k.as_str(), "类型" | "标题" | "归属分卷" | "归属章节"));
    if has_outline_key {
        Ok(vec![build_outline_from_headers(&fallback_title, headers, body)])
    } else {
        Ok(vec![ParsedOutline {
            kind: ParsedOutlineKind::Book,
            title: fallback_title,
            content: cleaned,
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

struct ScopedOutlineMeta<'a> {
    kind: &'a str,
    prefix: &'a str,
    not_found_note: &'a str,
}

fn preview_scoped_outline(
    store: &WorkspaceStore,
    book_id: &str,
    item: ParsedOutline,
    meta: ScopedOutlineMeta<'_>,
    target_by_title: &HashMap<&str, &str>,
    bo_titles: &HashSet<&str>,
    make_scope: impl FnOnce(String) -> OutlineScope,
) -> PaperkiteResult<ImportOutlinePreview> {
    let word_count = count_novel_words(&item.content);
    if let Some(target_id) = target_by_title.get(item.title.as_str()) {
        let existing = store.read_outline(book_id, make_scope((*target_id).to_string()))?;
        let has_conflict = !existing.content.trim().is_empty();
        Ok(ImportOutlinePreview {
            kind: meta.kind.to_string(),
            title: item.title.clone(),
            target_label: format!("{} · {}", meta.prefix, item.title),
            word_count,
            has_conflict,
            fallback_to_book: false,
            note: None,
        })
    } else {
        let fallback_title = format!("{}·{}", meta.prefix, item.title);
        let has_conflict = bo_titles.contains(fallback_title.as_str());
        Ok(ImportOutlinePreview {
            kind: meta.kind.to_string(),
            title: item.title,
            target_label: "转为总纲".to_string(),
            word_count,
            has_conflict,
            fallback_to_book: true,
            note: Some(meta.not_found_note.to_string()),
        })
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
        let preview = match item.kind {
            ParsedOutlineKind::Book => {
                let word_count = count_novel_words(&item.content);
                let has_conflict = bo_titles.contains(item.title.as_str());
                ImportOutlinePreview {
                    kind: "book".to_string(),
                    title: item.title,
                    target_label: "总纲".to_string(),
                    word_count,
                    has_conflict,
                    fallback_to_book: false,
                    note: None,
                }
            }
            ParsedOutlineKind::Volume => preview_scoped_outline(
                store,
                book_id,
                item,
                ScopedOutlineMeta {
                    kind: "volume",
                    prefix: "卷纲",
                    not_found_note: "未匹配到同名分卷，将自动收归为总纲保留",
                },
                &vol_by_title,
                &bo_titles,
                |volume_id| OutlineScope::Volume { volume_id },
            )?,
            ParsedOutlineKind::Chapter => preview_scoped_outline(
                store,
                book_id,
                item,
                ScopedOutlineMeta {
                    kind: "chapter",
                    prefix: "章纲",
                    not_found_note: "未匹配到同名章节，将自动收归为总纲保留",
                },
                &ch_by_title,
                &bo_titles,
                |chapter_id| OutlineScope::Chapter { chapter_id },
            )?,
        };
        previews.push(preview);
    }

    Ok(previews)
}

struct OutlineImportState<'a> {
    store: &'a WorkspaceStore,
    book_id: &'a str,
    bo_by_title: HashMap<String, String>,
    used_bo_titles: HashSet<String>,
    result: ImportBatchResult,
}

impl OutlineImportState<'_> {
    fn import_book_outline(
        &mut self,
        title: &str,
        content: String,
        strategy: ImportConflictStrategy,
    ) -> PaperkiteResult<()> {
        if let Some(existing_id) = self.bo_by_title.get(title).cloned() {
            match strategy {
                ImportConflictStrategy::Skip => {
                    self.result.skipped_count += 1;
                    return Ok(());
                }
                ImportConflictStrategy::Overwrite => {
                    let scope = OutlineScope::Book {
                        outline_id: existing_id,
                    };
                    let book_lock = self.store.book_mutex(self.book_id)?;
                    let guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let existing_doc = self.store.read_outline(self.book_id, scope.clone())?;
                    if !existing_doc.content.trim().is_empty() {
                        self.store.maybe_create_snapshot_for_target(
                            self.book_id,
                            &SnapshotTarget::outline_from_scope(&scope),
                            &existing_doc.content,
                            true,
                            "before_replace",
                        )?;
                    }
                    self.store
                        .save_outline_locked(&guard, self.book_id, scope, content, false)?;
                    self.result.overwritten_count += 1;
                    return Ok(());
                }
                ImportConflictStrategy::KeepBoth => {}
            }
        }
        let final_title = unique_title(title, &mut self.used_bo_titles);
        let created = self
            .store
            .create_book_outline(self.book_id, final_title.clone())?;
        self.store.save_outline(
            self.book_id,
            OutlineScope::Book {
                outline_id: created.id.clone(),
            },
            content,
        )?;
        self.bo_by_title.insert(final_title, created.id);
        self.result.imported_count += 1;
        Ok(())
    }

    fn import_scoped_outline(
        &mut self,
        target_id: Option<String>,
        prefix: &str,
        title: &str,
        content: String,
        strategy: ImportConflictStrategy,
        make_scope: impl FnOnce(String) -> OutlineScope,
    ) -> PaperkiteResult<()> {
        if let Some(id) = target_id {
            let scope = make_scope(id);
            let existing = self.store.read_outline(self.book_id, scope.clone())?;
            if existing.content.trim().is_empty() {
                self.store.save_outline(self.book_id, scope, content)?;
                self.result.imported_count += 1;
            } else {
                match strategy {
                    ImportConflictStrategy::Skip => self.result.skipped_count += 1,
                    ImportConflictStrategy::Overwrite => {
                        let book_lock = self.store.book_mutex(self.book_id)?;
                        let guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
                        let latest_doc = self.store.read_outline(self.book_id, scope.clone())?;
                        if !latest_doc.content.trim().is_empty() {
                            self.store.maybe_create_snapshot_for_target(
                                self.book_id,
                                &SnapshotTarget::outline_from_scope(&scope),
                                &latest_doc.content,
                                true,
                                "before_replace",
                            )?;
                        }
                        self.store
                            .save_outline_locked(&guard, self.book_id, scope, content, false)?;
                        self.result.overwritten_count += 1;
                    }
                    ImportConflictStrategy::KeepBoth => {
                        let fallback_name = format!("{prefix}·{title}（导入副本）");
                        self.import_book_outline(
                            &fallback_name,
                            content,
                            ImportConflictStrategy::KeepBoth,
                        )?;
                    }
                }
            }
        } else {
            let fallback_name = format!("{prefix}·{title}");
            self.import_book_outline(&fallback_name, content, strategy)?;
        }
        Ok(())
    }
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

    let mut state = OutlineImportState {
        store,
        book_id,
        bo_by_title,
        used_bo_titles,
        result: ImportBatchResult::default(),
    };

    for item in parsed {
        match item.kind {
            ParsedOutlineKind::Book => {
                state.import_book_outline(&item.title, item.content, strategy)?;
            }
            ParsedOutlineKind::Volume => {
                let target_id = vol_by_title.get(&item.title).cloned();
                state.import_scoped_outline(
                    target_id,
                    "卷纲",
                    &item.title,
                    item.content,
                    strategy,
                    |volume_id| OutlineScope::Volume { volume_id },
                )?;
            }
            ParsedOutlineKind::Chapter => {
                let target_id = ch_by_title.get(&item.title).cloned();
                state.import_scoped_outline(
                    target_id,
                    "章纲",
                    &item.title,
                    item.content,
                    strategy,
                    |chapter_id| OutlineScope::Chapter { chapter_id },
                )?;
            }
        }
    }

    Ok(state.result)
}
