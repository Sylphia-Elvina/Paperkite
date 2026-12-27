use std::collections::{BTreeMap, BTreeSet, HashMap};
use chrono::Utc;

use crate::models::book::{BookMeta, BookOutlineMeta, ChapterMeta, VolumeMeta};
use crate::models::stats::{DailyStatsEntry, DailyStatsLog};
use crate::models::workspace::{BookSummary, WorkspaceIndex};
use crate::models::{Extensions, SCHEMA_VERSION};

fn merge_field<T: PartialEq + Clone>(
    local: &T,
    base: Option<&T>,
    remote: &T,
    remote_newer: bool,
) -> T {
    match base {
        Some(b) => {
            let local_changed = local != b;
            let remote_changed = remote != b;
            match (local_changed, remote_changed) {
                (true, false) => local.clone(),
                (false, true) => remote.clone(),
                _ => {
                    if remote_newer {
                        remote.clone()
                    } else {
                        local.clone()
                    }
                }
            }
        }
        None => {
            if remote_newer {
                remote.clone()
            } else {
                local.clone()
            }
        }
    }
}

fn merge_extensions(
    local: &Extensions,
    base: Option<&Extensions>,
    remote: &Extensions,
    remote_newer: bool,
) -> Extensions {
    let mut keys: BTreeSet<&String> = BTreeSet::new();
    keys.extend(local.keys());
    keys.extend(remote.keys());
    let mut out = Extensions::new();
    for key in keys {
        let l = local.get(key);
        let r = remote.get(key);
        let b = base.and_then(|m| m.get(key));
        let picked = match (l, r, b) {
            (Some(lv), Some(rv), Some(bv)) => {
                if lv == bv && rv != bv {
                    Some(rv.clone())
                } else if rv == bv && lv != bv {
                    Some(lv.clone())
                } else if remote_newer {
                    Some(rv.clone())
                } else {
                    Some(lv.clone())
                }
            }
            (Some(lv), Some(rv), None) => Some(if remote_newer { rv.clone() } else { lv.clone() }),
            (Some(lv), None, Some(bv)) => {
                if lv != bv {
                    Some(lv.clone())
                } else {
                    None
                }
            }
            (None, Some(rv), Some(bv)) => {
                if rv != bv {
                    Some(rv.clone())
                } else {
                    None
                }
            }
            (Some(lv), None, None) => Some(lv.clone()),
            (None, Some(rv), None) => Some(rv.clone()),
            (None, None, _) => None,
        };
        if let Some(val) = picked {
            out.insert(key.clone(), val);
        }
    }
    out
}

