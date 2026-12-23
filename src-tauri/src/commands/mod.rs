use std::sync::Arc;
use tauri::{AppHandle, State};

use crate::error::PaperkiteResult;
use crate::logging::{AppLogger, LogInfo};
use crate::models::book::{BookMeta, BookOutlineMeta, ChapterMeta, OutlineScope, VolumeMeta};
use crate::models::entity::EntityCard;
use crate::models::note::{NoteItem, NoteScope};
use crate::models::stats::{DailyStatsLog, WorkspaceStatsOverview};
use crate::models::workspace::{AuthorProfileView, BookStatus, BookSummary, WorkspaceIndex};
use crate::models::{AppInfo, Extensions, SCHEMA_VERSION};
use crate::search::{self, ReplaceReport, SearchMatch, SearchScope, WorkspaceSearchMatch};
use crate::storage::catalog::{
    ChapterContent, ChapterOrderItem, SaveChapterResult, VolumeOrderItem,
};
use crate::storage::entity::{EntityAppearance, SaveEntityInput};
use crate::storage::note::SaveNoteInput;
use crate::storage::outline::OutlineDocument;
use crate::storage::snapshot::{SnapshotMeta, SnapshotRecord, SnapshotTarget, SnapshotTargetKind};
use crate::storage::trash::{TrashConfig, TrashItem};
use crate::storage::WorkspaceStore;
use crate::sync::config::{SaveSyncConfigInput, SyncConfigView, TestSyncConnectionInput};
use crate::sync::conflict::ConflictItem;
use crate::sync::engine::SyncReport;
use crate::sync::{SyncConnectionTestResult, SyncManager, SyncStatusSnapshot};
use crate::transfer::{
    self, ExportFormat, ExportOptions, ExportOutput, ExportSaveResult, ExportScope,
    ImportBatchResult, ImportBookBundleOptions, ImportBookBundlePreview, ImportChapterPreview,
    ImportConflictStrategy, ImportEntityPreview, ImportNotePreview, ImportOutlinePreview, Importer,
    TextImporter,
};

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
pub fn get_workspace(store: State<'_, WorkspaceStore>) -> PaperkiteResult<WorkspaceIndex> {
    store.get_workspace()
}

#[tauri::command]
pub fn create_book(
    store: State<'_, WorkspaceStore>,
    title: String,
    author: Option<String>,
    summary: Option<String>,
) -> PaperkiteResult<BookMeta> {
    store.create_book(title, author.unwrap_or_default(), summary.unwrap_or_default())
}

#[tauri::command]
pub fn update_book(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    title: Option<String>,
    author: Option<String>,
    summary: Option<String>,
    status: Option<BookStatus>,
    entity_tag_order: Option<Vec<String>>,
    note_tag_order: Option<Vec<String>>,
    extensions: Option<Extensions>,
) -> PaperkiteResult<BookMeta> {
    store.update_book(
        &book_id,
        title,
        author,
        summary,
        status,
        entity_tag_order,
        note_tag_order,
        extensions,
    )
}

#[tauri::command]
pub fn delete_book(store: State<'_, WorkspaceStore>, book_id: String) -> PaperkiteResult<TrashItem> {
    store.move_book_to_trash(&book_id)
}

#[tauri::command]
pub fn get_book_tree(store: State<'_, WorkspaceStore>, book_id: String) -> PaperkiteResult<BookMeta> {
    store.get_book_tree(&book_id)
}

#[tauri::command]
pub fn create_volume(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    title: String,
) -> PaperkiteResult<VolumeMeta> {
    store.create_volume(&book_id, title)
}

#[tauri::command]
pub fn update_volume(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volume_id: String,
    title: Option<String>,
    collapsed: Option<bool>,
) -> PaperkiteResult<VolumeMeta> {
    store.update_volume(&book_id, &volume_id, title, collapsed)
}

#[tauri::command]
pub fn delete_volume(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volume_id: String,
    delete_chapters: bool,
) -> PaperkiteResult<BookMeta> {
    store.delete_volume(&book_id, &volume_id, delete_chapters)
}

#[tauri::command]
pub fn create_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volume_id: Option<String>,
    title: String,
    initial_content: Option<String>,
) -> PaperkiteResult<ChapterMeta> {
    store.create_chapter(&book_id, volume_id, title, initial_content)
}

#[tauri::command]
pub fn update_chapter_meta(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
    title: Option<String>,
    volume_id: Option<Option<String>>,
) -> PaperkiteResult<ChapterMeta> {
    store.update_chapter_meta(&book_id, &chapter_id, title, volume_id)
}

