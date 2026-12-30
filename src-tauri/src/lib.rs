pub mod commands;
pub mod error;
pub mod logging;
pub mod models;
pub mod search;
pub mod storage;
pub mod sync;
pub mod transfer;
pub mod update;
pub mod util;

use tauri::Manager;
use commands::system::{StartupHealth, StartupStatus};
use error::PaperkiteError;
use storage::WorkspaceStore;
use sync::SyncManager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    #[cfg(not(target_os = "android"))]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    #[cfg(target_os = "android")]
    let builder = builder
        .plugin(tauri_plugin_paperkite_keystore::init())
        .plugin(tauri_plugin_paperkite_android_nav::init())
        .plugin(tauri_plugin_paperkite_android_ime::init())
        .plugin(tauri_plugin_paperkite_android_transfer::init());

    builder
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve Paperkite app data directory");
            let logger = logging::init_global_logger(data_dir.join("logs"));
            let store = WorkspaceStore::new(data_dir.join("workspace"));
            let workspace_path = store.root().display().to_string();
            let startup_status = match store.ensure_initialized() {
                Ok(_) => {
                    let _ = store.purge_expired_trash();
                    let store_clone = store.clone();
                    std::thread::spawn(move || {
                        let _ = store_clone
                            .sweep_stale_temp_files(std::time::Duration::from_secs(3600));
                        let staging = crate::transfer::staging::staging_dir(&store_clone);
                        crate::transfer::staging::cleanup_stale_staging_files(&staging);
                    });
                    StartupStatus::healthy(workspace_path)
                }
                Err(err) => {
                    logger.log_entry(
                        "error",
                        "startup",
                        &format!("工作区初始化失败 [{}]: {}", err.code(), err),
                        None,
                    );
                    let can_rebuild_index =
                        !matches!(err, PaperkiteError::UnsupportedSchemaVersion { .. });
                    StartupStatus::degraded(
                        err.code().to_string(),
                        err.to_string(),
                        can_rebuild_index,
                        workspace_path,
                    )
                }
            };
            app.manage(StartupHealth::new(startup_status));
            app.manage(logger);
            app.manage(store);
            app.manage(SyncManager::new());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_startup_status,
            commands::rebuild_workspace_index,
            commands::get_workspace,
            commands::create_book,
            commands::update_book,
            commands::delete_book,
            commands::get_book_tree,
            commands::create_volume,
            commands::update_volume,
            commands::delete_volume,
            commands::create_chapter,
            commands::update_chapter_meta,
            commands::reorder_catalog,
            commands::delete_chapter,
            commands::read_chapter,
            commands::save_chapter,
            commands::get_daily_stats,
            commands::read_outline,
            commands::save_outline,
            commands::create_book_outline,
            commands::update_book_outline,
            commands::delete_book_outline,
            commands::reorder_book_outlines,
            commands::list_entities,
            commands::save_entity,
            commands::reorder_entities,
            commands::delete_entity,
            commands::find_entity_appearances,
            commands::list_notes,
            commands::save_note,
            commands::reorder_notes,
            commands::delete_note,
            commands::list_snapshots,
            commands::read_snapshot,
            commands::create_manual_snapshot,
            commands::create_system_snapshot,
            commands::restore_snapshot,
            commands::delete_snapshot,
            commands::get_snapshot_config,
            commands::set_snapshot_config,
            commands::list_trash,
            commands::restore_trash_item,
            commands::purge_trash_item,
            commands::empty_trash,
            commands::get_trash_config,
            commands::set_trash_config,
            commands::search_book,
            commands::replace_in_book,
            commands::preview_import_txt,
            commands::execute_import_txt,
            commands::import_txt_as_new_book,
            commands::export_book,
            commands::export_and_save,
            commands::pick_import_file,
            commands::preview_import_book_bundle,
            commands::execute_import_book_bundle,
            commands::preview_import_book_bundle_path,
            commands::execute_import_book_bundle_path,
            commands::discard_staged_import_file,
            commands::preview_import_entities,
            commands::execute_import_entities,
            commands::preview_import_outlines,
            commands::execute_import_outlines,
            commands::preview_import_notes,
            commands::execute_import_notes,
            commands::get_sync_config,
            commands::save_sync_config,
            commands::test_sync_connection,
            commands::trigger_sync,
            commands::prepare_sync_plan,
            commands::get_pending_sync_item_detail,
            commands::commit_sync_plan,
            commands::export_pending_sync_zip,
            commands::cancel_sync_plan,
            commands::get_sync_status,
            commands::list_conflicts,
            commands::resolve_conflict,
            commands::discard_conflict,
            commands::reset_sync_baseline,
            commands::prune_remote_blobs,
            commands::clear_remote_sync_data,
            commands::get_remote_storage_usage,
            commands::get_author_profile,
            commands::save_author_profile,
            commands::set_book_cover,
            commands::read_asset_data_url,
            commands::reorder_books,
            commands::search_workspace,
            commands::get_workspace_stats,
            commands::open_workspace_folder,
            commands::check_app_update,
            commands::download_and_install_update,
            commands::open_external_url,
            commands::write_client_log,
            commands::get_log_info,
            commands::clear_logs,
            commands::open_logs_folder,
            commands::get_custom_font_info,
            commands::pick_custom_font_candidate,
            commands::read_custom_font_bytes,
            commands::commit_custom_font_import,
            commands::discard_custom_font_import,
            commands::clear_custom_font
        ])
        .run(tauri::generate_context!())
        .expect("error while running Paperkite application");
}

