use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, ChapterMeta};
use crate::storage::catalog::normalize_line_endings;
use crate::storage::{count_novel_words, WorkspaceStore};

pub const DEFAULT_CHAPTER_SPLIT_PATTERN: &str =
    r"(?m)^\s*(?:第[零一二三四五六七八九十百千万两0-9]+[章回节][^\r\n]*|楔子[^\r\n]*|序章[^\r\n]*|番外[^\r\n]*)\s*$";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Txt,
    Markdown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ExportScope {
    Chapter { chapter_id: String },
    Volume { volume_id: String },
    Book,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    #[serde(default)]
    pub indent_paragraphs: bool,
    #[serde(default = "default_true")]
    pub blank_line_between_paragraphs: bool,
    #[serde(default = "default_true")]
    pub include_titles: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            indent_paragraphs: false,
            blank_line_between_paragraphs: true,
            include_titles: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutput {
    pub suggested_filename: String,
    pub content: String,
    pub chapter_count: usize,
    pub word_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportChapterPreview {
    pub title: String,
    pub word_count: usize,
    pub excerpt: String,
}

/// Pluggable exporter abstraction; Phase 1 implements TXT & Markdown,
/// with DOCX / EPUB added later without modifying caller code.
pub trait Exporter: Send + Sync {
    fn format(&self) -> ExportFormat;
    fn export(
        &self,
        store: &WorkspaceStore,
        book_id: &str,
        scope: &ExportScope,
        options: &ExportOptions,
    ) -> PaperkiteResult<ExportOutput>;
}

/// Pluggable importer abstraction supporting single-chapter and regex chapter splitting.
pub trait Importer: Send + Sync {
    fn preview_split(
        &self,
        raw_text: &str,
        pattern: Option<&str>,
    ) -> PaperkiteResult<Vec<ImportChapterPreview>>;
}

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
        export_common(store, book_id, scope, options, false)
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
        export_common(store, book_id, scope, options, true)
    }
}

fn export_common(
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
        ExportScope::Book => {
            if options.include_titles {
                if as_markdown {
                    parts.push(format!("# {}", book.title));
                } else {
                    parts.push(book.title.clone());
                }
            }

            let ordered = ordered_book_sections(&book);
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
                            parts.push(format!("### {}\n\n{}", ch.title, body));
                        } else {
                            parts.push(format!("{}\n\n{}", ch.title, body));
                        }
                    } else {
                        parts.push(body);
                    }
                }
            }
            sanitize_filename(&book.title)
        }
    };

    Ok(ExportOutput {
        suggested_filename: format!("{filename_base}.{ext}"),
        content: parts.join("\n\n\n"),
        chapter_count,
        word_count,
    })
}

fn ordered_book_sections(book: &BookMeta) -> Vec<(Option<String>, Vec<&ChapterMeta>)> {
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
                let excerpt: String = content.trim().chars().take(60).collect::<String>().replace('\n', " ");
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

fn split_chapters(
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

pub fn export_with_format(
    store: &WorkspaceStore,
    book_id: &str,
    scope: &ExportScope,
    format: ExportFormat,
    options: &ExportOptions,
) -> PaperkiteResult<ExportOutput> {
    let exporter: Box<dyn Exporter> = match format {
        ExportFormat::Txt => Box::new(TxtExporter),
        ExportFormat::Markdown => Box::new(MarkdownExporter),
    };
    exporter.export(store, book_id, scope, options)
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "paperkite_export".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_chapters_preserves_first_line_fullwidth_indent() {
        let raw = "\u{feff}第一章 初遇\r\n\r\n　　第一段内容。\r\n\r\n　　第二段内容。\r\n\r\n第二章 重逢\r\n　　下一章首段。\r\n";
        let chapters = split_chapters(raw, None, "测试章节").expect("split should succeed");
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].0, "第一章 初遇");
        assert_eq!(chapters[0].1, "　　第一段内容。\n\n　　第二段内容。");
        assert_eq!(chapters[1].0, "第二章 重逢");
        assert_eq!(chapters[1].1, "　　下一章首段。");
    }

    #[test]
    fn split_chapters_preserves_indent_in_preface_and_single_chapter() {
        let with_preface = "\n  \n　　前言首段。\n\n第一章 起始\n　　正文首段。\n";
        let chapters = split_chapters(with_preface, None, "默认章").expect("split should succeed");
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0], ("前言".to_string(), "　　前言首段。".to_string()));
        assert_eq!(chapters[1], ("第一章 起始".to_string(), "　　正文首段。".to_string()));

        let single = "\n\n　　单章首段。\n　　单章次段。\n\n";
        let single_res = split_chapters(single, None, "导入单章").expect("split should succeed");
        assert_eq!(
            single_res,
            vec![("导入单章".to_string(), "　　单章首段。\n　　单章次段。".to_string())]
        );
    }
}
