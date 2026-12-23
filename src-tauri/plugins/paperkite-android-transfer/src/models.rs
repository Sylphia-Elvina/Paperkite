use serde::{Deserialize, Serialize};

#[cfg(mobile)]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileFromPathRequest<'a> {
    pub source_path: &'a str,
    pub suggested_filename: &'a str,
    pub mime_type: &'a str,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileResult {
    pub saved: bool,
    pub cancelled: bool,
    pub display_name: Option<String>,
    pub uri: Option<String>,
}
