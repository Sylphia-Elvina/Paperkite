use regex::Regex;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, ChapterMeta};
use crate::models::note::NoteScope;
use crate::storage::catalog::normalize_line_endings;
use crate::storage::{count_novel_words, WorkspaceStore};

use super::structured::{render_entities_text, render_notes_text, render_outlines_text};
use super::{
    sanitize_filename, ExportFormat, ExportOptions, ExportOutput, ExportScope, Exporter,
    ImportChapterPreview, Importer, DEFAULT_CHAPTER_SPLIT_PATTERN,
};

pub struct TxtExporter;
pub struct MarkdownExporter;
pub struct TextImporter;

pub fn format_paragraphs(content: &str, indent_paragraphs: bool, blank_line: bool) -> String {
    let normalized = normalize_line_endings(content);
    let separator = if blank_line { "\n\n" } else { "\n" };
    let lines: Vec<String> = normalized
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .map(|line| {
            if indent_paragraphs {
                format!("　　{line}")
            } else {
                line.to_string()
            }
        })
        .collect();
    lines.join(separator)
}

impl Exporter for TxtExporter {
    fn format(&self) -> ExportFormat {
        ExportFormat::Txt
    }

    fn export(
        &self,
        store: &WorkspaceStore,
        book_id: &str,
        scope: &ExportScope,
        options: &ExportOptions,
    ) -> PaperkiteResult<ExportOutput> {
        export_text_common(store, book_id, scope, options, false)
    }
}

impl Exporter for MarkdownExporter {
    fn format(&self) -> ExportFormat {
        ExportFormat::Markdown
    }

    fn export(
        &self,
        store: &WorkspaceStore,
        book_id: &str,
        scope: &ExportScope,
        options: &ExportOptions,
    ) -> PaperkiteResult<ExportOutput> {
        export_text_common(store, book_id, scope, options, true)
    }
}

