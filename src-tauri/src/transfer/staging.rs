use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::{default_schema_version, SCHEMA_VERSION};
use crate::storage::{atomic_write_bytes, atomic_write_json, read_json_file, WorkspaceStore};

use super::bundle::export_book_bundle_zip_to_path;
use super::chapters::export_text_common;
use super::{ExportFormat, ExportOptions, ExportScope};

const EXPORT_PREFS_FILE: &str = "export-prefs.json";
const STAGING_EXPIRE_SECS: u64 = 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportPrefs {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default)]
    last_export_dir: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StagedExportArtifact {
    pub staging_path: PathBuf,
    pub suggested_filename: String,
    pub mime_type: String,
    pub extension: String,
    pub item_count: usize,
    pub word_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSaveResult {
    pub saved: bool,
    pub cancelled: bool,
    pub saved_path: Option<String>,
    pub suggested_filename: String,
    pub item_count: usize,
    pub word_count: usize,
}

pub fn staging_dir(store: &WorkspaceStore) -> PathBuf {
    let base = store.root().parent().unwrap_or(store.root());
    base.join("exports-staging")
}

pub fn cleanup_stale_staging_files(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .map(|age| age > Duration::from_secs(STAGING_EXPIRE_SECS))
            .unwrap_or(false);
        if is_stale {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn build_export_artifact(
    store: &WorkspaceStore,
    book_id: &str,
    scope: &ExportScope,
    format: ExportFormat,
    options: &ExportOptions,
) -> PaperkiteResult<StagedExportArtifact> {
    let dir = staging_dir(store);
    fs::create_dir_all(&dir)?;
    cleanup_stale_staging_files(&dir);

    let staging_path = dir.join(format!("export_{}.tmp", Ulid::new()));

    match format {
        ExportFormat::PaperkiteZip => {
            if !matches!(scope, ExportScope::Book) {
                return Err(PaperkiteError::InvalidInput(
                    "书包归档 (.zip) 仅支持整书导出".into(),
                ));
            }
            let meta = export_book_bundle_zip_to_path(store, book_id, options, &staging_path)?;
            Ok(StagedExportArtifact {
                staging_path,
                suggested_filename: meta.suggested_filename,
                mime_type: "application/zip".to_string(),
                extension: "zip".to_string(),
                item_count: meta.item_count,
                word_count: meta.word_count,
            })
        }
        ExportFormat::Txt => {
            let out = export_text_common(store, book_id, scope, options, false)?;
            atomic_write_bytes(&staging_path, out.content.as_bytes())?;
            Ok(StagedExportArtifact {
                staging_path,
                suggested_filename: out.suggested_filename,
                mime_type: "text/plain".to_string(),
                extension: "txt".to_string(),
                item_count: out.chapter_count,
                word_count: out.word_count,
            })
        }
        ExportFormat::Markdown => {
            let out = export_text_common(store, book_id, scope, options, true)?;
            atomic_write_bytes(&staging_path, out.content.as_bytes())?;
            Ok(StagedExportArtifact {
                staging_path,
                suggested_filename: out.suggested_filename,
                mime_type: "text/markdown".to_string(),
                extension: "md".to_string(),
                item_count: out.chapter_count,
                word_count: out.word_count,
            })
        }
    }
}

/// Streams a staged export file to `dest_path` using a sibling temporary file + `sync_all` + rename,
/// avoiding reading the whole artifact back into memory.
pub fn copy_staged_to_destination(staging_path: &Path, dest_path: &Path) -> PaperkiteResult<()> {
    let parent = dest_path.parent().ok_or_else(|| {
        PaperkiteError::InvalidInput("无法解析目标保存目录".into())
    })?;
    fs::create_dir_all(parent)?;
    let tmp_name = format!(
        ".{}.{}.tmp",
        dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("export"),
        Ulid::new()
    );
    let tmp_path = parent.join(tmp_name);
    let copy_res = (|| -> PaperkiteResult<()> {
        let src = File::open(staging_path)?;
        let mut reader = BufReader::with_capacity(64 * 1024, src);
        let dst = File::create(&tmp_path)?;
        let mut writer = BufWriter::with_capacity(64 * 1024, dst);
        io::copy(&mut reader, &mut writer)?;
        writer.flush()?;
        let dst_file = writer
            .into_inner()
            .map_err(|e| PaperkiteError::Io(e.into_error()))?;
        dst_file.sync_all()?;
        drop(dst_file);
        if dest_path.exists() {
            let _ = fs::remove_file(dest_path);
        }
        fs::rename(&tmp_path, dest_path)?;
        Ok(())
    })();
    if copy_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
        return copy_res;
    }
    let _ = fs::remove_file(staging_path);
    Ok(())
}

pub fn remove_staging_file(staging_path: &Path) {
    let _ = fs::remove_file(staging_path);
}

/// Checks whether `path` is a direct regular file inside the controlled `exports-staging` directory.
pub fn is_controlled_staging_file(store: &WorkspaceStore, path: &Path) -> bool {
    let Ok(canonical_dir) = fs::canonicalize(staging_dir(store)) else {
        return false;
    };
    let Ok(canonical_file) = fs::canonicalize(path) else {
        return false;
    };
    canonical_file.is_file() && canonical_file.parent() == Some(canonical_dir.as_path())
}

fn export_prefs_path(store: &WorkspaceStore) -> PathBuf {
    store.root().join(".paperkite").join(EXPORT_PREFS_FILE)
}

pub fn load_last_export_dir(store: &WorkspaceStore) -> Option<PathBuf> {
    let path = export_prefs_path(store);
    let prefs: ExportPrefs = read_json_file(&path).ok()?;
    let dir = PathBuf::from(prefs.last_export_dir?);
    if dir.is_dir() {
        Some(dir)
    } else {
        None
    }
}

pub fn save_last_export_dir(store: &WorkspaceStore, dir: &Path) {
    if !dir.is_dir() {
        return;
    }
    let path = export_prefs_path(store);
    let prefs = ExportPrefs {
        schema_version: SCHEMA_VERSION,
        last_export_dir: Some(dir.to_string_lossy().to_string()),
    };
    let _ = atomic_write_json(&path, &prefs);
}
