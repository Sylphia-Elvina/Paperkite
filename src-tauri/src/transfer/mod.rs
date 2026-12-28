pub mod bundle;
pub mod chapters;
pub mod staging;
pub mod structured;

use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::OutlineScope;
use crate::storage::WorkspaceStore;

pub use bundle::{
    execute_import_book_bundle, execute_import_book_bundle_from_path, export_book_bundle_zip,
    export_book_bundle_zip_to_path, preview_import_book_bundle,
    preview_import_book_bundle_from_path, ExportBundleOutput, ExportBundleStreamMeta,
    ImportBookBundleOptions, ImportBookBundlePreview,
};
pub use chapters::{
    execute_import_txt, format_paragraphs, import_txt_as_new_book, split_chapters,
    MarkdownExporter, TextImporter, TxtExporter,
};
pub use staging::{
    build_export_artifact, cleanup_stale_staging_files, copy_staged_to_destination,
    is_controlled_staging_file, load_last_export_dir, remove_staging_file, save_last_export_dir,
    staging_dir, ExportSaveResult, StagedExportArtifact,
};
pub use structured::{
    execute_import_entities, execute_import_notes, execute_import_outlines,
    preview_import_entities, preview_import_notes, preview_import_outlines, ImportBatchResult,
    ImportEntityPreview, ImportNotePreview, ImportOutlinePreview,
};

