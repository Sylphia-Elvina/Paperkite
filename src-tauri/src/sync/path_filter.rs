use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use chrono::{DateTime, Utc};

use crate::error::PaperkiteResult;
use crate::storage::snapshot::parse_outline_scope_key;
use crate::storage::validate_id;
use crate::sync::conflict::is_conflict_filename;
use crate::util::sha256_file_hex;

/// Conservative safety window so same-second filesystem edits or clock skew never hit stale hashes.
const HASH_CACHE_SAFE_AGE_SECS: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncHashCacheEntry {
    pub size: u64,
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub sha256: String,
}

pub type SyncHashCache = HashMap<String, SyncHashCacheEntry>;

#[derive(Debug, Clone)]
pub(crate) struct LocalFileSnapshot {
    pub(crate) abs_path: PathBuf,
    pub(crate) sha256: String,
    pub(crate) updated_at: DateTime<Utc>,
    pub(crate) size: u64,
}

pub(crate) fn is_binary_asset_rel_path(rel_path: &str) -> bool {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 2 && parts[0] == "assets" && parts[1].starts_with("avatar.") {
        return true;
    }
    if parts.len() == 3 && parts[0] == "books" && parts[2].starts_with("cover.") {
        return true;
    }
    false
}

pub(crate) fn is_syncable_rel_path(rel_path: &str) -> bool {
    if rel_path.is_empty()
        || rel_path.starts_with('/')
        || rel_path.contains('\\')
        || rel_path.contains(':')
        || rel_path.contains('\0')
        || rel_path.starts_with(".paperkite/")
        || rel_path == ".paperkite"
        || rel_path.starts_with("trash/")
        || rel_path == "trash"
        || rel_path.ends_with(".tmp")
        || is_conflict_filename(rel_path)
    {
        return false;
    }

    if rel_path == "workspace.json" || rel_path == "profile.json" {
        return true;
    }

    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 2 && parts[0] == "assets" && is_allowed_image_filename(parts[1], "avatar.") {
        return true;
    }
    if parts.len() == 3
        && parts[0] == "books"
        && validate_id(parts[1]).is_ok()
        && (parts[2] == "book.json" || is_allowed_image_filename(parts[2], "cover."))
    {
        return true;
    }
    if parts.len() == 4 && parts[0] == "books" && validate_id(parts[1]).is_ok() {
        return match parts[2] {
            "chapters" => parts[3]
                .strip_suffix(".txt")
                .is_some_and(|id| validate_id(id).is_ok()),
            "outlines" => parts[3]
                .strip_suffix(".md")
                .is_some_and(|key| parse_outline_scope_key(key).is_ok()),
            "entities" => parts[3]
                .strip_suffix(".json")
                .is_some_and(|id| validate_id(id).is_ok()),
            "notes" => parts[3]
                .strip_suffix(".json")
                .is_some_and(|id| validate_id(id).is_ok()),
            "stats" => parts[3] == "daily-stats.json",
            _ => false,
        };
    }

    false
}

fn is_allowed_image_filename(name: &str, prefix: &str) -> bool {
    let Some(ext) = name.strip_prefix(prefix) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp"
    )
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn walk_sync_files(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, LocalFileSnapshot>,
) -> PaperkiteResult<()> {
    walk_sync_files_with_cache(root, dir, out, None)
}

pub(crate) fn walk_sync_files_with_cache(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, LocalFileSnapshot>,
    mut cache: Option<&mut SyncHashCache>,
) -> PaperkiteResult<()> {
    let now = Utc::now();
    walk_sync_files_inner(root, dir, out, cache.as_deref_mut(), now)?;
    if let Some(map) = cache {
        map.retain(|rel, _| out.contains_key(rel));
    }
    Ok(())
}

