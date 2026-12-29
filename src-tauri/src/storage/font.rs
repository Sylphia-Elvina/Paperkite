use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::{Extensions, SCHEMA_VERSION};
use crate::storage::{
    atomic_write_bytes, atomic_write_json, read_json_file, rename_replace_with_retry,
};

pub const MAX_CUSTOM_FONT_BYTES: usize = 32 * 1024 * 1024;
const MIN_CUSTOM_FONT_BYTES: usize = 12;
const MIN_WOFF2_HEADER_BYTES: usize = 48;
const MAX_SFNT_TABLES: usize = 256;
const MAX_WOFF2_TRAILING_PADDING: usize = 3;
const PENDING_CANDIDATE_TTL: Duration = Duration::from_secs(300);
const META_FILE_NAME: &str = "meta.json";
const ALLOWED_FORMATS: [&str; 3] = ["ttf", "otf", "woff2"];

// Lock order: always acquire FONT_IO_LOCK before PENDING_FONT_CANDIDATE.
static FONT_IO_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static PENDING_FONT_CANDIDATE: OnceLock<Mutex<Option<PendingCustomFont>>> = OnceLock::new();

struct PendingCustomFont {
    token: String,
    display_name: String,
    format: &'static str,
    size_bytes: u64,
    staging_path: PathBuf,
    created_at: Instant,
}

fn lock_font_io() -> std::sync::MutexGuard<'static, ()> {
    FONT_IO_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn lock_pending_candidate() -> std::sync::MutexGuard<'static, Option<PendingCustomFont>> {
    PENDING_FONT_CANDIDATE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomFontInfo {
    pub schema_version: u32,
    pub display_name: String,
    pub file_name: String,
    pub format: String,
    pub size_bytes: u64,
    pub updated_at: String,
    #[serde(default)]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PickCustomFontCandidateResult {
    pub picked: bool,
    pub cancelled: bool,
    pub token: Option<String>,
    pub display_name: Option<String>,
    pub format: Option<String>,
    pub size_bytes: Option<u64>,
}

fn is_valid_sfnt_flavor(magic: &[u8]) -> bool {
    magic == [0x00, 0x01, 0x00, 0x00] || magic == b"true" || magic == b"OTTO"
}

/// Validates font binary magic bytes, basic SFNT/WOFF2 header structure, and size limit.
/// Rejects spoofed extensions, empty/truncated headers, font collections (.ttc), and oversized binaries.
pub fn validate_font_bytes(bytes: &[u8]) -> PaperkiteResult<&'static str> {
    if bytes.len() < MIN_CUSTOM_FONT_BYTES {
        return Err(PaperkiteError::InvalidInput(
            "字体文件无效或已损坏，无法导入".into(),
        ));
    }
    if bytes.len() > MAX_CUSTOM_FONT_BYTES {
        return Err(PaperkiteError::InvalidInput(
            "字体文件体积超过 32 MB 上限，无法导入".into(),
        ));
    }

    let magic = &bytes[..4];
    if magic == [0x00, 0x01, 0x00, 0x00] || magic == b"true" || magic == b"OTTO" {
        let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        if num_tables == 0 || num_tables > MAX_SFNT_TABLES {
            return Err(PaperkiteError::InvalidInput(
                "字体表头结构无效或已损坏，无法导入".into(),
            ));
        }
        let required_len = 12usize.saturating_add(num_tables.saturating_mul(16));
        if bytes.len() < required_len {
            return Err(PaperkiteError::InvalidInput(
                "字体文件不完整或已截断，无法导入".into(),
            ));
        }
        return Ok(if magic == b"OTTO" { "otf" } else { "ttf" });
    }

    if magic == b"wOF2" {
        if bytes.len() < MIN_WOFF2_HEADER_BYTES {
            return Err(PaperkiteError::InvalidInput(
                "WOFF2 字体文件头不完整或已损坏，无法导入".into(),
            ));
        }
        let flavor = &bytes[4..8];
        if !is_valid_sfnt_flavor(flavor) {
            return Err(PaperkiteError::InvalidInput(
                "不支持的 WOFF2 字体格式，请选择标准字体文件".into(),
            ));
        }
        let declared_len = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let num_tables = u16::from_be_bytes([bytes[12], bytes[13]]) as usize;
        if declared_len < MIN_WOFF2_HEADER_BYTES
            || declared_len > bytes.len()
            || bytes.len().saturating_sub(declared_len) > MAX_WOFF2_TRAILING_PADDING
            || num_tables == 0
            || num_tables > MAX_SFNT_TABLES
        {
            return Err(PaperkiteError::InvalidInput(
                "WOFF2 字体结构无效或已截断，无法导入".into(),
            ));
        }
        return Ok("woff2");
    }

    Err(PaperkiteError::InvalidInput(
        "不支持的字体格式，请选择有效的 .ttf、.otf 或 .woff2 字体文件".into(),
    ))
}

