use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

pub mod error;
#[cfg(mobile)]
mod mobile;
pub mod models;

pub use error::{Error, Result};
pub use models::{PickImportFileResult, SaveFileResult};

/// Initializes the Paperkite Android SAF file transfer plugin.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("paperkite-android-transfer")
        .setup(|app, api| {
            #[cfg(mobile)]
            mobile::init(app, api)?;
            #[cfg(not(mobile))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

pub fn save_file_from_path(
    source_path: &str,
    suggested_filename: &str,
    mime_type: &str,
) -> Result<SaveFileResult> {
    #[cfg(mobile)]
    {
        mobile::save_file_from_path(source_path, suggested_filename, mime_type)
    }
    #[cfg(not(mobile))]
    {
        let _ = (source_path, suggested_filename, mime_type);
        Err(Error::Message("Android SAF 文件保存仅在移动端可用".into()))
    }
}

pub fn pick_import_file_to_staging(
    staging_dir: &str,
    mime_types: &[String],
    max_bytes: u64,
) -> Result<PickImportFileResult> {
    #[cfg(mobile)]
    {
        mobile::pick_import_file_to_staging(staging_dir, mime_types, max_bytes)
    }
    #[cfg(not(mobile))]
    {
        let _ = (staging_dir, mime_types, max_bytes);
        Err(Error::Message("Android SAF 文件导入仅在移动端可用".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::plugin::Plugin;

    #[test]
    fn save_file_result_serde_round_trip() {
        let original = SaveFileResult {
            saved: true,
            cancelled: false,
            display_name: Some("作品导出.txt".into()),
            uri: Some("content://example/doc/1".into()),
        };
        let json = match serde_json::to_string(&original) {
            Ok(v) => v,
            Err(err) => panic!("serialize SaveFileResult failed: {err}"),
        };
        assert!(json.contains("\"displayName\""));
        let decoded: SaveFileResult = match serde_json::from_str(&json) {
            Ok(v) => v,
            Err(err) => panic!("deserialize SaveFileResult failed: {err}"),
        };
        assert!(decoded.saved);
        assert!(!decoded.cancelled);
        assert_eq!(decoded.display_name.as_deref(), Some("作品导出.txt"));
        assert_eq!(decoded.uri.as_deref(), Some("content://example/doc/1"));
    }

    #[test]
    fn pick_import_file_result_serde_round_trip() {
        let original = PickImportFileResult {
            picked: true,
            cancelled: false,
            staging_path: Some("/data/staging/import_1.tmp".into()),
            display_name: Some("导入稿.txt".into()),
            size_bytes: Some(2048),
        };
        let json = match serde_json::to_string(&original) {
            Ok(v) => v,
            Err(err) => panic!("serialize PickImportFileResult failed: {err}"),
        };
        assert!(json.contains("\"stagingPath\""));
        assert!(json.contains("\"sizeBytes\""));
        let decoded: PickImportFileResult = match serde_json::from_str(&json) {
            Ok(v) => v,
            Err(err) => panic!("deserialize PickImportFileResult failed: {err}"),
        };
        assert!(decoded.picked);
        assert!(!decoded.cancelled);
        assert_eq!(decoded.staging_path.as_deref(), Some("/data/staging/import_1.tmp"));
        assert_eq!(decoded.display_name.as_deref(), Some("导入稿.txt"));
        assert_eq!(decoded.size_bytes, Some(2048));
    }

    #[test]
    fn error_serializes_as_display_message() {
        let msg_err = Error::Message("测试错误".into());
        assert_eq!(msg_err.to_string(), "测试错误");
        assert_eq!(
            serde_json::to_string(&msg_err).ok().as_deref(),
            Some("\"测试错误\"")
        );

        let io_err = Error::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "missing file",
        ));
        assert!(serde_json::to_string(&io_err)
            .ok()
            .is_some_and(|s| s.contains("missing file")));
    }

    #[test]
    fn plugin_init_registers_expected_name() {
        let plugin = init::<tauri::Wry>();
        assert_eq!(plugin.name(), "paperkite-android-transfer");
    }

    #[cfg(not(mobile))]
    #[test]
    fn desktop_transfer_calls_return_error() {
        assert!(save_file_from_path("/tmp/a.txt", "a.txt", "text/plain").is_err());
        assert!(pick_import_file_to_staging("/tmp", &[], 1024).is_err());
    }
}
