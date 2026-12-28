use std::fs;
use std::sync::MutexGuard;
use aho_corasick::{AhoCorasickBuilder, MatchKind};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{PaperkiteError, PaperkiteResult};
use crate::models::entity::{EntityCard, SummaryField};
use crate::models::{Extensions, SCHEMA_VERSION};
use crate::storage::{atomic_write_json, new_prefixed_id, read_json_file, WorkspaceStore};
use crate::util::extract_excerpt;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveEntityInput {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default = "default_true")]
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

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityAppearance {
    pub chapter_id: String,
    pub chapter_title: String,
    pub volume_id: Option<String>,
    pub count: usize,
    pub first_excerpt: String,
}

impl WorkspaceStore {
    pub fn list_entities(&self, book_id: &str) -> PaperkiteResult<Vec<EntityCard>> {
        let dir = self.entities_dir(book_id)?;
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut cards = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(card) = read_json_file::<EntityCard>(&path) {
                    cards.push(card);
                }
            }
        }
        cards.sort_by(cmp_entity_order);
        Ok(cards)
    }

    pub(crate) fn save_entity_locked(
        &self,
        _book_guard: &MutexGuard<'_, ()>,
        book_id: &str,
        input: SaveEntityInput,
    ) -> PaperkiteResult<EntityCard> {
        let trimmed_name = input.name.trim();
        if trimmed_name.is_empty() {
            return Err(PaperkiteError::InvalidInput("设定名称不能为空".into()));
        }

        let now = Utc::now();
        let (id, created_at, order) = match input.id {
            Some(existing_id) if !existing_id.trim().is_empty() => {
                let path = self.entity_path(book_id, &existing_id)?;
                if path.exists() {
                    let existing = match read_json_file::<EntityCard>(&path) {
                        Ok(card) => Some(card),
                        Err(err @ PaperkiteError::UnsupportedSchemaVersion { .. }) => {
                            return Err(err);
                        }
                        Err(_) => None,
                    };
                    let created = existing.as_ref().map(|c| c.created_at).unwrap_or(now);
                    let ord = existing.and_then(|c| c.order);
                    (existing_id, created, ord)
                } else {
                    let next_top = self
                        .list_entities(book_id)?
                        .iter()
                        .filter_map(|c| c.order)
                        .min()
                        .map(|m| m - 1)
                        .unwrap_or(-1);
                    (existing_id, now, Some(next_top))
                }
            }
            _ => {
                let next_top = self
                    .list_entities(book_id)?
                    .iter()
                    .filter_map(|c| c.order)
                    .min()
                    .map(|m| m - 1)
                    .unwrap_or(-1);
                (new_prefixed_id("ent"), now, Some(next_top))
            }
        };

        let aliases: Vec<String> = input
            .aliases
            .into_iter()
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty() && a != trimmed_name)
            .collect();

        let tags: Vec<String> = input
            .tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();

        let icon = if input.icon.trim().is_empty() {
            "sparkles".to_string()
        } else {
            input.icon.trim().to_string()
        };

        let color_token = if input.color_token.trim().is_empty() {
            "character".to_string()
        } else {
            input.color_token.trim().to_string()
        };

        let card = EntityCard {
            schema_version: SCHEMA_VERSION,
            id: id.clone(),
            name: trimmed_name.to_string(),
            icon,
            aliases,
            highlight_enabled: input.highlight_enabled,
            color_token,
            summary_fields: input.summary_fields,
            detail_markdown: input.detail_markdown,
            tags,
            order,
            created_at,
            updated_at: now,
            extensions: input.extensions,
        };

        let path = self.entity_path(book_id, &id)?;
        atomic_write_json(&path, &card)?;
        Ok(card)
    }

    pub fn save_entity(
        &self,
        book_id: &str,
        input: SaveEntityInput,
    ) -> PaperkiteResult<EntityCard> {
        let book_lock = self.book_mutex(book_id)?;
        let guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.save_entity_locked(&guard, book_id, input)
    }

    pub fn reorder_entities(
        &self,
        book_id: &str,
        ordered_ids: &[String],
    ) -> PaperkiteResult<Vec<EntityCard>> {
        let book_lock = self.book_mutex(book_id)?;
        let _guard = book_lock.lock().unwrap_or_else(|e| e.into_inner());
        let current = self.list_entities(book_id)?;
        if current.is_empty() {
            return Ok(current);
        }

        let mut by_id: std::collections::HashMap<String, EntityCard> =
            current.into_iter().map(|c| (c.id.clone(), c)).collect();
        let mut reordered = Vec::with_capacity(by_id.len());
        for id in ordered_ids {
            if let Some(card) = by_id.remove(id) {
                reordered.push(card);
            }
        }
        let mut leftovers: Vec<EntityCard> = by_id.into_values().collect();
        leftovers.sort_by(cmp_entity_order);
        reordered.extend(leftovers);

        for (idx, card) in reordered.iter_mut().enumerate() {
            let next_order = Some(idx as i32);
            if card.order != next_order {
                card.order = next_order;
                let path = self.entity_path(book_id, &card.id)?;
                atomic_write_json(&path, card)?;
            }
        }

        Ok(reordered)
    }

    pub fn find_entity_appearances(
        &self,
        book_id: &str,
        entity_id: &str,
    ) -> PaperkiteResult<Vec<EntityAppearance>> {
        let card: EntityCard = read_json_file(&self.entity_path(book_id, entity_id)?)?;
        let mut patterns = vec![card.name.clone()];
        patterns.extend(card.aliases.iter().cloned());
        patterns.retain(|p| !p.trim().is_empty());
        if patterns.is_empty() {
            return Ok(Vec::new());
        }

        let ac = AhoCorasickBuilder::new()
            .match_kind(MatchKind::LeftmostLongest)
            .build(&patterns)
            .map_err(|e| PaperkiteError::InvalidInput(format!("词库编译失败: {e}")))?;

        let book = self.get_book_tree(book_id)?;
        let mut appearances = Vec::new();

        for ch in &book.chapters {
            let path = self.chapter_path(book_id, &ch.id)?;
            if !path.exists() {
                continue;
            }
            let content = fs::read_to_string(&path)?;
            let mut count = 0usize;
            let mut first_span: Option<(usize, usize)> = None;
            for mat in ac.find_iter(&content) {
                if first_span.is_none() {
                    first_span = Some((mat.start(), mat.end()));
                }
                count += 1;
            }

            if let Some((start, end)) = first_span {
                let first_excerpt = extract_excerpt(&content, start, end, 24);
                appearances.push(EntityAppearance {
                    chapter_id: ch.id.clone(),
                    chapter_title: ch.title.clone(),
                    volume_id: ch.volume_id.clone(),
                    count,
                    first_excerpt,
                });
            }
        }

        Ok(appearances)
    }
}

fn cmp_entity_order(a: &EntityCard, b: &EntityCard) -> std::cmp::Ordering {
    match (a.order, b.order) {
        (Some(oa), Some(ob)) => oa
            .cmp(&ob)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b
            .updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.id.cmp(&b.id)),
    }
}
