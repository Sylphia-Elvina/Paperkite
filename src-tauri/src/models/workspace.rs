use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{default_schema_version, Extensions};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum BookStatus {
    #[default]
    Ongoing,
    Completed,
    Paused,
    Archived,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BookSummary {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub status: BookStatus,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub total_words: usize,
    #[serde(default)]
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceIndex {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub books: Vec<BookSummary>,
    #[serde(default)]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorProfile {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub bio: String,
    #[serde(default)]
    pub avatar_path: Option<String>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorProfileView {
    pub nickname: String,
    pub bio: String,
    pub avatar_path: Option<String>,
    pub avatar_data_url: Option<String>,
    pub updated_at: DateTime<Utc>,
}
