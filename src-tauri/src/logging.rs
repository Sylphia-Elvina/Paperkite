use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{DateTime, Duration, Local, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::PaperkiteResult;

pub const LOG_FILE_NAME: &str = "paperkite.log";
pub const MAX_LOG_FILE_BYTES: u64 = 1024 * 1024; // 1 MiB per file
pub const MAX_BACKUP_FILES: usize = 3; // paperkite.log + .1 .. .3 => <= 4 MiB total
const MAX_MESSAGE_CHARS: usize = 2_000;
const MAX_DETAIL_CHARS: usize = 4_000;
const DEDUP_WINDOW_SECS: i64 = 10;
const DEDUP_MAX_IMMEDIATE: u32 = 3;
const DEDUP_MAX_TRACKED_KEYS: usize = 32;

static GLOBAL_LOGGER: OnceLock<Arc<AppLogger>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogInfo {
    pub dir_path: String,
    pub active_file_path: String,
    pub total_bytes: u64,
    pub max_total_bytes: u64,
    pub file_count: usize,
}

#[derive(Debug, Clone)]
struct DedupBucket {
    key: String,
    window_start: DateTime<Utc>,
    last_seen: DateTime<Utc>,
    seen_in_window: u32,
    suppressed_count: u32,
}

#[derive(Debug, Default)]
struct DedupState {
    buckets: Vec<DedupBucket>,
}

#[derive(Debug)]
pub struct AppLogger {
    dir: PathBuf,
    max_file_bytes: u64,
    max_backups: usize,
    state: Mutex<DedupState>,
}

impl AppLogger {
    pub fn new(dir: PathBuf) -> Self {
        Self::with_limits(dir, MAX_LOG_FILE_BYTES, MAX_BACKUP_FILES)
    }

    pub fn with_limits(dir: PathBuf, max_file_bytes: u64, max_backups: usize) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self {
            dir,
            max_file_bytes: max_file_bytes.max(128),
            max_backups,
            state: Mutex::new(DedupState::default()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn active_file_path(&self) -> PathBuf {
        self.dir.join(LOG_FILE_NAME)
    }

    pub fn info(&self) -> LogInfo {
        let _guard = self.state.lock().ok();
        let mut total_bytes = 0u64;
        let mut file_count = 0usize;
        for path in self.managed_log_paths() {
            if let Ok(meta) = fs::metadata(&path) {
                if meta.is_file() {
                    total_bytes = total_bytes.saturating_add(meta.len());
                    file_count += 1;
                }
            }
        }
        LogInfo {
            dir_path: self.dir.display().to_string(),
            active_file_path: self.active_file_path().display().to_string(),
            total_bytes,
            max_total_bytes: self
                .max_file_bytes
                .saturating_mul((self.max_backups as u64).saturating_add(1)),
            file_count,
        }
    }

    pub fn clear(&self) -> PaperkiteResult<()> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        for path in self.managed_log_paths() {
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
        }
        *guard = DedupState::default();
        Ok(())
    }

    pub fn log_entry(&self, level: &str, source: &str, message: &str, detail: Option<&str>) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.log_entry_with_guard(&mut guard, Utc::now(), level, source, message, detail);
    }

    /// Non-blocking entry path used by the global panic hook so panicking while the logger
    /// mutex is already held on the same thread cannot self-deadlock.
    fn try_log_entry_nonblocking(
        &self,
        level: &str,
        source: &str,
        message: &str,
        detail: Option<&str>,
    ) {
        if let Ok(mut guard) = self.state.try_lock() {
            self.log_entry_with_guard(&mut guard, Utc::now(), level, source, message, detail);
        }
    }

    fn log_entry_with_guard(
        &self,
        guard: &mut DedupState,
        now: DateTime<Utc>,
        level: &str,
        source: &str,
        message: &str,
        detail: Option<&str>,
    ) {
        let norm_level = normalize_level(level);
        let norm_source = sanitize_inline(source, 64);
        let norm_source = if norm_source.is_empty() {
            "app".to_string()
        } else {
            norm_source
        };
        let norm_msg = truncate_chars(&sanitize_and_redact(message, false), MAX_MESSAGE_CHARS);
        if norm_msg.is_empty() {
            return;
        }
        let norm_detail = detail
            .map(|d| truncate_chars(&sanitize_and_redact(d.trim(), true), MAX_DETAIL_CHARS))
            .filter(|d| !d.is_empty());

        let dedup_key = format!("{norm_level}|{norm_source}|{norm_msg}");

        // Flush expired sliding-window buckets first
        let mut expired_suppressed: u32 = 0;
        guard.buckets.retain(|bucket| {
            let expired =
                now.signed_duration_since(bucket.window_start) > Duration::seconds(DEDUP_WINDOW_SECS);
            if expired {
                expired_suppressed = expired_suppressed.saturating_add(bucket.suppressed_count);
            }
            !expired
        });
        if expired_suppressed > 0 {
            let summary_line = format!(
                "[{}] [WARN] [logger] suppressed {expired_suppressed} duplicate log entries in previous {DEDUP_WINDOW_SECS}s window\n",
                Local::now().format("%Y-%m-%d %H:%M:%S%.3f")
            );
            self.append_raw_locked(&summary_line);
        }

        if let Some(bucket) = guard.buckets.iter_mut().find(|b| b.key == dedup_key) {
            bucket.last_seen = now;
            bucket.seen_in_window = bucket.seen_in_window.saturating_add(1);
            if bucket.seen_in_window > DEDUP_MAX_IMMEDIATE {
                bucket.suppressed_count = bucket.suppressed_count.saturating_add(1);
                return;
            }
        } else {
            if guard.buckets.len() >= DEDUP_MAX_TRACKED_KEYS {
                if let Some((evict_idx, _)) = guard
                    .buckets
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, b)| b.last_seen)
                {
                    let evicted = guard.buckets.remove(evict_idx);
                    if evicted.suppressed_count > 0 {
                        let summary_line = format!(
                            "[{}] [WARN] [logger] suppressed {} duplicate log entries in previous {DEDUP_WINDOW_SECS}s window\n",
                            Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
                            evicted.suppressed_count
                        );
                        self.append_raw_locked(&summary_line);
                    }
                }
            }
            guard.buckets.push(DedupBucket {
                key: dedup_key,
                window_start: now,
                last_seen: now,
                seen_in_window: 1,
                suppressed_count: 0,
            });
        }

        let mut entry = format!(
            "[{}] [{}] [{}] {}\n",
            Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
            norm_level,
            norm_source,
            norm_msg
        );
        if let Some(d) = norm_detail {
            for line in d.lines() {
                entry.push_str("  ");
                entry.push_str(line);
                entry.push('\n');
            }
        }

        let max_entry_bytes = self.max_file_bytes as usize;
        let bounded = truncate_utf8_bytes(&entry, max_entry_bytes);
        self.append_raw_locked(&bounded);
    }

    fn managed_log_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::with_capacity(self.max_backups + 1);
        paths.push(self.active_file_path());
        for idx in 1..=self.max_backups {
            paths.push(self.dir.join(format!("{LOG_FILE_NAME}.{idx}")));
        }
        paths
    }

    fn append_raw_locked(&self, text: &str) {
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let active = self.active_file_path();
        let incoming = text.len() as u64;
        if incoming > self.max_file_bytes {
            return;
        }
        let current_len = fs::metadata(&active).map(|m| m.len()).unwrap_or(0);
        if current_len > 0 && current_len.saturating_add(incoming) > self.max_file_bytes {
            let rotated = self.rotate_files_locked();
            if !rotated {
                // Rotation failed (e.g. external file lock); fall back to truncating the active
                // file or skipping write so total log volume strictly never exceeds the cap.
                if let Ok(mut file) = OpenOptions::new().write(true).truncate(true).open(&active) {
                    let _ = file.write_all(text.as_bytes());
                }
                return;
            }
            let after_len = fs::metadata(&active).map(|m| m.len()).unwrap_or(0);
            if after_len.saturating_add(incoming) > self.max_file_bytes {
                return;
            }
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&active) {
            let _ = file.write_all(text.as_bytes());
        }
    }

    fn rotate_files_locked(&self) -> bool {
        let active = self.active_file_path();
        if self.max_backups == 0 {
            if active.exists() {
                return fs::remove_file(&active).is_ok();
            }
            return true;
        }
        let oldest = self.dir.join(format!("{LOG_FILE_NAME}.{}", self.max_backups));
        if oldest.exists() && fs::remove_file(&oldest).is_err() {
            return false;
        }
        for idx in (1..self.max_backups).rev() {
            let src = self.dir.join(format!("{LOG_FILE_NAME}.{idx}"));
            let dst = self.dir.join(format!("{LOG_FILE_NAME}.{}", idx + 1));
            if src.exists() && fs::rename(&src, &dst).is_err() {
                return false;
            }
        }
        if active.exists() {
            let first_backup = self.dir.join(format!("{LOG_FILE_NAME}.1"));
            if fs::rename(&active, &first_backup).is_err() {
                return false;
            }
        }
        !active.exists()
    }
}

