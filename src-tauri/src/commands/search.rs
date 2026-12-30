use tauri::State;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::search::{self, ReplaceReport, SearchMatch, SearchScope, WorkspaceSearchMatch};
use crate::storage::WorkspaceStore;

use super::log_cmd_result;
use super::system::StartupHealth;

#[tauri::command]
pub async fn search_book(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    query: String,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<SearchMatch>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        search::search_book(&store_owned, &book_id, &query, scope, case_sensitive)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("书内检索任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn replace_in_book(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    query: String,
    replacement: String,
    scope: SearchScope,
    case_sensitive: bool,
    target_ids: Option<Vec<String>>,
) -> PaperkiteResult<ReplaceReport> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        search::replace_in_book(
            &store_owned,
            &book_id,
            &query,
            &replacement,
            scope,
            case_sensitive,
            target_ids,
        )
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("批量替换任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}

#[tauri::command]
pub async fn search_workspace(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    query: String,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<WorkspaceSearchMatch>> {
    if let Err(err) = health.ensure_healthy() {
        return log_cmd_result(Err(err));
    }
    let store_owned = store.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        search::search_workspace(&store_owned, &query, scope, case_sensitive)
    })
    .await
    .map_err(|e| PaperkiteError::InvalidInput(format!("全库检索任务异常: {e}")))
    .and_then(|inner| inner);
    log_cmd_result(res)
}
