<script setup lang="ts">
import { CheckCircle2 } from "@lucide/vue";
import type {
  ImportChapterPreview,
  ImportEntityPreview,
  ImportNotePreview,
  ImportOutlinePreview,
} from "@/types/models";

defineProps<{
  chapterPreviews: ImportChapterPreview[];
  entityPreviews: ImportEntityPreview[];
  outlinePreviews: ImportOutlinePreview[];
  notePreviews: ImportNotePreview[];
}>();
</script>

<template>
  <!-- Chapter Split Preview -->
  <div v-if="chapterPreviews.length > 0" class="td-preview-box">
    <div class="td-preview-head">
      <CheckCircle2 :size="13" />
      <span>已识别 {{ chapterPreviews.length }} 个章节</span>
    </div>
    <div class="td-preview-list">
      <div v-for="(ch, idx) in chapterPreviews.slice(0, 15)" :key="idx" class="td-preview-row">
        <span class="td-pv-title">{{ ch.title }}</span>
        <span class="td-pv-meta">{{ ch.wordCount.toLocaleString() }} 字</span>
      </div>
      <div v-if="chapterPreviews.length > 15" class="td-preview-more">
        其余 {{ chapterPreviews.length - 15 }} 章将在导入时一并创建
      </div>
    </div>
  </div>

  <!-- Entity Preview -->
  <div v-if="entityPreviews.length > 0" class="td-preview-box">
    <div class="td-preview-head">
      <CheckCircle2 :size="13" />
      <span>已解析 {{ entityPreviews.length }} 条设定</span>
    </div>
    <div class="td-preview-list">
      <div v-for="(item, idx) in entityPreviews.slice(0, 20)" :key="idx" class="td-preview-row">
        <span class="td-pv-title">{{ item.name }}</span>
        <div class="td-pv-badges">
          <span v-if="item.fieldCount > 0" class="td-badge">{{ item.fieldCount }} 项属性</span>
          <span v-if="item.hasConflict" class="td-badge warn">同名</span>
        </div>
      </div>
    </div>
  </div>

  <!-- Outline Preview -->
  <div v-if="outlinePreviews.length > 0" class="td-preview-box">
    <div class="td-preview-head">
      <CheckCircle2 :size="13" />
      <span>已解析 {{ outlinePreviews.length }} 篇大纲</span>
    </div>
    <div class="td-preview-list">
      <div v-for="(item, idx) in outlinePreviews.slice(0, 20)" :key="idx" class="td-preview-row col">
        <div class="td-pv-top">
          <span class="td-pv-title">{{ item.title }}</span>
          <div class="td-pv-badges">
            <span class="td-badge">{{ item.targetLabel }}</span>
            <span v-if="item.hasConflict" class="td-badge warn">已有内容</span>
          </div>
        </div>
        <span v-if="item.note" class="td-pv-note">{{ item.note }}</span>
      </div>
    </div>
  </div>

  <!-- Note Preview -->
  <div v-if="notePreviews.length > 0" class="td-preview-box">
    <div class="td-preview-head">
      <CheckCircle2 :size="13" />
      <span>已解析 {{ notePreviews.length }} 条笔记</span>
    </div>
    <div class="td-preview-list">
      <div v-for="(item, idx) in notePreviews.slice(0, 20)" :key="idx" class="td-preview-row">
        <span class="td-pv-title">{{ item.title }}</span>
        <div class="td-pv-badges">
          <span class="td-pv-meta">{{ item.wordCount.toLocaleString() }} 字</span>
          <span v-if="item.hasConflict" class="td-badge warn">同名</span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.td-preview-box {
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  overflow: hidden;
}

.td-preview-head {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 12px;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
}

.td-preview-list {
  max-height: 180px;
  overflow-y: auto;
  padding: 6px 12px;
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.td-preview-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12.5px;
  color: var(--text-primary);
}

.td-preview-row.col {
  flex-direction: column;
  align-items: stretch;
  gap: 2px;
}

.td-pv-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.td-pv-title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.td-pv-meta {
  font-size: 11.5px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.td-pv-badges {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex-shrink: 0;
}

.td-badge {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--bg-hover);
  color: var(--text-secondary);
}

.td-badge.warn {
  background: rgba(217, 119, 6, 0.14);
  color: var(--warning, #b45309);
}

.td-pv-note {
  font-size: 11px;
  color: var(--text-muted);
}

.td-preview-more {
  font-size: 11.5px;
  color: var(--text-muted);
  padding-top: 2px;
}
</style>
