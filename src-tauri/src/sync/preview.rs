use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use ulid::Ulid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::{BookMeta, OutlineScope};
use crate::models::entity::EntityCard;
use crate::models::note::NoteItem;
use crate::models::stats::DailyStatsLog;
use crate::models::sync::{SyncFileEntry, SyncManifest};
use crate::models::workspace::{AuthorProfile, WorkspaceIndex};
use crate::models::SCHEMA_VERSION;
use crate::storage::{read_json_bytes, WorkspaceStore};
use crate::sync::engine::{
    entries_same, entry_exists, is_core_index_rel_path, merge_book_meta, merge_daily_stats,
    merge_workspace_index, read_file_if_exists, resolve_download_remote_key,
    run_incremental_sync_with_cache, run_incremental_sync_with_options, same_as_entry,
    validate_downloaded_json_if_applicable, verify_downloaded_sha256, with_rel_path_lock,
    ExpectedRemoteManifestGuard, SyncReport,
};
use crate::sync::linkage::compute_sync_linkage_plan;
use crate::sync::path_filter::{
    is_syncable_rel_path, parse_sync_path_target, parse_sync_text_doc_target,
    walk_sync_files_with_cache, LocalFileSnapshot, SyncBinaryAssetTarget, SyncHashCache,
    SyncPathTarget, SyncTextDocTarget,
};
use crate::sync::SyncProvider;
use crate::transfer::{cleanup_stale_staging_files, staging_dir, StagedExportArtifact};
use crate::util::{safe_resolve_rel_path as rel_to_abs, sha256_hex};

pub(crate) const PREVIEW_MAX_BYTES: u64 = 48 * 1024 * 1024;
pub(crate) const PREVIEW_MAX_FILES: usize = 500;
const EXACT_LCS_CELL_LIMIT: usize = 250_000;

#[derive(Debug, Clone, Copy)]
pub(crate) struct PreviewLimits {
    pub max_bytes: u64,
    pub max_files: usize,
}

