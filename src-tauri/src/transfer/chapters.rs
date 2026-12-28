use regex::RegexBuilder;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, ChapterMeta};
use crate::models::note::NoteScope;
use crate::util::normalize_line_endings;
use crate::storage::{count_novel_words, WorkspaceStore};

use super::structured::{render_entities_text, render_notes_text, render_outlines_text};
use super::{
    sanitize_filename, ExportFormat, ExportOptions, ExportOutput, ExportScope, Exporter,
    ImportChapterPreview, Importer, DEFAULT_CHAPTER_SPLIT_PATTERN,
};

pub const MAX_IMPORT_TXT_BYTES: usize = 50 * 1024 * 1024;
pub const MAX_IMPORT_CHAPTER_COUNT: usize = 5_000;
const MAX_SPLIT_REGEX_SIZE: usize = 2 * 1024 * 1024;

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
            let doc = store.read_chapter_with_meta(book_id, ch)?;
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
                let doc = store.read_chapter_with_meta(book_id, ch)?;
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
                let doc = store.read_chapter_with_meta(book_id, ch)?;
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
                    render_outlines_text(store, book_id, None)?;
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
                    let entities_text = render_entities_text(&entities);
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
                    let notes_text = render_notes_text(&notes);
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
            let content = render_entities_text(&selected);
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
                render_outlines_text(store, book_id, scopes.as_deref())?;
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
            let content = render_notes_text(&selected);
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
            let doc = store.read_chapter_with_meta(&book.id, ch)?;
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
    let book = store.get_book_tree(book_id)?;
    if let Some(ref vid) = volume_id {
        if !book.volumes.iter().any(|v| v.id == *vid) {
            return Err(PaperkiteError::NotFound(format!("目标分卷不存在: {vid}")));
        }
    }

    let fallback = fallback_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("导入章节");
    let chunks = split_chapters(raw_text, pattern, fallback)?;
    let mut created = Vec::with_capacity(chunks.len());
    let mut created_ids = Vec::with_capacity(chunks.len());
    for (title, body) in chunks {
        match store.create_chapter(book_id, volume_id.clone(), title, Some(body)) {
            Ok(ch) => {
                created_ids.push(ch.id.clone());
                created.push(ch);
            }
            Err(err) => {
                if let Err(rb_err) = store.rollback_created_chapters(book_id, &created_ids) {
                    crate::logging::log_backend_warn(
                        "transfer",
                        &format!("TXT 导入失败回滚新建章节出错 ({book_id}): {rb_err}"),
                    );
                }
                return Err(err);
            }
        }
    }
    Ok(created)
}