pub fn init_global_logger(logs_dir: PathBuf) -> Arc<AppLogger> {
    let logger = Arc::new(AppLogger::new(logs_dir));
    let _ = GLOBAL_LOGGER.set(Arc::clone(&logger));

    logger.log_entry(
        "INFO",
        "system",
        &format!(
            "Paperkite v{} started (os={})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS
        ),
        None,
    );

    install_panic_hook();
    logger
}

fn install_panic_hook() {
    static HOOK_INSTALLED: OnceLock<()> = OnceLock::new();
    if HOOK_INSTALLED.set(()).is_err() {
        return;
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(logger) = GLOBAL_LOGGER.get() {
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic payload".to_string()
            };
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown location".to_string());
            logger.try_log_entry_nonblocking(
                "ERROR",
                "panic",
                &format!("Rust panic at {location}: {payload}"),
                None,
            );
        }
        prev(info);
    }));
}

pub fn log_backend_error(code: &str, message: &str) {
    let Some(logger) = GLOBAL_LOGGER.get() else {
        return;
    };
    let level = match code {
        "INVALID_INPUT" | "NOT_FOUND" => "WARN",
        _ => "ERROR",
    };
    logger.log_entry(level, &format!("backend:{code}"), message, None);
}

pub fn log_backend_warn(source: &str, message: &str) {
    let Some(logger) = GLOBAL_LOGGER.get() else {
        return;
    };
    logger.log_entry("WARN", source, message, None);
}

