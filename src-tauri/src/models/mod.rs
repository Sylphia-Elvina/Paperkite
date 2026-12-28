pub mod book;
pub mod entity;
pub mod note;
pub mod stats;
pub mod sync;
pub mod workspace;

use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SCHEMA_VERSION: u32 = 1;

pub type Extensions = BTreeMap<String, Value>;

pub fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub platform: String,
    pub schema_version: u32,
    pub rust_backend_ready: bool,
    #[serde(default)]
    pub workspace_path: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use book::{BookMeta, BookOutlineMeta, ChapterFormat, ChapterMeta, VolumeMeta};
    use chrono::Utc;
    use entity::{EntityCard, SummaryField};
    use note::{NoteItem, NoteScope};
    use serde_json::json;
    use stats::{DailyStatsEntry, DailyStatsLog};
    use sync::{SyncFileEntry, SyncManifest};
    use workspace::{BookStatus, BookSummary, WorkspaceIndex};

    #[test]
    fn schema_models_roundtrip_with_extensions() {
        let now = Utc::now();

        let mut ext = Extensions::new();
        ext.insert("customFlag".into(), json!(true));

        let ws = WorkspaceIndex {
            schema_version: SCHEMA_VERSION,
            books: vec![BookSummary {
                id: "bk_01".into(),
                title: "测试作品".into(),
                status: BookStatus::Ongoing,
                updated_at: now,
                order: 0,
                total_words: 1420,
                cover_path: None,
            }],
            extensions: ext.clone(),
        };
        let ws_roundtrip: WorkspaceIndex =
            serde_json::from_str(&serde_json::to_string(&ws).unwrap()).unwrap();
        assert_eq!(ws_roundtrip.schema_version, SCHEMA_VERSION);
        assert_eq!(ws_roundtrip.extensions.get("customFlag"), Some(&json!(true)));

        let book = BookMeta {
            schema_version: SCHEMA_VERSION,
            id: "bk_01".into(),
            title: "测试作品".into(),
            author: String::new(),
            summary: "全书简介".into(),
            status: BookStatus::Ongoing,
            created_at: now,
            updated_at: now,
            volumes: vec![VolumeMeta {
                id: "vol_01".into(),
                title: "第一卷".into(),
                order: 0,
                collapsed: false,
            }],
            chapters: vec![ChapterMeta {
                id: "ch_01".into(),
                volume_id: None,
                title: "楔子".into(),
                order: 0,
                format: ChapterFormat::Plain,
                word_count: 1420,
                updated_at: now,
                has_conflict: false,
            }],
            book_outlines: vec![BookOutlineMeta {
                id: "bo_01".into(),
                title: "主线总纲".into(),
                order: 0,
                updated_at: now,
            }],
            entity_tag_order: vec!["主角".into()],
            note_tag_order: vec!["伏笔".into()],
            extensions: ext.clone(),
        };
        let book_json = serde_json::to_string(&book).unwrap();
        let book_roundtrip: BookMeta = serde_json::from_str(&book_json).unwrap();
        assert_eq!(book_roundtrip.chapters[0].volume_id, None);
        assert_eq!(book_roundtrip.chapters[0].format, ChapterFormat::Plain);

        let entity = EntityCard {
            schema_version: SCHEMA_VERSION,
            id: "ent_01".into(),
            name: "角色甲".into(),
            icon: "user".into(),
            aliases: vec!["甲别名".into()],
            highlight_enabled: true,
            color_token: "indigo".into(),
            summary_fields: vec![SummaryField {
                label: "属性一".into(),
                value: "属性内容".into(),
            }],
            detail_markdown: "背景设定".into(),
            tags: vec!["标签一".into()],
            order: Some(0),
            created_at: now,
            updated_at: now,
            extensions: ext.clone(),
        };
        let entity_roundtrip: EntityCard =
            serde_json::from_str(&serde_json::to_string(&entity).unwrap()).unwrap();
        assert_eq!(entity_roundtrip.aliases, vec!["甲别名".to_string()]);

        let note = NoteItem {
            schema_version: SCHEMA_VERSION,
            id: "nt_01".into(),
            scope: NoteScope::Book,
            book_id: Some("bk_01".into()),
            title: "测试笔记".into(),
            tags: vec!["标签一".into()],
            order: Some(0),
            content: "笔记测试正文".into(),
            created_at: now,
            updated_at: now,
            extensions: ext.clone(),
        };
        let note_roundtrip: NoteItem =
            serde_json::from_str(&serde_json::to_string(&note).unwrap()).unwrap();
        assert_eq!(note_roundtrip.scope, NoteScope::Book);

        let stats = DailyStatsLog {
            schema_version: SCHEMA_VERSION,
            entries: vec![DailyStatsEntry {
                date: "2026-12-20".into(),
                net_words: 1850,
                total_words: 14200,
                active_seconds: 1800,
            }],
            extensions: ext.clone(),
        };
        let stats_roundtrip: DailyStatsLog =
            serde_json::from_str(&serde_json::to_string(&stats).unwrap()).unwrap();
        assert_eq!(stats_roundtrip.entries[0].net_words, 1850);

        let mut files = BTreeMap::new();
        files.insert(
            "books/bk_01/chapters/ch_01.txt".into(),
            SyncFileEntry {
                sha256: "abc123".into(),
                updated_at: now,
                size: 2048,
                deleted: false,
                remote_key: None,
            },
        );
        let manifest = SyncManifest {
            schema_version: SCHEMA_VERSION,
            rev: 1,
            updated_at: now,
            files,
            extensions: ext,
        };
        let manifest_roundtrip: SyncManifest =
            serde_json::from_str(&serde_json::to_string(&manifest).unwrap()).unwrap();
        assert_eq!(manifest_roundtrip.rev, 1);
    }
}
