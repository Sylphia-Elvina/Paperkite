use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use chrono::{DateTime, Utc};

use crate::error::PaperkiteResult;
use crate::models::book::OutlineScope;
use crate::storage::snapshot::parse_outline_scope_key;
use crate::storage::validate_id;
use crate::sync::conflict::is_conflict_filename;
use crate::util::sha256_file_hex;

/// Strongly-typed target for every text/JSON document in the sync whitelist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SyncTextDocTarget {
    Chapter { book_id: String, chapter_id: String },
    Outline { book_id: String, scope: OutlineScope },
    Entity { book_id: String, entity_id: String },
    Note { book_id: String, note_id: String },
    BookMeta { book_id: String },
    DailyStats { book_id: String },
    WorkspaceIndex,
    AuthorProfile,
}

impl SyncTextDocTarget {
    pub(crate) fn book_id(&self) -> Option<&str> {
        match self {
            Self::Chapter { book_id, .. }
            | Self::Outline { book_id, .. }
            | Self::Entity { book_id, .. }
            | Self::Note { book_id, .. }
            | Self::BookMeta { book_id }
            | Self::DailyStats { book_id } => Some(book_id.as_str()),
            Self::WorkspaceIndex | Self::AuthorProfile => None,
        }
    }

    pub(crate) fn is_core_index(&self) -> bool {
        match self {
            Self::WorkspaceIndex
            | Self::AuthorProfile
            | Self::BookMeta { .. }
            | Self::DailyStats { .. } => true,
            Self::Chapter { .. }
            | Self::Outline { .. }
            | Self::Entity { .. }
            | Self::Note { .. } => false,
        }
    }

    pub(crate) fn is_structural_index(&self) -> bool {
        match self {
            Self::WorkspaceIndex | Self::BookMeta { .. } => true,
            Self::AuthorProfile
            | Self::DailyStats { .. }
            | Self::Chapter { .. }
            | Self::Outline { .. }
            | Self::Entity { .. }
            | Self::Note { .. } => false,
        }
    }
}

/// Strongly-typed target for binary image assets in the sync whitelist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SyncBinaryAssetTarget {
    Cover { book_id: String, ext: String },
    Avatar { ext: String },
}

impl SyncBinaryAssetTarget {
    pub(crate) fn book_id(&self) -> Option<&str> {
        match self {
            Self::Cover { book_id, .. } => Some(book_id.as_str()),
            Self::Avatar { .. } => None,
        }
    }
}

/// Unified strongly-typed sync path target parsed once at the boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SyncPathTarget {
    TextDoc(SyncTextDocTarget),
    BinaryAsset(SyncBinaryAssetTarget),
}

impl SyncPathTarget {
    pub(crate) fn book_id(&self) -> Option<&str> {
        match self {
            Self::TextDoc(doc) => doc.book_id(),
            Self::BinaryAsset(asset) => asset.book_id(),
        }
    }

    pub(crate) fn is_binary_asset(&self) -> bool {
        matches!(self, Self::BinaryAsset(_))
    }

    pub(crate) fn into_text_doc(self) -> Option<SyncTextDocTarget> {
        match self {
            Self::TextDoc(doc) => Some(doc),
            Self::BinaryAsset(_) => None,
        }
    }
}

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

