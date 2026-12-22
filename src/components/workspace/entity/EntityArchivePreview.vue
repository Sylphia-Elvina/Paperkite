<script setup lang="ts">
import { computed } from "vue";
import { Sparkles } from "@lucide/vue";
import type { SummaryField } from "@/types/models";
import { resolveEntityIcon } from "@/utils/entityIcons";
import { renderSafeMarkdown } from "@/utils/markdown";

const props = defineProps<{
  name: string;
  icon: string;
  colorToken: string;
  aliases: string[];
  tags: string[];
  highlightEnabled: boolean;
  summaryFields: SummaryField[];
  detailMarkdown: string;
}>();

const displaySummaryFields = computed(() =>
  props.summaryFields
    .map((f) => ({ label: f.label.trim(), value: f.value.trim() }))
    .filter((f) => f.label || f.value),
);

const renderedDetailHtml = computed(() => renderSafeMarkdown(props.detailMarkdown));
</script>

<template>
  <section class="archive-hero">
    <div class="archive-icon-badge" :class="`tone-${colorToken || 'character'}`">
      <component :is="resolveEntityIcon(icon)" :size="24" />
    </div>

    <div class="archive-hero-body">
      <h1 class="archive-title">{{ name.trim() || "未命名设定" }}</h1>

      <div v-if="aliases.length > 0" class="archive-aliases">
        <span class="meta-label">别名</span>
        <span v-for="alias in aliases" :key="alias" class="archive-alias-chip">
          {{ alias }}
        </span>
      </div>

      <div v-if="tags.length > 0" class="archive-tags-row">
        <span class="meta-label">标签</span>
        <span v-for="tag in tags" :key="tag" class="archive-tag-chip">
          {{ tag }}
        </span>
      </div>

      <div class="archive-highlight-row">
        <span
          v-if="highlightEnabled"
          class="highlight-badge is-on"
          :class="`tone-${colorToken || 'character'}`"
        >
          <Sparkles :size="12" />
          <span>正文与大纲高亮已开启</span>
        </span>
        <span v-else class="highlight-badge is-off">
          <span>未开启高亮</span>
        </span>
      </div>
    </div>
  </section>

  <section v-if="displaySummaryFields.length > 0" class="archive-summary-card">
    <div
      v-for="(field, idx) in displaySummaryFields"
      :key="`${field.label}-${idx}`"
      class="summary-cell"
    >
      <span class="summary-label">{{ field.label || "字段" }}</span>
      <span class="summary-value">{{ field.value || "—" }}</span>
    </div>
  </section>

  <section class="archive-detail-section">
    <div class="archive-detail-head">详细设定</div>
    <div
      v-if="detailMarkdown.trim()"
      class="pk-markdown archive-markdown"
      v-html="renderedDetailHtml"
    />
    <p v-else class="archive-empty-hint">暂无详细设定</p>
  </section>
</template>

<style scoped>
.tone-character {
  background: var(--entity-character-bg);
  color: var(--accent);
}

.tone-location {
  background: var(--entity-location-bg);
  color: #0284c7;
}

.tone-faction {
  background: var(--entity-faction-bg);
  color: #059669;
}

.tone-artifact {
  background: var(--entity-artifact-bg);
  color: #d97706;
}

:global([data-theme="dark"]) .tone-location {
  color: #38bdf8;
}

:global([data-theme="dark"]) .tone-faction {
  color: #34d399;
}

:global([data-theme="dark"]) .tone-artifact {
  color: #fbbf24;
}

.archive-hero {
  display: flex;
  align-items: flex-start;
  gap: 16px;
  padding: 6px 2px 4px;
}

.archive-icon-badge {
  width: 48px;
  height: 48px;
  border-radius: 13px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  border: 1px solid var(--border-subtle);
}

.archive-icon-badge.tone-character {
  border-color: var(--entity-character-line);
}

.archive-icon-badge.tone-location {
  border-color: var(--entity-location-line);
}

.archive-icon-badge.tone-faction {
  border-color: var(--entity-faction-line);
}

.archive-icon-badge.tone-artifact {
  border-color: var(--entity-artifact-line);
}

.archive-hero-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.archive-title {
  margin: 0;
  font-size: 23px;
  font-weight: 700;
  line-height: 1.25;
  color: var(--text-primary);
  word-break: break-word;
}

.archive-aliases,
.archive-tags-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.meta-label {
  color: var(--text-muted);
  font-size: 12px;
  margin-right: 2px;
}

