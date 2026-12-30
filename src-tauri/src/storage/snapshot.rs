use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::book::OutlineScope;
use crate::models::entity::{EntityCard, SummaryField};
use crate::models::note::NoteItem;
use crate::models::{default_schema_version, Extensions, SCHEMA_VERSION};
use crate::storage::{
    atomic_write_bytes, atomic_write_json, count_novel_words, new_prefixed_id, read_json_bytes,
    read_json_file, validate_id, WorkspaceStore,
};
use crate::util::{normalize_line_endings, sha256_hex};

pub const MAX_MANUAL_SNAPSHOTS_PER_TARGET: usize = 20;
pub const MAX_SYSTEM_SNAPSHOTS_PER_TARGET: usize = 20;
pub const MAX_AUTO_SNAPSHOTS_PER_TARGET: usize = 30;
pub const DEFAULT_AUTO_SNAPSHOT_INTERVAL_MINS: u32 = 5;
pub const ALLOWED_AUTO_SNAPSHOT_INTERVAL_MINS: &[u32] = &[0, 1, 3, 5, 10, 15, 30];
pub const AUTO_DROP_PROTECT_MIN_DELTA: usize = 200;
pub const ALLOWED_SYSTEM_SNAPSHOT_REASONS: &[&str] = &[
    "pre-batch-format",
    "before_replace",
    "before_restore",
    "before_drop",
    "pre-sync",
    "pre-conflict-resolve",
];
const SNAPSHOT_INDEX_FILE: &str = "index.json";
pub const MAX_SNAPSHOT_DECOMPRESSED_BYTES: usize = 32 * 1024 * 1024;

fn default_auto_snapshot_interval_mins() -> u32 {
    DEFAULT_AUTO_SNAPSHOT_INTERVAL_MINS
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_auto_snapshot_interval_mins")]
    pub auto_interval_mins: u32,
}

impl Default for SnapshotConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            auto_interval_mins: DEFAULT_AUTO_SNAPSHOT_INTERVAL_MINS,
        }
    }
}

fn default_entity_icon_str() -> String {
    "sparkles".to_string()
}

fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntitySnapshotPayload {
    pub name: String,
    #[serde(default = "default_entity_icon_str")]
    pub icon: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default = "default_true_bool")]
    pub highlight_enabled: bool,
    #[serde(default)]
    pub color_token: String,
    #[serde(default)]
    pub summary_fields: Vec<SummaryField>,
    #[serde(default)]
    pub detail_markdown: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub extensions: Extensions,
}

impl EntitySnapshotPayload {
    pub fn from_card(card: &EntityCard) -> Self {
        Self {
            name: card.name.clone(),
            icon: card.icon.clone(),
            aliases: card.aliases.clone(),
            highlight_enabled: card.highlight_enabled,
            color_token: card.color_token.clone(),
            summary_fields: card.summary_fields.clone(),
            detail_markdown: normalize_line_endings(&card.detail_markdown),
            tags: card.tags.clone(),
            extensions: card.extensions.clone(),
        }
    }
}

pub fn entity_to_snapshot_json(card: &EntityCard) -> PaperkiteResult<String> {
    let payload = EntitySnapshotPayload::from_card(card);
    Ok(serde_json::to_string(&payload)?)
}

pub fn should_protect_before_drop(old_text: &str, new_text: &str) -> bool {
    if old_text.trim().is_empty() {
        return false;
    }
    if new_text.trim().is_empty() {
        return true;
    }
    let old_words = count_novel_words(old_text);
    let new_words = count_novel_words(new_text);
    old_words.saturating_sub(new_words) >= AUTO_DROP_PROTECT_MIN_DELTA
}

fn entity_non_name_word_count(card: &EntityCard) -> usize {
    let mut total = 0usize;
    for alias in &card.aliases {
        total += count_novel_words(alias);
    }
    for tag in &card.tags {
        total += count_novel_words(tag);
    }
    for field in &card.summary_fields {
        total += count_novel_words(&field.label);
        total += count_novel_words(&field.value);
    }
    total + count_novel_words(&card.detail_markdown)
}

