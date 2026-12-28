use std::collections::BTreeMap;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{default_schema_version, Extensions};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncFileEntry {
    pub sha256: String,
    pub updated_at: DateTime<Utc>,
    pub size: u64,
    #[serde(default)]
    pub deleted: bool,
    /// Optional content-addressed remote object path (e.g. `blobs/<sha256>`).
    /// When absent, clients fall back to the logical relative path for backward compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub rev: u64,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub files: BTreeMap<String, SyncFileEntry>,
    #[serde(default)]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
}
