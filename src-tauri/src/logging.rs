use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{DateTime, Duration, Local, Utc};
use serde::{Deserialize, Serialize};

use crate::error::PaperkiteResult;

pub const LOG_FILE_NAME: &str = "paperkite.log";
pub const MAX_LOG_FILE_BYTES: u64 = 1024 * 1024; // 1 MiB per file
pub const MAX_BACKUP_FILES: usize = 3; // paperkite.log + .1 .. .3 => <= 4 MiB total
const MAX_MESSAGE_CHARS: usize = 2_000;
const MAX_DETAIL_CHARS: usize = 4_000;
const DEDUP_WINDOW_SECS: i64 = 10;
const DEDUP_MAX_IMMEDIATE: u32 = 3;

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

#[derive(Debug, Default)]
struct DedupState {
    last_key: Option<String>,
    window_start: Option<DateTime<Utc>>,
    seen_in_window: u32,
    suppressed_count: u32,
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
        let norm_level = normalize_level(level);
        let norm_source = sanitize_inline(source, 64);
        let norm_source = if norm_source.is_empty() {
            "app".to_string()
        } else {
            norm_source
        };
        let norm_msg = truncate_chars(&collapse_control(message), MAX_MESSAGE_CHARS);
        if norm_msg.is_empty() {
            return;
        }
        let norm_detail = detail
            .map(|d| truncate_chars(d.trim(), MAX_DETAIL_CHARS))
            .filter(|d| !d.is_empty());

        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now();
        let dedup_key = format!("{norm_level}|{norm_source}|{norm_msg}");

        let is_same_window = guard.last_key.as_deref() == Some(dedup_key.as_str())
            && guard
                .window_start
                .map(|start| now.signed_duration_since(start) <= Duration::seconds(DEDUP_WINDOW_SECS))
                .unwrap_or(false);

        if is_same_window {
            guard.seen_in_window = guard.seen_in_window.saturating_add(1);
            if guard.seen_in_window > DEDUP_MAX_IMMEDIATE {
                guard.suppressed_count = guard.suppressed_count.saturating_add(1);
                return;
            }
        } else {
            if guard.suppressed_count > 0 {
                let suppressed = guard.suppressed_count;
                let summary_line = format!(
                    "[{}] [WARN] [logger] suppressed {suppressed} duplicate log entries in previous {DEDUP_WINDOW_SECS}s window\n",
                    Local::now().format("%Y-%m-%d %H:%M:%S%.3f")
                );
                self.append_raw_locked(&summary_line);
            }
            guard.last_key = Some(dedup_key);
            guard.window_start = Some(now);
            guard.seen_in_window = 1;
            guard.suppressed_count = 0;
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

        self.append_raw_locked(&entry);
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
        let current_len = fs::metadata(&active).map(|m| m.len()).unwrap_or(0);
        if current_len > 0 && current_len.saturating_add(incoming) > self.max_file_bytes {
            self.rotate_files_locked();
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&active) {
            let _ = file.write_all(text.as_bytes());
        }
    }

    fn rotate_files_locked(&self) {
        if self.max_backups == 0 {
            let _ = fs::remove_file(self.active_file_path());
            return;
        }
        let oldest = self.dir.join(format!("{LOG_FILE_NAME}.{}", self.max_backups));
        if oldest.exists() {
            let _ = fs::remove_file(&oldest);
        }
        for idx in (1..self.max_backups).rev() {
            let src = self.dir.join(format!("{LOG_FILE_NAME}.{idx}"));
            let dst = self.dir.join(format!("{LOG_FILE_NAME}.{}", idx + 1));
            if src.exists() {
                let _ = fs::rename(&src, &dst);
            }
        }
        let active = self.active_file_path();
        if active.exists() {
            let first_backup = self.dir.join(format!("{LOG_FILE_NAME}.1"));
            let _ = fs::rename(&active, &first_backup);
        }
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
            logger.log_entry(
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

fn collapse_control(raw: &str) -> String {
    raw.trim()
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect()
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
    fn suppresses_repeated_duplicate_errors_within_window() {
        let dir = std::env::temp_dir().join(format!("paperkite_log_dedup_{}", Ulid::new()));
        let logger = AppLogger::with_limits(dir.clone(), 64 * 1024, 2);

        for _ in 0..10 {
            logger.log_entry("ERROR", "ui", "WebDAV 连接超时", None);
        }
        logger.log_entry("WARN", "ui", "另一条提示", None);

        let content = fs::read_to_string(logger.active_file_path()).unwrap();
        assert_eq!(content.matches("WebDAV 连接超时").count(), DEDUP_MAX_IMMEDIATE as usize);
        assert!(content.contains("suppressed 7 duplicate log entries"));
        assert!(content.contains("另一条提示"));

        let _ = fs::remove_dir_all(&dir);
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
