use tauri::State;

use crate::error::PaperkiteResult;
use crate::search::{self, ReplaceReport, SearchMatch, SearchScope, WorkspaceSearchMatch};
use crate::storage::WorkspaceStore;

use super::log_cmd_result;

#[tauri::command]
pub fn search_book(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    query: String,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<SearchMatch>> {
    log_cmd_result(search::search_book(
        &store,
        &book_id,
        &query,
        scope,
        case_sensitive,
    ))
}

#[tauri::command]
pub fn replace_in_book(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    query: String,
    replacement: String,
    scope: SearchScope,
    case_sensitive: bool,
    target_ids: Option<Vec<String>>,
) -> PaperkiteResult<ReplaceReport> {
    log_cmd_result(search::replace_in_book(
        &store,
        &book_id,
        &query,
        &replacement,
        scope,
        case_sensitive,
        target_ids,
    ))
}

#[tauri::command]
pub fn search_workspace(
    store: State<'_, WorkspaceStore>,
    query: String,
    scope: SearchScope,
    case_sensitive: bool,
) -> PaperkiteResult<Vec<WorkspaceSearchMatch>> {
    log_cmd_result(search::search_workspace(
        &store,
        &query,
        scope,
        case_sensitive,
    ))
}
