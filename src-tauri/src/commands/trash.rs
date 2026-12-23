use tauri::State;

use crate::error::PaperkiteResult;
use crate::storage::trash::{TrashConfig, TrashItem};
use crate::storage::WorkspaceStore;

use super::log_cmd_result;

#[tauri::command]
pub fn list_trash(store: State<'_, WorkspaceStore>) -> PaperkiteResult<Vec<TrashItem>> {
    log_cmd_result(store.list_trash())
}

#[tauri::command]
pub fn restore_trash_item(
    store: State<'_, WorkspaceStore>,
    trash_id: String,
) -> PaperkiteResult<TrashItem> {
    log_cmd_result(store.restore_trash_item(&trash_id))
}

#[tauri::command]
pub fn purge_trash_item(store: State<'_, WorkspaceStore>, trash_id: String) -> PaperkiteResult<()> {
    log_cmd_result(store.purge_trash_item(&trash_id))
}

#[tauri::command]
pub fn empty_trash(store: State<'_, WorkspaceStore>) -> PaperkiteResult<()> {
    log_cmd_result(store.empty_trash())
}

#[tauri::command]
pub fn get_trash_config(store: State<'_, WorkspaceStore>) -> PaperkiteResult<TrashConfig> {
    log_cmd_result(store.get_trash_config())
}

#[tauri::command]
pub fn set_trash_config(
    store: State<'_, WorkspaceStore>,
    auto_purge_days: u32,
) -> PaperkiteResult<TrashConfig> {
    log_cmd_result(store.set_trash_config(auto_purge_days))
}