/// Three-way structural field-level merge for `books/<bookId>/book.json`.
/// Preserves concurrent field edits and newly added volumes/chapters/outlines from both devices,
/// propagates deletions cleanly, and leaves `has_conflict` as `false` (derived locally on read).
pub fn merge_book_meta(
    local: &BookMeta,
    base: Option<&BookMeta>,
    remote: &BookMeta,
) -> BookMeta {
    let remote_newer = remote.updated_at > local.updated_at;
    let mut merged = BookMeta {
        schema_version: SCHEMA_VERSION,
        id: local.id.clone(),
        title: merge_field(&local.title, base.map(|b| &b.title), &remote.title, remote_newer),
        author: merge_field(
            &local.author,
            base.map(|b| &b.author),
            &remote.author,
            remote_newer,
        ),
        summary: merge_field(
            &local.summary,
            base.map(|b| &b.summary),
            &remote.summary,
            remote_newer,
        ),
        status: merge_field(
            &local.status,
            base.map(|b| &b.status),
            &remote.status,
            remote_newer,
        ),
        created_at: local.created_at.min(remote.created_at),
        updated_at: local.updated_at.max(remote.updated_at).max(Utc::now()),
        volumes: Vec::new(),
        chapters: Vec::new(),
        book_outlines: Vec::new(),
        entity_tag_order: merge_field(
            &local.entity_tag_order,
            base.map(|b| &b.entity_tag_order),
            &remote.entity_tag_order,
            remote_newer,
        ),
        note_tag_order: merge_field(
            &local.note_tag_order,
            base.map(|b| &b.note_tag_order),
            &remote.note_tag_order,
            remote_newer,
        ),
        extensions: merge_extensions(
            &local.extensions,
            base.map(|b| &b.extensions),
            &remote.extensions,
            remote_newer,
        ),
    };

    // Merge volumes by ID (field-level)
    let base_vols: HashMap<&str, &VolumeMeta> = base
        .map(|b| b.volumes.iter().map(|v| (v.id.as_str(), v)).collect())
        .unwrap_or_default();
    let local_vols: HashMap<&str, &VolumeMeta> =
        local.volumes.iter().map(|v| (v.id.as_str(), v)).collect();
    let remote_vols: HashMap<&str, &VolumeMeta> =
        remote.volumes.iter().map(|v| (v.id.as_str(), v)).collect();

    let mut all_vol_ids: BTreeSet<String> = BTreeSet::new();
    for v in &local.volumes {
        all_vol_ids.insert(v.id.clone());
    }
    for v in &remote.volumes {
        all_vol_ids.insert(v.id.clone());
    }

    let mut volumes: Vec<VolumeMeta> = Vec::new();
    for vid in all_vol_ids {
        let l = local_vols.get(vid.as_str()).copied();
        let r = remote_vols.get(vid.as_str()).copied();
        let b = base_vols.get(vid.as_str()).copied();
        match (l, r, b) {
            (Some(lv), Some(rv), bv) => {
                volumes.push(VolumeMeta {
                    id: lv.id.clone(),
                    title: merge_field(&lv.title, bv.map(|v| &v.title), &rv.title, remote_newer),
                    order: merge_field(&lv.order, bv.map(|v| &v.order), &rv.order, remote_newer),
                    collapsed: merge_field(
                        &lv.collapsed,
                        bv.map(|v| &v.collapsed),
                        &rv.collapsed,
                        remote_newer,
                    ),
                });
            }
            (Some(lv), None, Some(bv)) => {
                // Deleted on remote; keep if edited locally.
                if lv.title != bv.title || lv.order != bv.order || lv.collapsed != bv.collapsed {
                    volumes.push(lv.clone());
                }
            }
            (None, Some(rv), Some(bv)) => {
                // Deleted locally; keep if edited remotely.
                if rv.title != bv.title || rv.order != bv.order || rv.collapsed != bv.collapsed {
                    volumes.push(rv.clone());
                }
            }
            (Some(lv), None, None) => volumes.push(lv.clone()),
            (None, Some(rv), None) => volumes.push(rv.clone()),
            (None, None, _) => {}
        }
    }
    volumes.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    for (idx, v) in volumes.iter_mut().enumerate() {
        v.order = idx as i32;
    }

    // Merge chapters by ID (field-level; has_conflict is always locally derived -> false)
    let base_chs: HashMap<&str, &ChapterMeta> = base
        .map(|b| b.chapters.iter().map(|c| (c.id.as_str(), c)).collect())
        .unwrap_or_default();
    let local_chs: HashMap<&str, &ChapterMeta> =
        local.chapters.iter().map(|c| (c.id.as_str(), c)).collect();
    let remote_chs: HashMap<&str, &ChapterMeta> =
        remote.chapters.iter().map(|c| (c.id.as_str(), c)).collect();

    let mut all_ch_ids: BTreeSet<String> = BTreeSet::new();
    for c in &local.chapters {
        all_ch_ids.insert(c.id.clone());
    }
    for c in &remote.chapters {
        all_ch_ids.insert(c.id.clone());
    }

    let valid_vol_ids: BTreeSet<String> = volumes.iter().map(|v| v.id.clone()).collect();
    let mut chapters: Vec<ChapterMeta> = Vec::new();
    for cid in all_ch_ids {
        let l = local_chs.get(cid.as_str()).copied();
        let r = remote_chs.get(cid.as_str()).copied();
        let b = base_chs.get(cid.as_str()).copied();
        let picked = match (l, r, b) {
            (Some(lc), Some(rc), bc) => {
                let ch_remote_newer = rc.updated_at > lc.updated_at;
                Some(ChapterMeta {
                    id: lc.id.clone(),
                    volume_id: merge_field(
                        &lc.volume_id,
                        bc.map(|c| &c.volume_id),
                        &rc.volume_id,
                        ch_remote_newer,
                    ),
                    title: merge_field(
                        &lc.title,
                        bc.map(|c| &c.title),
                        &rc.title,
                        ch_remote_newer,
                    ),
                    order: merge_field(
                        &lc.order,
                        bc.map(|c| &c.order),
                        &rc.order,
                        ch_remote_newer,
                    ),
                    format: merge_field(
                        &lc.format,
                        bc.map(|c| &c.format),
                        &rc.format,
                        ch_remote_newer,
                    ),
                    word_count: merge_field(
                        &lc.word_count,
                        bc.map(|c| &c.word_count),
                        &rc.word_count,
                        ch_remote_newer,
                    ),
                    updated_at: lc.updated_at.max(rc.updated_at),
                    has_conflict: false,
                })
            }
            (Some(lc), None, Some(bc)) => {
                if lc.updated_at > bc.updated_at
                    || lc.title != bc.title
                    || lc.word_count != bc.word_count
                    || lc.volume_id != bc.volume_id
                    || lc.order != bc.order
                    || lc.format != bc.format
                {
                    let mut keep = lc.clone();
                    keep.has_conflict = false;
                    Some(keep)
                } else {
                    None
                }
            }
            (None, Some(rc), Some(bc)) => {
                if rc.updated_at > bc.updated_at
                    || rc.title != bc.title
                    || rc.word_count != bc.word_count
                    || rc.volume_id != bc.volume_id
                    || rc.order != bc.order
                    || rc.format != bc.format
                {
                    let mut keep = rc.clone();
                    keep.has_conflict = false;
                    Some(keep)
                } else {
                    None
                }
            }
            (Some(lc), None, None) => {
                let mut keep = lc.clone();
                keep.has_conflict = false;
                Some(keep)
            }
            (None, Some(rc), None) => {
                let mut keep = rc.clone();
                keep.has_conflict = false;
                Some(keep)
            }
            (None, None, _) => None,
        };
        if let Some(mut ch) = picked {
            if let Some(ref vid) = ch.volume_id {
                if !valid_vol_ids.contains(vid) {
                    ch.volume_id = None;
                }
            }
            chapters.push(ch);
        }
    }

    // Normalize chapter orders within each volume group (including root volume_id = None)
    let mut grouped: BTreeMap<Option<String>, Vec<ChapterMeta>> = BTreeMap::new();
    for ch in chapters {
        grouped.entry(ch.volume_id.clone()).or_default().push(ch);
    }
    let mut normalized_chapters = Vec::new();
    for (_, mut list) in grouped {
        list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        for (idx, ch) in list.iter_mut().enumerate() {
            ch.order = idx as i32;
        }
        normalized_chapters.extend(list);
    }

    merged.volumes = volumes;
    merged.chapters = normalized_chapters;

    // Three-way merge multi-book outlines by ID
    let base_bos: HashMap<&str, &BookOutlineMeta> = base
        .map(|b| b.book_outlines.iter().map(|o| (o.id.as_str(), o)).collect())
        .unwrap_or_default();
    let local_bos: HashMap<&str, &BookOutlineMeta> = local
        .book_outlines
        .iter()
        .map(|o| (o.id.as_str(), o))
        .collect();
    let remote_bos: HashMap<&str, &BookOutlineMeta> = remote
        .book_outlines
        .iter()
        .map(|o| (o.id.as_str(), o))
        .collect();

    let mut all_bo_ids: BTreeSet<String> = BTreeSet::new();
    for o in &local.book_outlines {
        all_bo_ids.insert(o.id.clone());
    }
    for o in &remote.book_outlines {
        all_bo_ids.insert(o.id.clone());
    }

    let mut book_outlines: Vec<BookOutlineMeta> = Vec::new();
    for oid in all_bo_ids {
        let l = local_bos.get(oid.as_str()).copied();
        let r = remote_bos.get(oid.as_str()).copied();
        let b = base_bos.get(oid.as_str()).copied();
        let picked = match (l, r, b) {
            (Some(lo), Some(ro), bo) => {
                let bo_remote_newer = ro.updated_at > lo.updated_at;
                Some(BookOutlineMeta {
                    id: lo.id.clone(),
                    title: merge_field(&lo.title, bo.map(|o| &o.title), &ro.title, bo_remote_newer),
                    order: merge_field(&lo.order, bo.map(|o| &o.order), &ro.order, bo_remote_newer),
                    updated_at: lo.updated_at.max(ro.updated_at),
                })
            }
            (Some(lo), None, Some(bo)) => {
                if lo.title != bo.title || lo.updated_at > bo.updated_at {
                    Some(lo.clone())
                } else {
                    None
                }
            }
            (None, Some(ro), Some(bo)) => {
                if ro.title != bo.title || ro.updated_at > bo.updated_at {
                    Some(ro.clone())
                } else {
                    None
                }
            }
            (Some(lo), None, None) => Some(lo.clone()),
            (None, Some(ro), None) => Some(ro.clone()),
            (None, None, _) => None,
        };
        if let Some(o) = picked {
            book_outlines.push(o);
        }
    }
    book_outlines.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    for (idx, bo) in book_outlines.iter_mut().enumerate() {
        bo.order = idx as i32;
    }
    merged.book_outlines = book_outlines;
    merged
}

