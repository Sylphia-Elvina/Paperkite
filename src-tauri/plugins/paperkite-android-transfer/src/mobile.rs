use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use tauri::{
    plugin::{PluginApi, PluginHandle},
    AppHandle, Runtime,
};

use crate::error::{Error, Result};
use crate::models::{
    PickImportFileResult, PickImportFileToStagingRequest, SaveFileFromPathRequest, SaveFileResult,
};

const ANDROID_PLUGIN_PACKAGE: &str = "io.paperkite.transfer";
const ANDROID_PLUGIN_CLASS: &str = "PaperkiteAndroidTransferPlugin";

trait TransferBridge: Send + Sync {
    fn save_file_from_path(
        &self,
        source_path: &str,
        suggested_filename: &str,
        mime_type: &str,
    ) -> Result<SaveFileResult>;

    fn pick_import_file_to_staging(
        &self,
        staging_dir: &str,
        mime_types: &[String],
        max_bytes: u64,
    ) -> Result<PickImportFileResult>;
}

struct AndroidTransferBridge<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> TransferBridge for AndroidTransferBridge<R> {
    fn save_file_from_path(
        &self,
        source_path: &str,
        suggested_filename: &str,
        mime_type: &str,
    ) -> Result<SaveFileResult> {
        let result: SaveFileResult = self.0.run_mobile_plugin(
            "saveFileFromPath",
            SaveFileFromPathRequest {
                source_path,
                suggested_filename,
                mime_type,
            },
        )?;
        Ok(result)
    }

    fn pick_import_file_to_staging(
        &self,
        staging_dir: &str,
        mime_types: &[String],
        max_bytes: u64,
    ) -> Result<PickImportFileResult> {
        let result: PickImportFileResult = self.0.run_mobile_plugin(
            "pickImportFileToStaging",
            PickImportFileToStagingRequest {
                staging_dir,
                mime_types,
                max_bytes,
            },
        )?;
        Ok(result)
    }
}

static GLOBAL_BRIDGE: OnceLock<Box<dyn TransferBridge>> = OnceLock::new();

pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    api: PluginApi<R, C>,
) -> Result<()> {
    #[cfg(target_os = "android")]
    {
        let handle = api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, ANDROID_PLUGIN_CLASS)?;
        let _ = GLOBAL_BRIDGE.set(Box::new(AndroidTransferBridge(handle)));
    }
    #[cfg(not(target_os = "android"))]
    let _ = api;
    Ok(())
}

fn bridge() -> Result<&'static dyn TransferBridge> {
    GLOBAL_BRIDGE
        .get()
        .map(|b| b.as_ref())
        .ok_or_else(|| Error::Message("Android 文件导出保存插件尚未完成初始化".into()))
}

pub fn save_file_from_path(
    source_path: &str,
    suggested_filename: &str,
    mime_type: &str,
) -> Result<SaveFileResult> {
    bridge()?.save_file_from_path(source_path, suggested_filename, mime_type)
}

pub fn pick_import_file_to_staging(
    staging_dir: &str,
    mime_types: &[String],
    max_bytes: u64,
) -> Result<PickImportFileResult> {
    bridge()?.pick_import_file_to_staging(staging_dir, mime_types, max_bytes)
}