pub fn should_protect_entity_before_drop(old_card: &EntityCard, new_card: &EntityCard) -> bool {
    if should_protect_before_drop(&old_card.detail_markdown, &new_card.detail_markdown) {
        return true;
    }
    let old_non_name = entity_non_name_word_count(old_card);
    let new_non_name = entity_non_name_word_count(new_card);
    if old_non_name > 0 && new_non_name == 0 {
        return true;
    }
    let old_total = count_novel_words(&old_card.name) + old_non_name;
    let new_total = count_novel_words(&new_card.name) + new_non_name;
    old_total.saturating_sub(new_total) >= AUTO_DROP_PROTECT_MIN_DELTA
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SnapshotTargetKind {
    #[default]
    Chapter,
    Outline,
    Note,
    Entity,
}

fn default_target_kind() -> SnapshotTargetKind {
    SnapshotTargetKind::Chapter
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotTarget {
    pub kind: SnapshotTargetKind,
    pub id: String,
}

impl SnapshotTarget {
    pub fn chapter(chapter_id: impl Into<String>) -> Self {
        Self {
            kind: SnapshotTargetKind::Chapter,
            id: chapter_id.into(),
        }
    }

    pub fn outline(scope_key: impl Into<String>) -> Self {
        Self {
            kind: SnapshotTargetKind::Outline,
            id: scope_key.into(),
        }
    }

    pub fn outline_from_scope(scope: &OutlineScope) -> Self {
        Self::outline(outline_scope_key(scope))
    }

    pub fn note(note_id: impl Into<String>) -> Self {
        Self {
            kind: SnapshotTargetKind::Note,
            id: note_id.into(),
        }
    }

    pub fn entity(entity_id: impl Into<String>) -> Self {
        Self {
            kind: SnapshotTargetKind::Entity,
            id: entity_id.into(),
        }
    }
}

pub fn outline_scope_key(scope: &OutlineScope) -> String {
    match scope {
        OutlineScope::Book { outline_id } => format!("book_{outline_id}"),
        OutlineScope::Volume { volume_id } => format!("vol_{volume_id}"),
        OutlineScope::Chapter { chapter_id } => format!("chap_{chapter_id}"),
    }
}

pub fn parse_outline_scope_key(scope_key: &str) -> PaperkiteResult<OutlineScope> {
    if let Some(id) = scope_key.strip_prefix("book_") {
        validate_id(id)?;
        return Ok(OutlineScope::Book {
            outline_id: id.to_string(),
        });
    }
    if let Some(id) = scope_key.strip_prefix("vol_") {
        validate_id(id)?;
        return Ok(OutlineScope::Volume {
            volume_id: id.to_string(),
        });
    }
    if let Some(id) = scope_key.strip_prefix("chap_") {
        validate_id(id)?;
        return Ok(OutlineScope::Chapter {
            chapter_id: id.to_string(),
        });
    }
    Err(PaperkiteError::InvalidInput(format!(
        "无效的大纲快照目标标识: {scope_key}"
    )))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMeta {
    pub id: String,
    pub book_id: String,
    #[serde(default)]
    pub chapter_id: String,
    #[serde(default = "default_target_kind")]
    pub target_kind: SnapshotTargetKind,
    #[serde(default)]
    pub target_id: String,
    pub created_at: DateTime<Utc>,
    pub word_count: usize,
    pub reason: String,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotRecord {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub book_id: String,
    #[serde(default)]
    pub chapter_id: String,
    #[serde(default = "default_target_kind")]
    pub target_kind: SnapshotTargetKind,
    #[serde(default)]
    pub target_id: String,
    pub created_at: DateTime<Utc>,
    pub word_count: usize,
    pub reason: String,
    pub content: String,
}

impl SnapshotRecord {
    pub fn to_meta(&self) -> SnapshotMeta {
        SnapshotMeta {
            id: self.id.clone(),
            book_id: self.book_id.clone(),
            chapter_id: self.chapter_id.clone(),
            target_kind: self.target_kind,
            target_id: self.target_id.clone(),
            created_at: self.created_at,
            word_count: self.word_count,
            reason: self.reason.clone(),
            excerpt: make_excerpt_for_target(self.target_kind, &self.content),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotIndexEntry {
    pub id: String,
    pub book_id: String,
    #[serde(default)]
    pub chapter_id: String,
    #[serde(default = "default_target_kind")]
    pub target_kind: SnapshotTargetKind,
    #[serde(default)]
    pub target_id: String,
    pub created_at: DateTime<Utc>,
    pub word_count: usize,
    pub reason: String,
    pub excerpt: String,
    #[serde(default)]
    pub content_sha256: String,
    #[serde(default)]
    pub compressed: bool,
}

impl SnapshotIndexEntry {
    fn from_record(record: &SnapshotRecord, content_sha256: String, compressed: bool) -> Self {
        Self {
            id: record.id.clone(),
            book_id: record.book_id.clone(),
            chapter_id: record.chapter_id.clone(),
            target_kind: record.target_kind,
            target_id: record.target_id.clone(),
            created_at: record.created_at,
            word_count: record.word_count,
            reason: record.reason.clone(),
            excerpt: make_excerpt_for_target(record.target_kind, &record.content),
            content_sha256,
            compressed,
        }
    }

    fn to_meta(&self) -> SnapshotMeta {
        SnapshotMeta {
            id: self.id.clone(),
            book_id: self.book_id.clone(),
            chapter_id: self.chapter_id.clone(),
            target_kind: self.target_kind,
            target_id: self.target_id.clone(),
            created_at: self.created_at,
            word_count: self.word_count,
            reason: self.reason.clone(),
            excerpt: self.excerpt.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotIndex {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub entries: Vec<SnapshotIndexEntry>,
}

fn make_excerpt(content: &str) -> String {
    content
        .chars()
        .filter(|c| *c != '\r')
        .take(80)
        .collect::<String>()
        .replace('\n', " ")
}

fn make_excerpt_for_target(kind: SnapshotTargetKind, content: &str) -> String {
    if kind == SnapshotTargetKind::Entity {
        if let Ok(payload) = serde_json::from_str::<EntitySnapshotPayload>(content) {
            let mut parts: Vec<String> = Vec::new();
            let name = payload.name.trim();
            if !name.is_empty() {
                parts.push(name.to_string());
            }
            if !payload.aliases.is_empty() {
                parts.push(format!("别名：{}", payload.aliases.join("、")));
            }
            if !payload.tags.is_empty() {
                parts.push(format!("标签：{}", payload.tags.join("、")));
            }
            for field in payload.summary_fields.iter().take(2) {
                let l = field.label.trim();
                let v = field.value.trim();
                if !l.is_empty() || !v.is_empty() {
                    parts.push(format!("{l}：{v}"));
                }
            }
            let detail = payload.detail_markdown.trim();
            if !detail.is_empty() {
                parts.push(detail.to_string());
            }
            return make_excerpt(&parts.join(" · "));
        }
    }
    make_excerpt(content)
}

fn snapshot_word_count_for_target(kind: SnapshotTargetKind, content: &str) -> usize {
    if kind == SnapshotTargetKind::Entity {
        if let Ok(payload) = serde_json::from_str::<EntitySnapshotPayload>(content) {
            let mut total = count_novel_words(&payload.name);
            for alias in &payload.aliases {
                total += count_novel_words(alias);
            }
            for tag in &payload.tags {
                total += count_novel_words(tag);
            }
            for field in &payload.summary_fields {
                total += count_novel_words(&field.label);
                total += count_novel_words(&field.value);
            }
            total += count_novel_words(&payload.detail_markdown);
            return total;
        }
    }
    count_novel_words(content)
}

fn cmp_entries_desc(a: &SnapshotIndexEntry, b: &SnapshotIndexEntry) -> std::cmp::Ordering {
    b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id))
}

fn normalize_target_fields(
    target_kind: &mut SnapshotTargetKind,
    target_id: &mut String,
    chapter_id: &mut String,
    fallback: &SnapshotTarget,
) {
    if target_id.is_empty() {
        if !chapter_id.is_empty() {
            *target_id = chapter_id.clone();
        } else {
            *target_id = fallback.id.clone();
            *target_kind = fallback.kind;
        }
    }
    if chapter_id.is_empty() {
        *chapter_id = target_id.clone();
    }
}

fn read_snapshot_file(
    path: &Path,
    compressed: bool,
    target: &SnapshotTarget,
) -> PaperkiteResult<SnapshotRecord> {
    let meta = fs::metadata(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            PaperkiteError::NotFound(path.display().to_string())
        } else {
            PaperkiteError::Io(err)
        }
    })?;
    if meta.len() > MAX_SNAPSHOT_DECOMPRESSED_BYTES as u64 {
        return Err(PaperkiteError::InvalidInput(
            "快照文件体积超出安全上限，已拒绝读取".into(),
        ));
    }

    let mut record = if compressed {
        let file = fs::File::open(path)?;
        let decoder = GzDecoder::new(file);
        let mut json_bytes = Vec::new();
        decoder
            .take(MAX_SNAPSHOT_DECOMPRESSED_BYTES as u64 + 1)
            .read_to_end(&mut json_bytes)?;
        if json_bytes.len() > MAX_SNAPSHOT_DECOMPRESSED_BYTES {
            return Err(PaperkiteError::InvalidInput(
                "快照解压体积超出安全上限，已拒绝读取".into(),
            ));
        }
        read_json_bytes::<SnapshotRecord>(&json_bytes)?
    } else {
        let file = fs::File::open(path)?;
        let mut json_bytes = Vec::new();
        file.take(MAX_SNAPSHOT_DECOMPRESSED_BYTES as u64 + 1)
            .read_to_end(&mut json_bytes)?;
        if json_bytes.len() > MAX_SNAPSHOT_DECOMPRESSED_BYTES {
            return Err(PaperkiteError::InvalidInput(
                "快照文件体积超出安全上限，已拒绝读取".into(),
            ));
        }
        read_json_bytes::<SnapshotRecord>(&json_bytes)?
    };
    normalize_target_fields(
        &mut record.target_kind,
        &mut record.target_id,
        &mut record.chapter_id,
        target,
    );
    Ok(record)
}

fn remove_snapshot_files(dir: &Path, snapshot_id: &str) -> bool {
    let mut removed = false;
    let gz_path = dir.join(format!("{snapshot_id}.json.gz"));
    if gz_path.exists() && fs::remove_file(&gz_path).is_ok() {
        removed = true;
    }
    let raw_path = dir.join(format!("{snapshot_id}.json"));
    if raw_path.exists() && fs::remove_file(&raw_path).is_ok() {
        removed = true;
    }
    removed
}

fn load_snapshot_index(dir: &Path, target: &SnapshotTarget) -> PaperkiteResult<SnapshotIndex> {
    if !dir.exists() {
        return Ok(SnapshotIndex {
            schema_version: SCHEMA_VERSION,
            entries: Vec::new(),
        });
    }
    let index_path = dir.join(SNAPSHOT_INDEX_FILE);
    if index_path.exists() {
        match read_json_file::<SnapshotIndex>(&index_path) {
            Ok(mut index) => {
                for entry in &mut index.entries {
                    normalize_target_fields(
                        &mut entry.target_kind,
                        &mut entry.target_id,
                        &mut entry.chapter_id,
                        target,
                    );
                }
                index.entries.sort_by(cmp_entries_desc);
                return Ok(index);
            }
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => return Err(err),
            Err(_) => {}
        }
    }
    rebuild_snapshot_index(dir, target)
}

fn rebuild_snapshot_index(dir: &Path, target: &SnapshotTarget) -> PaperkiteResult<SnapshotIndex> {
    // Deduplicate by snapshot id, preferring compressed `.json.gz` over legacy `.json`.
    let mut candidates: HashMap<String, bool> = HashMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name == SNAPSHOT_INDEX_FILE
            || file_name.starts_with('.')
            || file_name.ends_with(".tmp")
        {
            continue;
        }
        if let Some(id) = file_name.strip_suffix(".json.gz") {
            if validate_id(id).is_ok() {
                candidates.insert(id.to_string(), true);
            }
        } else if let Some(id) = file_name.strip_suffix(".json") {
            if validate_id(id).is_ok() {
                candidates.entry(id.to_string()).or_insert(false);
            }
        }
    }

    let mut entries = Vec::with_capacity(candidates.len());
    for (id, compressed) in candidates {
        let file_name = if compressed {
            format!("{id}.json.gz")
        } else {
            format!("{id}.json")
        };
        let path = dir.join(file_name);
        if let Ok(record) = read_snapshot_file(&path, compressed, target) {
            let sha = sha256_hex(record.content.as_bytes());
            entries.push(SnapshotIndexEntry::from_record(&record, sha, compressed));
        }
    }

    entries.sort_by(cmp_entries_desc);
    let index = SnapshotIndex {
        schema_version: SCHEMA_VERSION,
        entries,
    };

    if !index.entries.is_empty() {
        let _ = atomic_write_json(&dir.join(SNAPSHOT_INDEX_FILE), &index);
    }
    Ok(index)
}

fn prune_index_entries(index: &mut SnapshotIndex) -> Vec<String> {
    let mut manual = Vec::new();
    let mut system = Vec::new();
    let mut auto = Vec::new();
    for entry in index.entries.drain(..) {
        match entry.reason.as_str() {
            "manual" => manual.push(entry),
            "auto" => auto.push(entry),
            _ => system.push(entry),
        }
    }
    manual.sort_by(cmp_entries_desc);
    system.sort_by(cmp_entries_desc);
    auto.sort_by(cmp_entries_desc);

    let mut stale_ids = Vec::new();
    if manual.len() > MAX_MANUAL_SNAPSHOTS_PER_TARGET {
        for stale in manual.drain(MAX_MANUAL_SNAPSHOTS_PER_TARGET..) {
            stale_ids.push(stale.id);
        }
    }
    if system.len() > MAX_SYSTEM_SNAPSHOTS_PER_TARGET {
        for stale in system.drain(MAX_SYSTEM_SNAPSHOTS_PER_TARGET..) {
            stale_ids.push(stale.id);
        }
    }
    if auto.len() > MAX_AUTO_SNAPSHOTS_PER_TARGET {
        for stale in auto.drain(MAX_AUTO_SNAPSHOTS_PER_TARGET..) {
            stale_ids.push(stale.id);
        }
    }

    manual.extend(system);
    manual.extend(auto);
    manual.sort_by(cmp_entries_desc);
    index.entries = manual;
    stale_ids
}

impl WorkspaceStore {
    fn read_snapshot_config_unlocked(&self) -> PaperkiteResult<SnapshotConfig> {
        let path = self.snapshot_config_path();
        if !path.exists() {
            return Ok(SnapshotConfig::default());
        }
        match read_json_file::<SnapshotConfig>(&path) {
            Ok(cfg) => {
                if ALLOWED_AUTO_SNAPSHOT_INTERVAL_MINS.contains(&cfg.auto_interval_mins) {
                    Ok(cfg)
                } else {
                    Ok(SnapshotConfig::default())
                }
            }
            Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => Err(err),
            Err(_) => Ok(SnapshotConfig::default()),
        }
    }

    pub fn get_snapshot_config(&self) -> PaperkiteResult<SnapshotConfig> {
        let _snap_guard = self.lock_snapshot();
        self.read_snapshot_config_unlocked()
    }

    pub fn set_snapshot_config(&self, auto_interval_mins: u32) -> PaperkiteResult<SnapshotConfig> {
        if !ALLOWED_AUTO_SNAPSHOT_INTERVAL_MINS.contains(&auto_interval_mins) {
            return Err(PaperkiteError::InvalidInput(format!(
                "不支持的自动快照间隔：{auto_interval_mins} 分钟"
            )));
        }
        let cfg = SnapshotConfig {
            schema_version: SCHEMA_VERSION,
            auto_interval_mins,
        };
        let _snap_guard = self.lock_snapshot();
        atomic_write_json(&self.snapshot_config_path(), &cfg)?;
        Ok(cfg)
    }

    pub fn maybe_create_snapshot_for_target(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
        content: &str,
        force: bool,
        reason: &str,
    ) -> PaperkiteResult<bool> {
        let _snap_guard = self.lock_snapshot();
        let dir = self.target_snapshots_dir(book_id, target)?;
        let mut index = load_snapshot_index(&dir, target)?;
        let word_count = snapshot_word_count_for_target(target.kind, content);
        let content_sha256 = sha256_hex(content.as_bytes());

        if !force {
            let cfg = self.read_snapshot_config_unlocked()?;
            if cfg.auto_interval_mins == 0 {
                return Ok(false);
            }
            if content.trim().is_empty() {
                return Ok(false);
            }
            if let Some(latest) = index.entries.first() {
                if !latest.content_sha256.is_empty() && latest.content_sha256 == content_sha256 {
                    return Ok(false);
                }
                let elapsed = Utc::now().signed_duration_since(latest.created_at);
                if elapsed < Duration::minutes(i64::from(cfg.auto_interval_mins)) {
                    return Ok(false);
                }
            }
        }

        fs::create_dir_all(&dir)?;

        let record = SnapshotRecord {
            schema_version: SCHEMA_VERSION,
            id: new_prefixed_id("snap"),
            book_id: book_id.to_string(),
            chapter_id: target.id.clone(),
            target_kind: target.kind,
            target_id: target.id.clone(),
            created_at: Utc::now(),
            word_count,
            reason: reason.to_string(),
            content: content.to_string(),
        };

        let raw_json = serde_json::to_vec(&record)?;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&raw_json)?;
        let gz_bytes = encoder.finish()?;

        let path = dir.join(format!("{}.json.gz", record.id));
        atomic_write_bytes(&path, &gz_bytes)?;

        index
            .entries
            .push(SnapshotIndexEntry::from_record(&record, content_sha256, true));
        let stale_ids = prune_index_entries(&mut index);
        atomic_write_json(&dir.join(SNAPSHOT_INDEX_FILE), &index)?;
        for stale_id in stale_ids {
            let _ = remove_snapshot_files(&dir, &stale_id);
        }
        Ok(true)
    }

    pub fn create_system_snapshot_for_target(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
        reason: &str,
    ) -> PaperkiteResult<bool> {
        let reason = reason.trim();
        if !ALLOWED_SYSTEM_SNAPSHOT_REASONS.contains(&reason) {
            return Err(PaperkiteError::InvalidInput(format!(
                "不支持的系统快照原因: {reason}"
            )));
        }
        let content = self.read_snapshot_target_content(book_id, target)?;
        if content.trim().is_empty() {
            return Ok(false);
        }
        self.maybe_create_snapshot_for_target(book_id, target, &content, true, reason)
    }

    pub fn list_snapshots_for_target(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
    ) -> PaperkiteResult<Vec<SnapshotMeta>> {
        let _snap_guard = self.lock_snapshot();
        let dir = self.target_snapshots_dir(book_id, target)?;
        let index = load_snapshot_index(&dir, target)?;
        Ok(index.entries.into_iter().map(|e| e.to_meta()).collect())
    }

    pub fn read_snapshot_for_target(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
        snapshot_id: &str,
    ) -> PaperkiteResult<SnapshotRecord> {
        validate_id(snapshot_id)?;
        let dir = self.target_snapshots_dir(book_id, target)?;
        let gz_path = dir.join(format!("{snapshot_id}.json.gz"));
        if gz_path.exists() {
            return read_snapshot_file(&gz_path, true, target);
        }
        let raw_path = dir.join(format!("{snapshot_id}.json"));
        if raw_path.exists() {
            return read_snapshot_file(&raw_path, false, target);
        }
        Err(PaperkiteError::NotFound(format!("snapshot {snapshot_id}")))
    }

    pub fn read_snapshot_target_content(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
    ) -> PaperkiteResult<String> {
        match target.kind {
            SnapshotTargetKind::Chapter => Ok(self.read_chapter(book_id, &target.id)?.content),
            SnapshotTargetKind::Outline => {
                let scope = parse_outline_scope_key(&target.id)?;
                Ok(self.read_outline(book_id, scope)?.content)
            }
            SnapshotTargetKind::Note => {
                let path = self.book_note_path(book_id, &target.id)?;
                let note: NoteItem = read_json_file(&path)?;
                Ok(note.content)
            }
            SnapshotTargetKind::Entity => {
                let path = self.entity_path(book_id, &target.id)?;
                let card: EntityCard = read_json_file(&path)?;
                entity_to_snapshot_json(&card)
            }
        }
    }

    pub fn delete_snapshot_for_target(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
        snapshot_id: &str,
    ) -> PaperkiteResult<bool> {
        validate_id(snapshot_id)?;
        let _snap_guard = self.lock_snapshot();
        let dir = self.target_snapshots_dir(book_id, target)?;
        if !dir.exists() {
            return Ok(false);
        }
        let mut index = load_snapshot_index(&dir, target)?;
        let orig_len = index.entries.len();
        index.entries.retain(|e| e.id != snapshot_id);
        let removed_entry = index.entries.len() < orig_len;
        if removed_entry {
            atomic_write_json(&dir.join(SNAPSHOT_INDEX_FILE), &index)?;
        }
        let removed_file = remove_snapshot_files(&dir, snapshot_id);
        Ok(removed_file || removed_entry)
    }

    pub fn remove_target_snapshots(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
    ) -> PaperkiteResult<()> {
        let _snap_guard = self.lock_snapshot();
        let dir = self.target_snapshots_dir(book_id, target)?;
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        Ok(())
    }

    pub fn remove_book_snapshots(&self, book_id: &str) -> PaperkiteResult<()> {
        let _snap_guard = self.lock_snapshot();
        let dir = self.book_snapshots_dir(book_id)?;
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        Ok(())
    }

    pub fn restore_snapshot_for_target(
        &self,
        book_id: &str,
        target: &SnapshotTarget,
        snapshot_id: &str,
    ) -> PaperkiteResult<String> {
        let target_snap = self.read_snapshot_for_target(book_id, target, snapshot_id)?;
        let restored = normalize_line_endings(&target_snap.content);

        let mut chapter_total_words: Option<usize> = None;
        {
            let book_lock = self.book_mutex(book_id)?;
            let book_guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());

            match target.kind {
                SnapshotTargetKind::Chapter => {
                    let mut book = self.get_book_tree(book_id)?;
                    let ch_idx = book
                        .chapters
                        .iter()
                        .position(|c| c.id == target.id)
                        .ok_or_else(|| {
                            PaperkiteError::NotFound(format!("chapter {}", target.id))
                        })?;
                    let path = self.chapter_path(book_id, &target.id)?;
                    if path.exists() {
                        let current_content = fs::read_to_string(&path)?;
                        if current_content != restored {
                            self.maybe_create_snapshot_for_target(
                                book_id,
                                target,
                                &current_content,
                                true,
                                "before_restore",
                            )?;
                        }
                    }

                    atomic_write_bytes(&path, restored.as_bytes())?;

                    let old_words = book.chapters[ch_idx].word_count;
                    let new_words = count_novel_words(&restored);
                    book.chapters[ch_idx].word_count = new_words;
                    book.chapters[ch_idx].updated_at = Utc::now();
                    book.updated_at = Utc::now();
                    let total_words: usize = book.chapters.iter().map(|c| c.word_count).sum();
                    self.save_book_tree_unlocked(&book)?;

                    let delta = new_words as i64 - old_words as i64;
                    let _ = self.record_daily_delta_unlocked(book_id, delta, total_words, 0);
                    chapter_total_words = Some(total_words);
                }
                SnapshotTargetKind::Outline => {
                    let scope = parse_outline_scope_key(&target.id)?;
                    let book = self.get_book_tree(book_id)?;
                    Self::verify_outline_target_exists(&book, &scope)?;
                    let current = self.read_outline(book_id, scope.clone())?;
                    if current.content != restored {
                        self.maybe_create_snapshot_for_target(
                            book_id,
                            target,
                            &current.content,
                            true,
                            "before_restore",
                        )?;
                    }
                    self.save_outline_locked(&book_guard, book_id, scope, restored.clone(), false)?;
                }
                SnapshotTargetKind::Note => {
                    let path = self.book_note_path(book_id, &target.id)?;
                    let mut note: NoteItem = read_json_file(&path)?;
                    if note.content != restored {
                        self.maybe_create_snapshot_for_target(
                            book_id,
                            target,
                            &note.content,
                            true,
                            "before_restore",
                        )?;
                    }
                    note.content = restored.clone();
                    note.updated_at = Utc::now();
                    atomic_write_json(&path, &note)?;
                }
                SnapshotTargetKind::Entity => {
                    let path = self.entity_path(book_id, &target.id)?;
                    let current_card: EntityCard = read_json_file(&path)?;
                    let payload: EntitySnapshotPayload = serde_json::from_str(&restored)
                        .map_err(|err| {
                            PaperkiteError::InvalidInput(format!("设定卡快照内容格式无效: {err}"))
                        })?;
                    let trimmed_name = payload.name.trim();
                    if trimmed_name.is_empty() {
                        return Err(PaperkiteError::InvalidInput(
                            "设定卡快照缺少有效名称".into(),
                        ));
                    }
                    let restored_card = EntityCard {
                        schema_version: SCHEMA_VERSION,
                        id: current_card.id.clone(),
                        name: trimmed_name.to_string(),
                        icon: if payload.icon.trim().is_empty() {
                            "sparkles".to_string()
                        } else {
                            payload.icon.trim().to_string()
                        },
                        aliases: payload
                            .aliases
                            .into_iter()
                            .map(|a| a.trim().to_string())
                            .filter(|a| !a.is_empty() && a != trimmed_name)
                            .collect(),
                        highlight_enabled: payload.highlight_enabled,
                        color_token: if payload.color_token.trim().is_empty() {
                            "character".to_string()
                        } else {
                            payload.color_token.trim().to_string()
                        },
                        summary_fields: payload.summary_fields,
                        detail_markdown: normalize_line_endings(&payload.detail_markdown),
                        tags: payload
                            .tags
                            .into_iter()
                            .map(|t| t.trim().to_string())
                            .filter(|t| !t.is_empty())
                            .collect(),
                        order: current_card.order,
                        created_at: current_card.created_at,
                        updated_at: Utc::now(),
                        extensions: payload.extensions,
                    };
                    let current_json = entity_to_snapshot_json(&current_card)?;
                    let restored_json = entity_to_snapshot_json(&restored_card)?;
                    if current_json != restored_json {
                        self.maybe_create_snapshot_for_target(
                            book_id,
                            target,
                            &current_json,
                            true,
                            "before_restore",
                        )?;
                    }
                    atomic_write_json(&path, &restored_card)?;
                    return Ok(restored_json);
                }
            }
        }

        if let Some(total_words) = chapter_total_words {
            let _ = self.sync_book_summary_words(book_id, total_words);
        }

        Ok(restored)
    }

    pub fn maybe_create_snapshot(
        &self,
        book_id: &str,
        chapter_id: &str,
        content: &str,
        force: bool,
        reason: &str,
    ) -> PaperkiteResult<bool> {
        self.maybe_create_snapshot_for_target(
            book_id,
            &SnapshotTarget::chapter(chapter_id),
            content,
            force,
            reason,
        )
    }

    pub fn list_snapshots(
        &self,
        book_id: &str,
        chapter_id: &str,
    ) -> PaperkiteResult<Vec<SnapshotMeta>> {
        self.list_snapshots_for_target(book_id, &SnapshotTarget::chapter(chapter_id))
    }

    pub fn read_snapshot(
        &self,
        book_id: &str,
        chapter_id: &str,
        snapshot_id: &str,
    ) -> PaperkiteResult<SnapshotRecord> {
        self.read_snapshot_for_target(book_id, &SnapshotTarget::chapter(chapter_id), snapshot_id)
    }

    pub fn restore_snapshot(
        &self,
        book_id: &str,
        chapter_id: &str,
        snapshot_id: &str,
    ) -> PaperkiteResult<String> {
        self.restore_snapshot_for_target(book_id, &SnapshotTarget::chapter(chapter_id), snapshot_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::note::NoteScope;
    use crate::models::Extensions;
    use crate::search::{replace_in_book, SearchScope};
    use crate::storage::note::SaveNoteInput;
    use ulid::Ulid;

    fn setup_store(tag: &str) -> (std::path::PathBuf, WorkspaceStore, String) {
        let root = std::env::temp_dir().join(format!("paperkite_{tag}_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("测试作品".into(), "".into(), "".into())
            .unwrap();
        (root, store, book.id)
    }

    #[test]
    fn snapshot_throttling_dual_quota_and_safe_restore_work() {
        let (root, store, bid) = setup_store("snap_dual");
        let cid = store
            .create_chapter(&bid, None, "第一章".into(), None)
            .unwrap()
            .id;

        // Empty initial content should not create an auto-snapshot or directory.
        assert!(!store.maybe_create_snapshot(&bid, &cid, "   ", false, "auto").unwrap());
        assert!(!store.snapshots_dir(&bid, &cid).unwrap().exists());

        // First non-empty content creates snapshot #1 as `.json.gz` plus `index.json`.
        assert!(store.maybe_create_snapshot(&bid, &cid, "第一版内容", false, "auto").unwrap());
        let dir = store.snapshots_dir(&bid, &cid).unwrap();
        assert!(dir.join(SNAPSHOT_INDEX_FILE).exists());
        let gz_count = fs::read_dir(&dir)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .ok()
                    .and_then(|e| e.file_name().to_str().map(|s| s.ends_with(".json.gz")))
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(gz_count, 1);

        // Identical content or changes within configured interval (even >= 300 words) are throttled via index.json.
        assert!(!store.maybe_create_snapshot(&bid, &cid, "第一版内容", false, "auto").unwrap());
        assert!(!store
            .maybe_create_snapshot(&bid, &cid, "第一版内容小改", false, "auto")
            .unwrap());
        let large_text = "文".repeat(320);
        assert!(!store.maybe_create_snapshot(&bid, &cid, &large_text, false, "auto").unwrap());

        // Non-forced auto snapshot skips empty content even when snapshots already exist.
        assert!(!store.maybe_create_snapshot(&bid, &cid, "   ", false, "auto").unwrap());

        // Three-bucket independent pruning: 25 manual + 25 system + 35 auto => 20 manual + 20 system + 30 auto.
        for i in 0..25 {
            assert!(store
                .maybe_create_snapshot(&bid, &cid, &format!("手动版本 {i}"), true, "manual")
                .unwrap());
        }
        for i in 0..25 {
            assert!(store
                .maybe_create_snapshot(&bid, &cid, &format!("系统保护 {i}"), true, "before_replace")
                .unwrap());
        }
        for i in 0..35 {
            assert!(store
                .maybe_create_snapshot(&bid, &cid, &format!("自动版本 {i}"), true, "auto")
                .unwrap());
        }
        let list = store.list_snapshots(&bid, &cid).unwrap();
        let manual_count = list.iter().filter(|s| s.reason == "manual").count();
        let system_count = list
            .iter()
            .filter(|s| s.reason != "manual" && s.reason != "auto")
            .count();
        let auto_count = list.iter().filter(|s| s.reason == "auto").count();
        assert_eq!(manual_count, MAX_MANUAL_SNAPSHOTS_PER_TARGET);
        assert_eq!(system_count, MAX_SYSTEM_SNAPSHOTS_PER_TARGET);
        assert_eq!(auto_count, MAX_AUTO_SNAPSHOTS_PER_TARGET);
        assert_eq!(
            list.len(),
            MAX_MANUAL_SNAPSHOTS_PER_TARGET
                + MAX_SYSTEM_SNAPSHOTS_PER_TARGET
                + MAX_AUTO_SNAPSHOTS_PER_TARGET
        );

        // Disk `.json.gz` count matches index count.
        let disk_gz_count = fs::read_dir(&dir)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .ok()
                    .and_then(|e| e.file_name().to_str().map(|s| s.ends_with(".json.gz")))
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(
            disk_gz_count,
            MAX_MANUAL_SNAPSHOTS_PER_TARGET
                + MAX_SYSTEM_SNAPSHOTS_PER_TARGET
                + MAX_AUTO_SNAPSHOTS_PER_TARGET
        );

        // Restore an older manual snapshot creates `before_restore` backup.
        store.save_chapter(&bid, &cid, "恢复前最新稿件".into()).unwrap();
        let target_id = list
            .iter()
            .find(|s| s.reason == "manual")
            .unwrap()
            .id
            .clone();
        let restored = store.restore_snapshot(&bid, &cid, &target_id).unwrap();
        assert_eq!(store.read_chapter(&bid, &cid).unwrap().content, restored);
        let after_list = store.list_snapshots(&bid, &cid).unwrap();
        assert!(after_list.iter().any(|s| s.reason == "before_restore"));

        // Single-snapshot deletion removes file and updates index.
        let del_id = after_list[0].id.clone();
        assert!(store
            .delete_snapshot_for_target(&bid, &SnapshotTarget::chapter(&cid), &del_id)
            .unwrap());
        assert!(!dir.join(format!("{del_id}.json.gz")).exists());
        assert!(store
            .list_snapshots(&bid, &cid)
            .unwrap()
            .iter()
            .all(|s| s.id != del_id));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_index_cache_rebuild_and_legacy_json_compat() {
        let (root, store, bid) = setup_store("snap_rebuild");
        let cid = store
            .create_chapter(&bid, None, "第一章".into(), None)
            .unwrap()
            .id;
        let target = SnapshotTarget::chapter(&cid);
        let dir = store.snapshots_dir(&bid, &cid).unwrap();
        fs::create_dir_all(&dir).unwrap();

        // Empty directory does not write index.json when listing.
        assert!(store.list_snapshots_for_target(&bid, &target).unwrap().is_empty());
        assert!(!dir.join(SNAPSHOT_INDEX_FILE).exists());

        // Write a legacy uncompressed `.json` snapshot without targetKind/targetId.
        let legacy_json = format!(
            r#"{{
                "schemaVersion": 1,
                "id": "snap_legacy01",
                "bookId": "{bid}",
                "chapterId": "{cid}",
                "createdAt": "2026-01-01T00:00:00Z",
                "wordCount": 6,
                "reason": "manual",
                "content": "旧版快照正文"
            }}"#
        );
        fs::write(dir.join("snap_legacy01.json"), legacy_json).unwrap();
        // Temp file should be ignored during rebuild.
        fs::write(dir.join(".snap_tmp.tmp"), "{bad").unwrap();

        // Rebuild index when index.json is missing.
        let list = store.list_snapshots_for_target(&bid, &target).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "snap_legacy01");
        assert_eq!(list[0].target_kind, SnapshotTargetKind::Chapter);
        assert_eq!(list[0].target_id, cid);
        assert!(dir.join(SNAPSHOT_INDEX_FILE).exists());

        let loaded = store.read_snapshot_for_target(&bid, &target, "snap_legacy01").unwrap();
        assert_eq!(loaded.content, "旧版快照正文");
        assert_eq!(loaded.target_id, cid);

        // Corrupt index.json -> automatically rebuilt.
        fs::write(dir.join(SNAPSHOT_INDEX_FILE), "not-valid-json").unwrap();
        let rebuilt = store.list_snapshots_for_target(&bid, &target).unwrap();
        assert_eq!(rebuilt.len(), 1);
        assert_eq!(rebuilt[0].id, "snap_legacy01");

        // Throttling uses index.json sha256 without reading body files.
        fs::write(dir.join("snap_legacy01.json"), "corrupted-body").unwrap();
        assert!(!store
            .maybe_create_snapshot_for_target(&bid, &target, "旧版快照正文", false, "auto")
            .unwrap());
        assert_eq!(store.list_snapshots_for_target(&bid, &target).unwrap().len(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn outline_and_note_snapshots_restore_replace_and_cleanup() {
        let (root, store, bid) = setup_store("snap_all_docs");
        let bo = store.create_book_outline(&bid, "总纲一".into()).unwrap();
        let bo_scope = OutlineScope::Book {
            outline_id: bo.id.clone(),
        };
        let bo_target = SnapshotTarget::outline_from_scope(&bo_scope);

        store
            .save_outline(&bid, bo_scope.clone(), "总纲第一版：角色甲出发".into())
            .unwrap();
        let bo_snaps = store.list_snapshots_for_target(&bid, &bo_target).unwrap();
        assert_eq!(bo_snaps.len(), 1);
        assert_eq!(bo_snaps[0].target_kind, SnapshotTargetKind::Outline);
        assert_eq!(bo_snaps[0].target_id, format!("book_{}", bo.id));

        // Replace creates `before_replace` snapshot on outline.
        let rep = replace_in_book(
            &store,
            &bid,
            "角色甲",
            "角色乙",
            SearchScope::Outlines,
            true,
            None,
        )
        .unwrap();
        assert_eq!(rep.files_updated, 1);
        let bo_after_replace = store.list_snapshots_for_target(&bid, &bo_target).unwrap();
        assert!(bo_after_replace.iter().any(|s| s.reason == "before_replace"));

        // Restore outline snapshot creates `before_restore` backup without duplicate `auto`.
        let auto_before = bo_after_replace
            .iter()
            .filter(|s| s.reason == "auto")
            .count();
        let restored_bo = store
            .restore_snapshot_for_target(&bid, &bo_target, &bo_snaps[0].id)
            .unwrap();
        assert_eq!(restored_bo, "总纲第一版：角色甲出发");
        assert_eq!(
            store.read_outline(&bid, bo_scope).unwrap().content,
            "总纲第一版：角色甲出发"
        );
        let bo_after_restore = store.list_snapshots_for_target(&bid, &bo_target).unwrap();
        assert!(bo_after_restore.iter().any(|s| s.reason == "before_restore"));
        assert_eq!(
            bo_after_restore
                .iter()
                .filter(|s| s.reason == "auto")
                .count(),
            auto_before
        );

        // Deleting book outline cleans its snapshot directory.
        let bo_dir = store.target_snapshots_dir(&bid, &bo_target).unwrap();
        assert!(bo_dir.exists());
        store.delete_book_outline(&bid, &bo.id).unwrap();
        assert!(!bo_dir.exists());

        // Volume outline cleanup on delete_volume.
        let vol = store.create_volume(&bid, "第一卷".into()).unwrap();
        let vol_scope = OutlineScope::Volume {
            volume_id: vol.id.clone(),
        };
        let vol_target = SnapshotTarget::outline_from_scope(&vol_scope);
        store
            .save_outline(&bid, vol_scope, "卷纲初稿".into())
            .unwrap();
        let vol_dir = store.target_snapshots_dir(&bid, &vol_target).unwrap();
        assert!(vol_dir.exists());
        store.delete_volume(&bid, &vol.id, false).unwrap();
        assert!(!vol_dir.exists());

        // Book note snapshot, replace backup, and restore.
        let note = store
            .save_note(SaveNoteInput {
                id: None,
                scope: NoteScope::Book,
                book_id: Some(bid.clone()),
                title: "笔记一".into(),
                tags: vec!["标签一".into()],
                content: "笔记初稿：角色甲记录".into(),
                extensions: Extensions::new(),
            })
            .unwrap();
        let note_target = SnapshotTarget::note(&note.id);
        let note_snaps = store.list_snapshots_for_target(&bid, &note_target).unwrap();
        assert_eq!(note_snaps.len(), 1);
        assert_eq!(note_snaps[0].target_kind, SnapshotTargetKind::Note);

        replace_in_book(
            &store,
            &bid,
            "角色甲",
            "角色丙",
            SearchScope::Notes,
            true,
            None,
        )
        .unwrap();
        let note_after_replace = store.list_snapshots_for_target(&bid, &note_target).unwrap();
        assert!(note_after_replace
            .iter()
            .any(|s| s.reason == "before_replace"));

        let restored_note = store
            .restore_snapshot_for_target(&bid, &note_target, &note_snaps[0].id)
            .unwrap();
        assert_eq!(restored_note, "笔记初稿：角色甲记录");
        let saved_notes = store.list_notes(NoteScope::Book, Some(&bid)).unwrap();
        assert_eq!(saved_notes[0].content, "笔记初稿：角色甲记录");
        let note_after_restore = store.list_snapshots_for_target(&bid, &note_target).unwrap();
        assert!(note_after_restore
            .iter()
            .any(|s| s.reason == "before_restore"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn outline_manual_snapshot_and_list_for_all_scopes() {
        let root = std::env::temp_dir().join(format!("paperkite_outline_snap_{}", Ulid::new()));
        let store = WorkspaceStore::new(root.clone());
        store.ensure_initialized().unwrap();
        let book = store
            .create_book("大纲快照测试".into(), "".into(), "".into())
            .unwrap();
        let bid = book.id.clone();

        let bo = store.create_book_outline(&bid, "总纲一".into()).unwrap();
        let vol = store.create_volume(&bid, "第一卷".into()).unwrap();
        let ch = store
            .create_chapter(&bid, Some(vol.id.clone()), "第一章".into(), None)
            .unwrap();

        let scopes = vec![
            (
                OutlineScope::Book {
                    outline_id: bo.id.clone(),
                },
                format!("book_{}", bo.id),
                "总纲初稿内容",
            ),
            (
                OutlineScope::Volume {
                    volume_id: vol.id.clone(),
                },
                format!("vol_{}", vol.id),
                "卷纲初稿内容",
            ),
            (
                OutlineScope::Chapter {
                    chapter_id: ch.id.clone(),
                },
                format!("chap_{}", ch.id),
                "章纲初稿内容",
            ),
        ];

        for (scope, expected_key, content) in scopes {
            store
                .save_outline(&bid, scope.clone(), content.to_string())
                .unwrap();
            let target = SnapshotTarget::outline(&expected_key);
            let read_content = store.read_snapshot_target_content(&bid, &target).unwrap();
            assert_eq!(read_content, content);
            let created = store
                .maybe_create_snapshot_for_target(&bid, &target, &read_content, true, "manual")
                .unwrap();
            assert!(created);

            let list = store.list_snapshots_for_target(&bid, &target).unwrap();
            let manual = list
                .iter()
                .find(|item| item.reason == "manual")
                .expect("manual outline snapshot should exist");
            assert_eq!(manual.target_kind, SnapshotTargetKind::Outline);
            assert_eq!(manual.target_id, expected_key);

            let rec = store
                .read_snapshot_for_target(&bid, &target, &manual.id)
                .unwrap();
            assert_eq!(rec.content, content);

            store
                .save_outline(&bid, scope.clone(), "修改后内容".into())
                .unwrap();
            let restored = store
                .restore_snapshot_for_target(&bid, &target, &manual.id)
                .unwrap();
            assert_eq!(restored, content);

            store
                .delete_snapshot_for_target(&bid, &target, &manual.id)
                .unwrap();
            let after_del = store.list_snapshots_for_target(&bid, &target).unwrap();
            assert!(!after_del.iter().any(|item| item.id == manual.id));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn system_snapshot_uses_independent_quota_validates_reason_and_skips_empty() {
        let (root, store, bid) = setup_store("snap_system");
        let cid = store
            .create_chapter(&bid, None, "第一章".into(), None)
            .unwrap()
            .id;
        let target = SnapshotTarget::chapter(&cid);

        // Empty or whitespace-only document skips safely without creating snapshot directory.
        store.save_chapter(&bid, &cid, "   \n  ".into()).unwrap();
        assert!(!store
            .create_system_snapshot_for_target(&bid, &target, "pre-batch-format")
            .unwrap());
        assert!(!store.snapshots_dir(&bid, &cid).unwrap().exists());

        // Reject empty, manual, and unknown reasons.
        for bad_reason in ["", "   ", "manual", "auto", "unknown-reason"] {
            let err = store
                .create_system_snapshot_for_target(&bid, &target, bad_reason)
                .unwrap_err();
            assert!(matches!(err, PaperkiteError::InvalidInput(_)));
        }

        // Non-empty content creates a forced system snapshot even right after an auto snapshot.
        let initial = "批量排版前的正文内容。";
        store.save_chapter(&bid, &cid, initial.into()).unwrap();
        assert!(store
            .create_system_snapshot_for_target(&bid, &target, "pre-batch-format")
            .unwrap());
        let list = store.list_snapshots_for_target(&bid, &target).unwrap();
        let sys = list
            .iter()
            .find(|item| item.reason == "pre-batch-format")
            .expect("pre-batch-format snapshot should exist");
        let rec = store
            .read_snapshot_for_target(&bid, &target, &sys.id)
            .unwrap();
        assert_eq!(rec.content, initial);
        assert_eq!(rec.reason, "pre-batch-format");

        // System snapshots use an independent 20-item quota and never evict the 20 manual or 30 auto snapshots.
        for i in 0..MAX_MANUAL_SNAPSHOTS_PER_TARGET {
            assert!(store
                .maybe_create_snapshot_for_target(
                    &bid,
                    &target,
                    &format!("手动留档 {i}"),
                    true,
                    "manual",
                )
                .unwrap());
        }
        for i in 0..MAX_AUTO_SNAPSHOTS_PER_TARGET {
            assert!(store
                .maybe_create_snapshot_for_target(
                    &bid,
                    &target,
                    &format!("自动版本 {i}"),
                    true,
                    "auto",
                )
                .unwrap());
        }
        let latest_content = "最终排版前正文";
        store
            .save_chapter(&bid, &cid, latest_content.into())
            .unwrap();
        assert!(store
            .create_system_snapshot_for_target(&bid, &target, "pre-batch-format")
            .unwrap());

        let after = store.list_snapshots_for_target(&bid, &target).unwrap();
        let manual_count = after.iter().filter(|s| s.reason == "manual").count();
        let system_count = after
            .iter()
            .filter(|s| s.reason != "manual" && s.reason != "auto")
            .count();
        let auto_count = after.iter().filter(|s| s.reason == "auto").count();
        assert_eq!(manual_count, MAX_MANUAL_SNAPSHOTS_PER_TARGET);
        assert_eq!(auto_count, MAX_AUTO_SNAPSHOTS_PER_TARGET);
        assert_eq!(system_count, 2);
        let newest_sys = after
            .iter()
            .find(|s| s.reason == "pre-batch-format")
            .expect("newest pre-batch-format snapshot should stay in system quota");
        assert_eq!(
            store
                .read_snapshot_for_target(&bid, &target, &newest_sys.id)
                .unwrap()
                .content,
            latest_content
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_config_defaults_validation_and_disable_auto_only() {
        let (root, store, bid) = setup_store("snap_cfg");
        let cid = store
            .create_chapter(&bid, None, "第一章".into(), None)
            .unwrap()
            .id;

        assert_eq!(
            store.get_snapshot_config().unwrap().auto_interval_mins,
            DEFAULT_AUTO_SNAPSHOT_INTERVAL_MINS
        );
        assert!(store.set_snapshot_config(7).is_err());

        // Disabling daily auto snapshots stops non-forced auto snapshots while keeping manual & system snapshots active.
        let disabled = store.set_snapshot_config(0).unwrap();
        assert_eq!(disabled.auto_interval_mins, 0);
        assert_eq!(store.get_snapshot_config().unwrap().auto_interval_mins, 0);

        assert!(!store
            .maybe_create_snapshot(&bid, &cid, "测试正文", false, "auto")
            .unwrap());
        assert!(store
            .maybe_create_snapshot(&bid, &cid, "手动留档内容", true, "manual")
            .unwrap());
        assert!(store
            .maybe_create_snapshot(&bid, &cid, "恢复前保护内容", true, "before_restore")
            .unwrap());

        let snaps = store.list_snapshots(&bid, &cid).unwrap();
        assert_eq!(snaps.len(), 2);
        assert!(snaps.iter().any(|s| s.reason == "manual"));
        assert!(snaps.iter().any(|s| s.reason == "before_restore"));

        let updated = store.set_snapshot_config(10).unwrap();
        assert_eq!(updated.auto_interval_mins, 10);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn before_drop_protection_preserves_old_manuscript_on_clear_or_steep_drop() {
        let (root, store, bid) = setup_store("snap_drop");
        let cid = store
            .create_chapter(&bid, None, "第一章".into(), None)
            .unwrap()
            .id;

        // Even with daily auto snapshots disabled, clearing a chapter must protect the previous draft first.
        store.set_snapshot_config(0).unwrap();
        let original = "这是一段尚未留快照的珍贵初稿内容。".repeat(20);
        store.save_chapter(&bid, &cid, original.clone()).unwrap();
        assert!(store.list_snapshots(&bid, &cid).unwrap().is_empty());

        // Accidental full clear triggers `before_drop` snapshot of previous disk content.
        store.save_chapter(&bid, &cid, "".into()).unwrap();
        let snaps = store.list_snapshots(&bid, &cid).unwrap();
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].reason, "before_drop");
        let rec = store.read_snapshot(&bid, &cid, &snaps[0].id).unwrap();
        assert_eq!(rec.content, original);

        // Steep drop (>= 200 words) also triggers `before_drop`.
        let long_draft = "甲".repeat(260);
        store.save_chapter(&bid, &cid, long_draft.clone()).unwrap();
        store.save_chapter(&bid, &cid, "乙".repeat(20)).unwrap();
        let snaps_after = store.list_snapshots(&bid, &cid).unwrap();
        let drop_snaps: Vec<_> = snaps_after
            .iter()
            .filter(|s| s.reason == "before_drop")
            .collect();
        assert_eq!(drop_snaps.len(), 2);
        assert_eq!(
            store
                .read_snapshot(&bid, &cid, &drop_snaps[0].id)
                .unwrap()
                .content,
            long_draft
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn entity_snapshot_lifecycle_restore_replace_import_and_trash_purge() {
        use crate::models::entity::SummaryField;
        use crate::storage::entity::SaveEntityInput;
        use crate::transfer::structured::execute_import_entities;
        use crate::transfer::ImportConflictStrategy;

        let (root, store, bid) = setup_store("snap_entity");
        let card = store
            .save_entity(
                &bid,
                SaveEntityInput {
                    id: None,
                    name: "角色甲".into(),
                    icon: "user".into(),
                    aliases: vec!["甲别名".into()],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![SummaryField {
                        label: "身份".into(),
                        value: "初版身份".into(),
                    }],
                    detail_markdown: "角色甲的详细设定正文。".into(),
                    tags: vec!["核心".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        let target = SnapshotTarget::entity(&card.id);
        let initial_snaps = store.list_snapshots_for_target(&bid, &target).unwrap();
        assert_eq!(initial_snaps.len(), 1);
        assert_eq!(initial_snaps[0].reason, "auto");
        assert!(initial_snaps[0].excerpt.contains("角色甲"));
        assert!(!initial_snaps[0].excerpt.contains('{'));

        // Batch replace creates `before_replace` snapshot for entity.
        let rep = replace_in_book(
            &store,
            &bid,
            "初版身份",
            "修订身份",
            SearchScope::Entities,
            true,
            None,
        )
        .unwrap();
        assert_eq!(rep.files_updated, 1);
        let after_replace = store.list_snapshots_for_target(&bid, &target).unwrap();
        assert!(after_replace.iter().any(|s| s.reason == "before_replace"));

        // Structured overwrite import creates `before_replace` snapshot before overwriting.
        let import_md = "=== 设定：角色甲 ===\n名称: 角色甲\n别名: 新别名\n---\n覆盖后的详细设定。";
        let imp = execute_import_entities(
            &store,
            &bid,
            import_md,
            Some("entities.md"),
            ImportConflictStrategy::Overwrite,
        )
        .unwrap();
        assert_eq!(imp.overwritten_count, 1);
        let after_import = store.list_snapshots_for_target(&bid, &target).unwrap();
        assert!(
            after_import
                .iter()
                .filter(|s| s.reason == "before_replace")
                .count()
                >= 2
        );

        // Restoring the initial snapshot preserves id, created_at, and order, and creates `before_restore`.
        let orig_order = card.order;
        let orig_created = card.created_at;
        store
            .restore_snapshot_for_target(&bid, &target, &initial_snaps[0].id)
            .unwrap();
        let restored_card = store
            .list_entities(&bid)
            .unwrap()
            .into_iter()
            .find(|e| e.id == card.id)
            .unwrap();
        assert_eq!(restored_card.order, orig_order);
        assert_eq!(restored_card.created_at, orig_created);
        assert_eq!(restored_card.summary_fields[0].value, "初版身份");
        assert!(store
            .list_snapshots_for_target(&bid, &target)
            .unwrap()
            .iter()
            .any(|s| s.reason == "before_restore"));

        // Moving entity to trash and purging cleans up entity snapshot directory.
        let snap_dir = store.target_snapshots_dir(&bid, &target).unwrap();
        assert!(snap_dir.exists());
        let trashed = store.move_entity_to_trash(&bid, &card.id).unwrap();
        assert!(snap_dir.exists());
        store.purge_trash_item(&trashed.id).unwrap();
        assert!(!snap_dir.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn batch_chapter_updates_commit_written_chapters_even_when_later_chapter_fails() {
        let (root, store, bid) = setup_store("batch_partial");
        let ch1 = store
            .create_chapter(&bid, None, "第一章".into(), Some("短文".into()))
            .unwrap();
        let updated_text = "更新后的第一章正文内容".repeat(5);

        let book_lock = store.book_mutex(&bid).unwrap();
        let guard = book_lock.lock().unwrap();
        let mut book = store.get_book_tree(&bid).unwrap();
        let mut persisted_total_words: Option<usize> = None;
        let err = store
            .apply_chapter_batch_updates_locked(
                &guard,
                &bid,
                &mut book,
                &[],
                &[
                    (ch1.id.clone(), updated_text.clone()),
                    ("ch_nonexistent".to_string(), "无效章节".to_string()),
                ],
                &mut persisted_total_words,
            )
            .unwrap_err();
        drop(guard);

        assert!(matches!(err, PaperkiteError::NotFound(_)));
        assert_eq!(persisted_total_words, Some(count_novel_words(&updated_text)));
        let persisted_book = store.get_book_tree(&bid).unwrap();
        let persisted_ch1 = persisted_book
            .chapters
            .iter()
            .find(|c| c.id == ch1.id)
            .unwrap();
        assert_eq!(persisted_ch1.word_count, count_novel_words(&updated_text));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn entity_drop_protection_covers_summary_fields_and_avoids_duplicate_system_snapshots() {
        use crate::models::entity::SummaryField;
        use crate::storage::entity::SaveEntityInput;

        let (root, store, bid) = setup_store("snap_entity_drop_dedup");
        store.set_snapshot_config(0).unwrap();

        // Entity with empty detail_markdown but rich summary fields should still trigger `before_drop` when cleared.
        let card = store
            .save_entity(
                &bid,
                SaveEntityInput {
                    id: None,
                    name: "角色乙".into(),
                    icon: "user".into(),
                    aliases: vec!["乙别名".into()],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![SummaryField {
                        label: "生平".into(),
                        value: "属性内容".repeat(20),
                    }],
                    detail_markdown: "".into(),
                    tags: vec!["核心".into()],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        let target = SnapshotTarget::entity(&card.id);
        assert!(store.list_snapshots_for_target(&bid, &target).unwrap().is_empty());

        store
            .save_entity(
                &bid,
                SaveEntityInput {
                    id: Some(card.id.clone()),
                    name: "角色乙".into(),
                    icon: "user".into(),
                    aliases: vec![],
                    highlight_enabled: true,
                    color_token: "character".into(),
                    summary_fields: vec![],
                    detail_markdown: "".into(),
                    tags: vec![],
                    extensions: Extensions::new(),
                },
            )
            .unwrap();
        let snaps = store.list_snapshots_for_target(&bid, &target).unwrap();
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].reason, "before_drop");

        // Restoring a shorter outline snapshot should create only `before_restore`, not a duplicate `before_drop`.
        let bo = store.create_book_outline(&bid, "主线大纲".into()).unwrap();
        let scope = OutlineScope::Book {
            outline_id: bo.id.clone(),
        };
        let ol_target = SnapshotTarget::outline_from_scope(&scope);
        store.save_outline(&bid, scope.clone(), "简短初稿".into()).unwrap();
        store
            .maybe_create_snapshot_for_target(&bid, &ol_target, "简短初稿", true, "manual")
            .unwrap();
        let manual_id = store
            .list_snapshots_for_target(&bid, &ol_target)
            .unwrap()
            .into_iter()
            .find(|s| s.reason == "manual")
            .unwrap()
            .id;
        store
            .save_outline(&bid, scope.clone(), "长篇大纲正文".repeat(60))
            .unwrap();
        store
            .restore_snapshot_for_target(&bid, &ol_target, &manual_id)
            .unwrap();
        let ol_snaps = store.list_snapshots_for_target(&bid, &ol_target).unwrap();
        assert_eq!(
            ol_snaps.iter().filter(|s| s.reason == "before_restore").count(),
            1
        );
        assert_eq!(
            ol_snaps.iter().filter(|s| s.reason == "before_drop").count(),
            0
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_gzip_bomb_exceeding_decompressed_limit_is_rejected() {
        let dir = std::env::temp_dir().join(format!("pk_snap_bomb_{}", ulid::Ulid::new()));
        fs::create_dir_all(&dir).unwrap();
        let bomb_path = dir.join("sn_bomb.json.gz");

        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        let chunk = vec![b' '; 1024 * 1024];
        for _ in 0..33 {
            encoder.write_all(&chunk).unwrap();
        }
        let compressed = encoder.finish().unwrap();
        assert!(compressed.len() < 1024 * 1024);
        fs::write(&bomb_path, compressed).unwrap();

        let target = SnapshotTarget::chapter("ch_test");
        let err = read_snapshot_file(&bomb_path, true, &target).unwrap_err();
        assert!(err.to_string().contains("超出安全上限"));

        let _ = fs::remove_dir_all(&dir);
    }
}