pub fn merge_workspace_index(
    local: &WorkspaceIndex,
    base: Option<&WorkspaceIndex>,
    remote: &WorkspaceIndex,
) -> WorkspaceIndex {
    let base_books: HashMap<&str, &BookSummary> = base
        .map(|b| b.books.iter().map(|s| (s.id.as_str(), s)).collect())
        .unwrap_or_default();
    let local_books: HashMap<&str, &BookSummary> =
        local.books.iter().map(|s| (s.id.as_str(), s)).collect();
    let remote_books: HashMap<&str, &BookSummary> =
        remote.books.iter().map(|s| (s.id.as_str(), s)).collect();

    let mut all_ids: BTreeSet<String> = BTreeSet::new();
    for b in &local.books {
        all_ids.insert(b.id.clone());
    }
    for b in &remote.books {
        all_ids.insert(b.id.clone());
    }

    let local_max_ts = local.books.iter().map(|b| b.updated_at).max();
    let remote_max_ts = remote.books.iter().map(|b| b.updated_at).max();
    let ws_remote_newer = remote_max_ts > local_max_ts;

    let mut books: Vec<BookSummary> = Vec::new();
    for bid in all_ids {
        let l = local_books.get(bid.as_str()).copied();
        let r = remote_books.get(bid.as_str()).copied();
        let b = base_books.get(bid.as_str()).copied();
        let picked = match (l, r, b) {
            (Some(lb), Some(rb), bb) => {
                let book_remote_newer = rb.updated_at > lb.updated_at;
                Some(BookSummary {
                    id: lb.id.clone(),
                    title: merge_field(
                        &lb.title,
                        bb.map(|x| &x.title),
                        &rb.title,
                        book_remote_newer,
                    ),
                    status: merge_field(
                        &lb.status,
                        bb.map(|x| &x.status),
                        &rb.status,
                        book_remote_newer,
                    ),
                    updated_at: lb.updated_at.max(rb.updated_at),
                    order: merge_field(
                        &lb.order,
                        bb.map(|x| &x.order),
                        &rb.order,
                        book_remote_newer,
                    ),
                    total_words: merge_field(
                        &lb.total_words,
                        bb.map(|x| &x.total_words),
                        &rb.total_words,
                        book_remote_newer,
                    ),
                    cover_path: merge_field(
                        &lb.cover_path,
                        bb.map(|x| &x.cover_path),
                        &rb.cover_path,
                        book_remote_newer,
                    ),
                })
            }
            (Some(lb), None, Some(bb)) => {
                if lb.title != bb.title
                    || lb.status != bb.status
                    || lb.total_words != bb.total_words
                    || lb.cover_path != bb.cover_path
                    || lb.updated_at > bb.updated_at
                {
                    Some(lb.clone())
                } else {
                    None
                }
            }
            (None, Some(rb), Some(bb)) => {
                if rb.title != bb.title
                    || rb.status != bb.status
                    || rb.total_words != bb.total_words
                    || rb.cover_path != bb.cover_path
                    || rb.updated_at > bb.updated_at
                {
                    Some(rb.clone())
                } else {
                    None
                }
            }
            (Some(lb), None, None) => Some(lb.clone()),
            (None, Some(rb), None) => Some(rb.clone()),
            (None, None, _) => None,
        };
        if let Some(summary) = picked {
            books.push(summary);
        }
    }
    books.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| b.updated_at.cmp(&a.updated_at)));
    WorkspaceIndex {
        schema_version: SCHEMA_VERSION,
        books,
        extensions: merge_extensions(
            &local.extensions,
            base.map(|b| &b.extensions),
            &remote.extensions,
            ws_remote_newer,
        ),
    }
}