pub const DEFAULT_CHAPTER_SPLIT_PATTERN: &str =
    r"(?m)^\s*(?:第[零一二三四五六七八九十百千万两0-9]+[章回节][^\r\n]*|楔子[^\r\n]*|序章[^\r\n]*|番外[^\r\n]*)\s*$";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Txt,
    Markdown,
    PaperkiteZip,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ExportScope {
    Chapter { chapter_id: String },
    Volume { volume_id: String },
    Chapters { chapter_ids: Vec<String> },
    BookChapters,
    Book,
    Entities { entity_ids: Option<Vec<String>> },
    Outlines { scopes: Option<Vec<OutlineScope>> },
    Notes { note_ids: Option<Vec<String>> },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ImportConflictStrategy {
    #[default]
    KeepBoth,
    Overwrite,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    #[serde(default)]
    pub indent_paragraphs: bool,
    #[serde(default = "default_true")]
    pub blank_line_between_paragraphs: bool,
    #[serde(default = "default_true")]
    pub include_titles: bool,
    #[serde(default)]
    pub include_entities: bool,
    #[serde(default)]
    pub include_outlines: bool,
    #[serde(default)]
    pub include_notes: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            indent_paragraphs: false,
            blank_line_between_paragraphs: true,
            include_titles: true,
            include_entities: false,
            include_outlines: false,
            include_notes: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutput {
    pub suggested_filename: String,
    pub content: String,
    pub chapter_count: usize,
    pub word_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportChapterPreview {
    pub title: String,
    pub word_count: usize,
    pub excerpt: String,
}

/// Pluggable exporter abstraction; supports TXT & Markdown text exports,
/// with PaperkiteZip bundle and future DOCX / EPUB formats.
pub trait Exporter: Send + Sync {
    fn format(&self) -> ExportFormat;
    fn export(
        &self,
        store: &WorkspaceStore,
        book_id: &str,
        scope: &ExportScope,
        options: &ExportOptions,
    ) -> PaperkiteResult<ExportOutput>;
}

/// Pluggable importer abstraction supporting single-chapter and regex chapter splitting.
pub trait Importer: Send + Sync {
    fn preview_split(
        &self,
        raw_text: &str,
        pattern: Option<&str>,
    ) -> PaperkiteResult<Vec<ImportChapterPreview>>;
}

pub fn export_with_format(
    store: &WorkspaceStore,
    book_id: &str,
    scope: &ExportScope,
    format: ExportFormat,
    options: &ExportOptions,
) -> PaperkiteResult<ExportOutput> {
    let exporter: Box<dyn Exporter> = match format {
        ExportFormat::Txt => Box::new(TxtExporter),
        ExportFormat::Markdown => Box::new(MarkdownExporter),
        ExportFormat::PaperkiteZip => {
            return Err(PaperkiteError::InvalidInput(
                "书包归档 (.zip) 请使用 export_and_save 导出".into(),
            ))
        }
    };
    exporter.export(store, book_id, scope, options)
}

pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "paperkite_export".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use ulid::Ulid;

    use crate::models::entity::SummaryField;
    use crate::models::note::NoteScope;
    use crate::models::Extensions;
    use crate::storage::entity::SaveEntityInput;
    use crate::storage::note::SaveNoteInput;

    use super::*;

    #[test]
    fn split_chapters_preserves_first_line_fullwidth_indent() {
        let raw = "\u{feff}第一章 初遇\r\n\r\n　　第一段内容。\r\n\r\n　　第二段内容。\r\n\r\n第二章 重逢\r\n　　下一章首段。\r\n";
        let chapters = split_chapters(raw, None, "测试章节").expect("split should succeed");
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].0, "第一章 初遇");
        assert_eq!(chapters[0].1, "　　第一段内容。\n\n　　第二段内容。");
        assert_eq!(chapters[1].0, "第二章 重逢");
        assert_eq!(chapters[1].1, "　　下一章首段。");
    }

    #[test]
    fn split_chapters_preserves_indent_in_preface_and_single_chapter() {
        let with_preface = "\n  \n　　前言首段。\n\n第一章 起始\n　　正文首段。\n";
        let chapters = split_chapters(with_preface, None, "默认章").expect("split should succeed");
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0], ("前言".to_string(), "　　前言首段。".to_string()));
        assert_eq!(
            chapters[1],
            ("第一章 起始".to_string(), "　　正文首段。".to_string())
        );

        let single = "\n\n　　单章首段。\n　　单章次段。\n\n";
        let single_res = split_chapters(single, None, "导入单章").expect("split should succeed");
        assert_eq!(
            single_res,
            vec![(
                "导入单章".to_string(),
                "　　单章首段。\n　　单章次段。".to_string()
            )]
        );
    }

    #[test]
    fn structured_entities_outlines_notes_roundtrip_and_conflicts() {
        let root = std::env::temp_dir().join(format!("paperkite_transfer_struct_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("测试作品".into(), "".into(), "简介".into())
            .unwrap();
        let bid = book.id.clone();

        let vol = store.create_volume(&bid, "第一卷".into()).unwrap();
        let ch = store
            .create_chapter(&bid, Some(vol.id.clone()), "第一章 初见".into(), Some("正文".into()))
            .unwrap();

        // Entity roundtrip
        let entity = store
            .save_entity(
                &bid,
                SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec!["甲别名".into(), "小甲".into()],
                    highlight_enabled: false,
                    color_token: "place".into(),
                    summary_fields: vec![SummaryField {
                        label: "身份".into(),
                        value: "调查员".into(),
                    }],
                    detail_markdown: "角色甲的详细说明。".into(),
                    tags: vec!["标签一".into(), "标签二".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();

        let exported_ent = export_with_format(
            &store,
            &bid,
            &ExportScope::Entities {
                entity_ids: Some(vec![entity.id.clone()]),
            },
            ExportFormat::Markdown,
            &ExportOptions::default(),
        )
        .unwrap();
        assert!(exported_ent.content.contains("属性.身份: 调查员"));
        assert!(exported_ent.content.contains("词库高亮: 关闭"));

        let ent_preview =
            preview_import_entities(&store, &bid, &exported_ent.content, None).unwrap();
        assert_eq!(ent_preview.len(), 1);
        assert!(ent_preview[0].has_conflict);
        assert_eq!(ent_preview[0].field_count, 1);

        let keep_res = execute_import_entities(
            &store,
            &bid,
            &exported_ent.content,
            None,
            ImportConflictStrategy::KeepBoth,
        )
        .unwrap();
        assert_eq!(keep_res.imported_count, 1);
        let entities = store.list_entities(&bid).unwrap();
        assert_eq!(entities.len(), 2);
        let cloned = entities.iter().find(|e| e.name == "角色甲 (2)").unwrap();
        assert_eq!(cloned.icon, "user");
        assert_eq!(cloned.color_token, "place");
        assert!(!cloned.highlight_enabled);
        assert_eq!(cloned.summary_fields.len(), 1);
        assert_eq!(cloned.summary_fields[0].value, "调查员");

        // Plain external text entity fallback
        let plain_res = execute_import_entities(
            &store,
            &bid,
            "纯外部设定内容",
            Some("角色乙.txt"),
            ImportConflictStrategy::KeepBoth,
        )
        .unwrap();
        assert_eq!(plain_res.imported_count, 1);
        assert!(store.list_entities(&bid).unwrap().iter().any(|e| e.name == "角色乙"));

        // Outlines roundtrip & unmatched volume fallback to book outline
        let bo = store.create_book_outline(&bid, "主线总纲".into()).unwrap();
        store
            .save_outline(
                &bid,
                OutlineScope::Book {
                    outline_id: bo.id.clone(),
                },
                "总纲内容".into(),
            )
            .unwrap();
        store
            .save_outline(
                &bid,
                OutlineScope::Volume {
                    volume_id: vol.id.clone(),
                },
                "卷纲内容".into(),
            )
            .unwrap();
        store
            .save_outline(
                &bid,
                OutlineScope::Chapter {
                    chapter_id: ch.id.clone(),
                },
                "章纲内容".into(),
            )
            .unwrap();

        let exported_outlines = export_with_format(
            &store,
            &bid,
            &ExportScope::Outlines { scopes: None },
            ExportFormat::Markdown,
            &ExportOptions::default(),
        )
        .unwrap();
        assert_eq!(exported_outlines.chapter_count, 3);

        let extra_unmatched = format!(
            "{}\n\n\n=== 大纲：不存在的分卷 ===\n类型: 卷纲\n归属分卷: 不存在的分卷\n---\n兜底卷纲内容",
            exported_outlines.content
        );
        let outline_previews =
            preview_import_outlines(&store, &bid, &extra_unmatched, None).unwrap();
        assert_eq!(outline_previews.len(), 4);
        assert!(outline_previews[3].fallback_to_book);

        let outline_skip = execute_import_outlines(
            &store,
            &bid,
            &extra_unmatched,
            None,
            ImportConflictStrategy::Skip,
        )
        .unwrap();
        assert_eq!(outline_skip.skipped_count, 3);
        assert_eq!(outline_skip.imported_count, 1);

        // Notes roundtrip
        store
            .save_note(SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(bid.clone()),
                title: "笔记甲".into(),
                tags: vec!["标签一".into()],
                content: "笔记正文内容".into(),
                extensions: Extensions::new(),
            })
            .unwrap();
        let exported_notes = export_with_format(
            &store,
            &bid,
            &ExportScope::Notes { note_ids: None },
            ExportFormat::Markdown,
            &ExportOptions::default(),
        )
        .unwrap();
        let note_overwrite = execute_import_notes(
            &store,
            &bid,
            &exported_notes.content,
            None,
            ImportConflictStrategy::Overwrite,
        )
        .unwrap();
        assert_eq!(note_overwrite.overwritten_count, 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn book_zip_bundle_lossless_roundtrip() {
        let root = std::env::temp_dir().join(format!("paperkite_transfer_zip_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();

        let src_book = store
            .create_book("源作品".into(), "作者甲".into(), "完整简介".into())
            .unwrap();
        let bid = src_book.id.clone();

        let tiny_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+X2dIAAAAASUVORK5CYII=";
        store
            .set_book_cover(&bid, Some(tiny_png.into()), false)
            .unwrap();

        let vol = store.create_volume(&bid, "第一卷".into()).unwrap();
        let ch1 = store
            .create_chapter(&bid, Some(vol.id.clone()), "第一章".into(), Some("第一章正文。".into()))
            .unwrap();
        store
            .create_chapter(&bid, None, "序章".into(), Some("序章正文。".into()))
            .unwrap();

        let bo = store.create_book_outline(&bid, "核心总纲".into()).unwrap();
        store
            .save_outline(
                &bid,
                OutlineScope::Book { outline_id: bo.id },
                "总纲内容".into(),
            )
            .unwrap();
        store
            .save_outline(
                &bid,
                OutlineScope::Volume {
                    volume_id: vol.id.clone(),
                },
                "卷纲内容".into(),
            )
            .unwrap();
        store
            .save_outline(
                &bid,
                OutlineScope::Chapter {
                    chapter_id: ch1.id.clone(),
                },
                "章纲内容".into(),
            )
            .unwrap();

        store
            .save_entity(
                &bid,
                SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "shield".into(),
                    aliases: vec!["别名甲".into()],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![SummaryField {
                        label: "阵营".into(),
                        value: "阵营甲".into(),
                    }],
                    detail_markdown: "详述".into(),
                    tags: vec!["标签一".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();

        store
            .save_note(SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(bid.clone()),
                title: "灵感一".into(),
                tags: vec!["标签一".into()],
                content: "笔记内容".into(),
                extensions: Extensions::new(),
            })
            .unwrap();

        let zip_out = export_book_bundle_zip(
            &store,
            &bid,
            &ExportOptions {
                include_entities: true,
                include_outlines: true,
                include_notes: true,
                ..ExportOptions::default()
            },
        )
        .unwrap();

        let preview = preview_import_book_bundle(&zip_out.bytes).unwrap();
        assert_eq!(preview.title, "源作品");
        assert_eq!(preview.volume_count, 1);
        assert_eq!(preview.chapter_count, 2);
        assert_eq!(preview.entity_count, 1);
        assert_eq!(preview.outline_count, 3);
        assert_eq!(preview.note_count, 1);
        assert!(preview.has_cover);

        let imported = execute_import_book_bundle(
            &store,
            &zip_out.bytes,
            &ImportBookBundleOptions {
                title_override: Some("导入副本作品".into()),
                ..ImportBookBundleOptions::default()
            },
        )
        .unwrap();
        assert_eq!(imported.title, "导入副本作品");
        assert_eq!(imported.volumes.len(), 1);
        assert_eq!(imported.chapters.len(), 2);
        assert_eq!(imported.book_outlines.len(), 1);
        assert_eq!(store.list_entities(&imported.id).unwrap().len(), 1);
        assert_eq!(
            store
                .list_notes(NoteScope::Book, Some(&imported.id))
                .unwrap()
                .len(),
            1
        );

        let imported_vol_id = &imported.volumes[0].id;
        let vol_outline = store
            .read_outline(
                &imported.id,
                OutlineScope::Volume {
                    volume_id: imported_vol_id.clone(),
                },
            )
            .unwrap();
        assert_eq!(vol_outline.content, "卷纲内容");

        let imported_ch = imported
            .chapters
            .iter()
            .find(|c| c.title == "第一章")
            .unwrap();
        assert_eq!(
            imported_ch.volume_id.as_deref(),
            Some(imported_vol_id.as_str())
        );
        let ch_outline = store
            .read_outline(
                &imported.id,
                OutlineScope::Chapter {
                    chapter_id: imported_ch.id.clone(),
                },
            )
            .unwrap();
        assert_eq!(ch_outline.content, "章纲内容");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bundle_zip_validation_allows_dots_in_filename_and_rejects_future_schema() {
        use std::io::{Cursor, Write};
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        // 1. Filename containing `..` (not a `..` segment) is allowed.
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(
                r#"{
                    "schemaVersion": 1,
                    "format": "paperkite-book-bundle",
                    "book": { "title": "点号测试", "author": "", "summary": "", "status": "ongoing" },
                    "volumes": [],
                    "chapters": [{ "oldId": "ch_1", "volumeOldId": null, "title": "等等..", "order": 0, "entryPath": "chapters/001_等等..txt" }],
                    "bookOutlines": [],
                    "volumeOutlines": [],
                    "chapterOutlines": []
                }"#
                .as_bytes(),
            )
            .unwrap();
            zw.start_file("chapters/001_等等..txt", opts).unwrap();
            zw.write_all("正文内容".as_bytes()).unwrap();
            zw.finish().unwrap();
        }
        let preview = preview_import_book_bundle(&buf.into_inner()).unwrap();
        assert_eq!(preview.chapter_count, 1);
        assert_eq!(preview.total_words, 4);

        // 2. Path traversal segment `..` is still rejected.
        let mut bad_buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut bad_buf);
            let opts = SimpleFileOptions::default();
            zw.start_file("chapters/../evil.txt", opts).unwrap();
            zw.write_all(b"x").unwrap();
            zw.finish().unwrap();
        }
        assert!(preview_import_book_bundle(&bad_buf.into_inner()).is_err());

        // 3. Future schemaVersion > SCHEMA_VERSION is rejected.
        let mut future_buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut future_buf);
            let opts = SimpleFileOptions::default();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(
                r#"{
                    "schemaVersion": 999,
                    "format": "paperkite-book-bundle",
                    "book": { "title": "未来版本", "author": "", "summary": "", "status": "ongoing" },
                    "volumes": [],
                    "chapters": [],
                    "bookOutlines": [],
                    "volumeOutlines": [],
                    "chapterOutlines": []
                }"#
                .as_bytes(),
            )
            .unwrap();
            zw.finish().unwrap();
        }
        assert!(preview_import_book_bundle(&future_buf.into_inner()).is_err());
    }
}
