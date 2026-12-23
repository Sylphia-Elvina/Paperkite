use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{PaperkiteError, PaperkiteResult};

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn normalize_line_endings(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn safe_resolve_rel_path(root: &Path, rel_posix: &str) -> PaperkiteResult<PathBuf> {
    if rel_posix.is_empty() || rel_posix.starts_with('/') || rel_posix.contains('\\') {
        return Err(PaperkiteError::InvalidInput(format!("非法相对路径: {rel_posix}")));
    }
    let mut path = root.to_path_buf();
    for seg in rel_posix.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PaperkiteError::InvalidInput(format!("非法路径片段: {rel_posix}")));
        }
        path.push(seg);
    }
    Ok(path)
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
