use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, ChapterMeta};
use crate::storage::WorkspaceStore;
use crate::transfer::{
    self, ExportFormat, ExportOptions, ExportOutput, ExportSaveResult, ExportScope,
    ImportBatchResult, ImportBookBundleOptions, ImportBookBundlePreview, ImportChapterPreview,
    ImportConflictStrategy, ImportEntityPreview, ImportNotePreview, ImportOutlinePreview, Importer,
    StagedExportArtifact, TextImporter,
};

use super::log_cmd_result;
use super::system::StartupHealth;

const MAX_IMPORT_ZIP_FILE_BYTES: u64 = 180 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickImportFileView {
    pub picked: bool,
    pub cancelled: bool,
    pub path: Option<String>,
    pub display_name: Option<String>,
    pub size_bytes: Option<u64>,
    pub is_staged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportTxtAsNewBookResult {
    pub book: BookMeta,
    pub chapters: Vec<ChapterMeta>,
}

#[cfg(not(target_os = "android"))]
fn save_export_artifact_desktop(
    app: &AppHandle,
    store: &WorkspaceStore,
    artifact: StagedExportArtifact,
) -> PaperkiteResult<ExportSaveResult> {
    use tauri_plugin_dialog::DialogExt;

    let filter_name = match artifact.extension.as_str() {
        "zip" => "Paperkite 书包 (*.zip)",
        "md" => "Markdown 文档 (*.md)",
        _ => "纯文本文档 (*.txt)",
    };

    let mut dialog_builder = app
        .dialog()
        .file()
        .set_file_name(&artifact.suggested_filename)
        .add_filter(filter_name, &[artifact.extension.as_str()]);

    if let Some(last_dir) = transfer::load_last_export_dir(store) {
        dialog_builder = dialog_builder.set_directory(last_dir);
    }

    let Some(file_path) = dialog_builder.blocking_save_file() else {
        transfer::remove_staging_file(&artifact.staging_path);
        return Ok(ExportSaveResult {
            saved: false,
            cancelled: true,
            saved_path: None,
            suggested_filename: artifact.suggested_filename,
            item_count: artifact.item_count,
            word_count: artifact.word_count,
        });
    };

    let dest = file_path.into_path().map_err(|e| {
        transfer::remove_staging_file(&artifact.staging_path);
        PaperkiteError::InvalidInput(format!("无法解析目标保存路径: {e}"))
    })?;

    if let Err(err) = transfer::copy_staged_to_destination(&artifact.staging_path, &dest) {
        transfer::remove_staging_file(&artifact.staging_path);
        return Err(err);
    }

    if let Some(parent) = dest.parent() {
        transfer::save_last_export_dir(store, parent);
    }

    Ok(ExportSaveResult {
        saved: true,
        cancelled: false,
        saved_path: Some(dest.to_string_lossy().to_string()),
        suggested_filename: artifact.suggested_filename,
        item_count: artifact.item_count,
        word_count: artifact.word_count,
    })
}

#[cfg(target_os = "android")]
fn save_export_artifact_android(
    artifact: StagedExportArtifact,
) -> PaperkiteResult<ExportSaveResult> {
    let source_str = artifact.staging_path.to_string_lossy().to_string();
    let res = tauri_plugin_paperkite_android_transfer::save_file_from_path(
        &source_str,
        &artifact.suggested_filename,
        &artifact.mime_type,
    );
    transfer::remove_staging_file(&artifact.staging_path);
    let saved_res = res.map_err(|e| PaperkiteError::InvalidInput(format!("导出保存失败: {e}")))?;
    Ok(ExportSaveResult {
        saved: saved_res.saved,
        cancelled: saved_res.cancelled,
        saved_path: saved_res.display_name.or(saved_res.uri),
        suggested_filename: artifact.suggested_filename,
        item_count: artifact.item_count,
        word_count: artifact.word_count,
    })
}

#[tauri::command]
pub fn preview_import_txt(
    health: State<'_, StartupHealth>,
    raw_text: String,
    pattern: Option<String>,
) -> PaperkiteResult<Vec<ImportChapterPreview>> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| TextImporter.preview_split(&raw_text, pattern.as_deref())),
    )
}

#[tauri::command]
pub fn execute_import_txt(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    volume_id: Option<String>,
    raw_text: String,
    pattern: Option<String>,
    fallback_title: Option<String>,
) -> PaperkiteResult<Vec<ChapterMeta>> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::execute_import_txt(
            &store,
            &book_id,
            volume_id,
            &raw_text,
            pattern.as_deref(),
            fallback_title,
        )
    }))
}

