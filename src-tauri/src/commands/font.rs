use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, State};

use crate::commands::log_cmd_result;
use crate::error::{PaperkiteError, PaperkiteResult};
use crate::storage::font::{
    clear_custom_font as storage_clear_custom_font,
    commit_custom_font_candidate as storage_commit_custom_font_candidate,
    discard_custom_font_candidate as storage_discard_custom_font_candidate,
    get_custom_font_info as storage_get_custom_font_info,
    prepare_custom_font_candidate_from_path as storage_prepare_custom_font_candidate_from_path,
    read_custom_font_bytes as storage_read_custom_font_bytes,
    read_pending_custom_font_bytes as storage_read_pending_custom_font_bytes, CustomFontInfo,
    PickCustomFontCandidateResult,
};
use crate::storage::WorkspaceStore;

use super::system::StartupHealth;

static FONT_PICK_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct PickInProgressGuard;

impl PickInProgressGuard {
    fn acquire() -> PaperkiteResult<Self> {
        if FONT_PICK_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(PaperkiteError::InvalidInput(
                "正在导入自定义字体，请等待当前操作完成".into(),
            ));
        }
        Ok(Self)
    }
}

impl Drop for PickInProgressGuard {
    fn drop(&mut self) {
        FONT_PICK_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

#[cfg(target_os = "android")]
struct StagingFileGuard(std::path::PathBuf);

#[cfg(target_os = "android")]
impl Drop for StagingFileGuard {
    fn drop(&mut self) {
        crate::transfer::remove_staging_file(&self.0);
    }
}

#[tauri::command]
pub async fn get_custom_font_info(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<Option<CustomFontInfo>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let fonts_dir = store.fonts_dir();
    let res = tauri::async_runtime::spawn_blocking(move || storage_get_custom_font_info(&fonts_dir))
        .await
        .map_err(|e| PaperkiteError::InvalidInput(format!("读取自定义字体信息异常: {e}")))
        .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn pick_custom_font_candidate(
    app: AppHandle,
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<PickCustomFontCandidateResult> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let _pick_guard = match PickInProgressGuard::acquire() {
        Ok(g) => g,
        Err(err) => return log_cmd_result(Err(err)),
    };

    #[cfg(target_os = "android")]
    let store_owned = store.inner().clone();
    let fonts_dir = store.fonts_dir();

    let res = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(not(target_os = "android"))]
        {
            use tauri_plugin_dialog::DialogExt;

            let Some(file_path) = app
                .dialog()
                .file()
                .add_filter("字体文件 (*.ttf, *.otf, *.woff2)", &["ttf", "otf", "woff2"])
                .blocking_pick_file()
            else {
                return Ok(PickCustomFontCandidateResult {
                    picked: false,
                    cancelled: true,
                    token: None,
                    display_name: None,
                    format: None,
                    size_bytes: None,
                });
            };
            let path = file_path
                .into_path()
                .map_err(|e| PaperkiteError::InvalidInput(format!("无法解析所选字体路径: {e}")))?;
            storage_prepare_custom_font_candidate_from_path(&fonts_dir, &path, None)
        }

        #[cfg(target_os = "android")]
        {
            use std::path::PathBuf;
            use crate::storage::font::MAX_CUSTOM_FONT_BYTES;
            use crate::transfer;

            let _ = app;
            let staging_dir = transfer::staging_dir(&store_owned);
            std::fs::create_dir_all(&staging_dir)?;
            transfer::cleanup_stale_staging_files(&staging_dir);

            let mime_types: Vec<String> = vec![
                "font/ttf".into(),
                "font/otf".into(),
                "font/woff2".into(),
                "font/sfnt".into(),
                "application/font-sfnt".into(),
                "application/x-font-truetype".into(),
                "application/x-truetype-font".into(),
                "application/x-font-ttf".into(),
                "application/x-font-opentype".into(),
                "application/x-opentype".into(),
                "application/font-woff2".into(),
                "application/x-font-woff2".into(),
                "application/octet-stream".into(),
                "binary/octet-stream".into(),
            ];
            let dir_str = staging_dir.to_string_lossy().to_string();
            let picked = tauri_plugin_paperkite_android_transfer::pick_import_file_to_staging(
                &dir_str,
                &mime_types,
                MAX_CUSTOM_FONT_BYTES as u64,
            )
            .map_err(|e| PaperkiteError::InvalidInput(format!("选择字体文件失败: {e}")))?;

            if picked.cancelled || !picked.picked {
                if let Some(ref raw_path) = picked.staging_path {
                    let p = PathBuf::from(raw_path);
                    if transfer::is_controlled_staging_file(&store_owned, &p) {
                        transfer::remove_staging_file(&p);
                    }
                }
                return Ok(PickCustomFontCandidateResult {
                    picked: false,
                    cancelled: true,
                    token: None,
                    display_name: None,
                    format: None,
                    size_bytes: None,
                });
            }

            let Some(raw_path) = picked.staging_path else {
                return Err(PaperkiteError::InvalidInput("未获取到导入字体暂存路径".into()));
            };
            let staged_path = PathBuf::from(&raw_path);
            if !transfer::is_controlled_staging_file(&store_owned, &staged_path) {
                return Err(PaperkiteError::InvalidInput("字体暂存路径不在受控目录内".into()));
            }
            let _cleanup_guard = StagingFileGuard(staged_path.clone());

            storage_prepare_custom_font_candidate_from_path(
                &fonts_dir,
                &staged_path,
                picked.display_name.as_deref(),
            )
        }
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("选择自定义字体任务异常: {e}")))
    .and_then(|inner| inner);

    log_cmd_result(res)
}

#[tauri::command]
pub async fn read_custom_font_bytes(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    token: Option<String>,
) -> PaperkiteResult<tauri::ipc::Response> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let fonts_dir = store.fonts_dir();
    let res = tauri::async_runtime::spawn_blocking(move || match token {
        Some(t) if !t.trim().is_empty() => storage_read_pending_custom_font_bytes(&fonts_dir, &t),
        _ => storage_read_custom_font_bytes(&fonts_dir),
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("读取自定义字体数据异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res).map(tauri::ipc::Response::new)
}

#[tauri::command]
pub async fn commit_custom_font_import(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    token: String,
) -> PaperkiteResult<CustomFontInfo> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let fonts_dir = store.fonts_dir();
    let res = tauri::async_runtime::spawn_blocking(move || {
        storage_commit_custom_font_candidate(&fonts_dir, &token)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("保存自定义字体任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn discard_custom_font_import(token: Option<String>) -> PaperkiteResult<()> {
    let res = tauri::async_runtime::spawn_blocking(move || {
        storage_discard_custom_font_candidate(token.as_deref());
        Ok(())
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("清理待校验字体异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn clear_custom_font(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<()> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let fonts_dir = store.fonts_dir();
    let res = tauri::async_runtime::spawn_blocking(move || storage_clear_custom_font(&fonts_dir))
        .await
        .map_err(|e| PaperkiteError::InvalidInput(format!("移除自定义字体任务异常: {e}")))
        .and_then(|inner| inner);
    log_cmd_result(res)
}
