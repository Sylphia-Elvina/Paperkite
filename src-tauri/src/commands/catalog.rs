use tauri::State;

use crate::error::PaperkiteResult;
use crate::models::book::{BookMeta, ChapterMeta, VolumeMeta};
use crate::models::stats::DailyStatsLog;
use crate::storage::catalog::{
    ChapterContent, ChapterOrderItem, SaveChapterResult, VolumeOrderItem,
};
use crate::storage::trash::TrashItem;
use crate::storage::WorkspaceStore;

use super::log_cmd_result;

#[tauri::command]
pub fn get_book_tree(store: State<'_, WorkspaceStore>, book_id: String) -> PaperkiteResult<BookMeta> {
    log_cmd_result(store.get_book_tree(&book_id))
}

#[tauri::command]
pub fn create_volume(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    title: String,
) -> PaperkiteResult<VolumeMeta> {
    log_cmd_result(store.create_volume(&book_id, title))
}

#[tauri::command]
pub fn update_volume(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volume_id: String,
    title: Option<String>,
    collapsed: Option<bool>,
) -> PaperkiteResult<VolumeMeta> {
    log_cmd_result(store.update_volume(&book_id, &volume_id, title, collapsed))
}

#[tauri::command]
pub fn delete_volume(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volume_id: String,
    delete_chapters: bool,
) -> PaperkiteResult<BookMeta> {
    log_cmd_result(store.delete_volume(&book_id, &volume_id, delete_chapters))
}

#[tauri::command]
pub fn create_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volume_id: Option<String>,
    title: String,
    initial_content: Option<String>,
) -> PaperkiteResult<ChapterMeta> {
    log_cmd_result(store.create_chapter(&book_id, volume_id, title, initial_content))
}

#[tauri::command]
pub fn update_chapter_meta(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
    title: Option<String>,
    volume_id: Option<Option<String>>,
) -> PaperkiteResult<ChapterMeta> {
    log_cmd_result(store.update_chapter_meta(&book_id, &chapter_id, title, volume_id))
}

#[tauri::command]
pub fn reorder_catalog(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    volumes: Vec<VolumeOrderItem>,
    chapters: Vec<ChapterOrderItem>,
) -> PaperkiteResult<BookMeta> {
    log_cmd_result(store.reorder_catalog(&book_id, volumes, chapters))
}

#[tauri::command]
pub fn delete_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
) -> PaperkiteResult<TrashItem> {
    log_cmd_result(store.move_chapter_to_trash(&book_id, &chapter_id))
}

#[tauri::command]
pub fn read_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
) -> PaperkiteResult<ChapterContent> {
    log_cmd_result(store.read_chapter(&book_id, &chapter_id))
}

#[tauri::command]
pub fn save_chapter(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: String,
    content: String,
    active_seconds_delta: Option<u64>,
) -> PaperkiteResult<SaveChapterResult> {
    log_cmd_result(store.save_chapter_with_duration(
        &book_id,
        &chapter_id,
        content,
        active_seconds_delta.unwrap_or(0),
    ))
}

#[tauri::command]
pub fn get_daily_stats(
    store: State<'_, WorkspaceStore>,
    book_id: String,
) -> PaperkiteResult<DailyStatsLog> {
    log_cmd_result(store.get_daily_stats(&book_id))
}