fn is_allowed_font_file_name_for_format(name: &str, format: &str) -> bool {
    if !ALLOWED_FORMATS.contains(&format) {
        return false;
    }
    let legacy = format!("custom-font.{format}");
    if name == legacy {
        return true;
    }
    let suffix = format!(".{format}");
    let Some(stem) = name
        .strip_prefix("custom-font-")
        .and_then(|rest| rest.strip_suffix(&suffix))
    else {
        return false;
    };
    stem.len() == 26 && stem.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_any_managed_font_file_name(name: &str) -> bool {
    ALLOWED_FORMATS
        .iter()
        .any(|fmt| is_allowed_font_file_name_for_format(name, fmt))
}

fn is_pending_candidate_file_name(name: &str) -> bool {
    name.starts_with(".pending-") && name.ends_with(".tmp")
}

fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

fn sanitize_display_name(raw_name: Option<&str>, format: &str) -> String {
    let candidate = raw_name
        .and_then(|raw| raw.rsplit(['/', '\\']).next())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c) && *c != '/' && *c != '\\')
        .collect::<String>();
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return format!("custom-font.{format}");
    }
    trimmed.chars().take(120).collect()
}

fn clear_pending_slot_unlocked(slot: &mut Option<PendingCustomFont>) {
    if let Some(prev) = slot.take() {
        let _ = fs::remove_file(&prev.staging_path);
    }
}

fn read_validated_meta_unlocked(fonts_dir: &Path) -> PaperkiteResult<Option<CustomFontInfo>> {
    let meta_path = fonts_dir.join(META_FILE_NAME);
    if !meta_path.is_file() {
        return Ok(None);
    }
    let info: CustomFontInfo = match read_json_file(&meta_path) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    if !is_allowed_font_file_name_for_format(&info.file_name, &info.format) {
        return Ok(None);
    }
    let font_path = fonts_dir.join(&info.file_name);
    let Ok(meta) = fs::metadata(&font_path) else {
        return Ok(None);
    };
    if !meta.is_file()
        || meta.len() < MIN_CUSTOM_FONT_BYTES as u64
        || meta.len() > MAX_CUSTOM_FONT_BYTES as u64
        || meta.len() != info.size_bytes
    {
        return Ok(None);
    }
    Ok(Some(info))
}

fn cleanup_other_managed_fonts_unlocked(fonts_dir: &Path, keep_file_name: Option<&str>) {
    let Ok(entries) = fs::read_dir(fonts_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if keep_file_name == Some(name.as_str()) || !is_any_managed_font_file_name(&name) {
            continue;
        }
        let stale_path = entry.path();
        if let Err(err) = fs::remove_file(&stale_path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                crate::logging::log_backend_error(
                    "FONT_CLEANUP_WARN",
                    &format!("清理旧自定义字体失败 ({}): {}", stale_path.display(), err),
                );
            }
        }
    }
}

/// Returns locally installed custom font metadata if both `meta.json` and the font binary exist.
pub fn get_custom_font_info(fonts_dir: &Path) -> PaperkiteResult<Option<CustomFontInfo>> {
    let _guard = lock_font_io();
    read_validated_meta_unlocked(fonts_dir)
}

