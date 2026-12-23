use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::logging::{AppLogger, LogInfo};
use crate::models::{AppInfo, SCHEMA_VERSION};
use crate::storage::WorkspaceStore;

use super::{log_cmd_result, open_directory};

#[tauri::command]
pub fn get_app_info(store: State<'_, WorkspaceStore>) -> AppInfo {
    AppInfo {
        name: "Paperkite".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        schema_version: SCHEMA_VERSION,
        rust_backend_ready: true,
        workspace_path: store.root().display().to_string(),
    }
}

#[tauri::command]
pub async fn check_app_update() -> PaperkiteResult<crate::update::UpdateCheckResult> {
    let res = tauri::async_runtime::spawn_blocking(crate::update::check_for_updates)
        .await
        .map_err(|e| PaperkiteError::Network(format!("检查更新任务异常中断：{e}")))
        .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    download_url: String,
    asset_name: Option<String>,
) -> PaperkiteResult<()> {
    let res = async {
        #[cfg(target_os = "windows")]
        {
            let app_for_download = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                crate::update::download_and_launch_windows_update(
                    &app_for_download,
                    &download_url,
                    asset_name.as_deref(),
                )
            })
            .await
            .map_err(|e| PaperkiteError::Network(format!("下载更新任务异常中断：{e}")))??;

            let app_for_exit = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(350));
                app_for_exit.exit(0);
            });
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (app, download_url, asset_name);
            Err(PaperkiteError::InvalidInput(
                "当前平台暂不支持应用内自动覆盖安装，请使用浏览器下载对应安装包。".into(),
            ))
        }
    }
    .await;
    log_cmd_result(res)
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> PaperkiteResult<()> {
    use tauri_plugin_opener::OpenerExt;

    let res = (|| {
        let trimmed = url.trim();
        if !trimmed.starts_with("https://") {
            return Err(PaperkiteError::InvalidInput(
                "仅允许打开安全的 HTTPS 外部链接".into(),
            ));
        }
        app.opener()
            .open_url(trimmed, None::<&str>)
            .map_err(|err| {
                PaperkiteError::Io(std::io::Error::other(format!("无法打开外部链接: {err}")))
            })
    })();
    log_cmd_result(res)
}

#[tauri::command]
pub fn write_client_log(
    logger: State<'_, Arc<AppLogger>>,
    level: String,
    source: String,
    message: String,
    detail: Option<String>,
) {
    logger.log_entry(&level, &source, &message, detail.as_deref());
}

#[tauri::command]
pub fn get_log_info(logger: State<'_, Arc<AppLogger>>) -> LogInfo {
    logger.info()
}

#[tauri::command]
pub fn clear_logs(logger: State<'_, Arc<AppLogger>>) -> PaperkiteResult<LogInfo> {
    let res = logger.clear().map(|()| logger.info());
    log_cmd_result(res)
}

#[tauri::command]
pub fn open_logs_folder(logger: State<'_, Arc<AppLogger>>) -> PaperkiteResult<()> {
    let res = (|| {
        let dir = logger.dir();
        std::fs::create_dir_all(dir)?;
        open_directory(dir)
    })();
    log_cmd_result(res)
}
