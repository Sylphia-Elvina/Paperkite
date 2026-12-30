use std::collections::{HashMap, HashSet};
use std::sync::MutexGuard;
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::OutlineScope;
use crate::models::note::NoteScope;
use crate::storage::snapshot::SnapshotTarget;
use crate::storage::WorkspaceStore;
use crate::util::extract_split_excerpt;

const MAX_OCCURRENCES_PER_DOC: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SearchScope {
    All,
    Chapters,
    Outlines,
    Entities,
    Notes,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchOccurrence {
    pub line: usize,
    pub field_label: Option<String>,
    pub before: String,
    pub matched: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    pub scope: SearchScope,
    pub target_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub line: usize,
    pub match_count: usize,
    pub snippet: String,
    pub occurrences: Vec<SearchOccurrence>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSearchMatch {
    pub book_id: String,
    pub book_title: String,
    pub scope: SearchScope,
    pub target_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub line: usize,
    pub match_count: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceReport {
    pub files_updated: usize,
    pub total_replacements: usize,
}

pub fn search_book(
    store: &WorkspaceStore,
    book_id: &str,
    query: &str,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<SearchMatch>> {
    if query.is_empty() {
        return Ok(Vec::new());
    }

    let Some(re) = build_literal_regex(query, case_sensitive) else {
        return Ok(Vec::new());
    };

    let book = store.get_book_tree(book_id)?;
    let vol_title_map: HashMap<&str, &str> = book
        .volumes
        .iter()
        .map(|v| (v.id.as_str(), v.title.as_str()))
        .collect();
    let mut results = Vec::new();

    if scope == SearchScope::All || scope == SearchScope::Chapters {
        for ch in &book.chapters {
            let mut occurrences = Vec::new();
            let mut total_count = 0usize;

            collect_matches(&ch.title, &re, Some("章节名称"), &mut occurrences, &mut total_count);
            if let Ok(doc) = store.read_chapter_with_meta(book_id, ch) {
                collect_matches(&doc.content, &re, None, &mut occurrences, &mut total_count);
            }

            if total_count > 0 {
                let first_line = occurrences.first().map(|o| o.line).unwrap_or(1);
                let snippet = occurrences
                    .first()
                    .map(|o| format!("{}{}{}", o.before, o.matched, o.after))
                    .unwrap_or_default();
                let subtitle = ch
                    .volume_id
                    .as_deref()
                    .and_then(|vid| vol_title_map.get(vid).copied())
                    .map(str::to_string);
                results.push(SearchMatch {
                    scope: SearchScope::Chapters,
                    target_id: ch.id.clone(),
                    title: ch.title.clone(),
                    subtitle,
                    line: first_line,
                    match_count: total_count,
                    snippet,
                    occurrences,
                });
            }
        }
    }

    if scope == SearchScope::All || scope == SearchScope::Outlines {
        for bo in &book.book_outlines {
            let mut occurrences = Vec::new();
            let mut total_count = 0usize;
            collect_matches(&bo.title, &re, Some("总纲名称"), &mut occurrences, &mut total_count);
            if let Ok(doc) = store.read_outline(
                book_id,
                OutlineScope::Book {
                    outline_id: bo.id.clone(),
                },
            ) {
                collect_matches(&doc.content, &re, None, &mut occurrences, &mut total_count);
            }
            if total_count > 0 {
                let first_line = occurrences.first().map(|o| o.line).unwrap_or(1);
                let snippet = occurrences
                    .first()
                    .map(|o| format!("{}{}{}", o.before, o.matched, o.after))
                    .unwrap_or_default();
                results.push(SearchMatch {
                    scope: SearchScope::Outlines,
                    target_id: format!("book:{}", bo.id),
                    title: bo.title.clone(),
                    subtitle: Some("总纲".to_string()),
                    line: first_line,
                    match_count: total_count,
                    snippet,
                    occurrences,
                });
            }
        }

        for vol in &book.volumes {
            if let Ok(doc) = store.read_outline(
                book_id,
                OutlineScope::Volume {
                    volume_id: vol.id.clone(),
                },
            ) {
                let mut occurrences = Vec::new();
                let mut total_count = 0usize;
                collect_matches(&doc.content, &re, None, &mut occurrences, &mut total_count);
                if total_count > 0 {
                    let first_line = occurrences.first().map(|o| o.line).unwrap_or(1);
                    let snippet = occurrences
                        .first()
                        .map(|o| format!("{}{}{}", o.before, o.matched, o.after))
                        .unwrap_or_default();
                    results.push(SearchMatch {
                        scope: SearchScope::Outlines,
                        target_id: format!("vol:{}", vol.id),
                        title: vol.title.clone(),
                        subtitle: Some("卷纲".to_string()),
                        line: first_line,
                        match_count: total_count,
                        snippet,
                        occurrences,
                    });
                }
            }
        }

        for ch in &book.chapters {
            if let Ok(doc) = store.read_outline(
                book_id,
                OutlineScope::Chapter {
                    chapter_id: ch.id.clone(),
                },
            ) {
                let mut occurrences = Vec::new();
                let mut total_count = 0usize;
                collect_matches(&doc.content, &re, None, &mut occurrences, &mut total_count);
                if total_count > 0 {
                    let first_line = occurrences.first().map(|o| o.line).unwrap_or(1);
                    let snippet = occurrences
                        .first()
                        .map(|o| format!("{}{}{}", o.before, o.matched, o.after))
                        .unwrap_or_default();
                    let subtitle = ch
                        .volume_id
                        .as_deref()
                        .and_then(|vid| vol_title_map.get(vid).copied())
                        .map(|v| format!("章纲 · {v}"))
                        .or_else(|| Some("章纲".to_string()));
                    results.push(SearchMatch {
                        scope: SearchScope::Outlines,
                        target_id: format!("chap:{}", ch.id),
                        title: ch.title.clone(),
                        subtitle,
                        line: first_line,
                        match_count: total_count,
                        snippet,
                        occurrences,
                    });
                }
            }
        }
    }

    if scope == SearchScope::All || scope == SearchScope::Entities {
        for card in store.list_entities(book_id)? {
            let mut occurrences = Vec::new();
            let mut total_count = 0usize;

            collect_matches(&card.name, &re, Some("主设定名"), &mut occurrences, &mut total_count);
            for alias in &card.aliases {
                collect_matches(alias, &re, Some("别名"), &mut occurrences, &mut total_count);
            }
            for field in &card.summary_fields {
                let lbl = if field.label.is_empty() {
                    "摘要".to_string()
                } else {
                    field.label.clone()
                };
                collect_matches(&field.value, &re, Some(&lbl), &mut occurrences, &mut total_count);
            }
            collect_matches(
                &card.detail_markdown,
                &re,
                Some("详细设定"),
                &mut occurrences,
                &mut total_count,
            );

            if total_count > 0 {
                let first_line = occurrences.first().map(|o| o.line).unwrap_or(1);
                let snippet = occurrences
                    .first()
                    .map(|o| format!("{}{}{}", o.before, o.matched, o.after))
                    .unwrap_or_default();
                let subtitle = if card.tags.is_empty() {
                    None
                } else {
                    Some(card.tags.join("、"))
                };
                results.push(SearchMatch {
                    scope: SearchScope::Entities,
                    target_id: card.id,
                    title: card.name,
                    subtitle,
                    line: first_line,
                    match_count: total_count,
                    snippet,
                    occurrences,
                });
            }
        }
    }

    if scope == SearchScope::All || scope == SearchScope::Notes {
        for note in store.list_notes(NoteScope::Book, Some(book_id))? {
            let mut occurrences = Vec::new();
            let mut total_count = 0usize;

            collect_matches(&note.title, &re, Some("笔记标题"), &mut occurrences, &mut total_count);
            collect_matches(&note.content, &re, None, &mut occurrences, &mut total_count);

            if total_count > 0 {
                let first_line = occurrences.first().map(|o| o.line).unwrap_or(1);
                let snippet = occurrences
                    .first()
                    .map(|o| format!("{}{}{}", o.before, o.matched, o.after))
                    .unwrap_or_default();
                let subtitle = if note.tags.is_empty() {
                    None
                } else {
                    Some(note.tags.join("、"))
                };
                results.push(SearchMatch {
                    scope: SearchScope::Notes,
                    target_id: note.id,
                    title: if note.title.is_empty() {
                        "无标题笔记".to_string()
                    } else {
                        note.title
                    },
                    subtitle,
                    line: first_line,
                    match_count: total_count,
                    snippet,
                    occurrences,
                });
            }
        }
    }

    Ok(results)
}

pub fn search_workspace(
    store: &WorkspaceStore,
    query: &str,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<WorkspaceSearchMatch>> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let ws = store.get_workspace()?;
    let mut results = Vec::new();
    for book in &ws.books {
        if let Ok(matches) = search_book(store, &book.id, query, scope.clone(), case_sensitive) {
            for m in matches {
                results.push(WorkspaceSearchMatch {
                    book_id: book.id.clone(),
                    book_title: book.title.clone(),
                    scope: m.scope,
                    target_id: m.target_id,
                    title: m.title,
                    subtitle: m.subtitle,
                    line: m.line,
                    match_count: m.match_count,
                    snippet: m.snippet,
                });
            }
        }
    }
    Ok(results)
}

pub fn replace_in_book(
    store: &WorkspaceStore,
    book_id: &str,
    query: &str,
    replacement: &str,
    scope: SearchScope,
    case_sensitive: bool,
    target_ids: Option<Vec<String>>,
) -> PaperkiteResult<ReplaceReport> {
    if query.is_empty() {
        return Err(PaperkiteError::InvalidInput("查找内容不能为空".into()));
    }
    let Some(re) = build_literal_regex(query, case_sensitive) else {
        return Ok(ReplaceReport {
            files_updated: 0,
            total_replacements: 0,
        });
    };

    let filter: Option<HashSet<String>> = target_ids.map(|ids| ids.into_iter().collect());
    let should_process = |id: &str| filter.as_ref().map_or(true, |set| set.contains(id));

    let mut files_updated = 0usize;
    let mut total_replacements = 0usize;
    let mut latest_total_words: Option<usize> = None;

    let replace_res: PaperkiteResult<()> = (|| {
        let book_lock = store.book_mutex(book_id)?;
        let book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut book = store.get_book_tree(book_id)?;

        if scope == SearchScope::All || scope == SearchScope::Chapters {
            let mut title_updates: Vec<(String, String)> = Vec::new();
            let mut content_updates: Vec<(String, String)> = Vec::new();

            for ch in &book.chapters {
                if !should_process(&ch.id) {
                    continue;
                }
                let mut ch_count = 0usize;
                let (next_title, ct) = replace_text_with_regex(&ch.title, &re, replacement);
                if ct > 0 && !next_title.trim().is_empty() {
                    title_updates.push((ch.id.clone(), next_title));
                    ch_count += ct;
                }
                if let Ok(doc) = store.read_chapter_with_meta(book_id, ch) {
                    let (next, count) = replace_text_with_regex(&doc.content, &re, replacement);
                    if count > 0 {
                        // Protect original chapter text before batch replacement; abort on failure.
                        store.maybe_create_snapshot(
                            book_id,
                            &ch.id,
                            &doc.content,
                            true,
                            "before_replace",
                        )?;
                        content_updates.push((ch.id.clone(), next));
                        ch_count += count;
                    }
                }
                if ch_count > 0 {
                    files_updated += 1;
                    total_replacements += ch_count;
                }
            }

            store.apply_chapter_batch_updates_locked(
                &book_guard,
                book_id,
                &mut book,
                &title_updates,
                &content_updates,
                &mut latest_total_words,
            )?;
        }

        if scope == SearchScope::All || scope == SearchScope::Outlines {
            for bo in &book.book_outlines {
                let tid = format!("book:{}", bo.id);
                if !should_process(&tid) {
                    continue;
                }
                let mut bo_count = 0usize;
                let (next_title, ct) = replace_text_with_regex(&bo.title, &re, replacement);
                if ct > 0 && !next_title.trim().is_empty() {
                    store.update_book_outline_locked(&book_guard, book_id, &bo.id, next_title)?;
                    bo_count += ct;
                }
                let sc = OutlineScope::Book {
                    outline_id: bo.id.clone(),
                };
                bo_count += replace_outline_doc_locked(
                    store,
                    &book_guard,
                    book_id,
                    sc,
                    &re,
                    replacement,
                )?;
                if bo_count > 0 {
                    files_updated += 1;
                    total_replacements += bo_count;
                }
            }
            for vol in &book.volumes {
                let tid = format!("vol:{}", vol.id);
                if !should_process(&tid) {
                    continue;
                }
                let sc = OutlineScope::Volume {
                    volume_id: vol.id.clone(),
                };
                let count = replace_outline_doc_locked(
                    store,
                    &book_guard,
                    book_id,
                    sc,
                    &re,
                    replacement,
                )?;
                if count > 0 {
                    files_updated += 1;
                    total_replacements += count;
                }
            }
            for ch in &book.chapters {
                let tid = format!("chap:{}", ch.id);
                if !should_process(&tid) {
                    continue;
                }
                let sc = OutlineScope::Chapter {
                    chapter_id: ch.id.clone(),
                };
                let count = replace_outline_doc_locked(
                    store,
                    &book_guard,
                    book_id,
                    sc,
                    &re,
                    replacement,
                )?;
                if count > 0 {
                    files_updated += 1;
                    total_replacements += count;
                }
            }
        }

        if scope == SearchScope::All || scope == SearchScope::Entities {
            for mut card in store.list_entities(book_id)? {
                if !should_process(&card.id) {
                    continue;
                }
                let orig_card = card.clone();
                let mut count = 0usize;
                let (next_name, c1) = replace_text_with_regex(&card.name, &re, replacement);
                if c1 > 0 && !next_name.trim().is_empty() {
                    card.name = next_name;
                    count += c1;
                }
                for alias in &mut card.aliases {
                    let (next_a, ca) = replace_text_with_regex(alias, &re, replacement);
                    count += ca;
                    *alias = next_a;
                }
                for field in &mut card.summary_fields {
                    let (next_v, cv) = replace_text_with_regex(&field.value, &re, replacement);
                    count += cv;
                    field.value = next_v;
                }
                let (next_detail, cd) =
                    replace_text_with_regex(&card.detail_markdown, &re, replacement);
                count += cd;
                card.detail_markdown = next_detail;

                if count > 0 {
                    let orig_json =
                        crate::storage::snapshot::entity_to_snapshot_json(&orig_card)?;
                    store.maybe_create_snapshot_for_target(
                        book_id,
                        &SnapshotTarget::entity(&orig_card.id),
                        &orig_json,
                        true,
                        "before_replace",
                    )?;
                    store.save_entity_locked(
                        &book_guard,
                        book_id,
                        crate::storage::entity::SaveEntityInput {
                            id: Some(card.id),
                            name: card.name,
                            icon: card.icon,
                            aliases: card.aliases,
                            highlight_enabled: card.highlight_enabled,
                            color_token: card.color_token,
                            summary_fields: card.summary_fields,
                            detail_markdown: card.detail_markdown,
                            tags: card.tags,
                            extensions: card.extensions,
                        },
                        false,
                    )?;
                    files_updated += 1;
                    total_replacements += count;
                }
            }
        }

        if scope == SearchScope::All || scope == SearchScope::Notes {
            for note in store.list_notes(NoteScope::Book, Some(book_id))? {
                if !should_process(&note.id) {
                    continue;
                }
                let (next_title, c1) = replace_text_with_regex(&note.title, &re, replacement);
                let (next_content, c2) = replace_text_with_regex(&note.content, &re, replacement);
                let count = c1 + c2;
                if count > 0 {
                    if c2 > 0 {
                        if let Some(ref bid) = note.book_id {
                            store.maybe_create_snapshot_for_target(
                                bid,
                                &SnapshotTarget::note(&note.id),
                                &note.content,
                                true,
                                "before_replace",
                            )?;
                        }
                    }
                    store.save_note_locked(
                        &book_guard,
                        crate::storage::note::SaveNoteInput {
                            id: Some(note.id),
                            scope: note.scope,
                            book_id: note.book_id,
                            title: next_title,
                            tags: note.tags,
                            content: next_content,
                            extensions: note.extensions,
                        },
                        c2 == 0,
                    )?;
                    files_updated += 1;
                    total_replacements += count;
                }
            }
        }
        Ok(())
    })();

    if let Some(total_words) = latest_total_words {
        let _ = store.sync_book_summary_words(book_id, total_words);
    }

    replace_res?;

    Ok(ReplaceReport {
        files_updated,
        total_replacements,
    })
}

fn replace_outline_doc_locked(
    store: &WorkspaceStore,
    book_guard: &MutexGuard<'_, ()>,
    book_id: &str,
    scope: OutlineScope,
    re: &regex::Regex,
    replacement: &str,
) -> PaperkiteResult<usize> {
    if let Ok(doc) = store.read_outline(book_id, scope.clone()) {
        let (next, count) = replace_text_with_regex(&doc.content, re, replacement);
        if count > 0 {
            store.maybe_create_snapshot_for_target(
                book_id,
                &SnapshotTarget::outline_from_scope(&scope),
                &doc.content,
                true,
                "before_replace",
            )?;
            store.save_outline_locked(book_guard, book_id, scope, next, false)?;
            return Ok(count);
        }
    }
    Ok(0)
}

fn collect_matches(
    text: &str,
    re: &regex::Regex,
    field_label: Option<&str>,
    out: &mut Vec<SearchOccurrence>,
    total_count: &mut usize,
) {
    if text.is_empty() {
        return;
    }
    for m in re.find_iter(text) {
        *total_count += 1;
        if out.len() >= MAX_OCCURRENCES_PER_DOC {
            continue;
        }
        let start = m.start();
        let end = m.end();
        let line = text[..start].bytes().filter(|&b| b == b'\n').count() + 1;
        let (before, matched, after) = extract_split_excerpt(text, start, end, 18);
        out.push(SearchOccurrence {
            line,
            field_label: field_label.map(str::to_string),
            before,
            matched,
            after,
        });
    }
}

fn replace_text_with_regex(text: &str, re: &regex::Regex, replacement: &str) -> (String, usize) {
    let count = re.find_iter(text).count();
    if count == 0 {
        return (text.to_string(), 0);
    }
    let replaced = re
        .replace_all(text, regex::NoExpand(replacement))
        .into_owned();
    (replaced, count)
}

fn build_literal_regex(query: &str, case_sensitive: bool) -> Option<regex::Regex> {
    let escaped = regex::escape(query);
    let mut builder = regex::RegexBuilder::new(&escaped);
    builder.case_insensitive(!case_sensitive);
    builder.build().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use ulid::Ulid;

    #[test]
    fn large_replace_does_not_create_duplicate_auto_snapshot() {
        let root = std::env::temp_dir().join(format!("paperkite_replace_snap_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("替换快照测试".into(), "".into(), "".into())
            .unwrap();
        let ch = store
            .create_chapter(
                &book.id,
                None,
                "第一章".into(),
                Some("甲".repeat(400)),
            )
            .unwrap();

        let report = replace_in_book(
            &store,
            &book.id,
            "甲",
            "甲乙丙",
            SearchScope::Chapters,
            true,
            Some(vec![ch.id.clone()]),
        )
        .unwrap();
        assert_eq!(report.total_replacements, 400);

        let snaps = store.list_snapshots(&book.id, &ch.id).unwrap();
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].reason, "before_replace");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn batch_replace_updates_multiple_chapters_titles_and_totals_once() {
        let root = std::env::temp_dir().join(format!("paperkite_replace_batch_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("批量替换测试".into(), "".into(), "".into())
            .unwrap();
        let c1 = store
            .create_chapter(&book.id, None, "第一章 角色甲".into(), Some("角色甲出场。".into()))
            .unwrap();
        let c2 = store
            .create_chapter(&book.id, None, "第二章 归来".into(), Some("角色甲与角色乙同行。".into()))
            .unwrap();

        let report = replace_in_book(
            &store,
            &book.id,
            "角色甲",
            "角色丙",
            SearchScope::Chapters,
            true,
            None,
        )
        .unwrap();
        assert_eq!(report.files_updated, 2);
        assert_eq!(report.total_replacements, 3);

        let tree = store.get_book_tree(&book.id).unwrap();
        assert_eq!(tree.chapters.iter().find(|c| c.id == c1.id).unwrap().title, "第一章 角色丙");
        assert_eq!(store.read_chapter(&book.id, &c1.id).unwrap().content, "角色丙出场。");
        assert_eq!(store.read_chapter(&book.id, &c2.id).unwrap().content, "角色丙与角色乙同行。");

        let _ = fs::remove_dir_all(&root);
    }
}