fn normalize_level(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "ERROR" | "ERR" => "ERROR",
        "WARN" | "WARNING" => "WARN",
        "INFO" => "INFO",
        "DEBUG" => "DEBUG",
        _ => "ERROR",
    }
}

fn sanitize_inline(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && *c != '[' && *c != ']')
        .take(max_chars)
        .collect();
    cleaned
}

fn compiled_regex(cell: &'static OnceLock<Option<Regex>>, pattern: &str) -> Option<&'static Regex> {
    cell.get_or_init(|| Regex::new(pattern).ok()).as_ref()
}

pub fn sanitize_and_redact(raw: &str, preserve_newlines: bool) -> String {
    static ANSI_RE: OnceLock<Option<Regex>> = OnceLock::new();
    static AUTH_RE: OnceLock<Option<Regex>> = OnceLock::new();
    static URL_USERINFO_RE: OnceLock<Option<Regex>> = OnceLock::new();
    static SECRET_KV_RE: OnceLock<Option<Regex>> = OnceLock::new();
    static WIN_USER_RE: OnceLock<Option<Regex>> = OnceLock::new();
    static MAC_USER_RE: OnceLock<Option<Regex>> = OnceLock::new();
    static LINUX_USER_RE: OnceLock<Option<Regex>> = OnceLock::new();

    // 1. Strip ANSI escape sequences
    let mut text = if let Some(re) = compiled_regex(&ANSI_RE, r"\x1b\[[0-9;?]*[ -/]*[@-~]") {
        re.replace_all(raw, "").into_owned()
    } else {
        raw.to_string()
    };

    // 2. Strip/normalize control characters
    text = text
        .chars()
        .filter_map(|c| {
            if c == '\r' {
                if preserve_newlines {
                    None
                } else {
                    Some(' ')
                }
            } else if c == '\n' {
                Some(if preserve_newlines { '\n' } else { ' ' })
            } else if c == '\t' {
                Some('\t')
            } else if c.is_control() {
                None
            } else {
                Some(c)
            }
        })
        .collect::<String>()
        .trim()
        .to_string();

    // 3. Redact HTTP Authorization headers
    if let Some(re) = compiled_regex(
        &AUTH_RE,
        r"(?i)\b(authorization\s*[:=]\s*)(?:basic|bearer|digest)\s+[^\s,;]+",
    ) {
        text = re.replace_all(&text, "${1}<redacted>").into_owned();
    }

    // 4. Redact URL embedded credentials (scheme://user:pass@host)
    if let Some(re) = compiled_regex(
        &URL_USERINFO_RE,
        r"([a-zA-Z][a-zA-Z0-9+.-]{1,15}://)([^/\s@:]+:[^/\s@]+@)",
    ) {
        text = re.replace_all(&text, "${1}<redacted>@").into_owned();
    }

    // 5. Redact sensitive key-value pairs (including JSON `"key": "value"` syntax)
    if let Some(re) = compiled_regex(
        &SECRET_KV_RE,
        r#"(?i)\b(password|passwd|pwd|token|access_token|refresh_token|secret|api_key|apikey|key_password|keystore_password|app_password)(["']?\s*[:=]\s*)(?:"[^"]*"|'[^']*'|[^\s,;}\]]+)"#,
    ) {
        text = re.replace_all(&text, "${1}${2}<redacted>").into_owned();
    }

    // 6. Redact OS home directory usernames
    if let Some(re) = compiled_regex(&WIN_USER_RE, r#"(?i)([A-Za-z]:\\Users\\)([^\\\r\n\s"']+)"#) {
        text = re.replace_all(&text, "${1}<user>").into_owned();
    }
    if let Some(re) = compiled_regex(&MAC_USER_RE, r#"(/Users/)([^/\r\n\s"']+)"#) {
        text = re.replace_all(&text, "${1}<user>").into_owned();
    }
    if let Some(re) = compiled_regex(&LINUX_USER_RE, r#"(/home/)([^/\r\n\s"']+)"#) {
        text = re.replace_all(&text, "${1}<user>").into_owned();
    }

    text
}

fn truncate_chars(raw: &str, max_chars: usize) -> String {
    let mut iter = raw.chars();
    let head: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{head}...(truncated)")
    } else {
        head
    }
}