#[tauri::command]
pub fn reorder_catalog(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volumes: Vec<VolumeOrderItem>,
    chapters: Vec<ChapterOrderItem>,
) -> PaperkiteResult<BookMeta> {
    store.reorder_catalog(&book_id, volumes, chapters)
}

#[tauri::command]
pub fn delete_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
) -> PaperkiteResult<TrashItem> {
    store.move_chapter_to_trash(&book_id, &chapter_id)
}

#[tauri::command]
pub fn read_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
) -> PaperkiteResult<ChapterContent> {
    store.read_chapter(&book_id, &chapter_id)
}

#[tauri::command]
pub fn save_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
    content: String,
    active_seconds_delta: Option<u64>,
) -> PaperkiteResult<SaveChapterResult> {
    store.save_chapter_with_duration(
        &book_id,
        &chapter_id,
        content,
        active_seconds_delta.unwrap_or(0),
    )
}

#[tauri::command]
pub fn get_daily_stats(
    store: State<'_, WorkspaceStore>,
    book_id: String,
) -> PaperkiteResult<DailyStatsLog> {
    store.get_daily_stats(&book_id)
}

#[tauri::command]
pub fn read_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    scope: OutlineScope,
) -> PaperkiteResult<OutlineDocument> {
    store.read_outline(&book_id, scope)
}

#[tauri::command]
pub fn save_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    scope: OutlineScope,
    content: String,
) -> PaperkiteResult<OutlineDocument> {
    store.save_outline(&book_id, scope, content)
}

#[tauri::command]
pub fn create_book_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    title: String,
) -> PaperkiteResult<BookOutlineMeta> {
    store.create_book_outline(&book_id, title)
}

#[tauri::command]
pub fn update_book_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    outline_id: String,
    title: String,
) -> PaperkiteResult<BookOutlineMeta> {
    store.update_book_outline(&book_id, &outline_id, title)
}

#[tauri::command]
pub fn delete_book_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    outline_id: String,
) -> PaperkiteResult<BookMeta> {
    store.delete_book_outline(&book_id, &outline_id)
}

#[tauri::command]
pub fn reorder_book_outlines(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    outline_ids: Vec<String>,
) -> PaperkiteResult<Vec<BookOutlineMeta>> {
    store.reorder_book_outlines(&book_id, &outline_ids)
}

#[tauri::command]
pub fn list_entities(
    store: State<'_, WorkspaceStore>,
    book_id: String,
) -> PaperkiteResult<Vec<EntityCard>> {
    store.list_entities(&book_id)
}

#[tauri::command]
pub fn save_entity(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    input: SaveEntityInput,
) -> PaperkiteResult<EntityCard> {
    store.save_entity(&book_id, input)
}

#[tauri::command]
pub fn reorder_entities(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    ordered_ids: Vec<String>,
) -> PaperkiteResult<Vec<EntityCard>> {
    store.reorder_entities(&book_id, &ordered_ids)
}

#[tauri::command]
pub fn delete_entity(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    entity_id: String,
) -> PaperkiteResult<TrashItem> {
    store.move_entity_to_trash(&book_id, &entity_id)
}

#[tauri::command]
pub fn find_entity_appearances(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    entity_id: String,
) -> PaperkiteResult<Vec<EntityAppearance>> {
    store.find_entity_appearances(&book_id, &entity_id)
}

#[tauri::command]
pub fn list_notes(
    store: State<'_, WorkspaceStore>,
    scope: NoteScope,
    book_id: Option<String>,
) -> PaperkiteResult<Vec<NoteItem>> {
    store.list_notes(scope, book_id.as_deref())
}

#[tauri::command]
pub fn save_note(store: State<'_, WorkspaceStore>, input: SaveNoteInput) -> PaperkiteResult<NoteItem> {
    store.save_note(input)
}

#[tauri::command]
pub fn reorder_notes(
    store: State<'_, WorkspaceStore>,
    scope: NoteScope,
    book_id: Option<String>,
    ordered_ids: Vec<String>,
) -> PaperkiteResult<Vec<NoteItem>> {
    store.reorder_notes(scope, book_id.as_deref(), &ordered_ids)
}

#[tauri::command]
pub fn delete_note(
    store: State<'_, WorkspaceStore>,
    scope: NoteScope,
    book_id: Option<String>,
    note_id: String,
) -> PaperkiteResult<TrashItem> {
    store.move_note_to_trash(&scope, book_id.as_deref(), &note_id)
}

