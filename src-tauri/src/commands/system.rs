use std::sync::{Arc, Mutex};

use reqwest::Url;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::logging::{AppLogger, LogInfo};
use crate::models::workspace::WorkspaceIndex;
use crate::models::{AppInfo, SCHEMA_VERSION};
use crate::storage::WorkspaceStore;
use crate::sync::SyncManager;

use super::{log_cmd_result, open_directory};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupStatus {
    pub ok: bool,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub can_rebuild_index: bool,
    pub workspace_path: String,
}

impl StartupStatus {
    pub fn healthy(workspace_path: String) -> Self {
        Self {
            ok: true,
            error_code: None,
            error_message: None,
            can_rebuild_index: false,
            workspace_path,
        }
    }

    pub fn degraded(
        error_code: String,
        error_message: String,
        can_rebuild_index: bool,
        workspace_path: String,
    ) -> Self {
        Self {
            ok: false,
            error_code: Some(error_code),
            error_message: Some(error_message),
            can_rebuild_index,
            workspace_path,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StartupHealth {
    inner: Arc<Mutex<StartupStatus>>,
}

impl StartupHealth {
    pub fn new(status: StartupStatus) -> Self {
        Self {
            inner: Arc::new(Mutex::new(status)),
        }
    }

    pub fn snapshot(&self) -> StartupStatus {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn mark_healthy(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.ok = true;
        guard.error_code = None;
        guard.error_message = None;
        guard.can_rebuild_index = false;
    }

    pub fn ensure_healthy(&self) -> PaperkiteResult<()> {
        let status = self.snapshot();
        if status.ok {
            return Ok(());
        }
        let detail = status
            .error_message
            .unwrap_or_else(|| "工作区初始化异常，请先完成恢复或重建索引".to_string());
        Err(PaperkiteError::StartupDegraded(format!(
            "工作区当前处于降级保护模式，已阻止读写操作：{detail}"
        )))
    }
}

pub(crate) fn validate_external_https_url(raw: &str) -> PaperkiteResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err(PaperkiteError::InvalidInput("外部链接格式无效".into()));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| PaperkiteError::InvalidInput("外部链接 URL 解析失败".into()))?;
    if parsed.scheme() != "https" {
        return Err(PaperkiteError::InvalidInput(
            "仅允许打开安全的 HTTPS 外部链接".into(),
        ));
    }
    if parsed.host_str().map(|h| h.is_empty()).unwrap_or(true) {
        return Err(PaperkiteError::InvalidInput("外部链接缺少有效主机名".into()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(PaperkiteError::InvalidInput(
            "外部链接不允许包含内嵌认证信息".into(),
        ));
    }
    Ok(parsed.into())
}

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
pub fn get_startup_status(health: State<'_, StartupHealth>) -> StartupStatus {
    health.snapshot()
}

#[tauri::command]
pub fn rebuild_workspace_index(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<WorkspaceIndex> {
    let res = store.rebuild_workspace_index_from_books().inspect(|_| {
        health.mark_healthy();
        let _ = store.purge_expired_trash();
    });
    log_cmd_result(res)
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
    sync: State<'_, SyncManager>,
    download_url: String,
    asset_name: Option<String>,
) -> PaperkiteResult<()> {
    let sync_arc = sync.inner().clone();
    let res = async {
        #[cfg(target_os = "windows")]
        {
            let app_for_download = app.clone();
            let sync_for_wait = sync_arc.clone();
            tauri::async_runtime::spawn_blocking(move || {
                sync_for_wait.wait_until_idle(std::time::Duration::from_secs(5));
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
                sync_arc.wait_until_idle(std::time::Duration::from_secs(5));
                std::thread::sleep(std::time::Duration::from_millis(350));
                app_for_exit.exit(0);
            });
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (app, sync_arc, download_url, asset_name);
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
        let validated = validate_external_https_url(&url)?;
        app.opener()
            .open_url(validated, None::<&str>)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_health_blocks_when_degraded_and_recovers_after_mark_healthy() {
        let degraded = StartupHealth::new(StartupStatus::degraded(
            "SERDE_ERROR".into(),
            "workspace.json 损坏".into(),
            true,
            "/tmp/ws".into(),
        ));
        let err = degraded.ensure_healthy().unwrap_err();
        assert_eq!(err.code(), "STARTUP_DEGRADED");
        assert!(err.to_string().contains("降级保护模式"));

        degraded.mark_healthy();
        assert!(degraded.ensure_healthy().is_ok());
        assert!(degraded.snapshot().ok);
    }
}
