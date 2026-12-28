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
    raw_text: String,
    pattern: Option<String>,
) -> PaperkiteResult<Vec<ImportChapterPreview>> {
    log_cmd_result(TextImporter.preview_split(&raw_text, pattern.as_deref()))
}

#[tauri::command]
pub fn execute_import_txt(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volume_id: Option<String>,
    raw_text: String,
    pattern: Option<String>,
    fallback_title: Option<String>,
) -> PaperkiteResult<Vec<ChapterMeta>> {
    log_cmd_result(transfer::execute_import_txt(
        &store,
        &book_id,
        volume_id,
        &raw_text,
        pattern.as_deref(),
        fallback_title,
    ))
}

#[tauri::command]
pub fn export_book(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    scope: ExportScope,
    format: ExportFormat,
    options: Option<ExportOptions>,
) -> PaperkiteResult<ExportOutput> {
    log_cmd_result(transfer::export_with_format(
        &store,
        &book_id,
        &scope,
        format,
        &options.unwrap_or_default(),
    ))
}

#[tauri::command]
pub async fn export_and_save(
    app: AppHandle,
    store: State<'_, WorkspaceStore>,
    book_id: String,
    scope: ExportScope,
    format: ExportFormat,
    options: Option<ExportOptions>,
) -> PaperkiteResult<ExportSaveResult> {
    let store_owned = store.inner().clone();
    let opts = options.unwrap_or_default();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let artifact =
            transfer::build_export_artifact(&store_owned, &book_id, &scope, format, &opts)?;
        #[cfg(not(target_os = "android"))]
        {
            save_export_artifact_desktop(&app, &store_owned, artifact)
        }
        #[cfg(target_os = "android")]
        {
            let _ = app;
            save_export_artifact_android(artifact)
        }
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("导出任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

const MAX_BUNDLE_BASE64_BYTES: usize = 180 * 1024 * 1024;

#[tauri::command]
pub async fn preview_import_book_bundle(
    zip_base64: String,
) -> PaperkiteResult<ImportBookBundlePreview> {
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
    zip_base64: String,
    options: Option<ImportBookBundleOptions>,
) -> PaperkiteResult<BookMeta> {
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
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportEntityPreview>> {
    log_cmd_result(transfer::preview_import_entities(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
    ))
}

#[tauri::command]
pub fn execute_import_entities(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    log_cmd_result(transfer::execute_import_entities(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
        strategy.unwrap_or_default(),
    ))
}

#[tauri::command]
pub fn preview_import_outlines(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportOutlinePreview>> {
    log_cmd_result(transfer::preview_import_outlines(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
    ))
}

#[tauri::command]
pub fn execute_import_outlines(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    log_cmd_result(transfer::execute_import_outlines(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
        strategy.unwrap_or_default(),
    ))
}

#[tauri::command]
pub fn preview_import_notes(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportNotePreview>> {
    log_cmd_result(transfer::preview_import_notes(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
    ))
}

#[tauri::command]
pub fn execute_import_notes(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    log_cmd_result(transfer::execute_import_notes(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
        strategy.unwrap_or_default(),
    ))
}
