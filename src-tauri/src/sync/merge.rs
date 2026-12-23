use std::collections::{BTreeMap, BTreeSet, HashMap};
use chrono::Utc;

use crate::models::book::{BookMeta, BookOutlineMeta, ChapterMeta, VolumeMeta};
use crate::models::stats::{DailyStatsEntry, DailyStatsLog};
use crate::models::workspace::{BookSummary, WorkspaceIndex};
use crate::models::SCHEMA_VERSION;

/// Three-way structural merge for `books/<bookId>/book.json`.
/// Preserves newly added volumes/chapters from both devices and avoids silent catalog loss.
pub fn merge_book_meta(
    local: &BookMeta,
    base: Option<&BookMeta>,
    remote: &BookMeta,
) -> BookMeta {
    let remote_newer = remote.updated_at > local.updated_at;
    let mut merged = if remote_newer {
        remote.clone()
    } else {
        local.clone()
    };
    merged.created_at = local.created_at.min(remote.created_at);
    merged.updated_at = local.updated_at.max(remote.updated_at).max(Utc::now());

    // Merge volumes by ID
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
            (Some(lv), Some(rv), Some(bv)) => {
                if lv == bv && rv != bv {
                    volumes.push(rv.clone());
                } else if rv == bv && lv != bv {
                    volumes.push(lv.clone());
                } else if remote_newer {
                    volumes.push(rv.clone());
                } else {
                    volumes.push(lv.clone());
                }
            }
            (Some(lv), Some(rv), None) => {
                volumes.push(if remote_newer { rv.clone() } else { lv.clone() });
            }
            (Some(lv), None, Some(bv)) => {
                // Deleted on remote; keep only if modified locally.
                if lv != bv {
                    volumes.push(lv.clone());
                }
            }
            (None, Some(rv), Some(bv)) => {
                // Deleted locally; keep only if modified remotely.
                if rv != bv {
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

    // Merge chapters by ID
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
            (Some(lc), Some(rc), _) => {
                let mut chosen = if rc.updated_at > lc.updated_at {
                    rc.clone()
                } else {
                    lc.clone()
                };
                chosen.has_conflict = lc.has_conflict || rc.has_conflict;
                Some(chosen)
            }
            (Some(lc), None, Some(bc)) => {
                if lc.updated_at > bc.updated_at || lc.title != bc.title {
                    Some(lc.clone())
                } else {
                    None
                }
            }
            (None, Some(rc), Some(bc)) => {
                if rc.updated_at > bc.updated_at || rc.title != bc.title {
                    Some(rc.clone())
                } else {
                    None
                }
            }
            (Some(lc), None, None) => Some(lc.clone()),
            (None, Some(rc), None) => Some(rc.clone()),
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

    // Merge multi-book outlines by ID
    let mut bo_map: BTreeMap<String, BookOutlineMeta> = BTreeMap::new();
    for bo in &local.book_outlines {
        bo_map.insert(bo.id.clone(), bo.clone());
    }
    for rbo in &remote.book_outlines {
        bo_map
            .entry(rbo.id.clone())
            .and_modify(|lbo| {
                if rbo.updated_at > lbo.updated_at {
                    *lbo = rbo.clone();
                }
            })
            .or_insert_with(|| rbo.clone());
    }
    let mut book_outlines: Vec<BookOutlineMeta> = bo_map.into_values().collect();
    book_outlines.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    for (idx, bo) in book_outlines.iter_mut().enumerate() {
        bo.order = idx as i32;
    }
    merged.book_outlines = book_outlines;
    merged.entity_tag_order = if remote_newer {
        remote.entity_tag_order.clone()
    } else {
        local.entity_tag_order.clone()
    };
    merged.note_tag_order = if remote_newer {
        remote.note_tag_order.clone()
    } else {
        local.note_tag_order.clone()
    };
    merged
}

pub fn merge_workspace_index(local: &WorkspaceIndex, remote: &WorkspaceIndex) -> WorkspaceIndex {
    let mut map: BTreeMap<String, BookSummary> = BTreeMap::new();
    for b in &local.books {
        map.insert(b.id.clone(), b.clone());
    }
    for rb in &remote.books {
        map.entry(rb.id.clone())
            .and_modify(|lb| {
                if rb.updated_at > lb.updated_at {
                    *lb = rb.clone();
                }
            })
            .or_insert_with(|| rb.clone());
    }
    let mut books: Vec<BookSummary> = map.into_values().collect();
    books.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| b.updated_at.cmp(&a.updated_at)));
    WorkspaceIndex {
        schema_version: SCHEMA_VERSION,
        books,
        extensions: local.extensions.clone(),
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
        extensions: local.extensions.clone(),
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

        // c1 takes newer title from remote while preserving local conflict flag.
        assert_eq!(ch_by_id["c1"].title, "第一章 远端");
        assert!(ch_by_id["c1"].has_conflict);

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

        let merged_ws = merge_workspace_index(&local_ws, &remote_ws);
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