pub fn export_text_common(
    store: &WorkspaceStore,
    book_id: &str,
    scope: &ExportScope,
    options: &ExportOptions,
    as_markdown: bool,
) -> PaperkiteResult<ExportOutput> {
    let book = store.get_book_tree(book_id)?;
    let ext = if as_markdown { "md" } else { "txt" };
    let mut parts: Vec<String> = Vec::new();
    let mut chapter_count = 0usize;
    let mut word_count = 0usize;

    let filename_base = match scope {
        ExportScope::Chapter { chapter_id } => {
            let ch = book
                .chapters
                .iter()
                .find(|c| &c.id == chapter_id)
                .ok_or_else(|| PaperkiteError::NotFound(format!("chapter {chapter_id}")))?;
            let doc = store.read_chapter(book_id, &ch.id)?;
            let body = format_paragraphs(
                &doc.content,
                options.indent_paragraphs,
                options.blank_line_between_paragraphs,
            );
            chapter_count = 1;
            word_count = count_novel_words(&doc.content);
            if options.include_titles {
                if as_markdown {
                    parts.push(format!("## {}\n\n{}", ch.title, body));
                } else {
                    parts.push(format!("{}\n\n{}", ch.title, body));
                }
            } else {
                parts.push(body);
            }
            sanitize_filename(&ch.title)
        }
        ExportScope::Volume { volume_id } => {
            let vol = book
                .volumes
                .iter()
                .find(|v| &v.id == volume_id)
                .ok_or_else(|| PaperkiteError::NotFound(format!("volume {volume_id}")))?;
            if options.include_titles {
                if as_markdown {
                    parts.push(format!("# {}", vol.title));
                } else {
                    parts.push(vol.title.clone());
                }
            }
            let mut chs: Vec<&ChapterMeta> = book
                .chapters
                .iter()
                .filter(|c| c.volume_id.as_deref() == Some(volume_id.as_str()))
                .collect();
            chs.sort_by_key(|c| c.order);

            for ch in chs {
                let doc = store.read_chapter(book_id, &ch.id)?;
                let body = format_paragraphs(
                    &doc.content,
                    options.indent_paragraphs,
                    options.blank_line_between_paragraphs,
                );
                chapter_count += 1;
                word_count += count_novel_words(&doc.content);
                if options.include_titles {
                    if as_markdown {
                        parts.push(format!("## {}\n\n{}", ch.title, body));
                    } else {
                        parts.push(format!("{}\n\n{}", ch.title, body));
                    }
                } else {
                    parts.push(body);
                }
            }
            sanitize_filename(&format!("{}_{}", book.title, vol.title))
        }
        ExportScope::Chapters { chapter_ids } => {
            if chapter_ids.is_empty() {
                return Err(PaperkiteError::InvalidInput("请至少选择一个章节".into()));
            }
            let selected_set: std::collections::HashSet<&str> =
                chapter_ids.iter().map(|s| s.as_str()).collect();
            let ordered = ordered_book_chapters(&book);
            for ch in ordered {
                if !selected_set.contains(ch.id.as_str()) {
                    continue;
                }
                let doc = store.read_chapter(book_id, &ch.id)?;
                let body = format_paragraphs(
                    &doc.content,
                    options.indent_paragraphs,
                    options.blank_line_between_paragraphs,
                );
                chapter_count += 1;
                word_count += count_novel_words(&doc.content);
                if options.include_titles {
                    if as_markdown {
                        parts.push(format!("## {}\n\n{}", ch.title, body));
                    } else {
                        parts.push(format!("{}\n\n{}", ch.title, body));
                    }
                } else {
                    parts.push(body);
                }
            }
            if chapter_count == 0 {
                return Err(PaperkiteError::NotFound("所选章节不存在".into()));
            }
            sanitize_filename(&format!("{}_精选{}章", book.title, chapter_count))
        }
        ExportScope::BookChapters => {
            append_book_chapters(
                store,
                &book,
                options,
                as_markdown,
                &mut parts,
                &mut chapter_count,
                &mut word_count,
            )?;
            sanitize_filename(&format!("{}_章节", book.title))
        }
        ExportScope::Book => {
            append_book_chapters(
                store,
                &book,
                options,
                as_markdown,
                &mut parts,
                &mut chapter_count,
                &mut word_count,
            )?;

            if options.include_outlines {
                let (outlines_text, _, outline_words, _) =
                    render_outlines_text(store, book_id, None, as_markdown)?;
                if !outlines_text.trim().is_empty() {
                    word_count += outline_words;
                    if as_markdown {
                        parts.push(format!("# 附录：大纲\n\n{outlines_text}"));
                    } else {
                        parts.push(format!("======== 附录：大纲 ========\n\n{outlines_text}"));
                    }
                }
            }

            if options.include_entities {
                let entities = store.list_entities(book_id)?;
                if !entities.is_empty() {
                    let entities_text = render_entities_text(&entities, as_markdown);
                    word_count += count_novel_words(&entities_text);
                    if as_markdown {
                        parts.push(format!("# 附录：设定集\n\n{entities_text}"));
                    } else {
                        parts.push(format!("======== 附录：设定集 ========\n\n{entities_text}"));
                    }
                }
            }

            if options.include_notes {
                let notes = store.list_notes(NoteScope::Book, Some(book_id))?;
                if !notes.is_empty() {
                    let notes_text = render_notes_text(&notes, as_markdown);
                    word_count += count_novel_words(&notes_text);
                    if as_markdown {
                        parts.push(format!("# 附录：笔记\n\n{notes_text}"));
                    } else {
                        parts.push(format!("======== 附录：笔记 ========\n\n{notes_text}"));
                    }
                }
            }

            sanitize_filename(&book.title)
        }
        ExportScope::Entities { entity_ids } => {
            let all = store.list_entities(book_id)?;
            let selected: Vec<_> = match entity_ids {
                None => all,
                Some(ids) => {
                    let set: std::collections::HashSet<&str> =
                        ids.iter().map(|s| s.as_str()).collect();
                    all.into_iter()
                        .filter(|e| set.contains(e.id.as_str()))
                        .collect()
                }
            };
            if selected.is_empty() {
                return Err(PaperkiteError::InvalidInput("当前没有可导出的设定".into()));
            }
            let content = render_entities_text(&selected, as_markdown);
            let words = count_novel_words(&content);
            let base = if selected.len() == 1 {
                sanitize_filename(&selected[0].name)
            } else {
                sanitize_filename(&format!("{}_设定集", book.title))
            };
            return Ok(ExportOutput {
                suggested_filename: format!("{base}.{ext}"),
                content,
                chapter_count: selected.len(),
                word_count: words,
            });
        }
        ExportScope::Outlines { scopes } => {
            let (content, count, words, suggested_base) =
                render_outlines_text(store, book_id, scopes.as_deref(), as_markdown)?;
            if count == 0 {
                return Err(PaperkiteError::InvalidInput("当前没有可导出的大纲".into()));
            }
            return Ok(ExportOutput {
                suggested_filename: format!("{}.{ext}", sanitize_filename(&suggested_base)),
                content,
                chapter_count: count,
                word_count: words,
            });
        }
        ExportScope::Notes { note_ids } => {
            let all = store.list_notes(NoteScope::Book, Some(book_id))?;
            let selected: Vec<_> = match note_ids {
                None => all,
                Some(ids) => {
                    let set: std::collections::HashSet<&str> =
                        ids.iter().map(|s| s.as_str()).collect();
                    all.into_iter()
                        .filter(|n| set.contains(n.id.as_str()))
                        .collect()
                }
            };
            if selected.is_empty() {
                return Err(PaperkiteError::InvalidInput("当前没有可导出的笔记".into()));
            }
            let content = render_notes_text(&selected, as_markdown);
            let words = count_novel_words(&content);
            let base = if selected.len() == 1 {
                sanitize_filename(&selected[0].title)
            } else {
                sanitize_filename(&format!("{}_笔记", book.title))
            };
            return Ok(ExportOutput {
                suggested_filename: format!("{base}.{ext}"),
                content,
                chapter_count: selected.len(),
                word_count: words,
            });
        }
    };

    Ok(ExportOutput {
        suggested_filename: format!("{filename_base}.{ext}"),
        content: parts.join("\n\n\n"),
        chapter_count,
        word_count,
    })
}

