use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::commands::transfer::save_export_artifact_native;
use crate::error::{PaperkiteError, PaperkiteResult};
use crate::storage::WorkspaceStore;
use crate::sync::config::{SaveSyncConfigInput, SyncConfigView, TestSyncConnectionInput};
use crate::sync::conflict::{ConflictItem, ConflictResolutionChoice};
use crate::sync::engine::SyncReport;
use crate::sync::preview::{PendingSyncItemDetail, SyncPrepareOutcome};
use crate::sync::{
    ClearRemoteSyncResult, PruneRemoteBlobsReport, RemoteStorageUsage, SyncConnectionTestResult,
    SyncManager, SyncStatusSnapshot,
};

use super::log_cmd_result;
use super::system::StartupHealth;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPendingSyncZipResult {
    pub saved: bool,
    pub cancelled: bool,
    pub saved_path: Option<String>,
    pub suggested_filename: String,
    pub item_count: usize,
    pub config: SyncConfigView,
}

#[tauri::command]
pub fn get_sync_config(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<SyncConfigView> {
    log_cmd_result(health.ensure_healthy().and_then(|()| sync.get_config(&store)))
}

#[tauri::command]
pub async fn save_sync_config(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    input: SaveSyncConfigInput,
) -> PaperkiteResult<SyncConfigView> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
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
    health: State<'_, StartupHealth>,
    input: Option<TestSyncConnectionInput>,
) -> PaperkiteResult<SyncConnectionTestResult> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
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
    health: State<'_, StartupHealth>,
    force: Option<bool>,
) -> PaperkiteResult<SyncReport> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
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
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<SyncStatusSnapshot> {
    log_cmd_result(health.ensure_healthy().and_then(|()| sync.get_status(&store)))
}

#[tauri::command]
pub fn list_conflicts(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    book_id: Option<String>,
) -> PaperkiteResult<Vec<ConflictItem>> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| sync.list_conflicts(&store, book_id.as_deref())),
    )
}

#[tauri::command]
pub async fn resolve_conflict(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    conflict_id: String,
    choice: ConflictResolutionChoice,
) -> PaperkiteResult<()> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.resolve_conflict(&store_owned, &conflict_id, choice)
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
    health: State<'_, StartupHealth>,
    conflict_id: String,
) -> PaperkiteResult<()> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.discard_conflict(&store_owned, &conflict_id)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("清理异常冲突副本任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn reset_sync_baseline(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<()> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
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
    health: State<'_, StartupHealth>,
    grace_hours: Option<u64>,
) -> PaperkiteResult<PruneRemoteBlobsReport> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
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
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<ClearRemoteSyncResult> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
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

#[tauri::command]
pub async fn get_remote_storage_usage(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    grace_hours: Option<u64>,
) -> PaperkiteResult<RemoteStorageUsage> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.get_remote_storage_usage(&store_owned, grace_hours)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("查询云端占用任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn prepare_sync_plan(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    force: Option<bool>,
    skip_pull_if_pending: Option<bool>,
) -> PaperkiteResult<SyncPrepareOutcome> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let is_force = force.unwrap_or(false);
    let skip_pull = skip_pull_if_pending.unwrap_or(false);
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.prepare_sync_plan(&store_owned, is_force, skip_pull)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("同步预览准备任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn get_pending_sync_item_detail(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    plan_id: String,
    rel_path: String,
) -> PaperkiteResult<PendingSyncItemDetail> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.get_pending_sync_item_detail(&store_owned, &plan_id, &rel_path)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("读取同步变更详情任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn commit_sync_plan(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    plan_id: String,
) -> PaperkiteResult<SyncReport> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.commit_sync_plan(&store_owned, &plan_id)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("应用同步变更任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn export_pending_sync_zip(
    app: AppHandle,
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    plan_id: String,
) -> PaperkiteResult<ExportPendingSyncZipResult> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let artifact = sync_arc.build_pending_sync_zip(&store_owned, &plan_id)?;
        let save_res = save_export_artifact_native(&app, &store_owned, artifact)?;
        let config = if save_res.saved && !save_res.cancelled {
            sync_arc.cancel_sync_plan(&store_owned, Some(&plan_id), true)?
        } else {
            sync_arc.get_config(&store_owned)?
        };
        Ok(ExportPendingSyncZipResult {
            saved: save_res.saved,
            cancelled: save_res.cancelled,
            saved_path: save_res.saved_path,
            suggested_filename: save_res.suggested_filename,
            item_count: save_res.item_count,
            config,
        })
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("导出云端变更包任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn cancel_sync_plan(
    store: State<'_, WorkspaceStore>,
    sync: State<'_, SyncManager>,
    health: State<'_, StartupHealth>,
    plan_id: Option<String>,
    disable_auto_sync: Option<bool>,
) -> PaperkiteResult<SyncConfigView> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let sync_arc = sync.inner().clone();
    let disable_auto = disable_auto_sync.unwrap_or(true);
    let res = tauri::async_runtime::spawn_blocking(move || {
        sync_arc.cancel_sync_plan(&store_owned, plan_id.as_deref(), disable_auto)
    })
    .await
    .map_err(|e| PaperkiteError::Sync(format!("取消同步预览任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}