fn resolve_snapshot_target(
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<SnapshotTarget> {
    let kind = target_kind.unwrap_or(SnapshotTargetKind::Chapter);
    let id = target_id
        .filter(|s| !s.trim().is_empty())
        .or_else(|| chapter_id.filter(|s| !s.trim().is_empty()))
        .ok_or_else(|| crate::error::PaperkiteError::InvalidInput("缺少快照目标 ID".into()))?;
    Ok(SnapshotTarget { kind, id })
}

#[tauri::command]
pub fn list_snapshots(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<Vec<SnapshotMeta>> {
    let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
    store.list_snapshots_for_target(&book_id, &target)
}

#[tauri::command]
pub fn read_snapshot(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<SnapshotRecord> {
    let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
    store.read_snapshot_for_target(&book_id, &target, &snapshot_id)
}

#[tauri::command]
pub fn create_manual_snapshot(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<bool> {
    let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
    let content = store.read_snapshot_target_content(&book_id, &target)?;
    store.maybe_create_snapshot_for_target(&book_id, &target, &content, true, "manual")
}

#[tauri::command]
pub fn restore_snapshot(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<String> {
    let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
    store.restore_snapshot_for_target(&book_id, &target, &snapshot_id)
}

#[tauri::command]
pub fn delete_snapshot(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<bool> {
    let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
    store.delete_snapshot_for_target(&book_id, &target, &snapshot_id)
}

#[tauri::command]
pub fn list_trash(store: State<'_, WorkspaceStore>) -> PaperkiteResult<Vec<TrashItem>> {
    store.list_trash()
}

#[tauri::command]
pub fn restore_trash_item(
    store: State<'_, WorkspaceStore>,
    trash_id: String,
) -> PaperkiteResult<TrashItem> {
    store.restore_trash_item(&trash_id)
}

#[tauri::command]
pub fn purge_trash_item(store: State<'_, WorkspaceStore>, trash_id: String) -> PaperkiteResult<()> {
    store.purge_trash_item(&trash_id)
}

#[tauri::command]
pub fn empty_trash(store: State<'_, WorkspaceStore>) -> PaperkiteResult<()> {
    store.empty_trash()
}

#[tauri::command]
pub fn get_trash_config(store: State<'_, WorkspaceStore>) -> PaperkiteResult<TrashConfig> {
    store.get_trash_config()
}

#[tauri::command]
pub fn set_trash_config(
    store: State<'_, WorkspaceStore>,
    auto_purge_days: u32,
) -> PaperkiteResult<TrashConfig> {
    store.set_trash_config(auto_purge_days)
}

#[tauri::command]
pub fn search_book(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    query: String,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<SearchMatch>> {
    search::search_book(&store, &book_id, &query, scope, case_sensitive)
}

#[tauri::command]
pub fn replace_in_book(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    query: String,
    replacement: String,
    scope: SearchScope,
    case_sensitive: bool,
    target_ids: Option<Vec<String>>,
) -> PaperkiteResult<ReplaceReport> {
    search::replace_in_book(
        &store,
        &book_id,
        &query,
        &replacement,
        scope,
        case_sensitive,
        target_ids,
    )
}

#[tauri::command]
pub fn preview_import_txt(
    raw_text: String,
    pattern: Option<String>,
) -> PaperkiteResult<Vec<ImportChapterPreview>> {
    TextImporter.preview_split(&raw_text, pattern.as_deref())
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
    transfer::execute_import_txt(
        &store,
        &book_id,
        volume_id,
        &raw_text,
        pattern.as_deref(),
        fallback_title,
    )
}

#[tauri::command]
pub fn export_book(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    scope: ExportScope,
    format: ExportFormat,
    options: Option<ExportOptions>,
) -> PaperkiteResult<ExportOutput> {
    transfer::export_with_format(
        &store,
        &book_id,
        &scope,
        format,
        &options.unwrap_or_default(),
    )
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
    tauri::async_runtime::spawn_blocking(move || {
        let artifact = transfer::build_export_artifact(&store_owned, &book_id, &scope, format, &opts)?;

        #[cfg(not(target_os = "android"))]
        {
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

            if let Some(last_dir) = transfer::load_last_export_dir(&store_owned) {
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
                crate::error::PaperkiteError::InvalidInput(format!("无法解析目标保存路径: {e}"))
            })?;

            if let Err(err) = transfer::copy_staged_to_destination(&artifact.staging_path, &dest) {
                transfer::remove_staging_file(&artifact.staging_path);
                return Err(err);
            }

            if let Some(parent) = dest.parent() {
                transfer::save_last_export_dir(&store_owned, parent);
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
        {
            let _ = app;
            let source_str = artifact.staging_path.to_string_lossy().to_string();
            let res = tauri_plugin_paperkite_android_transfer::save_file_from_path(
                &source_str,
                &artifact.suggested_filename,
                &artifact.mime_type,
            );
            transfer::remove_staging_file(&artifact.staging_path);
            let saved_res = res.map_err(|e| {
                crate::error::PaperkiteError::InvalidInput(format!("导出保存失败: {e}"))
            })?;
            Ok(ExportSaveResult {
                saved: saved_res.saved,
                cancelled: saved_res.cancelled,
                saved_path: saved_res.display_name.or(saved_res.uri),
                suggested_filename: artifact.suggested_filename,
                item_count: artifact.item_count,
                word_count: artifact.word_count,
            })
        }
    })
    .await
    .map_err(|e| crate::error::PaperkiteError::InvalidInput(format!("导出任务异常: {e}")))?
}

#[tauri::command]
pub fn preview_import_book_bundle(
    zip_base64: String,
) -> PaperkiteResult<ImportBookBundlePreview> {
    let bytes = crate::storage::base64_decode(zip_base64.trim())?;
    transfer::preview_import_book_bundle(&bytes)
}

#[tauri::command]
pub fn execute_import_book_bundle(
    store: State<'_, WorkspaceStore>,
    zip_base64: String,
    options: Option<ImportBookBundleOptions>,
) -> PaperkiteResult<BookMeta> {
    let bytes = crate::storage::base64_decode(zip_base64.trim())?;
    transfer::execute_import_book_bundle(&store, &bytes, &options.unwrap_or_default())
}

#[tauri::command]
pub fn preview_import_entities(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportEntityPreview>> {
    transfer::preview_import_entities(&store, &book_id, &raw_text, filename.as_deref())
}

#[tauri::command]
pub fn execute_import_entities(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    transfer::execute_import_entities(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
        strategy.unwrap_or_default(),
    )
}

#[tauri::command]
pub fn preview_import_outlines(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportOutlinePreview>> {
    transfer::preview_import_outlines(&store, &book_id, &raw_text, filename.as_deref())
}

#[tauri::command]
pub fn execute_import_outlines(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    transfer::execute_import_outlines(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
        strategy.unwrap_or_default(),
    )
}

#[tauri::command]
pub fn preview_import_notes(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
) -> PaperkiteResult<Vec<ImportNotePreview>> {
    transfer::preview_import_notes(&store, &book_id, &raw_text, filename.as_deref())
}

#[tauri::command]
pub fn execute_import_notes(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    raw_text: String,
    filename: Option<String>,
    strategy: Option<ImportConflictStrategy>,
) -> PaperkiteResult<ImportBatchResult> {
    transfer::execute_import_notes(
        &store,
        &book_id,
        &raw_text,
        filename.as_deref(),
        strategy.unwrap_or_default(),
    )
}

#[tauri::command]
pub fn get_sync_config(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
) -> PaperkiteResult<SyncConfigView> {
    sync.get_config(&store)
}

#[tauri::command]
pub fn save_sync_config(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    input: SaveSyncConfigInput,
) -> PaperkiteResult<SyncConfigView> {
    sync.save_config(&store, input)
}

#[tauri::command]
pub async fn test_sync_connection(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    input: Option<TestSyncConnectionInput>,
) -> PaperkiteResult<SyncConnectionTestResult> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    tauri::async_runtime::spawn_blocking(move || sync_arc.test_connection(&store_owned, input))
        .await
        .map_err(|e| crate::error::PaperkiteError::Sync(format!("同步连接测试任务异常: {e}")))?
}

#[tauri::command]
pub async fn trigger_sync(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    force: Option<bool>,
) -> PaperkiteResult<SyncReport> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let is_force = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || sync_arc.trigger_sync(&store_owned, is_force))
        .await
        .map_err(|e| crate::error::PaperkiteError::Sync(format!("同步任务执行异常: {e}")))?
}

#[tauri::command]
pub fn get_sync_status(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
) -> PaperkiteResult<SyncStatusSnapshot> {
    sync.get_status(&store)
}

#[tauri::command]
pub fn list_conflicts(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    book_id: Option<String>,
) -> PaperkiteResult<Vec<ConflictItem>> {
    sync.list_conflicts(&store, book_id.as_deref())
}

#[tauri::command]
pub fn resolve_conflict(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    conflict_id: String,
    resolved_content: String,
) -> PaperkiteResult<()> {
    sync.resolve_conflict(&store, &conflict_id, resolved_content)
}

#[tauri::command]
pub fn get_author_profile(store: State<'_, WorkspaceStore>) -> PaperkiteResult<AuthorProfileView> {
    store.get_author_profile()
}

#[tauri::command]
pub fn save_author_profile(
    store: State<'_, WorkspaceStore>,
    nickname: String,
    bio: String,
    avatar_data_url: Option<String>,
    clear_avatar: Option<bool>,
) -> PaperkiteResult<AuthorProfileView> {
    store.save_author_profile(nickname, bio, avatar_data_url, clear_avatar.unwrap_or(false))
}

#[tauri::command]
pub fn set_book_cover(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    cover_data_url: Option<String>,
    clear_cover: Option<bool>,
) -> PaperkiteResult<BookSummary> {
    store.set_book_cover(&book_id, cover_data_url, clear_cover.unwrap_or(false))
}

#[tauri::command]
pub fn read_asset_data_url(
    store: State<'_, WorkspaceStore>,
    rel_path: String,
) -> PaperkiteResult<Option<String>> {
    store.read_asset_data_url(&rel_path)
}

#[tauri::command]
pub fn reorder_books(
    store: State<'_, WorkspaceStore>,
    book_ids: Vec<String>,
) -> PaperkiteResult<WorkspaceIndex> {
    store.reorder_books(book_ids)
}

#[tauri::command]
pub fn search_workspace(
    store: State<'_, WorkspaceStore>,
    query: String,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<WorkspaceSearchMatch>> {
    search::search_workspace(&store, &query, scope, case_sensitive)
}

#[tauri::command]
pub fn get_workspace_stats(
    store: State<'_, WorkspaceStore>,
) -> PaperkiteResult<WorkspaceStatsOverview> {
    store.get_workspace_stats()
}

#[tauri::command]
pub fn open_workspace_folder(store: State<'_, WorkspaceStore>) -> PaperkiteResult<()> {
    let root = store.root();
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(root)
            .spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(root).spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(root).spawn()?;
        return Ok(());
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = root;
        return Err(crate::error::PaperkiteError::InvalidInput(
            "移动端暂不支持直接打开系统文件目录，请使用导出功能或 WebDAV 云同步管理稿件".into(),
        ));
    }
    #[allow(unreachable_code)]
    Ok(())
}

#[tauri::command]
pub fn save_export_file(
    store: State<'_, WorkspaceStore>,
    filename: String,
    content: String,
) -> PaperkiteResult<String> {
    let sanitized: String = filename
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let final_name = if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        "paperkite-export.txt".to_string()
    } else {
        sanitized
    };

    let base_dir = store.root().parent().unwrap_or(store.root());
    let export_dir = base_dir.join("exports");
    std::fs::create_dir_all(&export_dir)?;
    let target = export_dir.join(&final_name);
    crate::storage::atomic_write_bytes(&target, content.as_bytes())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn check_app_update() -> PaperkiteResult<crate::update::UpdateCheckResult> {
    tauri::async_runtime::spawn_blocking(crate::update::check_for_updates)
        .await
        .map_err(|e| crate::error::PaperkiteError::Network(format!("检查更新任务异常中断：{e}")))?
}

#[tauri::command]
pub async fn download_and_install_update(
    app: tauri::AppHandle,
    download_url: String,
    asset_name: Option<String>,
) -> PaperkiteResult<()> {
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
        .map_err(|e| {
            crate::error::PaperkiteError::Network(format!("下载更新任务异常中断：{e}"))
        })??;

        let app_for_exit = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(350));
            app_for_exit.exit(0);
        });
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, download_url, asset_name);
        Err(crate::error::PaperkiteError::InvalidInput(
            "当前平台暂不支持应用内自动覆盖安装，请使用浏览器下载对应安装包。".into(),
        ))
    }
}

#[tauri::command]
pub fn open_external_url(app: tauri::AppHandle, url: String) -> PaperkiteResult<()> {
    use tauri_plugin_opener::OpenerExt;

    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err(crate::error::PaperkiteError::InvalidInput(
            "仅允许打开安全的 HTTPS 外部链接".into(),
        ));
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(|err| {
            crate::error::PaperkiteError::Io(std::io::Error::other(format!(
                "无法打开外部链接: {err}"
            )))
        })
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
    logger.clear()?;
    Ok(logger.info())
}

#[tauri::command]
pub fn open_logs_folder(logger: State<'_, Arc<AppLogger>>) -> PaperkiteResult<()> {
    let dir = logger.dir();
    std::fs::create_dir_all(dir)?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer").arg(dir).spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(dir).spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(dir).spawn()?;
        return Ok(());
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = dir;
        return Err(crate::error::PaperkiteError::InvalidInput(
            "移动端暂不支持直接打开系统日志目录，可在此查看日志体积或一键清空。".into(),
        ));
    }
    #[allow(unreachable_code)]
    Ok(())
}