#[tauri::command]
pub fn export_book(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    scope: ExportScope,
    format: ExportFormat,
    options: Option<ExportOptions>,
) -> PaperkiteResult<ExportOutput> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::export_with_format(
            &store,
            &book_id,
            &scope,
            format,
            &options.unwrap_or_default(),
        )
    }))
}

pub(crate) fn save_export_artifact_native(
    app: &AppHandle,
    store: &WorkspaceStore,
    artifact: StagedExportArtifact,
) -> PaperkiteResult<ExportSaveResult> {
    #[cfg(not(target_os = "android"))]
    {
        save_export_artifact_desktop(app, store, artifact)
    }
    #[cfg(target_os = "android")]
    {
        let _ = (app, store);
        save_export_artifact_android(artifact)
    }
}

#[tauri::command]
pub async fn export_and_save(
    app: AppHandle,
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    scope: ExportScope,
    format: ExportFormat,
    options: Option<ExportOptions>,
) -> PaperkiteResult<ExportSaveResult> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let opts = options.unwrap_or_default();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let artifact =
            transfer::build_export_artifact(&store_owned, &book_id, &scope, format, &opts)?;
        save_export_artifact_native(&app, &store_owned, artifact)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("导出任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

const MAX_BUNDLE_BASE64_BYTES: usize = 180 * 1024 * 1024;

fn validate_bundle_import_path(store: &WorkspaceStore, raw_path: &str) -> PaperkiteResult<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(PaperkiteError::InvalidInput("书包文件路径不能为空".into()));
    }
    let path = PathBuf::from(trimmed);
    #[cfg(target_os = "android")]
    {
        if !transfer::is_controlled_staging_file(store, &path) {
            return Err(PaperkiteError::InvalidInput(
                "导入文件不在受控暂存目录内或不可读".into(),
            ));
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = store;
    }
    let meta = std::fs::metadata(&path).map_err(|_| {
        PaperkiteError::NotFound("所选书包文件不存在或无法读取".into())
    })?;
    if !meta.is_file() {
        return Err(PaperkiteError::InvalidInput("所选路径不是有效文件".into()));
    }
    if meta.len() > MAX_IMPORT_ZIP_FILE_BYTES {
        return Err(PaperkiteError::InvalidInput(
            "书包压缩文件体积超出安全上限，无法导入".into(),
        ));
    }
    Ok(path)
}

