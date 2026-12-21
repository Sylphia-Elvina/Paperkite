use serde::{Deserialize, Serialize};

use super::{default_schema_version, Extensions};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DailyStatsEntry {
    /// Local calendar date in YYYY-MM-DD format.
    pub date: String,
    pub net_words: i64,
    pub total_words: usize,
    #[serde(default)]
    pub active_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyStatsLog {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub entries: Vec<DailyStatsEntry>,
    #[serde(default)]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BookStatsSummary {
    pub book_id: String,
    pub title: String,
    pub total_words: usize,
    pub today_net_words: i64,
    pub today_active_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDailyStatsPoint {
    pub date: String,
    pub net_words: i64,
    pub active_seconds: u64,
    pub total_words: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStatsOverview {
    pub today_net_words: i64,
    pub today_active_seconds: u64,
    pub total_words: usize,
    pub books: Vec<BookStatsSummary>,
    pub daily_entries: Vec<WorkspaceDailyStatsPoint>,
}