#[cfg(test)]
mod integration_tests {
    use std::fs;
    use ulid::Ulid;

    use crate::models::book::OutlineScope;
    use crate::models::entity::SummaryField;
    use crate::models::note::NoteScope;
    use crate::models::Extensions;
    use crate::search::{replace_in_book, search_book, SearchScope};
    use crate::storage::entity::SaveEntityInput;
    use crate::storage::note::SaveNoteInput;
    use crate::storage::WorkspaceStore;
    use crate::transfer::{
        execute_import_txt, export_with_format, ExportFormat, ExportOptions, ExportScope, Importer,
        TextImporter,
    };

    #[test]
    fn phase1_full_local_writing_workflow() {
        let root = std::env::temp_dir().join(format!("paperkite_phase1_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());

        // 1. Workspace init (empty bookshelf) & book/volume/chapter CRUD
        let ws = store.ensure_initialized().unwrap();
        assert_eq!(ws.books.len(), 0);
        let default_profile = store.get_author_profile().unwrap();
        assert_eq!(default_profile.nickname, "作者");

        let created_book = store
            .create_book("测试作品".into(), "".into(), "测试简介".into())
            .unwrap();
        assert!(created_book.volumes.is_empty());
        assert!(created_book.chapters.is_empty());
        assert!(created_book.book_outlines.is_empty());
        let book_id = created_book.id.clone();

        let vol1 = store.create_volume(&book_id, "第一卷".into()).unwrap();
        let ch1 = store
            .create_chapter(&book_id, Some(vol1.id.clone()), "第一章".into(), None)
            .unwrap();
        let ch1_id = ch1.id.clone();
        let book = store.get_book_tree(&book_id).unwrap();

        let root_ch = store
            .create_chapter(&book_id, None, "序章".into(), Some("序章测试正文。".into()))
            .unwrap();
        assert!(root_ch.volume_id.is_none());

        // 2. Save chapter, daily stats, snapshots & restore
        let save_res = store
            .save_chapter(
                &book_id,
                &ch1_id,
                "角色甲推开木门，组织乙的旧信仍在案头。甲别名沉默片刻。".into(),
            )
            .unwrap();
        assert!(save_res.snapshot_created);
        assert!(save_res.today_net_words > 0);

        let snaps = store.list_snapshots(&book_id, &ch1_id).unwrap();
        assert_eq!(snaps.len(), 1);

        store
            .save_chapter(&book_id, &ch1_id, "改动后的第二版内容".into())
            .unwrap();
        let restored = store
            .restore_snapshot(&book_id, &ch1_id, &snaps[0].id)
            .unwrap();
        assert!(restored.contains("角色甲"));
        assert!(store.list_snapshots(&book_id, &ch1_id).unwrap().len() >= 2);

        // 3. Entity CRUD & Aho-Corasick appearance reverse lookup
        let entity = store
            .save_entity(
                &book_id,
                SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec!["甲别名".into()],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![SummaryField {
                        label: "身份".into(),
                        value: "组织乙成员".into(),
                    }],
                    detail_markdown: "性格沉静".into(),
                    tags: vec!["标签一".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        assert_eq!(entity.icon, "user");
        let appearances = store.find_entity_appearances(&book_id, &entity.id).unwrap();
        assert_eq!(appearances.len(), 1);
        assert_eq!(appearances[0].count, 2);

        // 4. Multi-book outlines & Book/Global Notes
        assert!(book.book_outlines.is_empty());
        let first_outline = store
            .create_book_outline(&book_id, "总纲一".into())
            .unwrap();
        let first_outline_id = first_outline.id.clone();
        store
            .save_outline(
                &book_id,
                OutlineScope::Book {
                    outline_id: first_outline_id.clone(),
                },
                "全书总纲：角色甲展开调查".into(),
            )
            .unwrap();
        let second_outline = store
            .create_book_outline(&book_id, "支线总纲甲".into())
            .unwrap();
        store
            .save_outline(
                &book_id,
                OutlineScope::Book {
                    outline_id: second_outline.id.clone(),
                },
                "角色甲与组织乙的关联".into(),
            )
            .unwrap();
        assert_eq!(store.get_book_tree(&book_id).unwrap().book_outlines.len(), 2);
        store
            .update_book_outline(&book_id, &second_outline.id, "支线总纲".into())
            .unwrap();
        let book_note = store
            .save_note(SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(book_id.clone()),
                title: "对话记录".into(),
                tags: vec!["标签一".into()],
                content: "笔记测试正文".into(),
                extensions: Extensions::new(),
            })
            .unwrap();
        assert_eq!(store.list_notes(NoteScope::Book, Some(&book_id)).unwrap().len(), 1);

        // 5. Global Search (detailed occurrences) & Selective Replace (with safety snapshot)
        let matches = search_book(&store, &book_id, "角色甲", SearchScope::All, true).unwrap();
        assert!(matches.len() >= 4);
        assert!(matches.iter().all(|m| !m.occurrences.is_empty()));
        let rep = replace_in_book(
            &store,
            &book_id,
            "角色甲",
            "角色乙",
            SearchScope::Chapters,
            true,
            Some(vec![ch1_id.clone()]),
        )
        .unwrap();
        assert_eq!(rep.files_updated, 1);
        assert_eq!(rep.total_replacements, 1);
        assert!(store.read_chapter(&book_id, &ch1_id).unwrap().content.contains("角色乙"));

        store.delete_book_outline(&book_id, &second_outline.id).unwrap();
        assert_eq!(store.get_book_tree(&book_id).unwrap().book_outlines.len(), 1);

        // 6. Soft-delete Trash & Restore
        let trashed_ch = store.move_chapter_to_trash(&book_id, &root_ch.id).unwrap();
        let trashed_note = store
            .move_note_to_trash(&NoteScope::Book, Some(&book_id), &book_note.id)
            .unwrap();
        assert_eq!(store.list_trash().unwrap().len(), 2);
        store.restore_trash_item(&trashed_ch.id).unwrap();
        store.restore_trash_item(&trashed_note.id).unwrap();
        assert!(store
            .get_book_tree(&book_id)
            .unwrap()
            .chapters
            .iter()
            .any(|c| c.id == root_ch.id));

        // 7. Regex chapter split import & TXT/Markdown export
        let sample_txt = "第一章 初见\n　　第一段内容。\n\n第二章 离别\n第二段内容。";
        let preview = TextImporter.preview_split(sample_txt, None).unwrap();
        assert_eq!(preview.len(), 2);
        let imported = execute_import_txt(&store, &book_id, None, sample_txt, None, None).unwrap();
        assert_eq!(imported.len(), 2);

        let exported_txt = export_with_format(
            &store,
            &book_id,
            &ExportScope::Book,
            ExportFormat::Txt,
            &ExportOptions {
                indent_paragraphs: true,
                blank_line_between_paragraphs: true,
                include_titles: true,
                ..ExportOptions::default()
            },
        )
        .unwrap();
        assert!(exported_txt.content.contains("　　第一段内容。"));
        assert!(!exported_txt.content.contains("　　　　第一段内容。"));
        assert!(exported_txt.chapter_count >= 4);

        let exported_md = export_with_format(
            &store,
            &book_id,
            &ExportScope::Book,
            ExportFormat::Markdown,
            &ExportOptions::default(),
        )
        .unwrap();
        assert!(exported_md.content.starts_with("# 测试作品"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scope_enums_accept_camel_case_ipc_payloads() {
        let outline_book: OutlineScope =
            serde_json::from_str(r#"{"book":{"outlineId":"bo_01"}}"#).unwrap();
        assert_eq!(
            outline_book,
            OutlineScope::Book {
                outline_id: "bo_01".into()
            }
        );
        let outline_ch: OutlineScope =
            serde_json::from_str(r#"{"chapter":{"chapterId":"ch_01"}}"#).unwrap();
        assert_eq!(
            outline_ch,
            OutlineScope::Chapter {
                chapter_id: "ch_01".into()
            }
        );
        let outline_vol: OutlineScope =
            serde_json::from_str(r#"{"volume":{"volumeId":"vol_01"}}"#).unwrap();
        assert_eq!(
            outline_vol,
            OutlineScope::Volume {
                volume_id: "vol_01".into()
            }
        );

        let export_ch: ExportScope =
            serde_json::from_str(r#"{"chapter":{"chapterId":"ch_01"}}"#).unwrap();
        assert_eq!(
            export_ch,
            ExportScope::Chapter {
                chapter_id: "ch_01".into()
            }
        );
        let export_vol: ExportScope =
            serde_json::from_str(r#"{"volume":{"volumeId":"vol_01"}}"#).unwrap();
        assert_eq!(
            export_vol,
            ExportScope::Volume {
                volume_id: "vol_01".into()
            }
        );
    }

    #[test]
    fn phase3_profile_cover_reorder_stats_and_workspace_search() {
        let root = std::env::temp_dir().join(format!("paperkite_phase3_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        let ws = store.ensure_initialized().unwrap();
        assert_eq!(ws.books.len(), 0);
        let b1 = store
            .create_book("第一部作品".into(), "".into(), "测试简介".into())
            .unwrap()
            .id;
        let b2 = store
            .create_book("第二部作品".into(), "".into(), "测试简介".into())
            .unwrap()
            .id;

        // Tiny valid 1x1 PNG data URL
        let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+X2dIAAAAASUVORK5CYII=";
        let profile = store
            .save_author_profile("测试作者".into(), "专注长篇".into(), Some(tiny_png.into()), false)
            .unwrap();
        assert_eq!(profile.nickname, "测试作者");
        assert_eq!(profile.avatar_path.as_deref(), Some("assets/avatar.png"));
        assert!(profile
            .avatar_data_url
            .as_deref()
            .unwrap_or("")
            .starts_with("data:image/png;base64,"));

        let covered = store
            .set_book_cover(&b1, Some(tiny_png.into()), false)
            .unwrap();
        assert_eq!(
            covered.cover_path.as_deref(),
            Some(format!("books/{b1}/cover.png").as_str())
        );
        assert!(store
            .read_asset_data_url(&format!("books/{b1}/cover.png"))
            .unwrap()
            .is_some());

        // Manual reorder books
        let reordered = store.reorder_books(vec![b2.clone(), b1.clone()]).unwrap();
        assert_eq!(reordered.books[0].id, b2);
        assert_eq!(reordered.books[1].id, b1);

        // Save chapter with active seconds & check cross-book search + workspace stats
        let b2_ch = store
            .create_chapter(&b2, None, "第一章".into(), None)
            .unwrap()
            .id;
        store
            .save_chapter_with_duration(&b2, &b2_ch, "测试关键词出现在正文段落中。".into(), 120)
            .unwrap();

        let ws_matches = crate::search::search_workspace(&store, "关键词", SearchScope::All, false).unwrap();
        assert_eq!(ws_matches.len(), 1);
        assert_eq!(ws_matches[0].book_id, b2);

        let overview = store.get_workspace_stats().unwrap();
        assert!(overview.today_active_seconds >= 120);
        assert!(overview.total_words >= 10);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reorder_entities_notes_and_book_outlines_with_legacy_compat() {
        let root = std::env::temp_dir().join(format!("paperkite_reorder_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book_id = store
            .create_book("排序测试书".into(), "".into(), "".into())
            .unwrap()
            .id;

        // Legacy note JSON with `pinned: true` and no `order` should deserialize cleanly
        let legacy_note_json = format!(
            r#"{{
                "schemaVersion": 1,
                "id": "nt_legacy",
                "scope": "book",
                "bookId": "{book_id}",
                "title": "旧版置顶笔记",
                "tags": [],
                "pinned": true,
                "content": "旧正文",
                "createdAt": "2026-01-01T00:00:00Z",
                "updatedAt": "2026-01-01T00:00:00Z",
                "extensions": {{}}
            }}"#
        );
        let note_dir = root.join("books").join(&book_id).join("notes");
        fs::create_dir_all(&note_dir).unwrap();
        fs::write(note_dir.join("nt_legacy.json"), legacy_note_json).unwrap();

        let n1 = store
            .save_note(SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(book_id.clone()),
                title: "笔记一".into(),
                tags: vec![],
                content: "".into(),
                extensions: Extensions::new(),
            })
            .unwrap();
        let n2 = store
            .save_note(SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(book_id.clone()),
                title: "笔记二".into(),
                tags: vec![],
                content: "".into(),
                extensions: Extensions::new(),
            })
            .unwrap();
        let listed_notes = store.list_notes(NoteScope::Book, Some(&book_id)).unwrap();
        assert_eq!(listed_notes[0].id, n2.id);
        assert_eq!(listed_notes[1].id, n1.id);
        assert_eq!(listed_notes[2].id, "nt_legacy");

        let reordered_notes = store
            .reorder_notes(
                NoteScope::Book,
                Some(&book_id),
                &["nt_legacy".into(), n1.id.clone(), n2.id.clone()],
            )
            .unwrap();
        assert_eq!(reordered_notes[0].id, "nt_legacy");
        assert_eq!(reordered_notes[0].order, Some(0));
        assert_eq!(reordered_notes[2].id, n2.id);
        assert_eq!(reordered_notes[2].order, Some(2));

        // Entities: newest created appears on top, reorder persists, edit preserves order
        let e1 = store
            .save_entity(
                &book_id,
                SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "".into(),
                    tags: vec!["标签一".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        let e2 = store
            .save_entity(
                &book_id,
                SaveEntityInput {
                    id: None,
                    name: "角色乙".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "".into(),
                    tags: vec!["标签一".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        let listed_entities = store.list_entities(&book_id).unwrap();
        assert_eq!(listed_entities[0].id, e2.id);
        assert_eq!(listed_entities[1].id, e1.id);

        let reordered_entities = store
            .reorder_entities(&book_id, &[e1.id.clone(), e2.id.clone()])
            .unwrap();
        assert_eq!(reordered_entities[0].id, e1.id);
        assert_eq!(reordered_entities[0].order, Some(0));

        let edited_e1 = store
            .save_entity(
                &book_id,
                SaveEntityInput {
                    id: Some(e1.id.clone()),
                    name: "角色甲改".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "更新正文".into(),
                    tags: vec!["标签一".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        assert_eq!(edited_e1.order, Some(0));

        // Book outlines reorder
        let o1 = store.create_book_outline(&book_id, "总纲一".into()).unwrap();
        let o2 = store.create_book_outline(&book_id, "总纲二".into()).unwrap();
        let reordered_outlines = store
            .reorder_book_outlines(&book_id, &[o2.id.clone(), o1.id.clone()])
            .unwrap();
        assert_eq!(reordered_outlines[0].id, o2.id);
        assert_eq!(reordered_outlines[0].order, 0);
        assert_eq!(reordered_outlines[1].id, o1.id);
        assert_eq!(reordered_outlines[1].order, 1);

        let _ = fs::remove_dir_all(&root);
    }
}