/// Single boundary parser for every syncable workspace relative path.
pub(crate) fn parse_sync_path_target(rel_path: &str) -> Option<SyncPathTarget> {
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
        return None;
    }

    if rel_path == "workspace.json" {
        return Some(SyncPathTarget::TextDoc(SyncTextDocTarget::WorkspaceIndex));
    }
    if rel_path == "profile.json" {
        return Some(SyncPathTarget::TextDoc(SyncTextDocTarget::AuthorProfile));
    }

    let parts: Vec<&str> = rel_path.split('/').collect();
    match parts.as_slice() {
        ["assets", filename] => {
            let ext = parse_allowed_image_ext(filename, "avatar.")?;
            Some(SyncPathTarget::BinaryAsset(SyncBinaryAssetTarget::Avatar { ext }))
        }
        ["books", book_id, "book.json"] if validate_id(book_id).is_ok() => {
            Some(SyncPathTarget::TextDoc(SyncTextDocTarget::BookMeta {
                book_id: (*book_id).to_string(),
            }))
        }
        ["books", book_id, filename] if validate_id(book_id).is_ok() => {
            let ext = parse_allowed_image_ext(filename, "cover.")?;
            Some(SyncPathTarget::BinaryAsset(SyncBinaryAssetTarget::Cover {
                book_id: (*book_id).to_string(),
                ext,
            }))
        }
        ["books", book_id, "chapters", filename] if validate_id(book_id).is_ok() => {
            let chapter_id = filename.strip_suffix(".txt")?;
            validate_id(chapter_id).ok()?;
            Some(SyncPathTarget::TextDoc(SyncTextDocTarget::Chapter {
                book_id: (*book_id).to_string(),
                chapter_id: chapter_id.to_string(),
            }))
        }
        ["books", book_id, "outlines", filename] if validate_id(book_id).is_ok() => {
            let scope_key = filename.strip_suffix(".md")?;
            let scope = parse_outline_scope_key(scope_key).ok()?;
            Some(SyncPathTarget::TextDoc(SyncTextDocTarget::Outline {
                book_id: (*book_id).to_string(),
                scope,
            }))
        }
        ["books", book_id, "entities", filename] if validate_id(book_id).is_ok() => {
            let entity_id = filename.strip_suffix(".json")?;
            validate_id(entity_id).ok()?;
            Some(SyncPathTarget::TextDoc(SyncTextDocTarget::Entity {
                book_id: (*book_id).to_string(),
                entity_id: entity_id.to_string(),
            }))
        }
        ["books", book_id, "notes", filename] if validate_id(book_id).is_ok() => {
            let note_id = filename.strip_suffix(".json")?;
            validate_id(note_id).ok()?;
            Some(SyncPathTarget::TextDoc(SyncTextDocTarget::Note {
                book_id: (*book_id).to_string(),
                note_id: note_id.to_string(),
            }))
        }
        ["books", book_id, "stats", "daily-stats.json"] if validate_id(book_id).is_ok() => {
            Some(SyncPathTarget::TextDoc(SyncTextDocTarget::DailyStats {
                book_id: (*book_id).to_string(),
            }))
        }
        _ => None,
    }
}

pub(crate) fn parse_sync_text_doc_target(rel_path: &str) -> Option<SyncTextDocTarget> {
    parse_sync_path_target(rel_path).and_then(SyncPathTarget::into_text_doc)
}

pub(crate) fn is_syncable_rel_path(rel_path: &str) -> bool {
    parse_sync_path_target(rel_path).is_some()
}