/// Atomically creates a new book and populates split TXT chapters; rolls back the created book
/// cleanly on any failure so partial/empty books are never left behind.
pub fn import_txt_as_new_book(
    store: &WorkspaceStore,
    title: String,
    author: String,
    summary: String,
    raw_text: &str,
    pattern: Option<&str>,
    fallback_title: Option<String>,
) -> PaperkiteResult<(BookMeta, Vec<ChapterMeta>)> {
    let trimmed_title = title.trim();
    if trimmed_title.is_empty() {
        return Err(PaperkiteError::InvalidInput("书名不能为空".into()));
    }
    let fallback = fallback_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("导入章节");
    // Stage 1: Pre-validate & split before touching disk.
    let chunks = split_chapters(raw_text, pattern, fallback)?;

    // Stage 2: Create book and populate chapters; roll back book completely on any error.
    let created_book = store.create_book(trimmed_title.to_string(), author, summary)?;
    let book_id = created_book.id.clone();

    let populate_res = (|| -> PaperkiteResult<(BookMeta, Vec<ChapterMeta>)> {
        let mut created = Vec::with_capacity(chunks.len());
        for (ch_title, body) in chunks {
            let ch = store.create_chapter(&book_id, None, ch_title, Some(body))?;
            created.push(ch);
        }
        let book = store.get_book_tree(&book_id)?;
        Ok((book, created))
    })();

    if let Err(err) = populate_res {
        if let Err(rb_err) = store.rollback_created_book(&book_id) {
            crate::logging::log_backend_warn(
                "transfer",
                &format!("TXT 建书失败回滚新建作品出错 ({book_id}): {rb_err}"),
            );
        }
        return Err(err);
    }

    populate_res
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
    if raw_text.len() > MAX_IMPORT_TXT_BYTES {
        return Err(PaperkiteError::InvalidInput(
            "导入文本体积不能超过 50 MB".into(),
        ));
    }

    let normalized_raw = normalize_line_endings(raw_text);
    let normalized = normalized_raw.trim_start_matches('\u{feff}');
    if normalized.trim().is_empty() {
        return Err(PaperkiteError::InvalidInput("导入文本不能为空".into()));
    }

    let pat = pattern
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_CHAPTER_SPLIT_PATTERN);

    let re = RegexBuilder::new(pat)
        .size_limit(MAX_SPLIT_REGEX_SIZE)
        .dfa_size_limit(MAX_SPLIT_REGEX_SIZE)
        .build()
        .map_err(|e| PaperkiteError::InvalidInput(format!("分章正则表达式无效或过于复杂: {e}")))?;

    let mut matches: Vec<(usize, usize, String)> = Vec::new();
    for m in re.find_iter(normalized) {
        if m.start() == m.end() {
            return Err(PaperkiteError::InvalidInput(
                "分章正则表达式不允许匹配空字符串".into(),
            ));
        }
        let title = m.as_str().trim().to_string();
        if title.is_empty() {
            return Err(PaperkiteError::InvalidInput(
                "分章正则表达式匹配到了纯空白标题，请调整表达式".into(),
            ));
        }
        matches.push((m.start(), m.end(), title));
        if matches.len() > MAX_IMPORT_CHAPTER_COUNT {
            return Err(PaperkiteError::InvalidInput(format!(
                "分章数量超过安全上限（最多 {MAX_IMPORT_CHAPTER_COUNT} 章），请调整分章规则或拆分文件"
            )));
        }
    }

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

    if result.len() > MAX_IMPORT_CHAPTER_COUNT {
        return Err(PaperkiteError::InvalidInput(format!(
            "分章数量超过安全上限（最多 {MAX_IMPORT_CHAPTER_COUNT} 章），请调整分章规则或拆分文件"
        )));
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_chapters_rejects_zero_width_regex_and_excessive_chapter_count() {
        let err = split_chapters("正文测试", Some("(?m)^"), "导入章节").unwrap_err();
        assert!(err.to_string().contains("空字符串"));

        let mut many = String::new();
        for i in 1..=(MAX_IMPORT_CHAPTER_COUNT + 2) {
            many.push_str(&format!("第{i}章 测试\n内容\n"));
        }
        let err = split_chapters(&many, None, "导入章节").unwrap_err();
        assert!(err.to_string().contains("安全上限"));
    }

    #[test]
    fn execute_import_txt_rejects_nonexistent_volume_without_creating_chapters() {
        let dir = std::env::temp_dir().join(format!("pk_txt_vol_{}", ulid::Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        let book = store
            .create_book("测试作品".into(), "作者".into(), "".into())
            .unwrap();

        let err = execute_import_txt(
            &store,
            &book.id,
            Some("vol_missing".into()),
            "第一章 开始\n内容",
            None,
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("目标分卷不存在"));
        assert!(store.get_book_tree(&book.id).unwrap().chapters.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rollback_created_chapters_restores_book_workspace_and_daily_stats() {
        let dir = std::env::temp_dir().join(format!("pk_txt_rb_{}", ulid::Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        let book = store
            .create_book("测试作品".into(), "作者".into(), "".into())
            .unwrap();

        let ch1 = store
            .create_chapter(&book.id, None, "第一章".into(), Some("角色甲出发了。".into()))
            .unwrap();
        let ch2 = store
            .create_chapter(&book.id, None, "第二章".into(), Some("角色乙抵达城门。".into()))
            .unwrap();

        assert!(store.get_daily_stats(&book.id).unwrap().entries[0].net_words > 0);
        store
            .rollback_created_chapters(&book.id, &[ch1.id.clone(), ch2.id.clone()])
            .unwrap();

        assert!(store.get_book_tree(&book.id).unwrap().chapters.is_empty());
        assert_eq!(store.get_workspace().unwrap().books[0].total_words, 0);
        let stats = store.get_daily_stats(&book.id).unwrap();
        assert_eq!(stats.entries[0].net_words, 0);
        assert_eq!(stats.entries[0].total_words, 0);
        assert!(!store.chapter_path(&book.id, &ch1.id).unwrap().exists());
        assert!(!store.chapter_path(&book.id, &ch2.id).unwrap().exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_txt_as_new_book_succeeds_and_leaves_no_empty_book_on_invalid_input() {
        let dir = std::env::temp_dir().join(format!("pk_txt_new_book_{}", ulid::Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().unwrap();

        // Negative test: empty text or invalid regex must not leave an empty book behind
        assert!(import_txt_as_new_book(
            &store,
            "不应残留的作品".into(),
            "".into(),
            "".into(),
            "   ",
            None,
            None,
        )
        .is_err());
        assert!(store.get_workspace().unwrap().books.is_empty());

        assert!(import_txt_as_new_book(
            &store,
            "坏正则作品".into(),
            "".into(),
            "".into(),
            "第一章 开始\n正文",
            Some("[invalid"),
            None,
        )
        .is_err());
        assert!(store.get_workspace().unwrap().books.is_empty());

        // Positive test: valid split creates book & chapters atomically
        let (book, chapters) = import_txt_as_new_book(
            &store,
            "测试新书".into(),
            "作者甲".into(),
            "测试简介".into(),
            "第一章 启程\n第一段正文。\n\n第二章 抵达\n第二段正文。",
            None,
            None,
        )
        .unwrap();
        assert_eq!(book.title, "测试新书");
        assert_eq!(chapters.len(), 2);
        assert_eq!(store.get_workspace().unwrap().books.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