fn walk_sync_files_inner(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, LocalFileSnapshot>,
    mut cache: Option<&mut SyncHashCache>,
    now: DateTime<Utc>,
) -> PaperkiteResult<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".paperkite" || name == "trash" || name.ends_with(".tmp") {
            continue;
        }
        if path.is_dir() {
            walk_sync_files_inner(root, &path, out, cache.as_deref_mut(), now)?;
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                let rel_posix = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                if !is_syncable_rel_path(&rel_posix) {
                    continue;
                }
                let meta = fs::metadata(&path)?;
                let file_size = meta.len();
                let modified_opt = meta.modified().ok().map(DateTime::<Utc>::from);
                let updated_at = modified_opt.unwrap_or(now);

                let cached_hit = modified_opt.and_then(|mtime| {
                    let age_secs = now.signed_duration_since(mtime).num_seconds();
                    if age_secs < HASH_CACHE_SAFE_AGE_SECS {
                        return None;
                    }
                    let entry = cache.as_deref()?.get(&rel_posix)?;
                    if entry.size == file_size
                        && entry.mtime_secs == mtime.timestamp()
                        && entry.mtime_nanos == mtime.timestamp_subsec_nanos()
                    {
                        Some(entry.sha256.clone())
                    } else {
                        None
                    }
                });

                let (sha256, size) = match cached_hit {
                    Some(hit) => (hit, file_size),
                    None => {
                        let (computed, read_len) = sha256_file_hex(&path)?;
                        if let (Some(map), Some(mtime)) = (cache.as_deref_mut(), modified_opt) {
                            map.insert(
                                rel_posix.clone(),
                                SyncHashCacheEntry {
                                    size: read_len,
                                    mtime_secs: mtime.timestamp(),
                                    mtime_nanos: mtime.timestamp_subsec_nanos(),
                                    sha256: computed.clone(),
                                },
                            );
                        }
                        (computed, read_len)
                    }
                };

                out.insert(
                    rel_posix,
                    LocalFileSnapshot {
                        abs_path: path,
                        sha256,
                        updated_at,
                        size,
                    },
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn parse_chapter_rel_path(rel_path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 4
        && parts[0] == "books"
        && parts[2] == "chapters"
        && validate_id(parts[1]).is_ok()
    {
        let ch_id = parts[3].strip_suffix(".txt")?;
        if validate_id(ch_id).is_ok() {
            return Some((parts[1].to_string(), ch_id.to_string()));
        }
    }
    None
}

pub(crate) fn parse_outline_rel_path(rel_path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 4
        && parts[0] == "books"
        && parts[2] == "outlines"
        && validate_id(parts[1]).is_ok()
    {
        let scope_key = parts[3].strip_suffix(".md")?;
        if parse_outline_scope_key(scope_key).is_ok() {
            return Some((parts[1].to_string(), scope_key.to_string()));
        }
    }
    None
}

pub(crate) fn is_valid_blob_remote_key(key: &str) -> bool {
    key.strip_prefix("blobs/").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

pub(crate) fn parse_book_entity_rel_path(rel_path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 4
        && parts[0] == "books"
        && parts[2] == "entities"
        && validate_id(parts[1]).is_ok()
    {
        let entity_id = parts[3].strip_suffix(".json")?;
        if validate_id(entity_id).is_ok() {
            return Some((parts[1].to_string(), entity_id.to_string()));
        }
    }
    None
}

pub(crate) fn parse_book_note_rel_path(rel_path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 4
        && parts[0] == "books"
        && parts[2] == "notes"
        && validate_id(parts[1]).is_ok()
    {
        let note_id = parts[3].strip_suffix(".json")?;
        if validate_id(note_id).is_ok() {
            return Some((parts[1].to_string(), note_id.to_string()));
        }
    }
    None
}

pub(crate) fn is_book_meta_path(rel_path: &str) -> Option<String> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() == 3
        && parts[0] == "books"
        && parts[2] == "book.json"
        && validate_id(parts[1]).is_ok()
    {
        return Some(parts[1].to_string());
    }
    None
}

pub(crate) fn is_daily_stats_path(rel_path: &str) -> bool {
    let parts: Vec<&str> = rel_path.split('/').collect();
    parts.len() == 4
        && parts[0] == "books"
        && validate_id(parts[1]).is_ok()
        && parts[2] == "stats"
        && parts[3] == "daily-stats.json"
}

pub(crate) fn extract_book_id_from_rel_path(rel_path: &str) -> Option<String> {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() >= 3 && parts[0] == "books" && validate_id(parts[1]).is_ok() {
        return Some(parts[1].to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::safe_resolve_rel_path as rel_to_abs;

    #[test]
    fn sync_path_filter_and_rel_to_abs_enforce_whitelist_and_safety() {
        assert!(is_syncable_rel_path("workspace.json"));
        assert!(is_syncable_rel_path("profile.json"));
        assert!(is_syncable_rel_path("assets/avatar.png"));
        assert!(is_syncable_rel_path("books/bk_1/book.json"));
        assert!(is_syncable_rel_path("books/bk_1/cover.webp"));
        assert!(is_syncable_rel_path("books/bk_1/chapters/ch_1.txt"));
        assert!(is_syncable_rel_path("books/bk_1/outlines/book_bo_01.md"));
        assert!(is_syncable_rel_path("books/bk_1/entities/ent_1.json"));
        assert!(is_syncable_rel_path("books/bk_1/notes/nt_1.json"));
        assert!(is_syncable_rel_path("books/bk_1/stats/daily-stats.json"));

        assert!(!is_syncable_rel_path(".paperkite/sync-config.json"));
        assert!(!is_syncable_rel_path("trash/tr_1/meta.json"));
        assert!(!is_syncable_rel_path("books/bk_1/chapters/ch_1.txt.tmp"));
        assert!(!is_syncable_rel_path(
            "books/bk_1/chapters/ch_1.conflict.dev1.20261221.txt"
        ));
        assert!(!is_syncable_rel_path("assets/avatar.exe"));
        assert!(!is_syncable_rel_path("books/C:/chapters/evil.txt"));
        assert!(!is_syncable_rel_path("books/D:foo/book.json"));
        assert!(!is_syncable_rel_path("books/bk_1/chapters/ch_1.txt:ads"));
        assert!(!is_syncable_rel_path("books/bk_1/chapters/ch_1.extra.txt"));
        assert!(!is_syncable_rel_path("books/bk_1/cover.foo.png"));
        assert!(!is_syncable_rel_path("books/bk_1/outlines/invalid_scope.md"));

        let root = Path::new("tmp_root");
        assert!(rel_to_abs(root, "books/bk_1/book.json").is_ok());
        assert!(rel_to_abs(root, "../escape.txt").is_err());
        assert!(rel_to_abs(root, "/abs.txt").is_err());
        assert!(rel_to_abs(root, "books\\bk_1\\book.json").is_err());
        assert!(rel_to_abs(root, "books/C:/chapters/evil.txt").is_err());
        assert!(rel_to_abs(root, "books/bk_1/chapters/ch_1.txt:ads").is_err());
    }

    #[test]
    fn walk_sync_files_with_cache_skips_same_second_and_hits_aged_entries() {
        let dir = std::env::temp_dir().join(format!("pk_hash_cache_{}", ulid::Ulid::new()));
        fs::create_dir_all(&dir).unwrap();
        let ws_path = dir.join("workspace.json");
        fs::write(&ws_path, br#"{"books":[]}"#).unwrap();

        let mut cache = SyncHashCache::new();
        let mut out1 = BTreeMap::new();
        walk_sync_files_with_cache(&dir, &dir, &mut out1, Some(&mut cache)).unwrap();
        let expected_hash = crate::util::sha256_hex(br#"{"books":[]}"#);
        assert_eq!(out1["workspace.json"].sha256, expected_hash);
        assert!(cache.contains_key("workspace.json"));

        // Negative test: poison cache hash while file was just modified (< 2s ago) -> must recompute, NOT trust stale cache
        if let Some(entry) = cache.get_mut("workspace.json") {
            entry.sha256 = "stale_poisoned_hash".to_string();
        }
        let mut out2 = BTreeMap::new();
        walk_sync_files_with_cache(&dir, &dir, &mut out2, Some(&mut cache)).unwrap();
        assert_eq!(out2["workspace.json"].sha256, expected_hash);

        // Positive test: when `now` is > 2s ahead of mtime, matching (size, mtime) hits cache directly
        let meta = fs::metadata(&ws_path).unwrap();
        let mtime = DateTime::<Utc>::from(meta.modified().unwrap());
        cache.insert(
            "workspace.json".to_string(),
            SyncHashCacheEntry {
                size: meta.len(),
                mtime_secs: mtime.timestamp(),
                mtime_nanos: mtime.timestamp_subsec_nanos(),
                sha256: "cached_fast_path_hash".to_string(),
            },
        );
        let mut out3 = BTreeMap::new();
        walk_sync_files_inner(
            &dir,
            &dir,
            &mut out3,
            Some(&mut cache),
            mtime + chrono::Duration::seconds(10),
        )
        .unwrap();
        assert_eq!(out3["workspace.json"].sha256, "cached_fast_path_hash");

        let _ = fs::remove_dir_all(&dir);
    }
}
