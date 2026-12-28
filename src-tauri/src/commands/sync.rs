use tauri::State;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::storage::WorkspaceStore;
use crate::sync::config::{SaveSyncConfigInput, SyncConfigView, TestSyncConnectionInput};
use crate::sync::conflict::ConflictItem;
use crate::sync::engine::SyncReport;
use crate::sync::{
    ClearRemoteSyncResult, PruneRemoteBlobsReport, SyncConnectionTestResult, SyncManager,
    SyncStatusSnapshot,
};

use super::log_cmd_result;

#[tauri::command]
pub fn get_sync_config(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
) -> PaperkiteResult<SyncConfigView> {
    log_cmd_result(sync.get_config(&store))
}

#[tauri::command]
pub async fn save_sync_config(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    input: SaveSyncConfigInput,
) -> PaperkiteResult<SyncConfigView> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res =
        tauri::async_runtime::spawn_blocking(move || sync_arc.save_config(&store_owned, input))
            .await
            .map_err(|e| PaperkiteError::Sync(format!("保存同步配置任务异常: {e}")))
            .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn test_sync_connection(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    input: Option<TestSyncConnectionInput>,
) -> PaperkiteResult<SyncConnectionTestResult> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res =
        tauri::async_runtime::spawn_blocking(move || sync_arc.test_connection(&store_owned, input))
            .await
            .map_err(|e| PaperkiteError::Sync(format!("同步连接测试任务异常: {e}")))
            .and_then(|inner| inner);
    log_cmd_result(res)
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
    let res =
        tauri::async_runtime::spawn_blocking(move || sync_arc.trigger_sync(&store_owned, is_force))
            .await
            .map_err(|e| PaperkiteError::Sync(format!("同步任务执行异常: {e}")))
            .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub fn get_sync_status(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
) -> PaperkiteResult<SyncStatusSnapshot> {
    log_cmd_result(sync.get_status(&store))
}

#[tauri::command]
pub fn list_conflicts(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    book_id: Option<String>,
) -> PaperkiteResult<Vec<ConflictItem>> {
    log_cmd_result(sync.list_conflicts(&store, book_id.as_deref()))
}

#[tauri::command]
pub async fn resolve_conflict(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    conflict_id: String,
    resolved_content: String,
) -> PaperkiteResult<()> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.resolve_conflict(&store_owned, &conflict_id, resolved_content)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("解决同步冲突任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn discard_conflict(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    conflict_id: String,
) -> PaperkiteResult<()> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.discard_conflict(&store_owned, &conflict_id)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("放弃同步冲突副本任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn reset_sync_baseline(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
) -> PaperkiteResult<()> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res =
        tauri::async_runtime::spawn_blocking(move || sync_arc.reset_sync_baseline(&store_owned))
            .await
            .map_err(|e| PaperkiteError::Sync(format!("重置同步基线任务异常: {e}")))
            .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn prune_remote_blobs(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    grace_hours: Option<u64>,
) -> PaperkiteResult<PruneRemoteBlobsReport> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.prune_remote_blobs(&store_owned, grace_hours)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("清理云端历史对象任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn clear_remote_sync_data(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
) -> PaperkiteResult<ClearRemoteSyncResult> {
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.clear_remote_sync_data(&store_owned)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("清空云端同步数据任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}