pub fn merge_daily_stats(local: &DailyStatsLog, remote: &DailyStatsLog) -> DailyStatsLog {
    let mut map: BTreeMap<String, DailyStatsEntry> = BTreeMap::new();
    for e in &local.entries {
        map.insert(e.date.clone(), e.clone());
    }
    for re in &remote.entries {
        map.entry(re.date.clone())
            .and_modify(|le| {
                le.net_words = le.net_words.max(re.net_words);
                le.total_words = le.total_words.max(re.total_words);
                le.active_seconds = le.active_seconds.max(re.active_seconds);
            })
            .or_insert_with(|| re.clone());
    }
    DailyStatsLog {
        schema_version: SCHEMA_VERSION,
        entries: map.into_values().collect(),
        extensions: merge_extensions(&local.extensions, None, &remote.extensions, false),
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Duration};
    use super::*;
    use crate::models::book::ChapterFormat;
    use crate::models::workspace::BookStatus;

    fn sample_volume(id: &str, title: &str, order: i32) -> VolumeMeta {
        VolumeMeta {
            id: id.into(),
            title: title.into(),
            order,
            collapsed: false,
        }
    }

    fn sample_chapter(
        id: &str,
        volume_id: Option<&str>,
        title: &str,
        order: i32,
        updated_at: DateTime<Utc>,
        has_conflict: bool,
    ) -> ChapterMeta {
        ChapterMeta {
            id: id.into(),
            volume_id: volume_id.map(str::to_string),
            title: title.into(),
            order,
            format: ChapterFormat::Plain,
            word_count: 100,
            updated_at,
            has_conflict,
        }
    }

    fn sample_book(
        volumes: Vec<VolumeMeta>,
        chapters: Vec<ChapterMeta>,
        updated_at: DateTime<Utc>,
    ) -> BookMeta {
        BookMeta {
            schema_version: SCHEMA_VERSION,
            id: "bk_1".into(),
            title: "测试书".into(),
            author: "".into(),
            summary: "".into(),
            status: BookStatus::Ongoing,
            created_at: updated_at - Duration::hours(1),
            updated_at,
            volumes,
            chapters,
            book_outlines: Vec::new(),
            entity_tag_order: Vec::new(),
            note_tag_order: Vec::new(),
            extensions: Default::default(),
        }
    }

    #[test]
    fn merge_book_meta_preserves_concurrent_additions_and_orphans_deleted_volume_chapters() {
        let t0 = Utc::now() - Duration::minutes(10);
        let t1 = t0 + Duration::minutes(5);
        let t2 = t0 + Duration::minutes(8);

        let base = sample_book(
            vec![sample_volume("v1", "第一卷", 0), sample_volume("v2", "第二卷", 1)],
            vec![
                sample_chapter("c1", Some("v1"), "第一章", 0, t0, false),
                sample_chapter("c2", Some("v2"), "第二章", 0, t0, false),
                sample_chapter("c3", Some("v1"), "第三章", 1, t0, false),
            ],
            t0,
        );

        // Local deletes v2 (unmodified remotely), edits c2's title, adds c_local, keeps c3 unmodified.
        let local = sample_book(
            vec![sample_volume("v1", "第一卷", 0)],
            vec![
                sample_chapter("c1", Some("v1"), "第一章", 0, t0, true),
                sample_chapter("c2", Some("v2"), "第二章 改", 0, t1, false),
                sample_chapter("c3", Some("v1"), "第三章", 1, t0, false),
                sample_chapter("c_local", Some("v1"), "本地新章", 2, t1, false),
            ],
            t1,
        );

        // Remote deletes c3, adds v_remote & c_remote, updates c1 timestamp.
        let remote = sample_book(
            vec![
                sample_volume("v1", "第一卷", 0),
                sample_volume("v2", "第二卷", 1),
                sample_volume("v_remote", "远端新卷", 2),
            ],
            vec![
                sample_chapter("c1", Some("v1"), "第一章 远端", 0, t2, false),
                sample_chapter("c2", Some("v2"), "第二章", 0, t0, false),
                sample_chapter("c_remote", Some("v_remote"), "远端新章", 0, t2, false),
            ],
            t2,
        );

        let merged = merge_book_meta(&local, Some(&base), &remote);

        let vol_ids: Vec<&str> = merged.volumes.iter().map(|v| v.id.as_str()).collect();
        assert!(vol_ids.contains(&"v1"));
        assert!(vol_ids.contains(&"v_remote"));
        assert!(!vol_ids.contains(&"v2"));

        let ch_by_id: HashMap<&str, &ChapterMeta> =
            merged.chapters.iter().map(|c| (c.id.as_str(), c)).collect();
        assert!(ch_by_id.contains_key("c_local"));
        assert!(ch_by_id.contains_key("c_remote"));
        assert!(!ch_by_id.contains_key("c3"));

        // c1 takes newer title from remote while has_conflict stays false (derived locally on read).
        assert_eq!(ch_by_id["c1"].title, "第一章 远端");
        assert!(!ch_by_id["c1"].has_conflict);

        // c2 belonged to deleted v2, so it safely falls back to root (volume_id = None).
        assert_eq!(ch_by_id["c2"].title, "第二章 改");
        assert_eq!(ch_by_id["c2"].volume_id, None);
    }

    #[test]
    fn merge_workspace_index_and_daily_stats_combine_disjoint_and_newer_records() {
        let t1 = Utc::now() - Duration::minutes(5);
        let t2 = Utc::now();

        let local_ws = WorkspaceIndex {
            schema_version: SCHEMA_VERSION,
            books: vec![
                BookSummary {
                    id: "b1".into(),
                    title: "旧名".into(),
                    status: BookStatus::Ongoing,
                    updated_at: t1,
                    order: 0,
                    total_words: 100,
                    cover_path: None,
                },
                BookSummary {
                    id: "b2".into(),
                    title: "本地书".into(),
                    status: BookStatus::Ongoing,
                    updated_at: t1,
                    order: 1,
                    total_words: 200,
                    cover_path: None,
                },
            ],
            extensions: Default::default(),
        };
        let remote_ws = WorkspaceIndex {
            schema_version: SCHEMA_VERSION,
            books: vec![
                BookSummary {
                    id: "b1".into(),
                    title: "新名".into(),
                    status: BookStatus::Completed,
                    updated_at: t2,
                    order: 0,
                    total_words: 500,
                    cover_path: None,
                },
                BookSummary {
                    id: "b3".into(),
                    title: "远端书".into(),
                    status: BookStatus::Ongoing,
                    updated_at: t2,
                    order: 2,
                    total_words: 300,
                    cover_path: None,
                },
            ],
            extensions: Default::default(),
        };

        let merged_ws = merge_workspace_index(&local_ws, None, &remote_ws);
        assert_eq!(merged_ws.books.len(), 3);
        assert_eq!(
            merged_ws.books.iter().find(|b| b.id == "b1").unwrap().title,
            "新名"
        );

        let local_stats = DailyStatsLog {
            schema_version: SCHEMA_VERSION,
            entries: vec![DailyStatsEntry {
                date: "2026-12-20".into(),
                net_words: 1200,
                total_words: 5000,
                active_seconds: 1800,
            }],
            extensions: Default::default(),
        };
        let remote_stats = DailyStatsLog {
            schema_version: SCHEMA_VERSION,
            entries: vec![
                DailyStatsEntry {
                    date: "2026-12-20".into(),
                    net_words: 1500,
                    total_words: 4800,
                    active_seconds: 2100,
                },
                DailyStatsEntry {
                    date: "2026-12-21".into(),
                    net_words: 800,
                    total_words: 5800,
                    active_seconds: 900,
                },
            ],
            extensions: Default::default(),
        };

        let merged_stats = merge_daily_stats(&local_stats, &remote_stats);
        assert_eq!(merged_stats.entries.len(), 2);
        let d20 = merged_stats
            .entries
            .iter()
            .find(|e| e.date == "2026-12-20")
            .unwrap();
        assert_eq!(d20.net_words, 1500);
        assert_eq!(d20.total_words, 5000);
        assert_eq!(d20.active_seconds, 2100);
    }
}
