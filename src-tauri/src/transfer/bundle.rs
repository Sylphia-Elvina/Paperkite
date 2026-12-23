use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, OutlineScope};
use crate::models::workspace::BookStatus;
use crate::models::entity::EntityCard;
use crate::models::note::{NoteItem, NoteScope};
use crate::models::{default_schema_version, Extensions, SCHEMA_VERSION};
use crate::storage::entity::SaveEntityInput;
use crate::storage::note::SaveNoteInput;
use crate::storage::{base64_encode, count_novel_words, WorkspaceStore};
use crate::util::normalize_line_endings;

use super::chapters::ordered_book_chapters;
use super::structured::{render_entities_text, render_notes_text};
use super::{sanitize_filename, ExportOptions};

const BUNDLE_FORMAT_ID: &str = "paperkite-book-bundle";
const MAX_BUNDLE_UNCOMPRESSED_BYTES: u64 = 128 * 1024 * 1024;
const MAX_BUNDLE_ENTRY_COUNT: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleManifest {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    format: String,
    book: BundleBookInfo,
    #[serde(default)]
    volumes: Vec<BundleVolumeEntry>,
    #[serde(default)]
    chapters: Vec<BundleChapterEntry>,
    #[serde(default)]
    book_outlines: Vec<BundleBookOutlineEntry>,
    #[serde(default)]
    volume_outlines: Vec<BundleVolumeOutlineEntry>,
    #[serde(default)]
    chapter_outlines: Vec<BundleChapterOutlineEntry>,
    #[serde(default)]
    cover_entry: Option<String>,
    #[serde(default)]
    entities_json_entry: Option<String>,
    #[serde(default)]
    notes_json_entry: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleBookInfo {
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    status: BookStatus,
    #[serde(default)]
    entity_tag_order: Vec<String>,
    #[serde(default)]
    note_tag_order: Vec<String>,
    #[serde(default)]
    extensions: Extensions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleVolumeEntry {
    old_id: String,
    title: String,
    order: i32,
    #[serde(default)]
    collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleChapterEntry {
    old_id: String,
    volume_old_id: Option<String>,
    title: String,
    order: i32,
    entry_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleBookOutlineEntry {
    title: String,
    order: i32,
    entry_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleVolumeOutlineEntry {
    volume_old_id: String,
    entry_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleChapterOutlineEntry {
    chapter_old_id: String,
    entry_path: String,
}

#[derive(Debug, Clone)]
pub struct ExportBundleOutput {
    pub suggested_filename: String,
    pub bytes: Vec<u8>,
    pub item_count: usize,
    pub word_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBookBundlePreview {
    pub title: String,
    pub author: String,
    pub summary: String,
    pub volume_count: usize,
    pub chapter_count: usize,
    pub total_words: usize,
    pub entity_count: usize,
    pub outline_count: usize,
    pub note_count: usize,
    pub has_cover: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBookBundleOptions {
    #[serde(default)]
    pub title_override: Option<String>,
    #[serde(default = "default_true")]
    pub include_entities: bool,
    #[serde(default = "default_true")]
    pub include_outlines: bool,
    #[serde(default = "default_true")]
    pub include_notes: bool,
    #[serde(default = "default_true")]
    pub include_cover: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ImportBookBundleOptions {
    fn default() -> Self {
        Self {
            title_override: None,
            include_entities: true,
            include_outlines: true,
            include_notes: true,
            include_cover: true,
        }
    }
}

pub fn export_book_bundle_zip(
    store: &WorkspaceStore,
    book_id: &str,
    options: &ExportOptions,
) -> PaperkiteResult<ExportBundleOutput> {
    let book = store.get_book_tree(book_id)?;
    let ws = store.get_workspace()?;
    let summary_entry = ws.books.iter().find(|b| b.id == book_id);

    let mut cursor = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(&mut cursor);
    let file_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // 1. Cover (if present)
    let mut cover_entry = None;
    if let Some(rel) = summary_entry.and_then(|b| b.cover_path.as_deref()) {
        let cover_disk = store.root().join(rel);
        if cover_disk.is_file() {
            let ext = cover_disk
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png")
                .to_lowercase();
            let zip_name = format!("cover.{ext}");
            let bytes = std::fs::read(&cover_disk)?;
            writer
                .start_file(&zip_name, file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入封面失败: {e}")))?;
            writer.write_all(&bytes)?;
            cover_entry = Some(zip_name);
        }
    }

    // 2. Volumes & Chapters
    let mut volumes = book.volumes.clone();
    volumes.sort_by_key(|v| v.order);
    let volume_entries: Vec<BundleVolumeEntry> = volumes
        .iter()
        .map(|v| BundleVolumeEntry {
            old_id: v.id.clone(),
            title: v.title.clone(),
            order: v.order,
            collapsed: v.collapsed,
        })
        .collect();

    let ordered_chapters = ordered_book_chapters(&book);
    let mut chapter_entries = Vec::with_capacity(ordered_chapters.len());
    let mut total_words = 0usize;

    for (idx, ch) in ordered_chapters.iter().enumerate() {
        let doc = store.read_chapter(book_id, &ch.id)?;
        let content = normalize_line_endings(&doc.content);
        total_words += count_novel_words(&content);
        let safe = sanitize_filename(&ch.title);
        let zip_path = format!("chapters/{:04}_{}.txt", idx + 1, safe);
        writer
            .start_file(&zip_path, file_opts)
            .map_err(|e| PaperkiteError::InvalidInput(format!("写入章节失败: {e}")))?;
        writer.write_all(content.as_bytes())?;
        chapter_entries.push(BundleChapterEntry {
            old_id: ch.id.clone(),
            volume_old_id: ch.volume_id.clone(),
            title: ch.title.clone(),
            order: ch.order,
            entry_path: zip_path,
        });
    }

    // 3. Outlines (optional)
    let mut book_outline_entries = Vec::new();
    let mut volume_outline_entries = Vec::new();
    let mut chapter_outline_entries = Vec::new();

    if options.include_outlines {
        let mut book_outlines = book.book_outlines.clone();
        book_outlines.sort_by_key(|o| o.order);
        for (idx, bo) in book_outlines.iter().enumerate() {
            let doc = store.read_outline(
                book_id,
                OutlineScope::Book {
                    outline_id: bo.id.clone(),
                },
            )?;
            let content = normalize_line_endings(&doc.content);
            let safe = sanitize_filename(&bo.title);
            let zip_path = format!("outlines/book/{:03}_{}.md", idx + 1, safe);
            writer
                .start_file(&zip_path, file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入总纲失败: {e}")))?;
            writer.write_all(content.as_bytes())?;
            book_outline_entries.push(BundleBookOutlineEntry {
                title: bo.title.clone(),
                order: bo.order,
                entry_path: zip_path,
            });
        }

        for (idx, vol) in volumes.iter().enumerate() {
            let doc = store.read_outline(
                book_id,
                OutlineScope::Volume {
                    volume_id: vol.id.clone(),
                },
            )?;
            let content = normalize_line_endings(&doc.content);
            if content.trim().is_empty() {
                continue;
            }
            let safe = sanitize_filename(&vol.title);
            let zip_path = format!("outlines/volume/{:03}_{}.md", idx + 1, safe);
            writer
                .start_file(&zip_path, file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入卷纲失败: {e}")))?;
            writer.write_all(content.as_bytes())?;
            volume_outline_entries.push(BundleVolumeOutlineEntry {
                volume_old_id: vol.id.clone(),
                entry_path: zip_path,
            });
        }

        for (idx, ch) in ordered_chapters.iter().enumerate() {
            let doc = store.read_outline(
                book_id,
                OutlineScope::Chapter {
                    chapter_id: ch.id.clone(),
                },
            )?;
            let content = normalize_line_endings(&doc.content);
            if content.trim().is_empty() {
                continue;
            }
            let safe = sanitize_filename(&ch.title);
            let zip_path = format!("outlines/chapter/{:04}_{}.md", idx + 1, safe);
            writer
                .start_file(&zip_path, file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入章纲失败: {e}")))?;
            writer.write_all(content.as_bytes())?;
            chapter_outline_entries.push(BundleChapterOutlineEntry {
                chapter_old_id: ch.id.clone(),
                entry_path: zip_path,
            });
        }
    }

    // 4. Entities (optional: lossless json + human-readable md)
    let mut entities_json_entry = None;
    if options.include_entities {
        let entities = store.list_entities(book_id)?;
        if !entities.is_empty() {
            let json_bytes = serde_json::to_vec_pretty(&entities)?;
            let json_path = "entities/entities.json".to_string();
            writer
                .start_file(&json_path, file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入设定数据失败: {e}")))?;
            writer.write_all(&json_bytes)?;
            entities_json_entry = Some(json_path);

            let readable = render_entities_text(&entities);
            writer
                .start_file("entities/设定集.md", file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入可读设定集失败: {e}")))?;
            writer.write_all(readable.as_bytes())?;
        }
    }

    // 5. Notes (optional: lossless json + human-readable md)
    let mut notes_json_entry = None;
    if options.include_notes {
        let notes = store.list_notes(NoteScope::Book, Some(book_id))?;
        if !notes.is_empty() {
            let json_bytes = serde_json::to_vec_pretty(&notes)?;
            let json_path = "notes/notes.json".to_string();
            writer
                .start_file(&json_path, file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入笔记数据失败: {e}")))?;
            writer.write_all(&json_bytes)?;
            notes_json_entry = Some(json_path);

            let readable = render_notes_text(&notes);
            writer
                .start_file("notes/笔记.md", file_opts)
                .map_err(|e| PaperkiteError::InvalidInput(format!("写入可读笔记失败: {e}")))?;
            writer.write_all(readable.as_bytes())?;
        }
    }

    // 6. Manifest
    let manifest = BundleManifest {
        schema_version: SCHEMA_VERSION,
        format: BUNDLE_FORMAT_ID.to_string(),
        book: BundleBookInfo {
            title: book.title.clone(),
            author: book.author.clone(),
            summary: book.summary.clone(),
            status: book.status.clone(),
            entity_tag_order: book.entity_tag_order.clone(),
            note_tag_order: book.note_tag_order.clone(),
            extensions: book.extensions.clone(),
        },
        volumes: volume_entries,
        chapters: chapter_entries,
        book_outlines: book_outline_entries,
        volume_outlines: volume_outline_entries,
        chapter_outlines: chapter_outline_entries,
        cover_entry,
        entities_json_entry,
        notes_json_entry,
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    writer
        .start_file("manifest.json", file_opts)
        .map_err(|e| PaperkiteError::InvalidInput(format!("写入书包清单失败: {e}")))?;
    writer.write_all(&manifest_bytes)?;
    writer
        .finish()
        .map_err(|e| PaperkiteError::InvalidInput(format!("封装书包压缩文件失败: {e}")))?;

    let suggested_filename = format!("{}.paperkite.zip", sanitize_filename(&book.title));
    Ok(ExportBundleOutput {
        suggested_filename,
        bytes: cursor.into_inner(),
        item_count: book.chapters.len(),
        word_count: total_words,
    })
}

fn validate_zip_entry_path(path: &str) -> PaperkiteResult<()> {
    if path.is_empty() || path.starts_with('/') || path.starts_with('\\') || path.contains(':') {
        return Err(PaperkiteError::InvalidInput(format!(
            "书包包含非法路径: {path}"
        )));
    }
    for seg in path.split(|c| c == '/' || c == '\\') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PaperkiteError::InvalidInput(format!(
                "书包包含非法路径片段: {path}"
            )));
        }
    }
    Ok(())
}

fn read_zip_entries_safe(zip_bytes: &[u8]) -> PaperkiteResult<HashMap<String, Vec<u8>>> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| PaperkiteError::InvalidInput(format!("无法解析压缩包文件: {e}")))?;

    if archive.len() > MAX_BUNDLE_ENTRY_COUNT {
        return Err(PaperkiteError::InvalidInput("压缩包条目数量超出安全上限".into()));
    }

    let mut total_uncompressed: u64 = 0;
    let mut entries = HashMap::with_capacity(archive.len());

    for idx in 0..archive.len() {
        let mut file = archive
            .by_index(idx)
            .map_err(|e| PaperkiteError::InvalidInput(format!("读取压缩包条目失败: {e}")))?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().replace('\\', "/");
        validate_zip_entry_path(&name)?;

        let mut buf = Vec::new();
        let remaining = MAX_BUNDLE_UNCOMPRESSED_BYTES.saturating_sub(total_uncompressed);
        let mut limited = (&mut file).take(remaining + 1);
        limited.read_to_end(&mut buf)?;
        total_uncompressed = total_uncompressed.saturating_add(buf.len() as u64);
        if total_uncompressed > MAX_BUNDLE_UNCOMPRESSED_BYTES {
            return Err(PaperkiteError::InvalidInput("压缩包解压体积超出安全上限".into()));
        }
        entries.insert(name, buf);
    }

    Ok(entries)
}

fn parse_manifest(entries: &HashMap<String, Vec<u8>>) -> PaperkiteResult<BundleManifest> {
    let raw = entries
        .get("manifest.json")
        .ok_or_else(|| PaperkiteError::InvalidInput("压缩包不是有效的 Paperkite 书包（缺少 manifest.json）".into()))?;
    let manifest: BundleManifest = serde_json::from_slice(raw)
        .map_err(|e| PaperkiteError::InvalidInput(format!("书包清单格式无效: {e}")))?;
    if manifest.format != BUNDLE_FORMAT_ID {
        return Err(PaperkiteError::InvalidInput(
            "不支持的书包格式标识".into(),
        ));
    }
    if manifest.schema_version > SCHEMA_VERSION {
        return Err(PaperkiteError::UnsupportedSchemaVersion {
            found: manifest.schema_version,
            supported: SCHEMA_VERSION,
        });
    }
    Ok(manifest)
}

pub fn preview_import_book_bundle(zip_bytes: &[u8]) -> PaperkiteResult<ImportBookBundlePreview> {
    let entries = read_zip_entries_safe(zip_bytes)?;
    let manifest = parse_manifest(&entries)?;

    let mut total_words = 0usize;
    for ch in &manifest.chapters {
        if let Some(bytes) = entries.get(&ch.entry_path) {
            let text = String::from_utf8_lossy(bytes);
            total_words += count_novel_words(&text);
        }
    }

    let entity_count = manifest
        .entities_json_entry
        .as_deref()
        .and_then(|p| entries.get(p))
        .and_then(|bytes| serde_json::from_slice::<Vec<EntityCard>>(bytes).ok())
        .map(|v| v.len())
        .unwrap_or(0);

    let note_count = manifest
        .notes_json_entry
        .as_deref()
        .and_then(|p| entries.get(p))
        .and_then(|bytes| serde_json::from_slice::<Vec<NoteItem>>(bytes).ok())
        .map(|v| v.len())
        .unwrap_or(0);

    let outline_count = manifest.book_outlines.len()
        + manifest.volume_outlines.len()
        + manifest.chapter_outlines.len();

    let has_cover = manifest
        .cover_entry
        .as_deref()
        .map(|p| entries.contains_key(p))
        .unwrap_or(false);

    Ok(ImportBookBundlePreview {
        title: manifest.book.title,
        author: manifest.book.author,
        summary: manifest.book.summary,
        volume_count: manifest.volumes.len(),
        chapter_count: manifest.chapters.len(),
        total_words,
        entity_count,
        outline_count,
        note_count,
        has_cover,
    })
}

pub fn execute_import_book_bundle(
    store: &WorkspaceStore,
    zip_bytes: &[u8],
    options: &ImportBookBundleOptions,
) -> PaperkiteResult<BookMeta> {
    let entries = read_zip_entries_safe(zip_bytes)?;
    let manifest = parse_manifest(&entries)?;

    let final_title = options
        .title_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| manifest.book.title.trim());
    let final_title = if final_title.is_empty() {
        "导入作品"
    } else {
        final_title
    };

    let created_book = store.create_book(
        final_title.to_string(),
        manifest.book.author.clone(),
        manifest.book.summary.clone(),
    )?;
    let book_id = created_book.id.clone();

    // Cover
    if options.include_cover {
        if let Some(cover_path) = manifest.cover_entry.as_deref() {
            if let Some(cover_bytes) = entries.get(cover_path) {
                let mime = if cover_path.ends_with(".jpg") || cover_path.ends_with(".jpeg") {
                    "image/jpeg"
                } else if cover_path.ends_with(".webp") {
                    "image/webp"
                } else {
                    "image/png"
                };
                let data_url = format!("data:{mime};base64,{}", base64_encode(cover_bytes));
                let _ = store.set_book_cover(&book_id, Some(data_url), false);
            }
        }
    }

    // Volumes
    let mut vol_id_map: HashMap<String, String> = HashMap::new();
    let mut volumes = manifest.volumes.clone();
    volumes.sort_by_key(|v| v.order);
    for vol in &volumes {
        let new_vol = store.create_volume(&book_id, vol.title.clone())?;
        if vol.collapsed {
            let _ = store.update_volume(&book_id, &new_vol.id, None, Some(true));
        }
        vol_id_map.insert(vol.old_id.clone(), new_vol.id);
    }

    // Chapters
    let mut ch_id_map: HashMap<String, String> = HashMap::new();
    let mut chapters = manifest.chapters.clone();
    chapters.sort_by_key(|c| c.order);
    for ch in &chapters {
        let content = entries
            .get(&ch.entry_path)
            .map(|bytes| String::from_utf8_lossy(bytes).to_string())
            .unwrap_or_default();
        let target_vol_id = ch
            .volume_old_id
            .as_deref()
            .and_then(|old| vol_id_map.get(old).cloned());
        let new_ch = store.create_chapter(&book_id, target_vol_id, ch.title.clone(), Some(content))?;
        ch_id_map.insert(ch.old_id.clone(), new_ch.id);
    }

    // Restore book metadata extras (status, tag orders, numbering extensions)
    let mut book = store.get_book_tree(&book_id)?;
    book.status = manifest.book.status.clone();
    if options.include_entities {
        book.entity_tag_order = manifest.book.entity_tag_order.clone();
    }
    if options.include_notes {
        book.note_tag_order = manifest.book.note_tag_order.clone();
    }
    book.extensions = manifest.book.extensions.clone();
    store.save_book_tree(&book)?;

    // Outlines
    if options.include_outlines {
        let mut book_outlines = manifest.book_outlines.clone();
        book_outlines.sort_by_key(|o| o.order);
        for bo in &book_outlines {
            let new_bo = store.create_book_outline(&book_id, bo.title.clone())?;
            if let Some(bytes) = entries.get(&bo.entry_path) {
                let text = String::from_utf8_lossy(bytes).to_string();
                store.save_outline_internal(
                    &book_id,
                    OutlineScope::Book {
                        outline_id: new_bo.id,
                    },
                    text,
                    false,
                )?;
            }
        }
        for vo in &manifest.volume_outlines {
            if let Some(new_vol_id) = vol_id_map.get(&vo.volume_old_id) {
                if let Some(bytes) = entries.get(&vo.entry_path) {
                    let text = String::from_utf8_lossy(bytes).to_string();
                    store.save_outline_internal(
                        &book_id,
                        OutlineScope::Volume {
                            volume_id: new_vol_id.clone(),
                        },
                        text,
                        false,
                    )?;
                }
            }
        }
        for co in &manifest.chapter_outlines {
            if let Some(new_ch_id) = ch_id_map.get(&co.chapter_old_id) {
                if let Some(bytes) = entries.get(&co.entry_path) {
                    let text = String::from_utf8_lossy(bytes).to_string();
                    store.save_outline_internal(
                        &book_id,
                        OutlineScope::Chapter {
                            chapter_id: new_ch_id.clone(),
                        },
                        text,
                        false,
                    )?;
                }
            }
        }
    }

    // Entities
    if options.include_entities {
        if let Some(path) = manifest.entities_json_entry.as_deref() {
            if let Some(bytes) = entries.get(path) {
                let entities: Vec<EntityCard> = serde_json::from_slice(bytes)?;
                let mut created_ids = Vec::with_capacity(entities.len());
                for card in entities {
                    let saved = store.save_entity(
                        &book_id,
                        SaveEntityInput {
                            id: None,
                            name: card.name,
                            icon: card.icon,
                            aliases: card.aliases,
                            highlight_enabled: card.highlight_enabled,
                            color_token: card.color_token,
                            summary_fields: card.summary_fields,
                            detail_markdown: card.detail_markdown,
                            tags: card.tags,
                            extensions: card.extensions,
                        },
                    )?;
                    created_ids.push(saved.id);
                }
                if !created_ids.is_empty() {
                    let _ = store.reorder_entities(&book_id, &created_ids);
                }
            }
        }
    }

    // Notes
    if options.include_notes {
        if let Some(path) = manifest.notes_json_entry.as_deref() {
            if let Some(bytes) = entries.get(path) {
                let notes: Vec<NoteItem> = serde_json::from_slice(bytes)?;
                let mut created_ids = Vec::with_capacity(notes.len());
                for note in notes {
                    let saved = store.save_note(SaveNoteInput {
                        id: None,
                        scope: NoteScope::Book,
                        book_id: Some(book_id.clone()),
                        title: note.title,
                        tags: note.tags,
                        content: note.content,
                        extensions: note.extensions,
                    })?;
                    created_ids.push(saved.id);
                }
                if !created_ids.is_empty() {
                    let _ = store.reorder_notes(NoteScope::Book, Some(&book_id), &created_ids);
                }
            }
        }
    }

    store.get_book_tree(&book_id)
}