impl Default for PreviewLimits {
    fn default() -> Self {
        Self {
            max_bytes: PREVIEW_MAX_BYTES,
            max_files: PREVIEW_MAX_FILES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PendingSyncAction {
    Add,
    Modify,
    Delete,
    Merge,
    Conflict,
}

impl PendingSyncAction {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Add => "新增",
            Self::Modify => "修改",
            Self::Delete => "删除",
            Self::Merge => "合并",
            Self::Conflict => "冲突",
        }
    }

    fn zip_folder_name(self) -> &'static str {
        match self {
            Self::Add => "新增",
            Self::Modify => "修改",
            Self::Delete => "已删除",
            Self::Merge => "合并参考",
            Self::Conflict => "冲突云端版",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PendingSyncItemKind {
    Chapter,
    Outline,
    Entity,
    Note,
    Cover,
    Avatar,
    Index,
    Profile,
    Stats,
}

impl PendingSyncItemKind {
    fn sort_rank(self) -> u8 {
        match self {
            Self::Chapter => 0,
            Self::Outline => 1,
            Self::Entity => 2,
            Self::Note => 3,
            Self::Cover => 4,
            Self::Avatar => 5,
            Self::Profile => 6,
            Self::Index => 7,
            Self::Stats => 8,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Chapter => "章节",
            Self::Outline => "大纲",
            Self::Entity => "设定",
            Self::Note => "笔记",
            Self::Cover => "封面",
            Self::Avatar => "头像",
            Self::Index => "目录索引",
            Self::Profile => "作者资料",
            Self::Stats => "写作统计",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSyncItemSummary {
    pub rel_path: String,
    pub action: PendingSyncAction,
    pub kind: PendingSyncItemKind,
    pub book_id: Option<String>,
    pub book_title: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    pub added_lines: Option<usize>,
    pub deleted_lines: Option<usize>,
    pub summary_text: Option<String>,
    pub local_size_bytes: u64,
    pub remote_size_bytes: u64,
    pub content_cached: bool,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSyncSummary {
    pub plan_id: String,
    pub created_at: DateTime<Utc>,
    pub remote_rev: u64,
    pub lightweight_mode: bool,
    pub degraded_reason: Option<String>,
    pub total_remote_bytes: u64,
    pub add_count: usize,
    pub modify_count: usize,
    pub delete_count: usize,
    pub merge_count: usize,
    pub conflict_count: usize,
    pub local_upload_count: usize,
    pub local_delete_remote_count: usize,
    pub items: Vec<PendingSyncItemSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSyncItemDetail {
    pub rel_path: String,
    pub action: PendingSyncAction,
    pub kind: PendingSyncItemKind,
    pub book_title: Option<String>,
    pub title: String,
    pub is_binary: bool,
    pub local_content: String,
    pub remote_content: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum SyncPrepareOutcome {
    Completed {
        report: SyncReport,
    },
    Pending {
        summary: PendingSyncSummary,
    },
    SkippedPendingPull {
        change_count: usize,
        summary: PendingSyncSummary,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct PendingPlanItemMeta {
    pub rel_path: String,
    pub action: PendingSyncAction,
    pub kind: PendingSyncItemKind,
    pub book_title: Option<String>,
    pub title: String,
    pub is_binary: bool,
    pub remote_entry: Option<SyncFileEntry>,
    pub local_size_bytes: u64,
    pub remote_size_bytes: u64,
    /// Linkage-reconciled bytes for `workspace.json` / `book.json` when P0-1 survival rules ran (M2).
    pub reconciled_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingSyncPlan {
    pub plan_id: String,
    pub remote_etag: Option<String>,
    pub remote_rev: u64,
    pub manifest_missing_remotely: bool,
    pub remote_manifest: SyncManifest,
    pub local_file_hashes: BTreeMap<String, String>,
    pub summary: PendingSyncSummary,
    pub items_meta: BTreeMap<String, PendingPlanItemMeta>,
    pub cached_remote_bytes: BTreeMap<String, Vec<u8>>,
}

impl PendingSyncPlan {
    pub(crate) fn expected_guard(&self) -> ExpectedRemoteManifestGuard {
        let mut file_hashes = BTreeMap::new();
        for (path, entry) in &self.remote_manifest.files {
            let sha = if entry.deleted {
                None
            } else {
                Some(entry.sha256.clone())
            };
            file_hashes.insert(path.clone(), sha);
        }
        ExpectedRemoteManifestGuard {
            etag: self.remote_etag.clone(),
            rev: self.remote_rev,
            manifest_missing: self.manifest_missing_remotely,
            file_hashes,
            local_file_hashes: self.local_file_hashes.clone(),
        }
    }
}

#[derive(Default)]
struct TitleResolver {
    book_titles: HashMap<String, String>,
    chapter_titles: HashMap<(String, String), String>,
    volume_titles: HashMap<(String, String), String>,
    book_outline_titles: HashMap<(String, String), String>,
}

impl TitleResolver {
    fn absorb_workspace_index(&mut self, ws: &WorkspaceIndex) {
        for b in &ws.books {
            if !b.title.trim().is_empty() {
                self.book_titles.insert(b.id.clone(), b.title.clone());
            }
        }
    }

    fn absorb_book_meta(&mut self, book: &BookMeta) {
        if !book.title.trim().is_empty() {
            self.book_titles.insert(book.id.clone(), book.title.clone());
        }
        for vol in &book.volumes {
            self.volume_titles
                .insert((book.id.clone(), vol.id.clone()), vol.title.clone());
        }
        for ch in &book.chapters {
            self.chapter_titles
                .insert((book.id.clone(), ch.id.clone()), ch.title.clone());
        }
        for bo in &book.book_outlines {
            self.book_outline_titles
                .insert((book.id.clone(), bo.id.clone()), bo.title.clone());
        }
    }

    fn load_from_local_and_remote(
        store: &WorkspaceStore,
        cached_remote: &BTreeMap<String, Vec<u8>>,
        book_ids: &BTreeSet<String>,
    ) -> Self {
        let mut resolver = Self::default();
        // Load local first, then remote so new remote titles win while deleted-remote titles still resolve via local.
        if let Ok(Some(bytes)) =
            with_rel_path_lock(store, "workspace.json", || read_file_if_exists(&store.workspace_index_path()))
        {
            if let Ok(ws) = serde_json::from_slice::<WorkspaceIndex>(&bytes) {
                resolver.absorb_workspace_index(&ws);
            }
        }
        for book_id in book_ids {
            let rel = format!("books/{book_id}/book.json");
            if let Ok(abs) = rel_to_abs(store.root(), &rel) {
                if let Ok(Some(bytes)) = with_rel_path_lock(store, &rel, || read_file_if_exists(&abs))
                {
                    if let Ok(book) = serde_json::from_slice::<BookMeta>(&bytes) {
                        resolver.absorb_book_meta(&book);
                    }
                }
            }
        }
        if let Some(bytes) = cached_remote.get("workspace.json") {
            if let Ok(ws) = serde_json::from_slice::<WorkspaceIndex>(bytes) {
                resolver.absorb_workspace_index(&ws);
            }
        }
        for (rel, bytes) in cached_remote {
            if matches!(
                parse_sync_text_doc_target(rel),
                Some(SyncTextDocTarget::BookMeta { .. })
            ) {
                if let Ok(book) = serde_json::from_slice::<BookMeta>(bytes) {
                    resolver.absorb_book_meta(&book);
                }
            }
        }
        resolver
    }

    fn book_title(&self, book_id: &str) -> String {
        self.book_titles
            .get(book_id)
            .cloned()
            .unwrap_or_else(|| format!("作品 ({book_id})"))
    }

    fn resolve_item_title(
        &self,
        target: &SyncPathTarget,
        local_bytes: Option<&[u8]>,
        remote_bytes: Option<&[u8]>,
    ) -> (Option<String>, String, Option<String>) {
        let book_title = target.book_id().map(|id| self.book_title(id));

        match target {
            SyncPathTarget::TextDoc(doc) => match doc {
                SyncTextDocTarget::Chapter {
                    book_id,
                    chapter_id,
                } => {
                    let title = self
                        .chapter_titles
                        .get(&(book_id.clone(), chapter_id.clone()))
                        .cloned()
                        .unwrap_or_else(|| format!("章节 ({chapter_id})"));
                    (book_title, title, Some("正文".to_string()))
                }
                SyncTextDocTarget::Outline { book_id, scope } => {
                    let title = match scope {
                        OutlineScope::Book { outline_id } => self
                            .book_outline_titles
                            .get(&(book_id.clone(), outline_id.clone()))
                            .cloned()
                            .unwrap_or_else(|| "作品总纲".to_string()),
                        OutlineScope::Volume { volume_id } => {
                            let vol = self
                                .volume_titles
                                .get(&(book_id.clone(), volume_id.clone()))
                                .cloned()
                                .unwrap_or_else(|| "分卷".to_string());
                            format!("{vol} · 卷纲")
                        }
                        OutlineScope::Chapter { chapter_id } => {
                            let ch = self
                                .chapter_titles
                                .get(&(book_id.clone(), chapter_id.clone()))
                                .cloned()
                                .unwrap_or_else(|| "章节".to_string());
                            format!("{ch} · 章纲")
                        }
                    };
                    (book_title, title, Some("大纲".to_string()))
                }
                SyncTextDocTarget::Entity { entity_id, .. } => {
                    let parsed_name = remote_bytes
                        .and_then(|b| serde_json::from_slice::<EntityCard>(b).ok())
                        .or_else(|| {
                            local_bytes.and_then(|b| serde_json::from_slice::<EntityCard>(b).ok())
                        })
                        .map(|c| c.name)
                        .filter(|s| !s.trim().is_empty());
                    let title = parsed_name.unwrap_or_else(|| format!("设定 ({entity_id})"));
                    (book_title, title, Some("设定".to_string()))
                }
                SyncTextDocTarget::Note { note_id, .. } => {
                    let parsed_title = remote_bytes
                        .and_then(|b| serde_json::from_slice::<NoteItem>(b).ok())
                        .or_else(|| {
                            local_bytes.and_then(|b| serde_json::from_slice::<NoteItem>(b).ok())
                        })
                        .map(|n| n.title)
                        .filter(|s| !s.trim().is_empty());
                    let title = parsed_title.unwrap_or_else(|| format!("笔记 ({note_id})"));
                    (book_title, title, Some("笔记".to_string()))
                }
                SyncTextDocTarget::BookMeta { .. } => {
                    (book_title, "书籍目录与元信息".to_string(), Some("索引".to_string()))
                }
                SyncTextDocTarget::DailyStats { .. } => {
                    (book_title, "写作统计记录".to_string(), Some("统计".to_string()))
                }
                SyncTextDocTarget::WorkspaceIndex => {
                    (None, "书架与工作区索引".to_string(), Some("索引".to_string()))
                }
                SyncTextDocTarget::AuthorProfile => {
                    (None, "作者资料".to_string(), Some("资料".to_string()))
                }
            },
            SyncPathTarget::BinaryAsset(asset) => match asset {
                SyncBinaryAssetTarget::Cover { .. } => {
                    (book_title, "作品封面".to_string(), Some("图片".to_string()))
                }
                SyncBinaryAssetTarget::Avatar { .. } => {
                    (None, "作者头像".to_string(), Some("图片".to_string()))
                }
            },
        }
    }
}

fn classify_target_kind(target: &SyncPathTarget) -> PendingSyncItemKind {
    match target {
        SyncPathTarget::TextDoc(doc) => match doc {
            SyncTextDocTarget::Chapter { .. } => PendingSyncItemKind::Chapter,
            SyncTextDocTarget::Outline { .. } => PendingSyncItemKind::Outline,
            SyncTextDocTarget::Entity { .. } => PendingSyncItemKind::Entity,
            SyncTextDocTarget::Note { .. } => PendingSyncItemKind::Note,
            SyncTextDocTarget::BookMeta { .. } | SyncTextDocTarget::WorkspaceIndex => {
                PendingSyncItemKind::Index
            }
            SyncTextDocTarget::AuthorProfile => PendingSyncItemKind::Profile,
            SyncTextDocTarget::DailyStats { .. } => PendingSyncItemKind::Stats,
        },
        SyncPathTarget::BinaryAsset(asset) => match asset {
            SyncBinaryAssetTarget::Cover { .. } => PendingSyncItemKind::Cover,
            SyncBinaryAssetTarget::Avatar { .. } => PendingSyncItemKind::Avatar,
        },
    }
}

fn resolve_entity_icon_label(icon_id: &str) -> &str {
    match icon_id {
        "sparkles" => "默认",
        "user" => "人物",
        "users" => "群体",
        "crown" => "皇室",
        "map-pin" => "地点",
        "castle" => "城邦",
        "flag" => "势力",
        "swords" => "兵器",
        "shield" => "防具",
        "wand" => "法术",
        "gem" => "器物",
        "flame" => "力量",
        "book" => "典籍",
        "scroll" => "事件",
        "globe" => "世界",
        "compass" => "秘境",
        "feather" => "生灵",
        other if !other.is_empty() => other,
        _ => "默认",
    }
}

fn resolve_entity_color_label(color_token: &str) -> &str {
    match color_token {
        "character" => "靛蓝",
        "location" => "天青",
        "faction" => "翠绿",
        "artifact" => "琥珀",
        other if !other.is_empty() => other,
        _ => "靛蓝",
    }
}

pub(crate) fn format_entity_readable(bytes: &[u8]) -> Option<String> {
    let card: EntityCard = serde_json::from_slice(bytes).ok()?;
    let mut lines = Vec::new();
    let name = card.name.trim();
    lines.push(format!(
        "名称：{}",
        if name.is_empty() { "未命名设定" } else { name }
    ));

    let icon_id = card.icon.trim();
    let icon_label = resolve_entity_icon_label(if icon_id.is_empty() {
        "sparkles"
    } else {
        icon_id
    });
    let color_token = card.color_token.trim();
    let color_label = resolve_entity_color_label(if color_token.is_empty() {
        "character"
    } else {
        color_token
    });
    lines.push(format!("图标与色标：{icon_label} · {color_label}"));
    lines.push(format!(
        "正文高亮：{}",
        if card.highlight_enabled { "开启" } else { "关闭" }
    ));

    let aliases: Vec<&str> = card
        .aliases
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    lines.push(format!(
        "别名：{}",
        if aliases.is_empty() {
            "无".to_string()
        } else {
            aliases.join("、")
        }
    ));

    let tags: Vec<&str> = card
        .tags
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    lines.push(format!(
        "标签：{}",
        if tags.is_empty() {
            "无".to_string()
        } else {
            tags.join("、")
        }
    ));

    let fields: Vec<(&str, &str)> = card
        .summary_fields
        .iter()
        .map(|f| (f.label.trim(), f.value.trim()))
        .filter(|(l, v)| !l.is_empty() || !v.is_empty())
        .collect();
    lines.push(String::new());
    lines.push("【核心属性】".to_string());
    if fields.is_empty() {
        lines.push("（暂无核心属性）".to_string());
    } else {
        for (l, v) in fields {
            let label = if l.is_empty() { "属性" } else { l };
            let value = if v.is_empty() { "（空）" } else { v };
            lines.push(format!("{label}：{value}"));
        }
    }

    let detail = card
        .detail_markdown
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let detail_trimmed = detail.trim();
    lines.push(String::new());
    lines.push("【详细设定】".to_string());
    lines.push(if detail_trimmed.is_empty() {
        "（暂无详细设定）".to_string()
    } else {
        detail_trimmed.to_string()
    });
    Some(lines.join("\n"))
}

pub(crate) fn format_note_readable(bytes: &[u8]) -> Option<String> {
    let note: NoteItem = serde_json::from_slice(bytes).ok()?;
    let mut lines = Vec::new();
    let title = note.title.trim();
    lines.push(format!(
        "标题：{}",
        if title.is_empty() { "无标题笔记" } else { title }
    ));
    let tags: Vec<&str> = note
        .tags
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    lines.push(format!(
        "标签：{}",
        if tags.is_empty() {
            "无".to_string()
        } else {
            tags.join("、")
        }
    ));
    let content = note.content.replace("\r\n", "\n").replace('\r', "\n");
    let content_trimmed = content.trim();
    lines.push(String::new());
    lines.push("【笔记正文】".to_string());
    lines.push(if content_trimmed.is_empty() {
        "（暂无正文）".to_string()
    } else {
        content_trimmed.to_string()
    });
    Some(lines.join("\n"))
}

pub(crate) fn format_profile_readable(bytes: &[u8]) -> Option<String> {
    let profile: AuthorProfile = serde_json::from_slice(bytes).ok()?;
    let mut lines = Vec::new();
    let nickname = profile.nickname.trim();
    lines.push(format!(
        "笔名：{}",
        if nickname.is_empty() { "未设置" } else { nickname }
    ));
    match profile
        .avatar_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(avatar) => lines.push(format!("头像文件：{avatar}")),
        None => lines.push("头像文件：未设置".to_string()),
    }
    let bio = profile.bio.replace("\r\n", "\n").replace('\r', "\n");
    let bio_trimmed = bio.trim();
    lines.push(String::new());
    lines.push("【个人签名】".to_string());
    lines.push(if bio_trimmed.is_empty() {
        "（暂无签名）".to_string()
    } else {
        bio_trimmed.to_string()
    });
    Some(lines.join("\n"))
}

fn format_bytes_for_diff(rel_path: &str, kind: PendingSyncItemKind, bytes: &[u8]) -> String {
    match kind {
        PendingSyncItemKind::Chapter | PendingSyncItemKind::Outline => {
            String::from_utf8_lossy(bytes).into_owned()
        }
        PendingSyncItemKind::Entity => format_entity_readable(bytes)
            .unwrap_or_else(|| pretty_json_or_utf8(bytes)),
        PendingSyncItemKind::Note => format_note_readable(bytes)
            .unwrap_or_else(|| pretty_json_or_utf8(bytes)),
        PendingSyncItemKind::Profile => format_profile_readable(bytes)
            .unwrap_or_else(|| pretty_json_or_utf8(bytes)),
        PendingSyncItemKind::Index | PendingSyncItemKind::Stats => {
            let _ = rel_path;
            pretty_json_or_utf8(bytes)
        }
        PendingSyncItemKind::Cover | PendingSyncItemKind::Avatar => String::new(),
    }
}

fn pretty_json_or_utf8(bytes: &[u8]) -> String {
    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) {
        if let Ok(pretty) = serde_json::to_string_pretty(&val) {
            return pretty;
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub(crate) fn compute_line_diff_counts(local_text: &str, remote_text: &str) -> (usize, usize) {
    let a: Vec<&str> = local_text.lines().collect();
    let b: Vec<&str> = remote_text.lines().collect();
    if a.is_empty() {
        return (b.len(), 0);
    }
    if b.is_empty() {
        return (0, a.len());
    }

    let mut prefix = 0usize;
    let min_len = a.len().min(b.len());
    while prefix < min_len && a[prefix] == b[prefix] {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < (a.len() - prefix).min(b.len() - prefix)
        && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let a_mid = &a[prefix..a.len() - suffix];
    let b_mid = &b[prefix..b.len() - suffix];
    if a_mid.is_empty() && b_mid.is_empty() {
        return (0, 0);
    }
    if a_mid.is_empty() {
        return (b_mid.len(), 0);
    }
    if b_mid.is_empty() {
        return (0, a_mid.len());
    }

    let common = if a_mid.len().saturating_mul(b_mid.len()) <= EXACT_LCS_CELL_LIMIT {
        let mut prev = vec![0usize; b_mid.len() + 1];
        let mut curr = vec![0usize; b_mid.len() + 1];
        for &la in a_mid {
            for (j, &lb) in b_mid.iter().enumerate() {
                curr[j + 1] = if la == lb {
                    prev[j] + 1
                } else {
                    prev[j + 1].max(curr[j])
                };
            }
            std::mem::swap(&mut prev, &mut curr);
        }
        prev[b_mid.len()]
    } else {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for &line in a_mid {
            *counts.entry(line).or_insert(0) += 1;
        }
        let mut matched = 0usize;
        for &line in b_mid {
            if let Some(c) = counts.get_mut(line) {
                if *c > 0 {
                    *c -= 1;
                    matched += 1;
                }
            }
        }
        matched
    };

    (
        b_mid.len().saturating_sub(common),
        a_mid.len().saturating_sub(common),
    )
}

fn format_byte_size_zh(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn summarize_structured_index(
    target: &SyncTextDocTarget,
    action: PendingSyncAction,
    local_bytes: Option<&[u8]>,
    remote_bytes: Option<&[u8]>,
) -> String {
    match target {
        SyncTextDocTarget::WorkspaceIndex => {
            let local_ws =
                local_bytes.and_then(|b| serde_json::from_slice::<WorkspaceIndex>(b).ok());
            let remote_ws =
                remote_bytes.and_then(|b| serde_json::from_slice::<WorkspaceIndex>(b).ok());
            if let (Some(l), Some(r)) = (local_ws, remote_ws) {
                let l_ids: HashSet<&str> = l.books.iter().map(|b| b.id.as_str()).collect();
                let r_ids: HashSet<&str> = r.books.iter().map(|b| b.id.as_str()).collect();
                let added = r_ids.difference(&l_ids).count();
                let removed = l_ids.difference(&r_ids).count();
                if added > 0 || removed > 0 {
                    return format!("书架更新（+{added} / -{removed} 本）");
                }
                return match action {
                    PendingSyncAction::Merge => "书架结构自动合并".to_string(),
                    _ => "书架顺序或作品信息更新".to_string(),
                };
            }
            match action {
                PendingSyncAction::Add => "新建书架索引".to_string(),
                PendingSyncAction::Merge => "书架结构自动合并".to_string(),
                _ => "书架索引更新".to_string(),
            }
        }
        SyncTextDocTarget::BookMeta { .. } => {
            let local_b = local_bytes.and_then(|b| serde_json::from_slice::<BookMeta>(b).ok());
            let remote_b = remote_bytes.and_then(|b| serde_json::from_slice::<BookMeta>(b).ok());
            if let (Some(l), Some(r)) = (local_b, remote_b) {
                let l_chs: HashSet<&str> = l.chapters.iter().map(|c| c.id.as_str()).collect();
                let r_chs: HashSet<&str> = r.chapters.iter().map(|c| c.id.as_str()).collect();
                let added = r_chs.difference(&l_chs).count();
                let removed = l_chs.difference(&r_chs).count();
                if added > 0 || removed > 0 {
                    return format!("目录结构更新（+{added} / -{removed} 章）");
                }
                return match action {
                    PendingSyncAction::Merge => "书籍目录自动合并".to_string(),
                    _ => "书籍目录或元信息更新".to_string(),
                };
            }
            match action {
                PendingSyncAction::Add => "新增作品目录".to_string(),
                PendingSyncAction::Delete => "移除作品目录".to_string(),
                PendingSyncAction::Merge => "书籍目录自动合并".to_string(),
                _ => "书籍目录更新".to_string(),
            }
        }
        SyncTextDocTarget::DailyStats { .. } => match action {
            PendingSyncAction::Merge => "写作字数统计自动合并".to_string(),
            _ => "写作字数统计更新".to_string(),
        },
        SyncTextDocTarget::Chapter { .. }
        | SyncTextDocTarget::Outline { .. }
        | SyncTextDocTarget::Entity { .. }
        | SyncTextDocTarget::Note { .. }
        | SyncTextDocTarget::AuthorProfile => "元数据更新".to_string(),
    }
}

pub(crate) fn prepare_sync_plan_with_provider(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    device_id: &str,
    confirm_before_pull: bool,
    skip_pull_if_pending: bool,
    mut hash_cache: Option<&mut SyncHashCache>,
    limits: PreviewLimits,
) -> PaperkiteResult<(SyncPrepareOutcome, Option<PendingSyncPlan>)> {
    if !confirm_before_pull {
        let report =
            run_incremental_sync_with_cache(store, provider, device_id, hash_cache.as_deref_mut())?;
        return Ok((SyncPrepareOutcome::Completed { report }, None));
    }

    let local_state = store.load_sync_state()?;
    let base_manifest = local_state.base_manifest.clone();

    let mut local_files: BTreeMap<String, LocalFileSnapshot> = BTreeMap::new();
    walk_sync_files_with_cache(
        store.root(),
        store.root(),
        &mut local_files,
        hash_cache.as_deref_mut(),
    )?;

    let (remote_manifest_opt, remote_etag) = match provider.fetch_manifest()? {
        Some((m, etag)) => (Some(m), etag),
        None => (None, None),
    };
    let manifest_missing_remotely = remote_manifest_opt.is_none();
    let remote_manifest_empty = remote_manifest_opt
        .as_ref()
        .is_some_and(|m| m.files.is_empty());

    if (manifest_missing_remotely || remote_manifest_empty)
        && base_manifest.files.values().any(|entry| !entry.deleted)
    {
        return Err(PaperkiteError::Sync(
            crate::sync::engine::REMOTE_MANIFEST_EMPTY_GUARD_MSG.into(),
        ));
    }

    let remote_manifest = remote_manifest_opt.unwrap_or_else(|| SyncManifest {
        schema_version: SCHEMA_VERSION,
        rev: 0,
        updated_at: DateTime::<Utc>::from_timestamp(0, 0).unwrap_or_else(Utc::now),
        files: BTreeMap::new(),
        extensions: Default::default(),
    });

    let mut all_paths: BTreeSet<String> = BTreeSet::new();
    for p in local_files.keys() {
        all_paths.insert(p.clone());
    }
    for p in base_manifest.files.keys() {
        if is_syncable_rel_path(p) {
            all_paths.insert(p.clone());
        }
    }
    for p in remote_manifest.files.keys() {
        if is_syncable_rel_path(p) {
            all_paths.insert(p.clone());
        }
    }

    // M2-3: Pre-fetch differing structural indices (workspace.json & book.json) when interactive,
    // or minimally in background `skip_pull_if_pending` mode whenever deletion-vs-edit linkage is possible.
    let has_delete_vs_edit_risk = if skip_pull_if_pending {
        let mut any_missing_one_side = false;
        let mut any_present_changed = false;
        for rel_path in &all_paths {
            let local_snap = local_files.get(rel_path);
            let base_entry = base_manifest.files.get(rel_path);
            let remote_entry = remote_manifest.files.get(rel_path);
            if same_as_entry(local_snap, remote_entry) {
                continue;
            }
            let local_exists = local_snap.is_some();
            let remote_exists = entry_exists(remote_entry).is_some();
            let local_changed = !same_as_entry(local_snap, base_entry);
            let remote_changed = !entries_same(remote_entry, base_entry);
            if local_exists != remote_exists && (local_changed || remote_changed) {
                any_missing_one_side = true;
            }
            if (local_exists && local_changed) || (remote_exists && remote_changed) {
                any_present_changed = true;
            }
        }
        any_missing_one_side && any_present_changed
    } else {
        false
    };

    let mut prefetched_indices: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    if !skip_pull_if_pending || has_delete_vs_edit_risk {
        for rel_path in &all_paths {
            let is_structural =
                parse_sync_text_doc_target(rel_path).is_some_and(|t| t.is_structural_index());
            if !is_structural {
                continue;
            }
            let local_snap = local_files.get(rel_path);
            let remote_entry = remote_manifest.files.get(rel_path);
            if same_as_entry(local_snap, remote_entry) {
                continue;
            }
            if let Some(re) = entry_exists(remote_entry) {
                let remote_key = resolve_download_remote_key(rel_path, re)?;
                let bytes = provider.download_file(&remote_key)?;
                verify_downloaded_sha256(rel_path, &bytes, &re.sha256)?;
                validate_downloaded_json_if_applicable(rel_path, &bytes)?;
                prefetched_indices.insert(rel_path.clone(), bytes);
            }
        }
    }

    let linkage = compute_sync_linkage_plan(
        store,
        &all_paths,
        &local_files,
        &base_manifest,
        &remote_manifest,
        &prefetched_indices,
    )?;

    struct RawPullItem {
        rel_path: String,
        target: SyncPathTarget,
        action: PendingSyncAction,
        kind: PendingSyncItemKind,
        remote_entry: Option<SyncFileEntry>,
        local_snap: Option<LocalFileSnapshot>,
        reconciled_bytes: Option<Vec<u8>>,
    }

    let mut pull_items: Vec<RawPullItem> = Vec::new();
    let mut local_upload_count = 0usize;
    let mut local_delete_remote_count = 0usize;

    for rel_path in all_paths {
        let Some(target) = parse_sync_path_target(&rel_path) else {
            continue;
        };
        let local_snap = local_files.get(&rel_path);
        let base_entry = base_manifest.files.get(&rel_path);
        let remote_entry = remote_manifest.files.get(&rel_path);
        let kind = classify_target_kind(&target);

        // M2-2: Only surface linkage-reconciled workspace.json/book.json as Merge when it actually
        // changes local disk bytes; otherwise treat pure remote backfill as local upload.
        match &target {
            SyncPathTarget::TextDoc(SyncTextDocTarget::WorkspaceIndex) => {
                if let Some(ref reconciled_ws) = linkage.reconciled_workspace {
                    let merged_bytes = serde_json::to_vec_pretty(reconciled_ws)?;
                    let merged_sha = sha256_hex(&merged_bytes);
                    if local_snap.map(|l| l.sha256.as_str()) != Some(merged_sha.as_str()) {
                        pull_items.push(RawPullItem {
                            rel_path,
                            target,
                            action: PendingSyncAction::Merge,
                            kind,
                            remote_entry: entry_exists(remote_entry).cloned(),
                            local_snap: local_snap.cloned(),
                            reconciled_bytes: Some(merged_bytes),
                        });
                    } else if entry_exists(remote_entry).map(|e| e.sha256.as_str())
                        != Some(merged_sha.as_str())
                    {
                        local_upload_count += 1;
                    }
                    continue;
                }
            }
            SyncPathTarget::TextDoc(SyncTextDocTarget::BookMeta { book_id }) => {
                if let Some(reconciled_book) = linkage.reconciled_books.get(book_id) {
                    let merged_bytes = serde_json::to_vec_pretty(reconciled_book)?;
                    let merged_sha = sha256_hex(&merged_bytes);
                    if local_snap.map(|l| l.sha256.as_str()) != Some(merged_sha.as_str()) {
                        pull_items.push(RawPullItem {
                            rel_path,
                            target,
                            action: PendingSyncAction::Merge,
                            kind,
                            remote_entry: entry_exists(remote_entry).cloned(),
                            local_snap: local_snap.cloned(),
                            reconciled_bytes: Some(merged_bytes),
                        });
                    } else if entry_exists(remote_entry).map(|e| e.sha256.as_str())
                        != Some(merged_sha.as_str())
                    {
                        local_upload_count += 1;
                    }
                    continue;
                }
            }
            SyncPathTarget::TextDoc(
                SyncTextDocTarget::Chapter { .. }
                | SyncTextDocTarget::Outline { .. }
                | SyncTextDocTarget::Entity { .. }
                | SyncTextDocTarget::Note { .. }
                | SyncTextDocTarget::DailyStats { .. }
                | SyncTextDocTarget::AuthorProfile,
            )
            | SyncPathTarget::BinaryAsset(_) => {}
        }

        if same_as_entry(local_snap, remote_entry) {
            continue;
        }

        let local_unchanged = same_as_entry(local_snap, base_entry);
        let remote_unchanged = entries_same(remote_entry, base_entry);

        // Case 2: Only local changed -> remote upload / remote delete (with P0-1 survival check)
        if remote_unchanged && !local_unchanged {
            if local_snap.is_some() {
                local_upload_count += 1;
            } else if let Some(re) = entry_exists(remote_entry) {
                if linkage.should_restore_from_remote_instead_of_delete_remote(&target) {
                    pull_items.push(RawPullItem {
                        rel_path,
                        target,
                        action: PendingSyncAction::Add,
                        kind,
                        remote_entry: Some(re.clone()),
                        local_snap: None,
                        reconciled_bytes: None,
                    });
                } else {
                    local_delete_remote_count += 1;
                }
            } else {
                local_delete_remote_count += 1;
            }
            continue;
        }

        // Case 1: Only remote changed
        if local_unchanged && !remote_unchanged {
            match (local_snap, entry_exists(remote_entry)) {
                (None, Some(re)) => pull_items.push(RawPullItem {
                    rel_path,
                    target,
                    action: PendingSyncAction::Add,
                    kind,
                    remote_entry: Some(re.clone()),
                    local_snap: None,
                    reconciled_bytes: None,
                }),
                (Some(ls), Some(re)) => pull_items.push(RawPullItem {
                    rel_path,
                    target,
                    action: PendingSyncAction::Modify,
                    kind,
                    remote_entry: Some(re.clone()),
                    local_snap: Some(ls.clone()),
                    reconciled_bytes: None,
                }),
                (Some(ls), None) => {
                    if linkage.should_reupload_from_local_instead_of_delete_local(&target) {
                        local_upload_count += 1;
                    } else {
                        pull_items.push(RawPullItem {
                            rel_path,
                            target,
                            action: PendingSyncAction::Delete,
                            kind,
                            remote_entry: None,
                            local_snap: Some(ls.clone()),
                            reconciled_bytes: None,
                        });
                    }
                }
                (None, None) => {}
            }
            continue;
        }

        // Case 3: Both sides diverged
        match (local_snap, entry_exists(remote_entry)) {
            (Some(ls), Some(re)) => match &target {
                SyncPathTarget::TextDoc(
                    SyncTextDocTarget::WorkspaceIndex
                    | SyncTextDocTarget::BookMeta { .. }
                    | SyncTextDocTarget::DailyStats { .. },
                ) => {
                    pull_items.push(RawPullItem {
                        rel_path,
                        target,
                        action: PendingSyncAction::Merge,
                        kind,
                        remote_entry: Some(re.clone()),
                        local_snap: Some(ls.clone()),
                        reconciled_bytes: None,
                    });
                }
                SyncPathTarget::BinaryAsset(_) => {
                    // M2-4: Mirror engine.rs LWW rule (`re.updated_at > ls.updated_at`).
                    if re.updated_at > ls.updated_at {
                        pull_items.push(RawPullItem {
                            rel_path,
                            target,
                            action: PendingSyncAction::Modify,
                            kind,
                            remote_entry: Some(re.clone()),
                            local_snap: Some(ls.clone()),
                            reconciled_bytes: None,
                        });
                    } else {
                        local_upload_count += 1;
                    }
                }
                SyncPathTarget::TextDoc(
                    SyncTextDocTarget::Chapter { .. }
                    | SyncTextDocTarget::Outline { .. }
                    | SyncTextDocTarget::Entity { .. }
                    | SyncTextDocTarget::Note { .. }
                    | SyncTextDocTarget::AuthorProfile,
                ) => {
                    pull_items.push(RawPullItem {
                        rel_path,
                        target,
                        action: PendingSyncAction::Conflict,
                        kind,
                        remote_entry: Some(re.clone()),
                        local_snap: Some(ls.clone()),
                        reconciled_bytes: None,
                    });
                }
            },
            (Some(_), None) => {
                // Local exists, remote deleted -> engine preserves local & re-uploads
                local_upload_count += 1;
            }
            (None, Some(re)) => {
                // Local deleted, remote modified -> restore remote to local
                pull_items.push(RawPullItem {
                    rel_path,
                    target,
                    action: PendingSyncAction::Add,
                    kind,
                    remote_entry: Some(re.clone()),
                    local_snap: None,
                    reconciled_bytes: None,
                });
            }
            (None, None) => {}
        }
    }

    // Pure local uploads (or completely up-to-date) -> complete silently without popup
    if pull_items.is_empty() {
        let report =
            run_incremental_sync_with_cache(store, provider, device_id, hash_cache)?;
        return Ok((SyncPrepareOutcome::Completed { report }, None));
    }

    let total_remote_bytes: u64 = pull_items
        .iter()
        .filter_map(|item| item.remote_entry.as_ref().map(|e| e.size))
        .fold(0u64, |acc, size| acc.saturating_add(size));
    let over_bytes = total_remote_bytes > limits.max_bytes;
    let over_files = pull_items.len() > limits.max_files;
    let lightweight_mode = skip_pull_if_pending || over_bytes || over_files;
    let degraded_reason = if skip_pull_if_pending {
        None
    } else if over_bytes || over_files {
        Some(format!(
            "本次待拉取变更较大（{} 个文件，约 {}），已自动切换为轻量清单模式：点击具体条目时按需加载差异，确认后流式下载落盘。",
            pull_items.len(),
            format_byte_size_zh(total_remote_bytes)
        ))
    } else {
        None
    };

    // Collect relevant book IDs for readable title resolution
    let mut book_ids: BTreeSet<String> = BTreeSet::new();
    for item in &pull_items {
        if let Some(bid) = item.target.book_id() {
            book_ids.insert(bid.to_string());
        }
    }

    // Pre-fetch remote bytes:
    // - In normal mode: download all remote items needed for preview & verify SHA-256 + JSON
    // - In lightweight mode (not skipped): pre-fetch only core index JSONs (workspace.json / book.json) for readable titles
    // - In skip_pull_if_pending mode: zero extra remote content downloads
    let mut cached_remote_bytes: BTreeMap<String, Vec<u8>> = prefetched_indices;
    if !skip_pull_if_pending {
        for item in &pull_items {
            if cached_remote_bytes.contains_key(&item.rel_path) {
                continue;
            }
            let Some(re) = item.remote_entry.as_ref() else {
                continue;
            };
            let should_fetch = if lightweight_mode {
                matches!(
                    item.target,
                    SyncPathTarget::TextDoc(
                        SyncTextDocTarget::WorkspaceIndex | SyncTextDocTarget::BookMeta { .. }
                    )
                )
            } else {
                true
            };
            if !should_fetch {
                continue;
            }
            let remote_key = resolve_download_remote_key(&item.rel_path, re)?;
            let bytes = provider.download_file(&remote_key)?;
            verify_downloaded_sha256(&item.rel_path, &bytes, &re.sha256)?;
            validate_downloaded_json_if_applicable(&item.rel_path, &bytes)?;
            cached_remote_bytes.insert(item.rel_path.clone(), bytes);
        }
    }

    let resolver =
        TitleResolver::load_from_local_and_remote(store, &cached_remote_bytes, &book_ids);

    let mut add_count = 0usize;
    let mut modify_count = 0usize;
    let mut delete_count = 0usize;
    let mut merge_count = 0usize;
    let mut conflict_count = 0usize;

    let mut summaries: Vec<PendingSyncItemSummary> = Vec::with_capacity(pull_items.len());
    let mut items_meta: BTreeMap<String, PendingPlanItemMeta> = BTreeMap::new();

    for item in pull_items {
        match item.action {
            PendingSyncAction::Add => add_count += 1,
            PendingSyncAction::Modify => modify_count += 1,
            PendingSyncAction::Delete => delete_count += 1,
            PendingSyncAction::Merge => merge_count += 1,
            PendingSyncAction::Conflict => conflict_count += 1,
        }

        let is_binary = item.target.is_binary_asset();
        let remote_bytes_opt = cached_remote_bytes.get(&item.rel_path).map(|v| v.as_slice());
        let content_cached = item.remote_entry.is_none()
            || remote_bytes_opt.is_some()
            || item.reconciled_bytes.is_some();

        // Read local file bytes only when needed for title/line-diff (never read binary assets just for diff)
        let local_bytes_opt = if !skip_pull_if_pending && !is_binary {
            if let Some(ls) = item.local_snap.as_ref() {
                let need_local = content_cached
                    || matches!(
                        item.kind,
                        PendingSyncItemKind::Entity | PendingSyncItemKind::Note
                    );
                if need_local {
                    with_rel_path_lock(store, &item.rel_path, || read_file_if_exists(&ls.abs_path))
                        .ok()
                        .flatten()
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let (book_title, title, subtitle) = resolver.resolve_item_title(
            &item.target,
            local_bytes_opt.as_deref(),
            remote_bytes_opt,
        );
        let book_id = item.target.book_id().map(str::to_string);
        let local_size_bytes = item.local_snap.as_ref().map(|s| s.size).unwrap_or(0);
        let remote_size_bytes = item.remote_entry.as_ref().map(|e| e.size).unwrap_or(0);

        let (added_lines, deleted_lines, summary_text) = if is_binary {
            let text = match item.action {
                PendingSyncAction::Add => {
                    format!("新增图片（{}）", format_byte_size_zh(remote_size_bytes))
                }
                PendingSyncAction::Delete => {
                    format!("移除图片（{}）", format_byte_size_zh(local_size_bytes))
                }
                _ => format!(
                    "图片变更（{}）",
                    format_byte_size_zh(remote_size_bytes)
                ),
            };
            (None, None, Some(text))
        } else if is_core_index_rel_path(&item.rel_path) && item.kind != PendingSyncItemKind::Profile
        {
            let text = match &item.target {
                SyncPathTarget::TextDoc(doc) => summarize_structured_index(
                    doc,
                    item.action,
                    local_bytes_opt.as_deref(),
                    item.reconciled_bytes.as_deref().or(remote_bytes_opt),
                ),
                SyncPathTarget::BinaryAsset(_) => "元数据更新".to_string(),
            };
            (None, None, Some(text))
        } else if !content_cached {
            (
                None,
                None,
                Some(format!(
                    "约 {} · 点击查看详情",
                    format_byte_size_zh(remote_size_bytes)
                )),
            )
        } else {
            let local_text = local_bytes_opt
                .as_deref()
                .map(|b| format_bytes_for_diff(&item.rel_path, item.kind, b))
                .unwrap_or_default();
            let remote_text = remote_bytes_opt
                .map(|b| format_bytes_for_diff(&item.rel_path, item.kind, b))
                .unwrap_or_default();
            let (added, deleted) = compute_line_diff_counts(&local_text, &remote_text);
            (Some(added), Some(deleted), None)
        };

        items_meta.insert(
            item.rel_path.clone(),
            PendingPlanItemMeta {
                rel_path: item.rel_path.clone(),
                action: item.action,
                kind: item.kind,
                book_title: book_title.clone(),
                title: title.clone(),
                is_binary,
                remote_entry: item.remote_entry,
                local_size_bytes,
                remote_size_bytes,
                reconciled_bytes: item.reconciled_bytes,
            },
        );

        summaries.push(PendingSyncItemSummary {
            rel_path: item.rel_path,
            action: item.action,
            kind: item.kind,
            book_id,
            book_title,
            title,
            subtitle,
            added_lines,
            deleted_lines,
            summary_text,
            local_size_bytes,
            remote_size_bytes,
            content_cached,
            is_binary,
        });
    }

    summaries.sort_by(|a, b| {
        a.kind
            .sort_rank()
            .cmp(&b.kind.sort_rank())
            .then_with(|| a.book_title.cmp(&b.book_title))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });

    let plan_id = format!("sp_{}", Ulid::new());
    let created_at = Utc::now();
    let change_count = summaries.len();

    let summary = PendingSyncSummary {
        plan_id: plan_id.clone(),
        created_at,
        remote_rev: remote_manifest.rev,
        lightweight_mode,
        degraded_reason,
        total_remote_bytes,
        add_count,
        modify_count,
        delete_count,
        merge_count,
        conflict_count,
        local_upload_count,
        local_delete_remote_count,
        items: summaries,
    };

    if skip_pull_if_pending {
        return Ok((
            SyncPrepareOutcome::SkippedPendingPull {
                change_count,
                summary,
            },
            None,
        ));
    }

    let local_file_hashes: BTreeMap<String, String> = local_files
        .iter()
        .map(|(k, v)| (k.clone(), v.sha256.clone()))
        .collect();

    let plan = PendingSyncPlan {
        plan_id,
        remote_etag,
        remote_rev: remote_manifest.rev,
        manifest_missing_remotely,
        remote_manifest,
        local_file_hashes,
        summary: summary.clone(),
        items_meta,
        cached_remote_bytes,
    };

    Ok((SyncPrepareOutcome::Pending { summary }, Some(plan)))
}

pub(crate) fn build_item_detail(
    store: &WorkspaceStore,
    meta: &PendingPlanItemMeta,
    remote_bytes: Option<&[u8]>,
) -> PaperkiteResult<PendingSyncItemDetail> {
    if meta.is_binary {
        let note = match meta.action {
            PendingSyncAction::Add => format!(
                "云端新增图片资源（约 {}），应用后将保存至本机。",
                format_byte_size_zh(meta.remote_size_bytes)
            ),
            PendingSyncAction::Delete => format!(
                "云端已移除该图片资源（本机约 {}），应用后将从本机删除。",
                format_byte_size_zh(meta.local_size_bytes)
            ),
            _ => format!(
                "二进制图片资源无法展示文本行差异（本机约 {} → 云端约 {}）。",
                format_byte_size_zh(meta.local_size_bytes),
                format_byte_size_zh(meta.remote_size_bytes)
            ),
        };
        return Ok(PendingSyncItemDetail {
            rel_path: meta.rel_path.clone(),
            action: meta.action,
            kind: meta.kind,
            book_title: meta.book_title.clone(),
            title: meta.title.clone(),
            is_binary: true,
            local_content: String::new(),
            remote_content: String::new(),
            note: Some(note),
        });
    }

    let abs = rel_to_abs(store.root(), &meta.rel_path)?;
    let local_bytes = with_rel_path_lock(store, &meta.rel_path, || read_file_if_exists(&abs))?;
    let local_content = local_bytes
        .as_deref()
        .map(|b| format_bytes_for_diff(&meta.rel_path, meta.kind, b))
        .unwrap_or_default();

    let (remote_content, note) = match meta.action {
        PendingSyncAction::Delete => (
            String::new(),
            Some("云端已删除该文件，确认应用后将从本机移除（正文、大纲、设定卡与笔记在移除前会自动创建同步前快照）。".to_string()),
        ),
        PendingSyncAction::Merge => {
            let merged_preview = compute_merge_preview_text(
                store,
                &meta.rel_path,
                local_bytes.as_deref(),
                remote_bytes,
                meta.reconciled_bytes.as_deref(),
            );
            let content = merged_preview.unwrap_or_else(|| {
                remote_bytes
                    .map(|b| format_bytes_for_diff(&meta.rel_path, meta.kind, b))
                    .unwrap_or_default()
            });
            (content, None)
        }
        PendingSyncAction::Conflict => (
            remote_bytes
                .map(|b| format_bytes_for_diff(&meta.rel_path, meta.kind, b))
                .unwrap_or_default(),
            Some("本机与云端同时修改了该内容：应用后本地文件保持不动，云端版本将保存为冲突副本，随后请在冲突窗口中完成「本地 / 云端」二选一。".to_string()),
        ),
        PendingSyncAction::Add | PendingSyncAction::Modify => (
            remote_bytes
                .map(|b| format_bytes_for_diff(&meta.rel_path, meta.kind, b))
                .unwrap_or_default(),
            None,
        ),
    };

    Ok(PendingSyncItemDetail {
        rel_path: meta.rel_path.clone(),
        action: meta.action,
        kind: meta.kind,
        book_title: meta.book_title.clone(),
        title: meta.title.clone(),
        is_binary: false,
        local_content,
        remote_content,
        note,
    })
}

fn compute_merge_preview_text(
    store: &WorkspaceStore,
    rel_path: &str,
    local_bytes: Option<&[u8]>,
    remote_bytes: Option<&[u8]>,
    reconciled_bytes: Option<&[u8]>,
) -> Option<String> {
    if let Some(bytes) = reconciled_bytes {
        return Some(pretty_json_or_utf8(bytes));
    }
    let (local_b, remote_b) = (local_bytes?, remote_bytes?);
    let target = parse_sync_text_doc_target(rel_path)?;
    match target {
        SyncTextDocTarget::WorkspaceIndex => {
            let l = read_json_bytes::<WorkspaceIndex>(local_b).ok()?;
            let r = read_json_bytes::<WorkspaceIndex>(remote_b).ok()?;
            let base = store.read_sync_workspace_base();
            let merged = merge_workspace_index(&l, base.as_ref(), &r);
            serde_json::to_string_pretty(&merged).ok()
        }
        SyncTextDocTarget::BookMeta { book_id } => {
            let l = read_json_bytes::<BookMeta>(local_b).ok()?;
            let r = read_json_bytes::<BookMeta>(remote_b).ok()?;
            let base = store.read_sync_book_base(&book_id);
            let merged = merge_book_meta(&l, base.as_ref(), &r);
            serde_json::to_string_pretty(&merged).ok()
        }
        SyncTextDocTarget::DailyStats { .. } => {
            let l = read_json_bytes::<DailyStatsLog>(local_b).ok()?;
            let r = read_json_bytes::<DailyStatsLog>(remote_b).ok()?;
            let merged = merge_daily_stats(&l, &r);
            serde_json::to_string_pretty(&merged).ok()
        }
        SyncTextDocTarget::Chapter { .. }
        | SyncTextDocTarget::Outline { .. }
        | SyncTextDocTarget::Entity { .. }
        | SyncTextDocTarget::Note { .. }
        | SyncTextDocTarget::AuthorProfile => None,
    }
}

pub(crate) fn commit_pending_plan_with_provider(
    store: &WorkspaceStore,
    provider: &dyn SyncProvider,
    device_id: &str,
    plan: &PendingSyncPlan,
    hash_cache: Option<&mut SyncHashCache>,
) -> PaperkiteResult<SyncReport> {
    let guard = plan.expected_guard();
    run_incremental_sync_with_options(
        store,
        provider,
        device_id,
        hash_cache,
        Some(&plan.cached_remote_bytes),
        Some(&guard),
    )
}

fn sanitize_zip_segment(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::new();
    for ch in raw.chars() {
        if ch.is_control()
            || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    let mut result = if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    };
    let stem_upper = result
        .split('.')
        .next()
        .unwrap_or(result.as_str())
        .to_ascii_uppercase();
    let is_reserved = matches!(
        stem_upper.as_str(),
        "CON"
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
    );
    if is_reserved {
        result = format!("_{result}");
    }
    if result.chars().count() > 80 {
        result = result.chars().take(80).collect();
        result = result.trim_end_matches(['.', ' ']).to_string();
        if result.is_empty() {
            result = fallback.to_string();
        }
    }
    result
}

fn allocate_unique_zip_path(
    used_lower: &mut HashSet<String>,
    dir_prefix: &str,
    stem: &str,
    ext: &str,
) -> String {
    let safe_stem = sanitize_zip_segment(stem, "未命名");
    let mut idx = 1usize;
    loop {
        let filename = if idx == 1 {
            format!("{safe_stem}.{ext}")
        } else {
            format!("{safe_stem} ({idx}).{ext}")
        };
        let full = if dir_prefix.is_empty() {
            filename
        } else {
            format!("{dir_prefix}/{filename}")
        };
        let lower = full.to_ascii_lowercase();
        if used_lower.insert(lower) {
            return full;
        }
        idx += 1;
    }
}

fn item_export_extension(rel_path: &str, kind: PendingSyncItemKind) -> String {
    match kind {
        PendingSyncItemKind::Chapter
        | PendingSyncItemKind::Entity
        | PendingSyncItemKind::Note
        | PendingSyncItemKind::Profile => "txt".to_string(),
        PendingSyncItemKind::Outline => "md".to_string(),
        PendingSyncItemKind::Index | PendingSyncItemKind::Stats => "json".to_string(),
        PendingSyncItemKind::Cover | PendingSyncItemKind::Avatar => rel_path
            .rsplit('.')
            .next()
            .filter(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
            .unwrap_or("png")
            .to_ascii_lowercase(),
    }
}

/// Streams a human-readable `.zip` archive of the pending cloud changes into `exports-staging`.
/// Purely read-only with respect to local workspace files and cloud storage.
pub(crate) fn build_pending_sync_zip_artifact(
    store: &WorkspaceStore,
    plan_summary: &PendingSyncSummary,
    items_meta: &BTreeMap<String, PendingPlanItemMeta>,
    cached_remote_bytes: &BTreeMap<String, Vec<u8>>,
    provider: Option<&dyn SyncProvider>,
) -> PaperkiteResult<StagedExportArtifact> {
    let dir = staging_dir(store);
    fs::create_dir_all(&dir)?;
    cleanup_stale_staging_files(&dir);

    let staging_path = dir.join(format!("sync_preview_{}.tmp", Ulid::new()));
    let write_res = (|| -> PaperkiteResult<usize> {
        let file = File::create(&staging_path)?;
        let writer = BufWriter::with_capacity(64 * 1024, file);
        let mut zip = ZipWriter::new(writer);
        let zip_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut used_paths: HashSet<String> = HashSet::new();
        used_paths.insert("变更摘要.txt".to_ascii_lowercase());

        let mut summary_lines: Vec<String> = Vec::new();
        summary_lines.push("Paperkite 云端待同步变更包".to_string());
        summary_lines.push(format!(
            "导出时间：{}",
            Local::now().format("%Y-%m-%d %H:%M:%S")
        ));
        summary_lines.push(format!("云端清单版本：rev {}", plan_summary.remote_rev));
        summary_lines.push(format!(
            "变更统计：新增 {} / 修改 {} / 删除 {} / 自动合并 {} / 冲突 {}",
            plan_summary.add_count,
            plan_summary.modify_count,
            plan_summary.delete_count,
            plan_summary.merge_count,
            plan_summary.conflict_count
        ));
        summary_lines.push(
            "说明：本压缩包仅包含云端变更副本供查阅与备份，不会改动本地工作区或云端文件。"
                .to_string(),
        );
        summary_lines.push(String::new());
        summary_lines.push("【变更明细】".to_string());

        let mut deleted_by_book: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut written_count = 0usize;

        for item in &plan_summary.items {
            let Some(meta) = items_meta.get(&item.rel_path) else {
                continue;
            };
            let book_folder = meta
                .book_title
                .as_deref()
                .map(|t| sanitize_zip_segment(t, "未命名作品"))
                .unwrap_or_else(|| "工作区全局".to_string());

            if meta.action == PendingSyncAction::Delete {
                deleted_by_book
                    .entry(book_folder.clone())
                    .or_default()
                    .push(format!(
                        "- [{}] {}（原路径：{}）",
                        meta.kind.label_zh(),
                        meta.title,
                        meta.rel_path
                    ));
                summary_lines.push(format!(
                    "- [删除] [{}] {}（原路径：{}）",
                    book_folder, meta.title, meta.rel_path
                ));
                written_count += 1;
                continue;
            }

            let raw_bytes: Vec<u8> = if meta.action == PendingSyncAction::Merge {
                if let Some(reconciled) = meta.reconciled_bytes.as_ref() {
                    reconciled.clone()
                } else {
                    let remote_b = if let Some(cached) = cached_remote_bytes.get(&meta.rel_path) {
                        Some(cached.clone())
                    } else if let (Some(re), Some(prov)) = (meta.remote_entry.as_ref(), provider) {
                        let remote_key = resolve_download_remote_key(&meta.rel_path, re)?;
                        let fetched = prov.download_file(&remote_key)?;
                        verify_downloaded_sha256(&meta.rel_path, &fetched, &re.sha256)?;
                        validate_downloaded_json_if_applicable(&meta.rel_path, &fetched)?;
                        Some(fetched)
                    } else {
                        None
                    };
                    let abs = rel_to_abs(store.root(), &meta.rel_path)?;
                    let local_b = with_rel_path_lock(store, &meta.rel_path, || {
                        read_file_if_exists(&abs)
                    })?;
                    if let Some(merged_text) = compute_merge_preview_text(
                        store,
                        &meta.rel_path,
                        local_b.as_deref(),
                        remote_b.as_deref(),
                        None,
                    ) {
                        merged_text.into_bytes()
                    } else if let Some(rb) = remote_b {
                        rb
                    } else {
                        return Err(PaperkiteError::Sync(format!(
                            "无法获取云端文件 {} 的内容用于打包",
                            meta.rel_path
                        )));
                    }
                }
            } else if let Some(cached) = cached_remote_bytes.get(&meta.rel_path) {
                cached.clone()
            } else if let (Some(re), Some(prov)) = (meta.remote_entry.as_ref(), provider) {
                let remote_key = resolve_download_remote_key(&meta.rel_path, re)?;
                let fetched = prov.download_file(&remote_key)?;
                verify_downloaded_sha256(&meta.rel_path, &fetched, &re.sha256)?;
                validate_downloaded_json_if_applicable(&meta.rel_path, &fetched)?;
                fetched
            } else {
                return Err(PaperkiteError::Sync(format!(
                    "无法获取云端文件 {} 的内容用于打包",
                    meta.rel_path
                )));
            };

            let ext = item_export_extension(&meta.rel_path, meta.kind);
            let dir_prefix = format!("{}/{}", book_folder, meta.action.zip_folder_name());
            let entry_path =
                allocate_unique_zip_path(&mut used_paths, &dir_prefix, &meta.title, &ext);

            let out_bytes: Vec<u8> = if meta.is_binary {
                raw_bytes
            } else {
                match meta.kind {
                    PendingSyncItemKind::Entity
                    | PendingSyncItemKind::Note
                    | PendingSyncItemKind::Profile => {
                        format_bytes_for_diff(&meta.rel_path, meta.kind, &raw_bytes).into_bytes()
                    }
                    PendingSyncItemKind::Index | PendingSyncItemKind::Stats => {
                        pretty_json_or_utf8(&raw_bytes).into_bytes()
                    }
                    PendingSyncItemKind::Chapter | PendingSyncItemKind::Outline => raw_bytes,
                    PendingSyncItemKind::Cover | PendingSyncItemKind::Avatar => raw_bytes,
                }
            };

            zip.start_file(&entry_path, zip_opts)
                .map_err(|e| PaperkiteError::Sync(format!("写入压缩包条目失败: {e}")))?;
            zip.write_all(&out_bytes)?;

            summary_lines.push(format!(
                "- [{}] [{}] {} -> {}（原路径：{}）",
                meta.action.label_zh(),
                book_folder,
                meta.title,
                entry_path,
                meta.rel_path
            ));
            written_count += 1;
        }

        for (book_folder, lines) in deleted_by_book {
            let del_path = allocate_unique_zip_path(
                &mut used_paths,
                &book_folder,
                "云端已删除清单",
                "txt",
            );
            let mut content = format!("以下文件在云端已被删除（{book_folder}）：\n\n");
            content.push_str(&lines.join("\n"));
            content.push('\n');
            zip.start_file(&del_path, zip_opts)
                .map_err(|e| PaperkiteError::Sync(format!("写入删除清单失败: {e}")))?;
            zip.write_all(content.as_bytes())?;
        }

        zip.start_file("变更摘要.txt", zip_opts)
            .map_err(|e| PaperkiteError::Sync(format!("写入变更摘要失败: {e}")))?;
        zip.write_all(summary_lines.join("\n").as_bytes())?;
        zip.write_all(b"\n")?;

        let mut buf_writer = zip
            .finish()
            .map_err(|e| PaperkiteError::Sync(format!("完成压缩包写入失败: {e}")))?;
        buf_writer.flush()?;
        let file = buf_writer
            .into_inner()
            .map_err(|e| PaperkiteError::Io(e.into_error()))?;
        file.sync_all()?;
        Ok(written_count)
    })();

    let item_count = match write_res {
        Ok(cnt) => cnt,
        Err(err) => {
            let _ = fs::remove_file(&staging_path);
            return Err(err);
        }
    };

    let suggested_filename = format!(
        "Paperkite云端变更_{}.zip",
        Local::now().format("%Y%m%d_%H%M%S")
    );

    Ok(StagedExportArtifact {
        staging_path,
        suggested_filename,
        mime_type: "application/zip".to_string(),
        extension: "zip".to_string(),
        item_count,
        word_count: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_line_diff_counts_handles_insert_delete_and_modify() {
        assert_eq!(compute_line_diff_counts("", "a\nb\nc"), (3, 0));
        assert_eq!(compute_line_diff_counts("a\nb", ""), (0, 2));
        assert_eq!(compute_line_diff_counts("a\nb\nc", "a\nb\nc"), (0, 0));
        assert_eq!(compute_line_diff_counts("a\nb\nc", "a\nx\ny\nc"), (2, 1));
    }

    #[test]
    fn sanitize_and_deduplicate_zip_paths_prevent_collisions_and_reserved_names() {
        assert_eq!(sanitize_zip_segment("第1章:测试/标题?", "默认"), "第1章_测试_标题_");
        assert_eq!(sanitize_zip_segment("CON", "默认"), "_CON");
        assert_eq!(sanitize_zip_segment("con.txt", "默认"), "_con.txt");
        assert_eq!(sanitize_zip_segment("   ... ", "默认"), "默认");

        let mut used = HashSet::new();
        let p1 = allocate_unique_zip_path(&mut used, "测试作品/新增", "第一章", "txt");
        let p2 = allocate_unique_zip_path(&mut used, "测试作品/新增", "第一章", "txt");
        let p3 = allocate_unique_zip_path(&mut used, "测试作品/新增", "第一章", "txt");
        assert_eq!(p1, "测试作品/新增/第一章.txt");
        assert_eq!(p2, "测试作品/新增/第一章 (2).txt");
        assert_eq!(p3, "测试作品/新增/第一章 (3).txt");
    }
}