.archive-alias-chip {
  display: inline-flex;
  align-items: center;
  padding: 2px 8px;
  border-radius: 5px;
  font-size: 12px;
  line-height: 1.4;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  word-break: break-word;
}

.archive-tag-chip {
  display: inline-flex;
  align-items: center;
  padding: 2px 10px;
  border-radius: 999px;
  font-size: 12px;
  line-height: 1.4;
  font-weight: 500;
  color: var(--accent);
  background: var(--accent-soft);
  border: 1px solid color-mix(in srgb, var(--accent) 22%, transparent);
}

.archive-highlight-row {
  display: flex;
  align-items: center;
  margin-top: 2px;
}

.highlight-badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 9px;
  border-radius: 999px;
  font-size: 11.5px;
  font-weight: 500;
}

.highlight-badge.is-on {
  border: 1px solid transparent;
}

.highlight-badge.is-off {
  background: var(--bg-subtle);
  color: var(--text-muted);
}

.archive-summary-card {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 24px;
  padding: 15px 18px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
}

.summary-cell {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.summary-label {
  font-size: 12px;
  color: var(--text-muted);
}

.summary-value {
  font-size: 14px;
  font-weight: 500;
  line-height: 1.5;
  color: var(--text-primary);
  word-break: break-word;
}

.archive-detail-section {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding-top: 16px;
  border-top: 1px solid var(--border-subtle);
}

.archive-detail-head {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-muted);
  letter-spacing: 0.02em;
}

.archive-markdown {
  font-family: var(--editor-font-family);
  font-size: 15px;
  line-height: 1.85;
  color: var(--text-primary);
}

.archive-empty-hint {
  margin: 0;
  padding: 10px 0 6px;
  font-size: 13.5px;
  color: var(--text-muted);
}

/* Safe Markdown Rendering */
.pk-markdown {
  font-size: 14px;
  line-height: 1.75;
  color: var(--text-primary);
  word-break: break-word;
}

.pk-markdown :deep(h1),
.pk-markdown :deep(h2),
.pk-markdown :deep(h3),
.pk-markdown :deep(h4) {
  margin: 0.9em 0 0.45em;
  font-weight: 700;
  line-height: 1.35;
  color: var(--text-primary);
}

.pk-markdown :deep(h1:first-child),
.pk-markdown :deep(h2:first-child),
.pk-markdown :deep(h3:first-child),
.pk-markdown :deep(p:first-child) {
  margin-top: 0;
}

.pk-markdown :deep(h1) {
  font-size: 1.35em;
  border-bottom: 1px solid var(--border-subtle);
  padding-bottom: 4px;
}

.pk-markdown :deep(h2) {
  font-size: 1.18em;
}

.pk-markdown :deep(h3) {
  font-size: 1.05em;
}

.pk-markdown :deep(p) {
  margin: 0.55em 0;
}

.pk-markdown :deep(ul),
.pk-markdown :deep(ol) {
  margin: 0.55em 0;
  padding-left: 1.5em;
}

.pk-markdown :deep(blockquote) {
  margin: 0.65em 0;
  padding: 6px 12px;
  border-left: 3px solid var(--accent);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
}

.pk-markdown :deep(code) {
  font-family: var(--font-mono);
  font-size: 0.9em;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--bg-subtle);
}

.pk-markdown :deep(pre) {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  overflow-x: auto;
}

.pk-markdown :deep(pre code) {
  padding: 0;
  background: transparent;
}

.pk-markdown :deep(hr) {
  border: none;
  border-top: 1px solid var(--border-subtle);
  margin: 14px 0;
}

.pk-markdown :deep(table) {
  width: 100%;
  border-collapse: collapse;
  margin: 8px 0;
  font-size: 13px;
}

.pk-markdown :deep(th),
.pk-markdown :deep(td) {
  border: 1px solid var(--border-subtle);
  padding: 6px 9px;
  text-align: left;
}

.pk-markdown :deep(th) {
  background: var(--bg-subtle);
  font-weight: 600;
}

@media (max-width: 767px) {
  .archive-hero {
    gap: 12px;
  }

  .archive-icon-badge {
    width: 44px;
    height: 44px;
    border-radius: 12px;
  }

  .archive-title {
    font-size: 20px;
  }

  .archive-summary-card {
    grid-template-columns: 1fr;
    gap: 10px;
    padding: 13px 14px;
  }

  .summary-cell {
    display: grid;
    grid-template-columns: minmax(68px, 30%) minmax(0, 1fr);
    align-items: baseline;
    gap: 10px;
  }
}
</style>
