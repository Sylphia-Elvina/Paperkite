use tauri::State;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::storage::snapshot::{SnapshotMeta, SnapshotRecord, SnapshotTarget, SnapshotTargetKind};
use crate::storage::WorkspaceStore;

use super::log_cmd_result;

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
pub async fn list_snapshots(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<Vec<SnapshotMeta>> {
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
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<SnapshotRecord> {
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
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<bool> {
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
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    reason: String,
) -> PaperkiteResult<bool> {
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
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<String> {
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
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    snapshot_id: String,
) -> PaperkiteResult<bool> {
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