fn truncate_utf8_bytes(raw: &str, max_bytes: usize) -> String {
    if raw.len() <= max_bytes {
        return raw.to_string();
    }
    let suffix = "...(truncated)\n";
    if max_bytes <= suffix.len() {
        let mut end = max_bytes;
        while end > 0 && !raw.is_char_boundary(end) {
            end -= 1;
        }
        return raw[..end].to_string();
    }
    let mut end = max_bytes - suffix.len();
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", &raw[..end], suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ulid::Ulid;

    #[test]
    fn rotates_files_and_enforces_total_size_cap() {
        let dir = std::env::temp_dir().join(format!("paperkite_log_rot_{}", Ulid::new()));
        let logger = AppLogger::with_limits(dir.clone(), 256, 3);

        for i in 0..40 {
            logger.log_entry(
                "ERROR",
                "sync",
                &format!("第 {i} 次同步失败：连接超时，请检查网络环境与远端服务状态"),
                None,
            );
        }

        let info = logger.info();
        assert!(info.file_count <= 4, "file_count={}", info.file_count);
        assert!(
            info.total_bytes <= info.max_total_bytes,
            "total_bytes={} > max={}",
            info.total_bytes,
            info.max_total_bytes
        );
        assert!(!dir.join(format!("{LOG_FILE_NAME}.4")).exists());

        logger.clear().unwrap();
        let after = logger.info();
        assert_eq!(after.file_count, 0);
        assert_eq!(after.total_bytes, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sliding_window_dedup_blocks_alternating_errors_and_flushes_after_window() {
        let dir = std::env::temp_dir().join(format!("paperkite_log_dedup_{}", Ulid::new()));
        let logger = AppLogger::with_limits(dir.clone(), 64 * 1024, 2);
        let t0 = Utc::now();

        {
            let mut guard = logger.state.lock().unwrap();
            for _ in 0..6 {
                logger.log_entry_with_guard(&mut guard, t0, "ERROR", "ui", "错误A", None);
                logger.log_entry_with_guard(&mut guard, t0, "ERROR", "ui", "错误B", None);
            }
            // Advance beyond dedup window so suppressed counts flush
            let t1 = t0 + Duration::seconds(DEDUP_WINDOW_SECS + 1);
            logger.log_entry_with_guard(&mut guard, t1, "WARN", "ui", "窗口后新日志", None);
        }

        let content = fs::read_to_string(logger.active_file_path()).unwrap();
        assert_eq!(content.matches("错误A").count(), DEDUP_MAX_IMMEDIATE as usize);
        assert_eq!(content.matches("错误B").count(), DEDUP_MAX_IMMEDIATE as usize);
        assert!(content.contains("suppressed 6 duplicate log entries"));
        assert!(content.contains("窗口后新日志"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitizes_ansi_control_chars_and_redacts_secrets_and_user_paths() {
        let raw = "\x1b[31mFAIL\x1b[0m\x07 Authorization: Bearer secretToken123 https://alice:hunter2@dav.example.com/dav password=mySecret99 token=\"abc-xyz\" {\"password\": \"jsonSecret42\", \"api_key\": \"k-999\"} at C:\\Users\\TestUser\\AppData\\paperkite.log and /Users/MacPerson/docs and /home/linuxdev/file";
        let clean = sanitize_and_redact(raw, false);

        assert!(!clean.contains('\x1b'));
        assert!(!clean.contains('\x07'));
        assert!(!clean.contains("secretToken123"));
        assert!(!clean.contains("alice:hunter2"));
        assert!(!clean.contains("mySecret99"));
        assert!(!clean.contains("abc-xyz"));
        assert!(!clean.contains("jsonSecret42"));
        assert!(!clean.contains("k-999"));
        assert!(!clean.contains("TestUser"));
        assert!(!clean.contains("MacPerson"));
        assert!(!clean.contains("linuxdev"));
        assert!(clean.contains("Authorization: <redacted>"));
        assert!(clean.contains("https://<redacted>@dav.example.com/dav"));
        assert!(clean.contains("password=<redacted>"));
        assert!(clean.contains("\"password\": <redacted>"));
        assert!(clean.contains("\"api_key\": <redacted>"));
        assert!(clean.contains("C:\\Users\\<user>\\AppData\\paperkite.log"));
        assert!(clean.contains("/Users/<user>/docs"));
        assert!(clean.contains("/home/<user>/file"));
    }

    #[test]
    fn truncates_oversized_utf8_messages_safely() {
        let dir = std::env::temp_dir().join(format!("paperkite_log_trunc_{}", Ulid::new()));
        let logger = AppLogger::with_limits(dir.clone(), 64 * 1024, 1);

        let huge = "错".repeat(3_500);
        logger.log_entry("ERROR", "editor", &huge, Some(&"详".repeat(5_000)));

        let content = fs::read_to_string(logger.active_file_path()).unwrap();
        assert!(content.contains("...(truncated)"));

        let _ = fs::remove_dir_all(&dir);
    }
}