fn append_book_chapters(
    store: &WorkspaceStore,
    book: &BookMeta,
    options: &ExportOptions,
    as_markdown: bool,
    parts: &mut Vec<String>,
    chapter_count: &mut usize,
    word_count: &mut usize,
) -> PaperkiteResult<()> {
    if options.include_titles {
        if as_markdown {
            parts.push(format!("# {}", book.title));
        } else {
            parts.push(book.title.clone());
        }
    }

    let ordered = ordered_book_sections(book);
    for (vol_title, chs) in ordered {
        if let Some(vt) = vol_title {
            if options.include_titles {
                if as_markdown {
                    parts.push(format!("## {vt}"));
                } else {
                    parts.push(format!("=== {vt} ==="));
                }
            }
        }
        for ch in chs {
            let doc = store.read_chapter(&book.id, &ch.id)?;
            let body = format_paragraphs(
                &doc.content,
                options.indent_paragraphs,
                options.blank_line_between_paragraphs,
            );
            *chapter_count += 1;
            *word_count += count_novel_words(&doc.content);
            if options.include_titles {
                if as_markdown {
                    parts.push(format!("### {}\n\n{}", ch.title, body));
                } else {
                    parts.push(format!("{}\n\n{}", ch.title, body));
                }
            } else {
                parts.push(body);
            }
        }
    }
    Ok(())
}