fn parse_allowed_image_ext(name: &str, prefix: &str) -> Option<String> {
    let ext = name.strip_prefix(prefix)?;
    let lower = ext.to_ascii_lowercase();
    match lower.as_str() {
        "png" | "jpg" | "jpeg" | "webp" => Some(lower),
        _ => None,
    }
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

pub(crate) fn is_valid_blob_remote_key(key: &str) -> bool {
    key.strip_prefix("blobs/").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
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

    #[test]
    fn parse_sync_path_target_table_driven_covers_all_variants() {
        let valid_cases: Vec<(&str, SyncPathTarget, Option<&str>)> = vec![
            (
                "workspace.json",
                SyncPathTarget::TextDoc(SyncTextDocTarget::WorkspaceIndex),
                None,
            ),
            (
                "profile.json",
                SyncPathTarget::TextDoc(SyncTextDocTarget::AuthorProfile),
                None,
            ),
            (
                "books/bk_01/book.json",
                SyncPathTarget::TextDoc(SyncTextDocTarget::BookMeta {
                    book_id: "bk_01".into(),
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/stats/daily-stats.json",
                SyncPathTarget::TextDoc(SyncTextDocTarget::DailyStats {
                    book_id: "bk_01".into(),
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/chapters/ch_01.txt",
                SyncPathTarget::TextDoc(SyncTextDocTarget::Chapter {
                    book_id: "bk_01".into(),
                    chapter_id: "ch_01".into(),
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/outlines/book_bo_01.md",
                SyncPathTarget::TextDoc(SyncTextDocTarget::Outline {
                    book_id: "bk_01".into(),
                    scope: OutlineScope::Book {
                        outline_id: "bo_01".into(),
                    },
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/outlines/vol_vol_01.md",
                SyncPathTarget::TextDoc(SyncTextDocTarget::Outline {
                    book_id: "bk_01".into(),
                    scope: OutlineScope::Volume {
                        volume_id: "vol_01".into(),
                    },
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/outlines/chap_ch_01.md",
                SyncPathTarget::TextDoc(SyncTextDocTarget::Outline {
                    book_id: "bk_01".into(),
                    scope: OutlineScope::Chapter {
                        chapter_id: "ch_01".into(),
                    },
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/entities/ent_01.json",
                SyncPathTarget::TextDoc(SyncTextDocTarget::Entity {
                    book_id: "bk_01".into(),
                    entity_id: "ent_01".into(),
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/notes/nt_01.json",
                SyncPathTarget::TextDoc(SyncTextDocTarget::Note {
                    book_id: "bk_01".into(),
                    note_id: "nt_01".into(),
                }),
                Some("bk_01"),
            ),
            (
                "books/bk_01/cover.PNG",
                SyncPathTarget::BinaryAsset(SyncBinaryAssetTarget::Cover {
                    book_id: "bk_01".into(),
                    ext: "png".into(),
                }),
                Some("bk_01"),
            ),
            (
                "assets/avatar.webp",
                SyncPathTarget::BinaryAsset(SyncBinaryAssetTarget::Avatar {
                    ext: "webp".into(),
                }),
                None,
            ),
        ];

        for (raw, expected, expected_book) in valid_cases {
            let parsed = parse_sync_path_target(raw)
                .unwrap_or_else(|| panic!("expected valid sync target for {raw}"));
            assert_eq!(parsed, expected, "mismatch for {raw}");
            assert_eq!(parsed.book_id(), expected_book, "book_id mismatch for {raw}");
            assert_eq!(
                parse_sync_text_doc_target(raw).is_some(),
                !parsed.is_binary_asset(),
                "text doc vs binary mismatch for {raw}"
            );
        }

        let invalid_cases = [
            "",
            "/workspace.json",
            "books\\bk_01\\book.json",
            "books/bk_01/outlines/unknown_1.md",
            "books/bk_01/outlines/book_.md",
            "books/bk_01/chapters/ch_01.conflict.remote.20261228T000000.000Z.txt",
            "books/bk_01/entities/ent_01.json.corrupt.20261228T000000Z.bak",
            "books/bk_01/chapters/ch_01.txt.tmp",
            "assets/avatar.gif",
            "books/bk_01/cover.svg",
            "trash/tr_1/meta.json",
            ".paperkite/sync-state.json",
        ];
        for raw in invalid_cases {
            assert!(
                parse_sync_path_target(raw).is_none(),
                "expected invalid sync path to be rejected: {raw}"
            );
        }
    }

    #[test]
    fn static_guard_sync_modules_use_strongly_typed_path_dispatch() {
        let sync_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sync");
        let forbidden_patterns = [
            "strip_prefix(\"chap_\")",
            "strip_prefix(\"vol_\")",
            "strip_prefix(\"book_\")",
            "parts[2] == \"outlines\"",
            "parts[2] == \"chapters\"",
            "parts[2] == \"entities\"",
            "parts[2] == \"notes\"",
            "parse_outline_rel_path",
        ];

        for entry in fs::read_dir(&sync_dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if file_name == "path_filter.rs" || file_name.contains("test") {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            let prod_source = source.split("#[cfg(test)]").next().unwrap_or(&source);
            for pat in forbidden_patterns {
                assert!(
                    !prod_source.contains(pat),
                    "sync production module `{file_name}` must not use raw path string branching `{pat}`; use SyncPathTarget/SyncTextDocTarget instead"
                );
            }
        }
    }
}
