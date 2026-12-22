use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{default_schema_version, Extensions};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SummaryField {
    pub label: String,
    pub value: String,
}

fn default_true() -> bool {
    true
}

fn default_entity_icon() -> String {
    "sparkles".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityCard {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default = "default_entity_icon")]
    pub icon: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default = "default_true")]
    pub highlight_enabled: bool,
    #[serde(default)]
    pub color_token: String,
    #[serde(default)]
    pub summary_fields: Vec<SummaryField>,
    #[serde(default)]
    pub detail_markdown: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub extensions: Extensions,
}
