use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

pub mod error;
#[cfg(mobile)]
mod mobile;
pub mod models;

pub use error::{Error, Result};
pub use models::SaveFileResult;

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
