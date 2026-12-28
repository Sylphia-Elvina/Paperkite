use serde::{Deserialize, Serialize};

#[cfg(mobile)]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileFromPathRequest<'a> {
    pub source_path: &'a str,
    pub suggested_filename: &'a str,
    pub mime_type: &'a str,
}

#[cfg(mobile)]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickImportFileToStagingRequest<'a> {
    pub staging_dir: &'a str,
    pub mime_types: &'a [String],
    pub max_bytes: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileResult {
    pub saved: bool,
    pub cancelled: bool,
    pub display_name: Option<String>,
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickImportFileResult {
    pub picked: bool,
    pub cancelled: bool,
    pub staging_path: Option<String>,
    pub display_name: Option<String>,
    pub size_bytes: Option<u64>,
}
