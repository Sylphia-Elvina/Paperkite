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
pub fn list_snapshots(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<Vec<SnapshotMeta>> {
    let res = (|| {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store.list_snapshots_for_target(&book_id, &target)
    })();
    log_cmd_result(res)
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
    let res = (|| {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store.read_snapshot_for_target(&book_id, &target, &snapshot_id)
    })();
    log_cmd_result(res)
}

#[tauri::command]
pub fn create_manual_snapshot(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
) -> PaperkiteResult<bool> {
    let res = (|| {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        let content = store.read_snapshot_target_content(&book_id, &target)?;
        store.maybe_create_snapshot_for_target(&book_id, &target, &content, true, "manual")
    })();
    log_cmd_result(res)
}

#[tauri::command]
pub fn create_system_snapshot(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    chapter_id: Option<String>,
    target_kind: Option<SnapshotTargetKind>,
    target_id: Option<String>,
    reason: String,
) -> PaperkiteResult<bool> {
    let res = (|| {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store.create_system_snapshot_for_target(&book_id, &target, &reason)
    })();
    log_cmd_result(res)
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
    let res = (|| {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store.restore_snapshot_for_target(&book_id, &target, &snapshot_id)
    })();
    log_cmd_result(res)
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
    let res = (|| {
        let target = resolve_snapshot_target(chapter_id, target_kind, target_id)?;
        store.delete_snapshot_for_target(&book_id, &target, &snapshot_id)
    })();
    log_cmd_result(res)
}
