use tauri::State;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, ChapterMeta, VolumeMeta};
use crate::models::stats::DailyStatsLog;
use crate::storage::catalog::{
    ChapterContent, ChapterOrderItem, SaveChapterResult, VolumeOrderItem,
};
use crate::storage::trash::TrashItem;
use crate::storage::WorkspaceStore;

use super::log_cmd_result;
use super::system::StartupHealth;

async fn run_blocking<T, F>(task_name: &'static str, f: F) -> PaperkiteResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> PaperkiteResult<T> + Send + 'static,
{
    let res = tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| PaperkiteError::InvalidInput(format!("{task_name}异常: {e}")))
        .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn get_book_tree(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
) -> PaperkiteResult<BookMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("读取书籍目录", move || store_owned.get_book_tree(&book_id)).await
}

#[tauri::command]
pub async fn create_volume(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    title: String,
) -> PaperkiteResult<VolumeMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("创建分卷", move || store_owned.create_volume(&book_id, title)).await
}

#[tauri::command]
pub async fn update_volume(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    volume_id: String,
    title: Option<String>,
    collapsed: Option<bool>,
) -> PaperkiteResult<VolumeMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("更新分卷", move || {
        store_owned.update_volume(&book_id, &volume_id, title, collapsed)
    })
    .await
}

#[tauri::command]
pub async fn delete_volume(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    volume_id: String,
    delete_chapters: bool,
) -> PaperkiteResult<BookMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("删除分卷", move || {
        store_owned.delete_volume(&book_id, &volume_id, delete_chapters)
    })
    .await
}

#[tauri::command]
pub async fn create_chapter(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    volume_id: Option<String>,
    title: String,
    initial_content: Option<String>,
) -> PaperkiteResult<ChapterMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("创建章节", move || {
        store_owned.create_chapter(&book_id, volume_id, title, initial_content)
    })
    .await
}

#[tauri::command]
pub async fn update_chapter_meta(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: String,
    title: Option<String>,
    volume_id: Option<Option<String>>,
) -> PaperkiteResult<ChapterMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("更新章节信息", move || {
        store_owned.update_chapter_meta(&book_id, &chapter_id, title, volume_id)
    })
    .await
}

#[tauri::command]
pub async fn reorder_catalog(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    volumes: Vec<VolumeOrderItem>,
    chapters: Vec<ChapterOrderItem>,
) -> PaperkiteResult<BookMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("调整目录排序", move || {
        store_owned.reorder_catalog(&book_id, volumes, chapters)
    })
    .await
}

#[tauri::command]
pub async fn delete_chapter(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: String,
) -> PaperkiteResult<TrashItem> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("删除章节", move || {
        store_owned.move_chapter_to_trash(&book_id, &chapter_id)
    })
    .await
}

#[tauri::command]
pub async fn read_chapter(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: String,
) -> PaperkiteResult<ChapterContent> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("读取章节正文", move || {
        store_owned.read_chapter(&book_id, &chapter_id)
    })
    .await
}

#[tauri::command]
pub async fn save_chapter(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: String,
    content: String,
    active_seconds_delta: Option<u64>,
) -> PaperkiteResult<SaveChapterResult> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("保存章节正文", move || {
        store_owned.save_chapter_with_duration(
            &book_id,
            &chapter_id,
            content,
            active_seconds_delta.unwrap_or(0),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_daily_stats(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
) -> PaperkiteResult<DailyStatsLog> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("读取字数统计", move || store_owned.get_daily_stats(&book_id)).await
}
