use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::Path;
use ulid::Ulid;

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
use crate::storage::{
    allowed_image_mime_for_rel_path, base64_encode, count_novel_words, WorkspaceStore,
    MAX_IMAGE_BYTES,
};
use crate::util::{normalize_line_endings, safe_resolve_rel_path};

use super::chapters::ordered_book_chapters;
use super::structured::{render_entities_text, render_notes_text};
use super::{sanitize_filename, ExportOptions};

const BUNDLE_FORMAT_ID: &str = "paperkite-book-bundle";
const MAX_BUNDLE_UNCOMPRESSED_BYTES: u64 = 128 * 1024 * 1024;
const MAX_BUNDLE_ENTRY_COUNT: usize = 20_000;
const MAX_BUNDLE_JSON_ENTRY_BYTES: usize = 32 * 1024 * 1024;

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

pub struct ExportBundleStreamMeta {
    pub suggested_filename: String,
    pub item_count: usize,
    pub word_count: usize,
}

fn write_book_bundle_to_writer<W: Write + Seek>(
    store: &WorkspaceStore,
    book_id: &str,
    options: &ExportOptions,
    sink: W,
) -> PaperkiteResult<(ExportBundleStreamMeta, W)> {
    let book = store.get_book_tree(book_id)?;
    let ws = store.get_workspace()?;
    let summary_entry = ws.books.iter().find(|b| b.id == book_id);

    let mut writer = ZipWriter::new(sink);
    let file_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // 1. Cover (if present) - strictly constrained to this book's allowed cover path & 2 MiB cap
    let mut cover_entry = None;
    if let Some(rel) = summary_entry.and_then(|b| b.cover_path.as_deref()) {
        let expected_prefix = format!("books/{book_id}/");
        if !rel.starts_with(&expected_prefix) || allowed_image_mime_for_rel_path(rel).is_none() {
            return Err(PaperkiteError::InvalidInput(format!(
                "书籍封面路径不在允许范围内，已拒绝导出: {rel}"
            )));
        }
        let cover_disk = safe_resolve_rel_path(store.root(), rel)?;
        match std::fs::metadata(&cover_disk) {
            Ok(meta) if meta.is_file() => {
                if meta.len() > MAX_IMAGE_BYTES as u64 {
                    return Err(PaperkiteError::InvalidInput(
                        "封面图片体积超过 2 MB 安全上限，无法导出".into(),
                    ));
                }
                let ext = cover_disk
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
                    .ok_or_else(|| {
                        PaperkiteError::InvalidInput("封面图片格式不受支持".into())
                    })?;
                let zip_name = format!("cover.{ext}");
                let file = std::fs::File::open(&cover_disk)?;
                let mut bytes = Vec::with_capacity((meta.len() as usize).min(MAX_IMAGE_BYTES));
                file.take(MAX_IMAGE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)?;
                if bytes.len() > MAX_IMAGE_BYTES {
                    return Err(PaperkiteError::InvalidInput(
                        "封面图片体积超过 2 MB 安全上限，无法导出".into(),
                    ));
                }
                writer
                    .start_file(&zip_name, file_opts)
                    .map_err(|e| PaperkiteError::InvalidInput(format!("写入封面失败: {e}")))?;
                writer.write_all(&bytes)?;
                cover_entry = Some(zip_name);
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(PaperkiteError::Io(err)),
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
        let doc = store.read_chapter_with_meta(book_id, ch)?;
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
    let finished = writer
        .finish()
        .map_err(|e| PaperkiteError::InvalidInput(format!("封装书包压缩文件失败: {e}")))?;

    let suggested_filename = format!("{}.paperkite.zip", sanitize_filename(&book.title));
    Ok((
        ExportBundleStreamMeta {
            suggested_filename,
            item_count: book.chapters.len(),
            word_count: total_words,
        },
        finished,
    ))
}

pub fn export_book_bundle_zip(
    store: &WorkspaceStore,
    book_id: &str,
    options: &ExportOptions,
) -> PaperkiteResult<ExportBundleOutput> {
    let (meta, cursor) =
        write_book_bundle_to_writer(store, book_id, options, Cursor::new(Vec::new()))?;
    Ok(ExportBundleOutput {
        suggested_filename: meta.suggested_filename,
        bytes: cursor.into_inner(),
        item_count: meta.item_count,
        word_count: meta.word_count,
    })
}

/// Streams the `.paperkite.zip` bundle directly to a temporary file beside `dest_path`,
/// flushes and syncs to disk, then atomically renames into place to avoid buffering large books in RAM.
pub fn export_book_bundle_zip_to_path(
    store: &WorkspaceStore,
    book_id: &str,
    options: &ExportOptions,
    dest_path: &Path,
) -> PaperkiteResult<ExportBundleStreamMeta> {
    let parent = dest_path.parent().ok_or_else(|| {
        PaperkiteError::InvalidInput("无效的导出暂存路径".into())
    })?;
    fs::create_dir_all(parent)?;
    let tmp_path = parent.join(format!(".bundle_{}.tmp", Ulid::new()));
    let write_res = (|| -> PaperkiteResult<ExportBundleStreamMeta> {
        let file = File::create(&tmp_path)?;
        let buf_writer = BufWriter::with_capacity(64 * 1024, file);
        let (meta, mut buf_writer) =
            write_book_bundle_to_writer(store, book_id, options, buf_writer)?;
        buf_writer.flush()?;
        let inner_file = buf_writer
            .into_inner()
            .map_err(|e| PaperkiteError::Io(e.into_error()))?;
        inner_file.sync_all()?;
        drop(inner_file);
        if dest_path.exists() {
            let _ = fs::remove_file(dest_path);
        }
        fs::rename(&tmp_path, dest_path)?;
        Ok(meta)
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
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

fn read_zip_entries_safe_from_reader<R: Read + Seek>(
    reader: R,
) -> PaperkiteResult<HashMap<String, Vec<u8>>> {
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

fn read_zip_entries_safe(zip_bytes: &[u8]) -> PaperkiteResult<HashMap<String, Vec<u8>>> {
    read_zip_entries_safe_from_reader(Cursor::new(zip_bytes))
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

struct ValidatedBundle {
    manifest: BundleManifest,
    entries: HashMap<String, Vec<u8>>,
    total_words: usize,
    entities: Vec<EntityCard>,
    notes: Vec<NoteItem>,
    cover: Option<(&'static str, Vec<u8>)>,
}

fn cover_mime_for_bundle_entry(path: &str) -> PaperkiteResult<&'static str> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".png") {
        Ok("image/png")
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        Ok("image/jpeg")
    } else if lower.ends_with(".webp") {
        Ok("image/webp")
    } else {
        Err(PaperkiteError::InvalidInput(format!(
            "书包封面格式不受支持: {path}"
        )))
    }
}

fn validate_and_parse_bundle_from_entries(
    entries: HashMap<String, Vec<u8>>,
    validate_cover: bool,
    validate_entities: bool,
    validate_notes: bool,
    validate_outlines: bool,
) -> PaperkiteResult<ValidatedBundle> {
    let manifest = parse_manifest(&entries)?;

    let mut total_words = 0usize;
    for ch in &manifest.chapters {
        let bytes = entries.get(&ch.entry_path).ok_or_else(|| {
            PaperkiteError::InvalidInput(format!(
                "书包缺少清单声明的章节文件: {}",
                ch.entry_path
            ))
        })?;
        let text = String::from_utf8_lossy(bytes);
        total_words += count_novel_words(&text);
    }

    if validate_outlines {
        for bo in &manifest.book_outlines {
            if !entries.contains_key(&bo.entry_path) {
                return Err(PaperkiteError::InvalidInput(format!(
                    "书包缺少清单声明的总纲文件: {}",
                    bo.entry_path
                )));
            }
        }
        for vo in &manifest.volume_outlines {
            if !entries.contains_key(&vo.entry_path) {
                return Err(PaperkiteError::InvalidInput(format!(
                    "书包缺少清单声明的卷纲文件: {}",
                    vo.entry_path
                )));
            }
        }
        for co in &manifest.chapter_outlines {
            if !entries.contains_key(&co.entry_path) {
                return Err(PaperkiteError::InvalidInput(format!(
                    "书包缺少清单声明的章纲文件: {}",
                    co.entry_path
                )));
            }
        }
    }

    let entities = if validate_entities {
        if let Some(path) = manifest.entities_json_entry.as_deref() {
            let bytes = entries.get(path).ok_or_else(|| {
                PaperkiteError::InvalidInput(format!("书包缺少设定数据文件: {path}"))
            })?;
            if bytes.len() > MAX_BUNDLE_JSON_ENTRY_BYTES {
                return Err(PaperkiteError::InvalidInput(
                    "书包设定数据文件体积超出安全上限".into(),
                ));
            }
            serde_json::from_slice::<Vec<EntityCard>>(bytes).map_err(|e| {
                PaperkiteError::InvalidInput(format!("书包设定数据（{path}）解析失败: {e}"))
            })?
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let notes = if validate_notes {
        if let Some(path) = manifest.notes_json_entry.as_deref() {
            let bytes = entries.get(path).ok_or_else(|| {
                PaperkiteError::InvalidInput(format!("书包缺少笔记数据文件: {path}"))
            })?;
            if bytes.len() > MAX_BUNDLE_JSON_ENTRY_BYTES {
                return Err(PaperkiteError::InvalidInput(
                    "书包笔记数据文件体积超出安全上限".into(),
                ));
            }
            serde_json::from_slice::<Vec<NoteItem>>(bytes).map_err(|e| {
                PaperkiteError::InvalidInput(format!("书包笔记数据（{path}）解析失败: {e}"))
            })?
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let cover = if validate_cover {
        if let Some(cover_path) = manifest.cover_entry.as_deref() {
            let bytes = entries.get(cover_path).ok_or_else(|| {
                PaperkiteError::InvalidInput(format!("书包缺少封面文件: {cover_path}"))
            })?;
            let mime = cover_mime_for_bundle_entry(cover_path)?;
            if bytes.is_empty() {
                return Err(PaperkiteError::InvalidInput("书包封面文件为空".into()));
            }
            if bytes.len() > MAX_IMAGE_BYTES {
                return Err(PaperkiteError::InvalidInput(
                    "书包封面体积超过 2 MB 安全上限".into(),
                ));
            }
            Some((mime, bytes.clone()))
        } else {
            None
        }
    } else {
        None
    };

    Ok(ValidatedBundle {
        manifest,
        entries,
        total_words,
        entities,
        notes,
        cover,
    })
}

fn preview_from_validated(parsed: ValidatedBundle) -> ImportBookBundlePreview {
    let outline_count = parsed.manifest.book_outlines.len()
        + parsed.manifest.volume_outlines.len()
        + parsed.manifest.chapter_outlines.len();

    ImportBookBundlePreview {
        title: parsed.manifest.book.title,
        author: parsed.manifest.book.author,
        summary: parsed.manifest.book.summary,
        volume_count: parsed.manifest.volumes.len(),
        chapter_count: parsed.manifest.chapters.len(),
        total_words: parsed.total_words,
        entity_count: parsed.entities.len(),
        outline_count,
        note_count: parsed.notes.len(),
        has_cover: parsed.cover.is_some(),
    }
}

pub fn preview_import_book_bundle(zip_bytes: &[u8]) -> PaperkiteResult<ImportBookBundlePreview> {
    let entries = read_zip_entries_safe(zip_bytes)?;
    let parsed = validate_and_parse_bundle_from_entries(entries, true, true, true, true)?;
    Ok(preview_from_validated(parsed))
}

pub fn preview_import_book_bundle_from_path(
    zip_path: &Path,
) -> PaperkiteResult<ImportBookBundlePreview> {
    let file = File::open(zip_path)?;
    let reader = BufReader::with_capacity(64 * 1024, file);
    let entries = read_zip_entries_safe_from_reader(reader)?;
    let parsed = validate_and_parse_bundle_from_entries(entries, true, true, true, true)?;
    Ok(preview_from_validated(parsed))
}

pub fn execute_import_book_bundle(
    store: &WorkspaceStore,
    zip_bytes: &[u8],
    options: &ImportBookBundleOptions,
) -> PaperkiteResult<BookMeta> {
    let entries = read_zip_entries_safe(zip_bytes)?;
    let parsed = validate_and_parse_bundle_from_entries(
        entries,
        options.include_cover,
        options.include_entities,
        options.include_notes,
        options.include_outlines,
    )?;
    execute_import_validated_bundle(store, parsed, options)
}

pub fn execute_import_book_bundle_from_path(
    store: &WorkspaceStore,
    zip_path: &Path,
    options: &ImportBookBundleOptions,
) -> PaperkiteResult<BookMeta> {
    let file = File::open(zip_path)?;
    let reader = BufReader::with_capacity(64 * 1024, file);
    let entries = read_zip_entries_safe_from_reader(reader)?;
    let parsed = validate_and_parse_bundle_from_entries(
        entries,
        options.include_cover,
        options.include_entities,
        options.include_notes,
        options.include_outlines,
    )?;
    execute_import_validated_bundle(store, parsed, options)
}

fn execute_import_validated_bundle(
    store: &WorkspaceStore,
    parsed: ValidatedBundle,
    options: &ImportBookBundleOptions,
) -> PaperkiteResult<BookMeta> {

    let final_title = options
        .title_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| parsed.manifest.book.title.trim());
    let final_title = if final_title.is_empty() {
        "导入作品"
    } else {
        final_title
    };

    // Stage 2: Create book and populate all items; roll back completely on any error
    let created_book = store.create_book(
        final_title.to_string(),
        parsed.manifest.book.author.clone(),
        parsed.manifest.book.summary.clone(),
    )?;
    let book_id = created_book.id.clone();

    let populate_res = (|| -> PaperkiteResult<BookMeta> {
        // Cover
        if let Some((mime, ref cover_bytes)) = parsed.cover {
            let data_url = format!("data:{mime};base64,{}", base64_encode(cover_bytes));
            store.set_book_cover(&book_id, Some(data_url), false)?;
        }

        // Volumes
        let mut vol_id_map: HashMap<String, String> = HashMap::new();
        let mut volumes = parsed.manifest.volumes.clone();
        volumes.sort_by_key(|v| v.order);
        for vol in &volumes {
            let new_vol = store.create_volume(&book_id, vol.title.clone())?;
            if vol.collapsed {
                store.update_volume(&book_id, &new_vol.id, None, Some(true))?;
            }
            vol_id_map.insert(vol.old_id.clone(), new_vol.id);
        }

        // Chapters
        let mut ch_id_map: HashMap<String, String> = HashMap::new();
        let mut chapters = parsed.manifest.chapters.clone();
        chapters.sort_by_key(|c| c.order);
        for ch in &chapters {
            let content = parsed
                .entries
                .get(&ch.entry_path)
                .map(|bytes| String::from_utf8_lossy(bytes).to_string())
                .ok_or_else(|| {
                    PaperkiteError::InvalidInput(format!("缺少章节文件: {}", ch.entry_path))
                })?;
            let target_vol_id = ch
                .volume_old_id
                .as_deref()
                .and_then(|old| vol_id_map.get(old).cloned());
            let new_ch =
                store.create_chapter(&book_id, target_vol_id, ch.title.clone(), Some(content))?;
            ch_id_map.insert(ch.old_id.clone(), new_ch.id);
        }

        // Restore book metadata extras (status, tag orders, numbering extensions)
        let mut book = store.get_book_tree(&book_id)?;
        book.status = parsed.manifest.book.status.clone();
        if options.include_entities {
            book.entity_tag_order = parsed.manifest.book.entity_tag_order.clone();
        }
        if options.include_notes {
            book.note_tag_order = parsed.manifest.book.note_tag_order.clone();
        }
        book.extensions = parsed.manifest.book.extensions.clone();
        store.save_book_tree(&book)?;

        // Outlines
        if options.include_outlines {
            let mut book_outlines = parsed.manifest.book_outlines.clone();
            book_outlines.sort_by_key(|o| o.order);
            for bo in &book_outlines {
                let new_bo = store.create_book_outline(&book_id, bo.title.clone())?;
                if let Some(bytes) = parsed.entries.get(&bo.entry_path) {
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
            for vo in &parsed.manifest.volume_outlines {
                if let Some(new_vol_id) = vol_id_map.get(&vo.volume_old_id) {
                    if let Some(bytes) = parsed.entries.get(&vo.entry_path) {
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
            for co in &parsed.manifest.chapter_outlines {
                if let Some(new_ch_id) = ch_id_map.get(&co.chapter_old_id) {
                    if let Some(bytes) = parsed.entries.get(&co.entry_path) {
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
        if options.include_entities && !parsed.entities.is_empty() {
            let mut created_ids = Vec::with_capacity(parsed.entities.len());
            for card in parsed.entities {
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
                store.reorder_entities(&book_id, &created_ids)?;
            }
        }

        // Notes
        if options.include_notes && !parsed.notes.is_empty() {
            let mut created_ids = Vec::with_capacity(parsed.notes.len());
            for note in parsed.notes {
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
                store.reorder_notes(NoteScope::Book, Some(&book_id), &created_ids)?;
            }
        }

        store.get_book_tree(&book_id)
    })();

    if let Err(err) = populate_res {
        if let Err(rb_err) = store.rollback_created_book(&book_id) {
            crate::logging::log_backend_warn(
                "transfer",
                &format!("书包导入失败回滚新建作品出错 ({book_id}): {rb_err}"),
            );
        }
        return Err(err);
    }

    populate_res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_custom_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for (name, data) in files {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn export_bundle_rejects_disallowed_cover_path() {
        let dir = std::env::temp_dir().join(format!("pk_bundle_cover_{}", ulid::Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());
        let book = store
            .create_book("封面越界测试".into(), "作者".into(), "".into())
            .unwrap();

        // Ensure target sensitive files actually exist so get_workspace() does not strip cover_path
        std::fs::write(store.profile_path(), b"{\"nickname\":\"secret\"}").unwrap();
        std::fs::create_dir_all(store.assets_dir()).unwrap();
        std::fs::write(store.assets_dir().join("avatar.png"), b"\x89PNG").unwrap();

        // Tamper workspace.json cover_path to point to profile.json
        let mut ws = store.get_workspace().unwrap();
        ws.books[0].cover_path = Some("profile.json".into());
        store.save_workspace(&ws).unwrap();

        let err = export_book_bundle_zip(&store, &book.id, &ExportOptions::default()).unwrap_err();
        assert!(err.to_string().contains("不在允许范围内"));

        // Also reject pointing a book's cover to assets/avatar.png (wrong scope)
        let mut ws = store.get_workspace().unwrap();
        ws.books[0].cover_path = Some("assets/avatar.png".into());
        store.save_workspace(&ws).unwrap();

        let err = export_book_bundle_zip(&store, &book.id, &ExportOptions::default()).unwrap_err();
        assert!(err.to_string().contains("不在允许范围内"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_and_import_reject_corrupt_entities_and_rollback_cleanly() {
        let dir = std::env::temp_dir().join(format!("pk_bundle_bad_{}", ulid::Ulid::new()));
        let store = WorkspaceStore::new(dir.clone());

        let manifest = serde_json::json!({
            "schemaVersion": SCHEMA_VERSION,
            "format": BUNDLE_FORMAT_ID,
            "book": {
                "title": "坏书包测试",
                "author": "测试作者",
                "summary": "",
                "status": "ongoing",
                "entityTagOrder": [],
                "noteTagOrder": [],
                "extensions": {}
            },
            "volumes": [],
            "chapters": [
                {
                    "oldId": "ch_1",
                    "volumeOldId": null,
                    "title": "第一章",
                    "order": 0,
                    "entryPath": "chapters/0001_ch1.txt"
                }
            ],
            "bookOutlines": [],
            "volumeOutlines": [],
            "chapterOutlines": [],
            "coverEntry": null,
            "entitiesJsonEntry": "entities/entities.json",
            "notesJsonEntry": null
        });
        let zip_bytes = build_custom_zip(&[
            ("manifest.json", manifest.to_string().as_bytes()),
            ("chapters/0001_ch1.txt", "正文".as_bytes()),
            ("entities/entities.json", b"{not-valid-json"),
        ]);

        assert!(preview_import_book_bundle(&zip_bytes).is_err());
        assert!(execute_import_book_bundle(
            &store,
            &zip_bytes,
            &ImportBookBundleOptions::default()
        )
        .is_err());
        assert!(store.get_workspace().unwrap().books.is_empty());

        // Test Stage-2 disk write failure rollback: chapter with empty title triggers create_chapter error
        let empty_ch_manifest = serde_json::json!({
            "schemaVersion": SCHEMA_VERSION,
            "format": BUNDLE_FORMAT_ID,
            "book": {
                "title": "中途失败回滚测试",
                "author": "测试作者",
                "summary": "",
                "status": "ongoing",
                "entityTagOrder": [],
                "noteTagOrder": [],
                "extensions": {}
            },
            "volumes": [],
            "chapters": [
                {
                    "oldId": "ch_1",
                    "volumeOldId": null,
                    "title": "第一章",
                    "order": 0,
                    "entryPath": "chapters/0001_ch1.txt"
                },
                {
                    "oldId": "ch_2",
                    "volumeOldId": null,
                    "title": "   ",
                    "order": 1,
                    "entryPath": "chapters/0002_ch2.txt"
                }
            ],
            "bookOutlines": [],
            "volumeOutlines": [],
            "chapterOutlines": [],
            "coverEntry": null,
            "entitiesJsonEntry": null,
            "notesJsonEntry": null
        });
        let rollback_zip = build_custom_zip(&[
            ("manifest.json", empty_ch_manifest.to_string().as_bytes()),
            ("chapters/0001_ch1.txt", "第一章正文".as_bytes()),
            ("chapters/0002_ch2.txt", "第二章正文".as_bytes()),
        ]);

        assert!(execute_import_book_bundle(
            &store,
            &rollback_zip,
            &ImportBookBundleOptions::default()
        )
        .is_err());
        assert!(store.get_workspace().unwrap().books.is_empty());
        let books_dir_count = std::fs::read_dir(store.books_dir())
            .map(|rd| rd.count())
            .unwrap_or(0);
        assert_eq!(books_dir_count, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_bundle_export_and_path_import_roundtrip() {
        let dir = std::env::temp_dir().join(format!("pk_bundle_stream_{}", ulid::Ulid::new()));
        let store = WorkspaceStore::new(dir.join("ws"));
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("流式书包测试".into(), "作者甲".into(), "简介".into())
            .unwrap();
        store
            .create_chapter(&book.id, None, "第一章".into(), Some("正文内容甲。".into()))
            .unwrap();
        store
            .create_chapter(&book.id, None, "第二章".into(), Some("正文内容乙。".into()))
            .unwrap();

        let zip_path = dir.join("out.paperkite.zip");
        let meta = export_book_bundle_zip_to_path(
            &store,
            &book.id,
            &ExportOptions {
                include_entities: true,
                include_outlines: true,
                include_notes: true,
                ..ExportOptions::default()
            },
            &zip_path,
        )
        .unwrap();
        assert_eq!(meta.item_count, 2);
        assert!(zip_path.exists());

        let preview = preview_import_book_bundle_from_path(&zip_path).unwrap();
        assert_eq!(preview.title, "流式书包测试");
        assert_eq!(preview.chapter_count, 2);

        let imported = execute_import_book_bundle_from_path(
            &store,
            &zip_path,
            &ImportBookBundleOptions {
                title_override: Some("流式导入副本".into()),
                ..ImportBookBundleOptions::default()
            },
        )
        .unwrap();
        assert_eq!(imported.title, "流式导入副本");
        assert_eq!(imported.chapters.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
