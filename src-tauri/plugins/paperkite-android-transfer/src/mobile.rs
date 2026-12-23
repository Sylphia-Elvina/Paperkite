use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use tauri::{
    plugin::{PluginApi, PluginHandle},
    AppHandle, Runtime,
};

use crate::error::{Error, Result};
use crate::models::{SaveFileFromPathRequest, SaveFileResult};

const ANDROID_PLUGIN_PACKAGE: &str = "io.paperkite.transfer";
const ANDROID_PLUGIN_CLASS: &str = "PaperkiteAndroidTransferPlugin";

trait TransferBridge: Send + Sync {
    fn save_file_from_path(
        &self,
        source_path: &str,
        suggested_filename: &str,
        mime_type: &str,
    ) -> Result<SaveFileResult>;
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
