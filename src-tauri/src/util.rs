use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{PaperkiteError, PaperkiteResult};

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn sha256_file_hex(path: &Path) -> PaperkiteResult<(String, u64)> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((hex::encode(hasher.finalize()), total))
}

pub fn normalize_line_endings(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}

fn is_windows_reserved_device_name(stem: &str) -> bool {
    let upper = stem.trim_end_matches(' ').to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "CONIN$"
            | "CONOUT$"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn safe_resolve_rel_path(root: &Path, rel_posix: &str) -> PaperkiteResult<PathBuf> {
    if rel_posix.is_empty()
        || rel_posix.starts_with('/')
        || rel_posix.contains('\\')
        || rel_posix.contains('\0')
        || rel_posix.contains(':')
    {
        return Err(PaperkiteError::InvalidInput(format!("非法相对路径: {rel_posix}")));
    }
    let mut rel_path = PathBuf::new();
    for seg in rel_posix.split('/') {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.ends_with('.')
            || seg.ends_with(' ')
        {
            return Err(PaperkiteError::InvalidInput(format!("非法路径片段: {rel_posix}")));
        }
        let stem = seg.split('.').next().unwrap_or(seg);
        if is_windows_reserved_device_name(stem) {
            return Err(PaperkiteError::InvalidInput(format!(
                "非法保留路径名: {rel_posix}"
            )));
        }
        rel_path.push(seg);
    }
    if rel_path.as_os_str().is_empty()
        || !rel_path
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(PaperkiteError::InvalidInput(format!("非法相对路径组件: {rel_posix}")));
    }
    Ok(root.join(rel_path))
}

pub fn extract_split_excerpt(
    text: &str,
    byte_start: usize,
    byte_end: usize,
    radius_chars: usize,
) -> (String, String, String) {
    let prefix = &text[..byte_start];
    let matched = text[byte_start..byte_end].replace('\n', " ");
    let suffix = &text[byte_end..];

    let before_line = prefix.rsplit('\n').next().unwrap_or(prefix);
    let after_line = suffix.split('\n').next().unwrap_or(suffix);

    let before_chars: Vec<char> = before_line.chars().collect();
    let before = if before_chars.len() > radius_chars {
        let tail: String = before_chars[before_chars.len() - radius_chars..]
            .iter()
            .collect();
        format!("…{tail}")
    } else {
        before_line.to_string()
    };

    let after_chars: Vec<char> = after_line.chars().collect();
    let after = if after_chars.len() > radius_chars {
        let head: String = after_chars[..radius_chars].iter().collect();
        format!("{head}…")
    } else {
        after_line.to_string()
    };

    (before, matched, after)
}

pub fn extract_excerpt(
    text: &str,
    byte_start: usize,
    byte_end: usize,
    radius_chars: usize,
) -> String {
    let prefix = &text[..byte_start];
    let matched = &text[byte_start..byte_end];
    let suffix = &text[byte_end..];

    let before: String = prefix
        .chars()
        .rev()
        .take(radius_chars)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let after: String = suffix.chars().take(radius_chars).collect();

    format!("{before}{matched}{after}").replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_resolve_rel_path_blocks_drive_prefix_ads_and_traversal() {
        let root = Path::new("workspace_root");
        assert!(safe_resolve_rel_path(root, "books/bk_1/chapters/ch_1.txt").is_ok());
        assert!(safe_resolve_rel_path(root, "").is_err());
        assert!(safe_resolve_rel_path(root, "/etc/passwd").is_err());
        assert!(safe_resolve_rel_path(root, "../escape.txt").is_err());
        assert!(safe_resolve_rel_path(root, "books/../escape.txt").is_err());
        assert!(safe_resolve_rel_path(root, "books\\bk_1\\book.json").is_err());
        assert!(safe_resolve_rel_path(root, "books/C:/chapters/evil.txt").is_err());
        assert!(safe_resolve_rel_path(root, "books/D:foo/book.json").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/chapters/ch_1.txt:ads").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/chapters/ch_1\0.txt").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/chapters/ch_1.txt.").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/chapters/ch_1.txt ").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/CON.txt").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/nul").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/com1.json").is_err());
        assert!(safe_resolve_rel_path(root, "books/bk_1/lpt9.md").is_err());
    }

    #[test]
    fn safe_resolve_rel_path_blocks_trailing_space_and_conin_conout() {
        let root = Path::new("workspace_root");
        for bad in [
            "CON .txt",
            "aux .json",
            "CONIN$",
            "CONOUT$",
            "books/CONIN$.txt",
        ] {
            assert!(
                safe_resolve_rel_path(root, bad).is_err(),
                "expected safe_resolve_rel_path to reject {bad:?}"
            );
        }
    }
}
