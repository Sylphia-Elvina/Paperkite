use tauri::State;

use crate::error::PaperkiteResult;
use crate::models::book::BookMeta;
use crate::models::stats::WorkspaceStatsOverview;
use crate::models::workspace::{AuthorProfileView, BookStatus, BookSummary, WorkspaceIndex};
use crate::models::Extensions;
use crate::storage::trash::TrashItem;
use crate::storage::WorkspaceStore;

use super::system::StartupHealth;
use super::{log_cmd_result, open_directory};

#[tauri::command]
pub fn get_workspace(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<WorkspaceIndex> {
    log_cmd_result(health.ensure_healthy().and_then(|()| store.get_workspace()))
}

#[tauri::command]
pub fn create_book(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    title: String,
    author: Option<String>,
    summary: Option<String>,
) -> PaperkiteResult<BookMeta> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        store.create_book(title, author.unwrap_or_default(), summary.unwrap_or_default())
    }))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn update_book(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    title: Option<String>,
    author: Option<String>,
    summary: Option<String>,
    status: Option<BookStatus>,
    entity_tag_order: Option<Vec<String>>,
    note_tag_order: Option<Vec<String>>,
    extensions: Option<Extensions>,
) -> PaperkiteResult<BookMeta> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        store.update_book(
            &book_id,
            crate::storage::workspace::BookUpdatePatch {
                title,
                author,
                summary,
                status,
                entity_tag_order,
                note_tag_order,
                extensions,
            },
        )
    }))
}

#[tauri::command]
pub fn delete_book(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
) -> PaperkiteResult<TrashItem> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| store.move_book_to_trash(&book_id)),
    )
}

#[tauri::command]
pub fn reorder_books(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_ids: Vec<String>,
) -> PaperkiteResult<WorkspaceIndex> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| store.reorder_books(book_ids)),
    )
}

#[tauri::command]
pub fn get_author_profile(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<AuthorProfileView> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| store.get_author_profile()),
    )
}

#[tauri::command]
pub fn save_author_profile(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    nickname: String,
    bio: String,
    avatar_data_url: Option<String>,
    clear_avatar: Option<bool>,
) -> PaperkiteResult<AuthorProfileView> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        store.save_author_profile(nickname, bio, avatar_data_url, clear_avatar.unwrap_or(false))
    }))
}

#[tauri::command]
pub fn set_book_cover(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    book_id: String,
    cover_data_url: Option<String>,
    clear_cover: Option<bool>,
) -> PaperkiteResult<BookSummary> {
    log_cmd_result(health.ensure_healthy().and_then(|()| {
        store.set_book_cover(&book_id, cover_data_url, clear_cover.unwrap_or(false))
    }))
}

#[tauri::command]
pub fn read_asset_data_url(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
    rel_path: String,
) -> PaperkiteResult<Option<String>> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| store.read_asset_data_url(&rel_path)),
    )
}

#[tauri::command]
pub fn get_workspace_stats(
    store: State<'_, WorkspaceStore>,
    health: State<'_, StartupHealth>,
) -> PaperkiteResult<WorkspaceStatsOverview> {
    log_cmd_result(
        health
            .ensure_healthy()
            .and_then(|()| store.get_workspace_stats()),
    )
}

#[tauri::command]
pub fn open_workspace_folder(store: State<'_, WorkspaceStore>) -> PaperkiteResult<()> {
    log_cmd_result(open_directory(store.root()))
}
