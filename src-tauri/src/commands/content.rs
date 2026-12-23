use tauri::State;

use crate::error::PaperkiteResult;
use crate::models::book::{BookMeta, BookOutlineMeta, OutlineScope};
use crate::models::entity::EntityCard;
use crate::models::note::{NoteItem, NoteScope};
use crate::storage::entity::{EntityAppearance, SaveEntityInput};
use crate::storage::note::SaveNoteInput;
use crate::storage::outline::OutlineDocument;
use crate::storage::trash::TrashItem;
use crate::storage::WorkspaceStore;

use super::log_cmd_result;

#[tauri::command]
pub fn read_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    scope: OutlineScope,
) -> PaperkiteResult<OutlineDocument> {
    log_cmd_result(store.read_outline(&book_id, scope))
}

#[tauri::command]
pub fn save_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    scope: OutlineScope,
    content: String,
) -> PaperkiteResult<OutlineDocument> {
    log_cmd_result(store.save_outline(&book_id, scope, content))
}

#[tauri::command]
pub fn create_book_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    title: String,
) -> PaperkiteResult<BookOutlineMeta> {
    log_cmd_result(store.create_book_outline(&book_id, title))
}

#[tauri::command]
pub fn update_book_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    outline_id: String,
    title: String,
) -> PaperkiteResult<BookOutlineMeta> {
    log_cmd_result(store.update_book_outline(&book_id, &outline_id, title))
}

#[tauri::command]
pub fn delete_book_outline(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    outline_id: String,
) -> PaperkiteResult<BookMeta> {
    log_cmd_result(store.delete_book_outline(&book_id, &outline_id))
}

#[tauri::command]
pub fn reorder_book_outlines(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    outline_ids: Vec<String>,
) -> PaperkiteResult<Vec<BookOutlineMeta>> {
    log_cmd_result(store.reorder_book_outlines(&book_id, &outline_ids))
}

#[tauri::command]
pub fn list_entities(
    store: State<'_, WorkspaceStore>,
    book_id: String,
) -> PaperkiteResult<Vec<EntityCard>> {
    log_cmd_result(store.list_entities(&book_id))
}

#[tauri::command]
pub fn save_entity(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    input: SaveEntityInput,
) -> PaperkiteResult<EntityCard> {
    log_cmd_result(store.save_entity(&book_id, input))
}

#[tauri::command]
pub fn reorder_entities(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    ordered_ids: Vec<String>,
) -> PaperkiteResult<Vec<EntityCard>> {
    log_cmd_result(store.reorder_entities(&book_id, &ordered_ids))
}

#[tauri::command]
pub fn delete_entity(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    entity_id: String,
) -> PaperkiteResult<TrashItem> {
    log_cmd_result(store.move_entity_to_trash(&book_id, &entity_id))
}

#[tauri::command]
pub fn find_entity_appearances(
    store: State<'_, WorkspaceStore>,
    book_id: String,
    entity_id: String,
) -> PaperkiteResult<Vec<EntityAppearance>> {
    log_cmd_result(store.find_entity_appearances(&book_id, &entity_id))
}

#[tauri::command]
pub fn list_notes(
    store: State<'_, WorkspaceStore>,
    scope: NoteScope,
    book_id: Option<String>,
) -> PaperkiteResult<Vec<NoteItem>> {
    log_cmd_result(store.list_notes(scope, book_id.as_deref()))
}

#[tauri::command]
pub fn save_note(store: State<'_, WorkspaceStore>, input: SaveNoteInput) -> PaperkiteResult<NoteItem> {
    log_cmd_result(store.save_note(input))
}

#[tauri::command]
pub fn reorder_notes(
    store: State<'_, WorkspaceStore>,
    scope: NoteScope,
    book_id: Option<String>,
    ordered_ids: Vec<String>,
) -> PaperkiteResult<Vec<NoteItem>> {
    log_cmd_result(store.reorder_notes(scope, book_id.as_deref(), &ordered_ids))
}

#[tauri::command]
pub fn delete_note(
    store: State<'_, WorkspaceStore>,
    scope: NoteScope,
    book_id: Option<String>,
    note_id: String,
) -> PaperkiteResult<TrashItem> {
    log_cmd_result(store.move_note_to_trash(&scope, book_id.as_deref(), &note_id))
}
