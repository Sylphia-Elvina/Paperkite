use tauri::State;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, BookOutlineMeta, OutlineScope};
use crate::models::entity::EntityCard;
use crate::models::note::{NoteItem, NoteScope};
use crate::storage::entity::{EntityAppearance, SaveEntityInput};
use crate::storage::note::SaveNoteInput;
use crate::storage::outline::OutlineDocument;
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
pub async fn read_outline(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    scope: OutlineScope,
) -> PaperkiteResult<OutlineDocument> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("读取大纲", move || store_owned.read_outline(&book_id, scope)).await
}

#[tauri::command]
pub async fn save_outline(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    scope: OutlineScope,
    content: String,
) -> PaperkiteResult<OutlineDocument> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("保存大纲", move || {
        store_owned.save_outline(&book_id, scope, content)
    })
    .await
}

#[tauri::command]
pub async fn create_book_outline(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    title: String,
) -> PaperkiteResult<BookOutlineMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("创建总纲", move || {
        store_owned.create_book_outline(&book_id, title)
    })
    .await
}

#[tauri::command]
pub async fn update_book_outline(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    outline_id: String,
    title: String,
) -> PaperkiteResult<BookOutlineMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("更新总纲", move || {
        store_owned.update_book_outline(&book_id, &outline_id, title)
    })
    .await
}

#[tauri::command]
pub async fn delete_book_outline(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    outline_id: String,
) -> PaperkiteResult<BookMeta> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("删除总纲", move || {
        store_owned.delete_book_outline(&book_id, &outline_id)
    })
    .await
}

#[tauri::command]
pub async fn reorder_book_outlines(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    outline_ids: Vec<String>,
) -> PaperkiteResult<Vec<BookOutlineMeta>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("排序总纲", move || {
        store_owned.reorder_book_outlines(&book_id, &outline_ids)
    })
    .await
}

#[tauri::command]
pub async fn list_entities(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
) -> PaperkiteResult<Vec<EntityCard>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("读取设定列表", move || store_owned.list_entities(&book_id)).await
}

#[tauri::command]
pub async fn save_entity(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    input: SaveEntityInput,
) -> PaperkiteResult<EntityCard> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("保存设定", move || store_owned.save_entity(&book_id, input)).await
}

#[tauri::command]
pub async fn reorder_entities(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    ordered_ids: Vec<String>,
) -> PaperkiteResult<Vec<EntityCard>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("排序设定", move || {
        store_owned.reorder_entities(&book_id, &ordered_ids)
    })
    .await
}

#[tauri::command]
pub async fn delete_entity(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    entity_id: String,
) -> PaperkiteResult<TrashItem> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("删除设定", move || {
        store_owned.move_entity_to_trash(&book_id, &entity_id)
    })
    .await
}

#[tauri::command]
pub async fn find_entity_appearances(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    entity_id: String,
) -> PaperkiteResult<Vec<EntityAppearance>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("查询设定出场记录", move || {
        store_owned.find_entity_appearances(&book_id, &entity_id)
    })
    .await
}

#[tauri::command]
pub async fn list_notes(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    scope: NoteScope,
    book_id: Option<String>,
) -> PaperkiteResult<Vec<NoteItem>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("读取笔记列表", move || {
        store_owned.list_notes(scope, book_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn save_note(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    input: SaveNoteInput,
) -> PaperkiteResult<NoteItem> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("保存笔记", move || store_owned.save_note(input)).await
}

#[tauri::command]
pub async fn reorder_notes(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    scope: NoteScope,
    book_id: Option<String>,
    ordered_ids: Vec<String>,
) -> PaperkiteResult<Vec<NoteItem>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("排序笔记", move || {
        store_owned.reorder_notes(scope, book_id.as_deref(), &ordered_ids)
    })
    .await
}

#[tauri::command]
pub async fn delete_note(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    scope: NoteScope,
    book_id: Option<String>,
    note_id: String,
) -> PaperkiteResult<TrashItem> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    run_blocking("删除笔记", move || {
        store_owned.move_note_to_trash(&scope, book_id.as_deref(), &note_id)
    })
    .await
}