pub fn ordered_book_sections(book: &BookMeta) -> Vec<(Option<String>, Vec<&ChapterMeta>)> {
    let mut sections = Vec::new();

    let mut root_chs: Vec<&ChapterMeta> = book
        .chapters
        .iter()
        .filter(|c| c.volume_id.is_none())
        .collect();
    root_chs.sort_by_key(|c| c.order);
    if !root_chs.is_empty() {
        sections.push((None, root_chs));
    }

    let mut vols = book.volumes.clone();
    vols.sort_by_key(|v| v.order);
    for vol in vols {
        let mut chs: Vec<&ChapterMeta> = book
            .chapters
            .iter()
            .filter(|c| c.volume_id.as_deref() == Some(vol.id.as_str()))
            .collect();
        chs.sort_by_key(|c| c.order);
        sections.push((Some(vol.title), chs));
    }

    sections
}

pub fn ordered_book_chapters(book: &BookMeta) -> Vec<&ChapterMeta> {
    let mut result = Vec::with_capacity(book.chapters.len());
    for (_, chs) in ordered_book_sections(book) {
        result.extend(chs);
    }
    result
}

impl Importer for TextImporter {
    fn preview_split(
        &self,
        raw_text: &str,
        pattern: Option<&str>,
    ) -> PaperkiteResult<Vec<ImportChapterPreview>> {
        let chunks = split_chapters(raw_text, pattern, "导入章节")?;
        Ok(chunks
            .into_iter()
            .map(|(title, content)| {
                let word_count = count_novel_words(&content);
                let excerpt: String = content
                    .trim()
                    .chars()
                    .take(60)
                    .collect::<String>()
                    .replace('\n', " ");
                ImportChapterPreview {
                    title,
                    word_count,
                    excerpt,
                }
            })
            .collect())
    }
}

pub fn execute_import_txt(
    store: &WorkspaceStore,
    book_id: &str,
    volume_id: Option<String>,
    raw_text: &str,
    pattern: Option<&str>,
    fallback_title: Option<String>,
) -> PaperkiteResult<Vec<ChapterMeta>> {
    let fallback = fallback_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("导入章节");
    let chunks = split_chapters(raw_text, pattern, fallback)?;
    let mut created = Vec::with_capacity(chunks.len());
    for (title, body) in chunks {
        let ch = store.create_chapter(book_id, volume_id.clone(), title, Some(body))?;
        created.push(ch);
    }
    Ok(created)
}

fn trim_chapter_edge_blank_lines(raw: &str) -> String {
    let lines: Vec<&str> = raw.split('\n').collect();
    let start = lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(lines.len());
    if start == lines.len() {
        return String::new();
    }
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map(|idx| idx + 1)
        .unwrap_or(start);
    lines[start..end].join("\n")
}

pub fn split_chapters(
    raw_text: &str,
    pattern: Option<&str>,
    fallback_title: &str,
) -> PaperkiteResult<Vec<(String, String)>> {
    let normalized_raw = normalize_line_endings(raw_text);
    let normalized = normalized_raw.trim_start_matches('\u{feff}');
    if normalized.trim().is_empty() {
        return Err(PaperkiteError::InvalidInput("导入文本不能为空".into()));
    }

    let pat = pattern
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_CHAPTER_SPLIT_PATTERN);

    let re = Regex::new(pat)
        .map_err(|e| PaperkiteError::InvalidInput(format!("分章正则表达式无效: {e}")))?;

    let matches: Vec<(usize, usize, String)> = re
        .find_iter(normalized)
        .map(|m| (m.start(), m.end(), m.as_str().trim().to_string()))
        .collect();

    if matches.is_empty() {
        return Ok(vec![(
            fallback_title.to_string(),
            trim_chapter_edge_blank_lines(normalized),
        )]);
    }

    let mut result = Vec::new();
    let preface = trim_chapter_edge_blank_lines(&normalized[..matches[0].0]);
    if !preface.is_empty() {
        result.push(("前言".to_string(), preface));
    }

    for (idx, (_, end, title)) in matches.iter().enumerate() {
        let next_start = matches
            .get(idx + 1)
            .map(|(s, _, _)| *s)
            .unwrap_or(normalized.len());
        let body = trim_chapter_edge_blank_lines(&normalized[*end..next_start]);
        result.push((title.clone(), body));
    }

    Ok(result)
}
