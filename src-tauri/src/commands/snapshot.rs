use tauri::State;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::storage::snapshot::{
    SnapshotConfig, SnapshotMeta, SnapshotRecord, SnapshotTarget, SnapshotTargetKind,
};
use crate::storage::WorkspaceStore;

use super::log_cmd_result;
use super::system::StartupHealth;

fn resolve_snapshot_target(
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<SnapshotTarget> {
    let kind = target_kind.unwrap_or(SnapshotTargetKind::Chapter);
    let id = target_id
        .filter(|s| !s.trim().is_empty())
        .or_else(|| chapter_id.filter(|s| !s.trim().is_empty()))
        .ok_or_else(|| PaperkiteError::InvalidInput("缺少快照目标 ID".into()))?;
    Ok(SnapshotTarget { kind, id })
}

#[tauri::command]
pub fn get_snapshot_config(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<SnapshotConfig> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| store.get_snapshot_config()),
    )
}

#[tauri::command]
pub fn set_snapshot_config(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    auto_interval_mins: u32,
) -> PaperkiteResult<SnapshotConfig> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| store.set_snapshot_config(auto_interval_mins)),
    )
}

#[tauri::command]
pub async fn list_snapshots(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<Vec<SnapshotMeta>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store_owned.list_snapshots_for_target(&book_id, &target)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("读取快照列表异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn read_snapshot(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<SnapshotRecord> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store_owned.read_snapshot_for_target(&book_id, &target, &snapshot_id)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("读取快照内容异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn create_manual_snapshot(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<bool> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        let content = store_owned.read_snapshot_target_content(&book_id, &target)?;
        store_owned.maybe_create_snapshot_for_target(&book_id, &target, &content, true, "manual")
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("创建手动快照异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn create_system_snapshot(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    reason: String,
) -> PaperkiteResult<bool> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store_owned.create_system_snapshot_for_target(&book_id, &target, &reason)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("创建系统快照异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn restore_snapshot(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<String> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store_owned.restore_snapshot_for_target(&book_id, &target, &snapshot_id)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("恢复快照异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn delete_snapshot(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<bool> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store_owned.delete_snapshot_for_target(&book_id, &target, &snapshot_id)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("删除快照异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}