/// Validates and stages a picked font file to a controlled `.pending-<ulid>.tmp` file under
/// `<appDataRoot>/fonts/` so the frontend rendering engine can verify it with `FontFace.load()`
/// before committing — avoiding holding up to 32 MiB resident in memory or cloning buffers.
pub fn prepare_custom_font_candidate_from_path(
    fonts_dir: &Path,
    source_path: &Path,
    display_name_override: Option<&str>,
) -> PaperkiteResult<PickCustomFontCandidateResult> {
    let meta = fs::metadata(source_path)?;
    if !meta.is_file() {
        return Err(PaperkiteError::InvalidInput("所选路径不是有效文件".into()));
    }
    if meta.len() > MAX_CUSTOM_FONT_BYTES as u64 {
        return Err(PaperkiteError::InvalidInput(
            "字体文件体积超过 32 MB 上限，无法导入".into(),
        ));
    }

    let file = File::open(source_path)?;
    let mut bytes = Vec::with_capacity((meta.len() as usize).min(MAX_CUSTOM_FONT_BYTES));
    file.take((MAX_CUSTOM_FONT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;

    let format = validate_font_bytes(&bytes)?;
    let fallback_name = source_path.file_name().and_then(|n| n.to_str());
    let display_name = sanitize_display_name(display_name_override.or(fallback_name), format);
    let size_bytes = bytes.len() as u64;
    let token = Ulid::new().to_string();
    let staging_path = fonts_dir.join(format!(".pending-{token}.tmp"));

    let _io_guard = lock_font_io();
    let mut slot = lock_pending_candidate();
    clear_pending_slot_unlocked(&mut slot);
    atomic_write_bytes(&staging_path, &bytes)?;
    *slot = Some(PendingCustomFont {
        token: token.clone(),
        display_name: display_name.clone(),
        format,
        size_bytes,
        staging_path,
        created_at: Instant::now(),
    });

    Ok(PickCustomFontCandidateResult {
        picked: true,
        cancelled: false,
        token: Some(token),
        display_name: Some(display_name),
        format: Some(format.to_string()),
        size_bytes: Some(size_bytes),
    })
}

/// Reads bytes of a staged font candidate for frontend `FontFace.load()` verification.
pub fn read_pending_custom_font_bytes(fonts_dir: &Path, token: &str) -> PaperkiteResult<Vec<u8>> {
    let _io_guard = lock_font_io();
    let mut slot = lock_pending_candidate();
    let Some(candidate) = slot.as_ref() else {
        return Err(PaperkiteError::NotFound("待校验字体已过期，请重新选择".into()));
    };
    if candidate.token != token {
        return Err(PaperkiteError::InvalidInput("待校验字体令牌已失效，请重新选择".into()));
    }
    if candidate.created_at.elapsed() > PENDING_CANDIDATE_TTL {
        clear_pending_slot_unlocked(&mut slot);
        return Err(PaperkiteError::NotFound("待校验字体已过期，请重新选择".into()));
    }
    if candidate.staging_path.parent() != Some(fonts_dir) {
        clear_pending_slot_unlocked(&mut slot);
        return Err(PaperkiteError::InvalidInput("待校验字体路径无效，请重新选择".into()));
    }

    let file = File::open(&candidate.staging_path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            PaperkiteError::NotFound("待校验字体已过期，请重新选择".into())
        } else {
            PaperkiteError::Io(err)
        }
    })?;
    let alloc_hint = file
        .metadata()
        .map(|m| (m.len() as usize).min(MAX_CUSTOM_FONT_BYTES))
        .unwrap_or(0);
    let mut bytes = Vec::with_capacity(alloc_hint);
    file.take((MAX_CUSTOM_FONT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != candidate.size_bytes {
        clear_pending_slot_unlocked(&mut slot);
        return Err(PaperkiteError::InvalidInput("待校验字体文件已被修改，请重新选择".into()));
    }
    validate_font_bytes(&bytes)?;
    Ok(bytes)
}

/// Discards a staged font candidate, removing its `.pending-*.tmp` file without touching the active font.
pub fn discard_custom_font_candidate(token: Option<&str>) {
    let _io_guard = lock_font_io();
    let mut slot = lock_pending_candidate();
    let should_clear = match (slot.as_ref(), token) {
        (Some(candidate), Some(expected)) => candidate.token == expected,
        (Some(_), None) => true,
        (None, _) => false,
    };
    if should_clear {
        clear_pending_slot_unlocked(&mut slot);
    }
}

/// Commits a verified staged font candidate to `<appDataRoot>/fonts/` atomically under `FONT_IO_LOCK`.
pub fn commit_custom_font_candidate(fonts_dir: &Path, token: &str) -> PaperkiteResult<CustomFontInfo> {
    let _io_guard = lock_font_io();
    let candidate = {
        let mut slot = lock_pending_candidate();
        match slot.as_ref() {
            Some(c) if c.token == token => {
                if c.created_at.elapsed() > PENDING_CANDIDATE_TTL {
                    clear_pending_slot_unlocked(&mut slot);
                    return Err(PaperkiteError::NotFound(
                        "待校验字体已过期，请重新选择".into(),
                    ));
                }
                slot.take()
            }
            Some(_) => {
                return Err(PaperkiteError::InvalidInput(
                    "待校验字体令牌已失效，请重新选择".into(),
                ));
            }
            None => {
                return Err(PaperkiteError::NotFound(
                    "待校验字体已过期，请重新选择".into(),
                ));
            }
        }
    };
    let Some(candidate) = candidate else {
        return Err(PaperkiteError::NotFound("待校验字体已过期，请重新选择".into()));
    };
    if candidate.staging_path.parent() != Some(fonts_dir) {
        let _ = fs::remove_file(&candidate.staging_path);
        return Err(PaperkiteError::InvalidInput("待校验字体路径无效，请重新选择".into()));
    }

    let file_name = format!("custom-font-{}.{}", Ulid::new(), candidate.format);
    let target_font_path = fonts_dir.join(&file_name);
    let target_meta_path = fonts_dir.join(META_FILE_NAME);

    // Phase 1: move verified staging binary to its unique versioned path (zero-copy rename)
    if let Err(err) = rename_replace_with_retry(&candidate.staging_path, &target_font_path) {
        let _ = fs::remove_file(&candidate.staging_path);
        return Err(if err.kind() == std::io::ErrorKind::NotFound {
            PaperkiteError::NotFound("待校验字体已过期，请重新选择".into())
        } else {
            PaperkiteError::Io(err)
        });
    }

    // Phase 2: commit metadata index atomically; clean up the newly committed binary on failure
    let info = CustomFontInfo {
        schema_version: SCHEMA_VERSION,
        display_name: candidate.display_name,
        file_name: file_name.clone(),
        format: candidate.format.to_string(),
        size_bytes: candidate.size_bytes,
        updated_at: Utc::now().to_rfc3339(),
        extensions: Extensions::new(),
    };
    if let Err(err) = atomic_write_json(&target_meta_path, &info) {
        let _ = fs::remove_file(&target_font_path);
        return Err(err);
    }

    // Phase 3: remove stale font binaries from previous installs
    cleanup_other_managed_fonts_unlocked(fonts_dir, Some(&file_name));

    Ok(info)
}

/// Atomically stores a validated font binary under `<appDataRoot>/fonts/` using a unique versioned
/// filename: write new binary -> commit `meta.json` -> remove old binaries.
/// Existing font files and metadata remain completely intact if any phase fails.
pub fn save_custom_font_bytes(
    fonts_dir: &Path,
    bytes: &[u8],
    original_name: Option<&str>,
) -> PaperkiteResult<CustomFontInfo> {
    let format = validate_font_bytes(bytes)?;
    let _guard = lock_font_io();

    let file_name = format!("custom-font-{}.{format}", Ulid::new());
    let target_font_path = fonts_dir.join(&file_name);
    let target_meta_path = fonts_dir.join(META_FILE_NAME);

    // Phase 1: write new unique font binary atomically (never overwrites existing active binary)
    atomic_write_bytes(&target_font_path, bytes)?;

    // Phase 2: commit metadata index atomically; clean up the newly written file on failure
    let info = CustomFontInfo {
        schema_version: SCHEMA_VERSION,
        display_name: sanitize_display_name(original_name, format),
        file_name: file_name.clone(),
        format: format.to_string(),
        size_bytes: bytes.len() as u64,
        updated_at: Utc::now().to_rfc3339(),
        extensions: Extensions::new(),
    };
    if let Err(err) = atomic_write_json(&target_meta_path, &info) {
        let _ = fs::remove_file(&target_font_path);
        return Err(err);
    }

    // Phase 3: remove stale font binaries from previous installs
    cleanup_other_managed_fonts_unlocked(fonts_dir, Some(&file_name));

    Ok(info)
}

/// Reads the installed custom font binary and re-verifies its header structure and size cap.
pub fn read_custom_font_bytes(fonts_dir: &Path) -> PaperkiteResult<Vec<u8>> {
    let _guard = lock_font_io();
    let Some(info) = read_validated_meta_unlocked(fonts_dir)? else {
        return Err(PaperkiteError::NotFound("未找到已导入的自定义字体文件".into()));
    };
    let font_path = fonts_dir.join(&info.file_name);
    let file = File::open(&font_path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            PaperkiteError::NotFound("自定义字体文件不存在或已被移除".into())
        } else {
            PaperkiteError::Io(err)
        }
    })?;
    let alloc_hint = file
        .metadata()
        .map(|m| (m.len() as usize).min(MAX_CUSTOM_FONT_BYTES))
        .unwrap_or(0);
    let mut bytes = Vec::with_capacity(alloc_hint);
    file.take((MAX_CUSTOM_FONT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != info.size_bytes {
        return Err(PaperkiteError::InvalidInput(
            "自定义字体文件已损坏或被外部篡改".into(),
        ));
    }
    validate_font_bytes(&bytes)?;
    Ok(bytes)
}

/// Removes the installed custom font metadata, pending candidates, and any stored font binaries.
pub fn clear_custom_font(fonts_dir: &Path) -> PaperkiteResult<()> {
    let _guard = lock_font_io();
    {
        let mut slot = lock_pending_candidate();
        clear_pending_slot_unlocked(&mut slot);
    }
    let meta_path = fonts_dir.join(META_FILE_NAME);
    if let Err(err) = fs::remove_file(&meta_path) {
        if err.kind() != std::io::ErrorKind::NotFound {
            return Err(PaperkiteError::Io(err));
        }
    }
    cleanup_other_managed_fonts_unlocked(fonts_dir, None);
    if let Ok(entries) = fs::read_dir(fonts_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if is_pending_candidate_file_name(name) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
    Ok(())
}

/// Removes orphan managed font binaries (`custom-font-*.<ext>` not referenced by a valid `meta.json`)
/// and stale unreferenced `.pending-*.tmp` files under `<appDataRoot>/fonts/`.
pub fn cleanup_orphan_font_files(fonts_dir: &Path) -> usize {
    if !fonts_dir.is_dir() {
        return 0;
    }
    let _guard = lock_font_io();
    let active_file_name = read_validated_meta_unlocked(fonts_dir)
        .ok()
        .flatten()
        .map(|info| info.file_name);

    let active_pending_name = {
        let mut slot = lock_pending_candidate();
        if let Some(candidate) = slot.as_ref() {
            if candidate.created_at.elapsed() > PENDING_CANDIDATE_TTL {
                clear_pending_slot_unlocked(&mut slot);
                None
            } else if candidate.staging_path.parent() == Some(fonts_dir) {
                candidate
                    .staging_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
            } else {
                None
            }
        } else {
            None
        }
    };

    let Ok(entries) = fs::read_dir(fonts_dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let is_orphan_font = is_any_managed_font_file_name(&name)
            && active_file_name.as_deref() != Some(name.as_str());
        let is_orphan_pending = is_pending_candidate_file_name(&name)
            && active_pending_name.as_deref() != Some(name.as_str());
        if (is_orphan_font || is_orphan_pending) && fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_fonts_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("paperkite_font_test_{}", Ulid::new()))
    }

    fn sample_ttf() -> Vec<u8> {
        // sfntVersion(4) + numTables=2(2) + searchRange/entrySelector/rangeShift(6) + 2*16 table records + payload
        let mut v = vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0, 0, 0, 0, 0, 0];
        v.extend_from_slice(&[0u8; 64]);
        v
    }

    fn sample_otf() -> Vec<u8> {
        let mut v = vec![b'O', b'T', b'T', b'O', 0x00, 0x01, 0, 0, 0, 0, 0, 0];
        v.extend_from_slice(&[1u8; 80]);
        v
    }

    fn sample_woff2() -> Vec<u8> {
        let mut v = vec![0u8; 96];
        v[0..4].copy_from_slice(b"wOF2");
        v[4..8].copy_from_slice(&[0x00, 0x01, 0x00, 0x00]); // TrueType flavor
        v[8..12].copy_from_slice(&(96u32).to_be_bytes()); // declared length
        v[12..14].copy_from_slice(&(2u16).to_be_bytes()); // numTables
        v
    }

    #[test]
    fn imports_replaces_same_and_cross_ext_reads_and_clears_atomically() {
        let dir = make_temp_fonts_dir();
        assert!(get_custom_font_info(&dir).unwrap().is_none());

        // 1. Import TTF
        let ttf1 = sample_ttf();
        let info_ttf1 = save_custom_font_bytes(&dir, &ttf1, Some("MyFont1.ttf")).unwrap();
        assert_eq!(info_ttf1.format, "ttf");
        assert!(info_ttf1.file_name.starts_with("custom-font-"));
        assert!(info_ttf1.file_name.ends_with(".ttf"));
        assert_eq!(info_ttf1.display_name, "MyFont1.ttf");
        assert_eq!(read_custom_font_bytes(&dir).unwrap(), ttf1);

        // 2. Replace with another TTF (same extension -> new unique file, old cleaned)
        let mut ttf2 = sample_ttf();
        ttf2.extend_from_slice(&[7u8; 16]);
        let info_ttf2 = save_custom_font_bytes(&dir, &ttf2, Some("MyFont2.ttf")).unwrap();
        assert_ne!(info_ttf2.file_name, info_ttf1.file_name);
        assert!(!dir.join(&info_ttf1.file_name).exists());
        assert!(dir.join(&info_ttf2.file_name).exists());
        assert_eq!(read_custom_font_bytes(&dir).unwrap(), ttf2);

        // 3. Replace with OTF -> cleans old .ttf file
        let otf = sample_otf();
        let info_otf = save_custom_font_bytes(&dir, &otf, Some("Serif.otf")).unwrap();
        assert_eq!(info_otf.format, "otf");
        assert!(!dir.join(&info_ttf2.file_name).exists());
        assert!(dir.join(&info_otf.file_name).exists());
        assert_eq!(read_custom_font_bytes(&dir).unwrap(), otf);

        // 4. Replace with WOFF2
        let woff2 = sample_woff2();
        let info_woff2 = save_custom_font_bytes(&dir, &woff2, Some("WebFont.woff2")).unwrap();
        assert_eq!(info_woff2.format, "woff2");
        assert!(!dir.join(&info_otf.file_name).exists());
        assert_eq!(read_custom_font_bytes(&dir).unwrap(), woff2);

        // 5. Clear restores empty state and removes binaries
        clear_custom_font(&dir).unwrap();
        assert!(get_custom_font_info(&dir).unwrap().is_none());
        assert!(!dir.join(&info_woff2.file_name).exists());
        assert!(read_custom_font_bytes(&dir).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn candidate_prepare_read_discard_and_commit_leave_existing_font_untouched_until_commit() {
        let dir = make_temp_fonts_dir();
        let src_dir = make_temp_fonts_dir();
        fs::create_dir_all(&src_dir).unwrap();

        let ttf_old = sample_ttf();
        let old_info = save_custom_font_bytes(&dir, &ttf_old, Some("Old.ttf")).unwrap();

        let new_src = src_dir.join("NewSerif.otf");
        let otf_new = sample_otf();
        fs::write(&new_src, &otf_new).unwrap();

        // Prepare candidate: disk font is still Old.ttf and staged in .pending-<token>.tmp
        let picked = prepare_custom_font_candidate_from_path(&dir, &new_src, None).unwrap();
        let token = picked.token.clone().unwrap();
        let staged_path = dir.join(format!(".pending-{token}.tmp"));
        assert!(staged_path.is_file());
        assert_eq!(picked.format.as_deref(), Some("otf"));
        assert_eq!(read_pending_custom_font_bytes(&dir, &token).unwrap(), otf_new);
        assert_eq!(get_custom_font_info(&dir).unwrap().unwrap().display_name, old_info.display_name);

        // Discard candidate: disk remains Old.ttf, staging file removed, token becomes invalid
        discard_custom_font_candidate(Some(&token));
        assert!(!staged_path.exists());
        assert!(read_pending_custom_font_bytes(&dir, &token).is_err());
        assert_eq!(read_custom_font_bytes(&dir).unwrap(), ttf_old);

        // Prepare again and commit: disk atomically updates to NewSerif.otf via rename
        let picked2 = prepare_custom_font_candidate_from_path(&dir, &new_src, None).unwrap();
        let token2 = picked2.token.unwrap();
        let staged_path2 = dir.join(format!(".pending-{token2}.tmp"));
        let committed = commit_custom_font_candidate(&dir, &token2).unwrap();
        assert!(!staged_path2.exists());
        assert_eq!(committed.display_name, "NewSerif.otf");
        assert_eq!(read_custom_font_bytes(&dir).unwrap(), otf_new);
        assert!(!dir.join(&old_info.file_name).exists());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&src_dir);
    }

    #[test]
    fn rejects_spoofed_corrupt_header_or_truncated_fonts_without_touching_existing_font() {
        let dir = make_temp_fonts_dir();
        let ttf = sample_ttf();
        save_custom_font_bytes(&dir, &ttf, Some("KeepMe.ttf")).unwrap();

        // Spoofed PNG disguised as .ttf
        let fake_png = b"\x89PNG\r\n\x1a\n0123456789abcdef";
        assert_eq!(
            save_custom_font_bytes(&dir, fake_png, Some("fake.ttf"))
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        // Valid 4-byte TTF magic but numTables=0
        let zero_tables = vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4];
        assert_eq!(
            save_custom_font_bytes(&dir, &zero_tables, Some("zero.ttf"))
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        // Valid TTF magic claiming 10 tables (needs 172 bytes) but truncated to 32 bytes
        let mut truncated_sfnt = vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x0A, 0, 0, 0, 0, 0, 0];
        truncated_sfnt.resize(32, 0u8);
        assert_eq!(
            save_custom_font_bytes(&dir, &truncated_sfnt, Some("short.ttf"))
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        // Truncated WOFF2 (< 48 bytes)
        let short_woff2 = b"wOF2\x00\x01\x00\x0012345678";
        assert_eq!(
            save_custom_font_bytes(&dir, short_woff2, Some("short.woff2"))
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        // WOFF2 with excessive trailing garbage beyond 3-byte padding
        let mut trailing_woff2 = sample_woff2();
        trailing_woff2.extend_from_slice(&[0u8; 64]);
        assert_eq!(
            save_custom_font_bytes(&dir, &trailing_woff2, Some("trailing.woff2"))
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        // WOFF2 with excessive table count (> MAX_SFNT_TABLES)
        let mut huge_tables_woff2 = sample_woff2();
        huge_tables_woff2[12..14].copy_from_slice(&(500u16).to_be_bytes());
        assert_eq!(
            save_custom_font_bytes(&dir, &huge_tables_woff2, Some("tables.woff2"))
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        // Existing font stays completely intact
        let current = get_custom_font_info(&dir).unwrap().unwrap();
        assert_eq!(current.display_name, "KeepMe.ttf");
        assert_eq!(read_custom_font_bytes(&dir).unwrap(), ttf);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_oversized_or_directory_source_paths_before_reading() {
        let dir = make_temp_fonts_dir();
        fs::create_dir_all(&dir).unwrap();

        // Directory rejected
        assert_eq!(
            prepare_custom_font_candidate_from_path(&dir, &dir, None)
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        // Oversized bytes rejected
        let mut oversized = sample_ttf();
        oversized.resize(MAX_CUSTOM_FONT_BYTES + 1, 0u8);
        assert_eq!(
            save_custom_font_bytes(&dir, &oversized, Some("huge.ttf"))
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn returns_none_when_meta_tampered_or_binary_deleted() {
        let dir = make_temp_fonts_dir();
        let ttf = sample_ttf();
        let info = save_custom_font_bytes(&dir, &ttf, Some("Valid.ttf")).unwrap();

        // Tampered fileName path traversal
        let mut bad_info = info.clone();
        bad_info.file_name = "../evil.ttf".into();
        atomic_write_json(&dir.join(META_FILE_NAME), &bad_info).unwrap();
        assert!(get_custom_font_info(&dir).unwrap().is_none());

        // Tampered sizeBytes mismatch
        let mut bad_size = info.clone();
        bad_size.size_bytes = info.size_bytes + 100;
        atomic_write_json(&dir.join(META_FILE_NAME), &bad_size).unwrap();
        assert!(get_custom_font_info(&dir).unwrap().is_none());

        // Restore valid meta, then delete binary
        atomic_write_json(&dir.join(META_FILE_NAME), &info).unwrap();
        fs::remove_file(dir.join(&info.file_name)).unwrap();
        assert!(get_custom_font_info(&dir).unwrap().is_none());
        assert!(read_custom_font_bytes(&dir).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitizes_unix_and_windows_path_components_and_control_chars_in_display_name() {
        let dir = make_temp_fonts_dir();
        let ttf = sample_ttf();
        let info1 = save_custom_font_bytes(&dir, &ttf, Some("../evil/\nFont\tTest.ttf")).unwrap();
        assert_eq!(info1.display_name, "FontTest.ttf");

        let info2 =
            save_custom_font_bytes(&dir, &ttf, Some(r"C:\Windows\Fonts\CustomFont.ttf")).unwrap();
        assert_eq!(info2.display_name, "CustomFont.ttf");

        let info3 = save_custom_font_bytes(
            &dir,
            &ttf,
            Some("Font\u{202E}ftt.exe\u{202C}.ttf"),
        )
        .unwrap();
        assert!(!info3.display_name.contains('\u{202E}'));
        assert!(!info3.display_name.contains('\u{202C}'));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleans_up_orphan_font_binaries_and_stale_pending_files_while_keeping_active() {
        let dir = make_temp_fonts_dir();
        let ttf = sample_ttf();
        let active = save_custom_font_bytes(&dir, &ttf, Some("Active.ttf")).unwrap();
        let orphan_font = dir.join(format!("custom-font-{}.otf", Ulid::new()));
        let orphan_pending = dir.join(format!(".pending-{}.tmp", Ulid::new()));
        fs::write(&orphan_font, sample_otf()).unwrap();
        fs::write(&orphan_pending, b"stale").unwrap();

        let removed = cleanup_orphan_font_files(&dir);
        assert_eq!(removed, 2);
        assert!(dir.join(&active.file_name).is_file());
        assert!(!orphan_font.exists());
        assert!(!orphan_pending.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