#[tauri::command]
pub async fn pick_import_file(
    app: AppHandle,
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    kind: String,
) -> PaperkiteResult<PickImportFileView> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let is_bundle = kind.trim().eq_ignore_ascii_case("bundle");
        #[cfg(not(target_os = "android"))]
        {
            use tauri_plugin_dialog::DialogExt;

            let mut dialog = app.dialog().file();
            if is_bundle {
                dialog = dialog.add_filter("Paperkite 书包 (*.zip)", &["zip"]);
            } else {
                dialog = dialog.add_filter("文本文档 (*.txt, *.md)", &["txt", "md", "markdown"]);
            }
            if let Some(last_dir) = transfer::load_last_export_dir(&store_owned) {
                dialog = dialog.set_directory(last_dir);
            }
            let Some(file_path) = dialog.blocking_pick_file() else {
                return Ok(PickImportFileView {
                    picked: false,
                    cancelled: true,
                    path: None,
                    display_name: None,
                    size_bytes: None,
                    is_staged: false,
                });
            };
            let path = file_path
                .into_path()
                .map_err(|e| PaperkiteError::InvalidInput(format!("无法解析所选文件路径: {e}")))?;
            let meta = std::fs::metadata(&path)?;
            if !meta.is_file() {
                return Err(PaperkiteError::InvalidInput("所选路径不是有效文件".into()));
            }
            if meta.len() > MAX_IMPORT_ZIP_FILE_BYTES {
                return Err(PaperkiteError::InvalidInput(
                    "所选文件体积超出安全上限，无法导入".into(),
                ));
            }
            let display_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string);
            Ok(PickImportFileView {
                picked: true,
                cancelled: false,
                path: Some(path.to_string_lossy().to_string()),
                display_name,
                size_bytes: Some(meta.len()),
                is_staged: false,
            })
        }
        #[cfg(target_os = "android")]
        {
            let _ = app;
            let dir = transfer::staging_dir(&store_owned);
            std::fs::create_dir_all(&dir)?;
            transfer::cleanup_stale_staging_files(&dir);
            let mime_types: Vec<String> = if is_bundle {
                vec![
                    "application/zip".into(),
                    "application/x-zip-compressed".into(),
                    "application/octet-stream".into(),
                ]
            } else {
                vec!["text/plain".into(), "text/markdown".into()]
            };
            let dir_str = dir.to_string_lossy().to_string();
            let picked = tauri_plugin_paperkite_android_transfer::pick_import_file_to_staging(
                &dir_str,
                &mime_types,
                MAX_IMPORT_ZIP_FILE_BYTES,
            )
            .map_err(|e| PaperkiteError::InvalidInput(format!("选择导入文件失败: {e}")))?;
            Ok(PickImportFileView {
                picked: picked.picked,
                cancelled: picked.cancelled,
                path: picked.staging_path,
                display_name: picked.display_name,
                size_bytes: picked.size_bytes,
                is_staged: true,
            })
        }
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("选择导入文件任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn preview_import_book_bundle_path(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    path: String,
) -> PaperkiteResult<ImportBookBundlePreview> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_bundle_import_path(&store_owned, &path)?;
        transfer::preview_import_book_bundle_from_path(&validated)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("解析书包任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn execute_import_book_bundle_path(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    path: String,
    options: Option<ImportBookBundleOptions>,
) -> PaperkiteResult<BookMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let opts = options.unwrap_or_default();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_bundle_import_path(&store_owned, &path)?;
        let result = transfer::execute_import_book_bundle_from_path(&store_owned, &validated, &opts);
        if transfer::is_controlled_staging_file(&store_owned, &validated) {
            transfer::remove_staging_file(&validated);
        }
        result
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("导入书包任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn discard_staged_import_file(
    store: State<'_, WorkspaceStore>,
    path: String,
) -> PaperkiteResult<()> {
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(path.trim());
        if transfer::is_controlled_staging_file(&store_owned, &p) {
            transfer::remove_staging_file(&p);
        }
        Ok(())
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("清理导入暂存文件异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn import_txt_as_new_book(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    title: String,
    author: String,
    summary: String,
    raw_text: String,
    pattern: Option<String>,
    fallback_title: Option<String>,
) -> PaperkiteResult<ImportTxtAsNewBookResult> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let (book, chapters) = transfer::import_txt_as_new_book(
            &store_owned,
            title,
            author,
            summary,
            &raw_text,
            pattern.as_deref(),
            fallback_title,
        )?;
        Ok(ImportTxtAsNewBookResult { book, chapters })
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("文本导入建书任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn preview_import_book_bundle(
    health: State<'_, StartupHealth>,
    zip_base64: String,
) -> PaperkiteResult<ImportBookBundlePreview> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let res = tauri::async_runtime::spawn_blocking(move || {
        let trimmed = zip_base64.trim();
        if trimmed.len() > MAX_BUNDLE_BASE64_BYTES {
            return Err(PaperkiteError::InvalidInput(
                "书包压缩文件体积超出安全上限，无法导入".into(),
            ));
        }
        let bytes = crate::storage::base64_decode(trimmed)?;
        transfer::preview_import_book_bundle(&bytes)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("解析书包任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn execute_import_book_bundle(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    zip_base64: String,
    options: Option<ImportBookBundleOptions>,
) -> PaperkiteResult<BookMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let opts = options.unwrap_or_default();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let trimmed = zip_base64.trim();
        if trimmed.len() > MAX_BUNDLE_BASE64_BYTES {
            return Err(PaperkiteError::InvalidInput(
                "书包压缩文件体积超出安全上限，无法导入".into(),
            ));
        }
        let bytes = crate::storage::base64_decode(trimmed)?;
        transfer::execute_import_book_bundle(&store_owned, &bytes, &opts)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("导入书包任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub fn preview_import_entities(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportEntityPreview>> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::preview_import_entities(&store, &book_id, &raw_text, filename.as_deref())
    }))
}

#[tauri::command]
pub fn execute_import_entities(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::execute_import_entities(
            &store,
            &book_id,
            &raw_text,
            filename.as_deref(),
            strategy.unwrap_or_default(),
        )
    }))
}

#[tauri::command]
pub fn preview_import_outlines(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportOutlinePreview>> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::preview_import_outlines(&store, &book_id, &raw_text, filename.as_deref())
    }))
}

#[tauri::command]
pub fn execute_import_outlines(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::execute_import_outlines(
            &store,
            &book_id,
            &raw_text,
            filename.as_deref(),
            strategy.unwrap_or_default(),
        )
    }))
}

#[tauri::command]
pub fn preview_import_notes(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportNotePreview>> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::preview_import_notes(&store, &book_id, &raw_text, filename.as_deref())
    }))
}

#[tauri::command]
pub fn execute_import_notes(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        transfer::execute_import_notes(
            &store,
            &book_id,
            &raw_text,
            filename.as_deref(),
            strategy.unwrap_or_default(),
        )
    }))
}
