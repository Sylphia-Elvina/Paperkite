use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::workspace::BookStatus;
use super::{default_schema_version, Extensions};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ChapterFormat {
    #[default]
    Plain,
    Markdown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum OutlineScope {
    Book { outline_id: String },
    Volume { volume_id: String },
    Chapter { chapter_id: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BookOutlineMeta {
    pub id: String,
    pub title: String,
    pub order: i32,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeMeta {
    pub id: String,
    pub title: String,
    pub order: i32,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterMeta {
    pub id: String,
    pub volume_id: Option<String>,
    pub title: String,
    pub order: i32,
    #[serde(default)]
    pub format: ChapterFormat,
    #[serde(default)]
    pub word_count: usize,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub has_conflict: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookMeta {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub status: BookStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub volumes: Vec<VolumeMeta>,
    #[serde(default)]
    pub chapters: Vec<ChapterMeta>,
    #[serde(default)]
    pub book_outlines: Vec<BookOutlineMeta>,
    #[serde(default)]
    pub entity_tag_order: Vec<String>,
    #[serde(default)]
    pub note_tag_order: Vec<String>,
    #[serde(default)]
    pub extensions: Extensions,
}
