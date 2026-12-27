<script setup lang="ts">
import { computed, ref } from "vue";
import { ArrowUpRight } from "@lucide/vue";
import type { EntityCard } from "@/types/models";
import { resolveEntityIcon } from "@/utils/entityIcons";
import { renderSafeMarkdown } from "@/utils/markdown";

const props = defineProps<{
  card: EntityCard;
  matchedTerm?: string;
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "edit", entityId: string): void;
}>();

const renderedDetailHtml = computed(() => renderSafeMarkdown(props.card.detailMarkdown));

const dragOffsetY = ref(0);
let dragStartY = 0;
let isDragging = false;

function onHeadTouchStart(e: TouchEvent) {
  if (e.touches.length !== 1) return;
  dragStartY = e.touches[0].clientY;
  dragOffsetY.value = 0;
  isDragging = true;
}

function onHeadTouchMove(e: TouchEvent) {
  if (!isDragging || e.touches.length !== 1) return;
  const dy = e.touches[0].clientY - dragStartY;
  if (dy > 0) dragOffsetY.value = dy;
}

function onHeadTouchEnd() {
  if (!isDragging) return;
  isDragging = false;
  if (dragOffsetY.value > 64) {
    dragOffsetY.value = 0;
    emit("close");
  } else {
    dragOffsetY.value = 0;
  }
}
</script>

<template>
  <div class="sheet-mask" v-backdrop-close="() => emit('close')">
    <div
      class="sheet-panel"
      :style="dragOffsetY > 0 ? { transform: `translateY(${dragOffsetY}px)` } : undefined"
    >
      <div
        class="sheet-head"
        @touchstart="onHeadTouchStart"
        @touchmove="onHeadTouchMove"
        @touchend="onHeadTouchEnd"
      >
        <div class="sheet-handle" />
        <div class="entity-title-row">
          <div class="title-left">
            <span class="icon-badge" :class="`tone-${card.colorToken || 'character'}`">
              <component :is="resolveEntityIcon(card.icon)" :size="15" />
            </span>
            <h3>{{ card.name }}</h3>
          </div>
          <button class="edit-btn" @click="emit('edit', card.id)">
            <span>编辑</span>
            <ArrowUpRight :size="14" />
          </button>
        </div>
        <div v-if="card.aliases.length > 0" class="alias-line">
          <span class="meta-lbl">别名</span>
          <span
            v-for="alias in card.aliases"
            :key="alias"
            class="alias-chip"
            :class="{
              'is-matched': Boolean(matchedTerm && matchedTerm !== card.name && alias === matchedTerm),
            }"
          >
            {{ alias }}
          </span>
        </div>
        <div v-if="card.tags.length > 0" class="tag-row">
          <span class="meta-lbl">标签</span>
          <span v-for="tag in card.tags" :key="tag" class="tag-pill">{{ tag }}</span>
        </div>
      </div>

      <div class="sheet-body">
        <div v-if="card.summaryFields.length > 0" class="summary-grid">
          <div v-for="(field, idx) in card.summaryFields" :key="idx" class="summary-item">
            <span class="sf-label">{{ field.label || "摘要" }}</span>
            <span class="sf-val">{{ field.value || "—" }}</span>
          </div>
        </div>

        <div v-if="card.detailMarkdown.trim()" class="detail-box">
          <div class="detail-title">详细设定</div>
          <div class="pk-markdown" v-html="renderedDetailHtml" />
        </div>
        <div v-else-if="card.summaryFields.length === 0" class="empty-hint">
          暂无详细设定内容，点击右上角「编辑」补充。
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.sheet-mask {
  position: fixed;
  inset: 0;
  z-index: 82;
  background: rgba(15, 23, 42, 0.42);
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
}

.sheet-panel {
  width: 100%;
  max-height: 70vh;
  background: var(--bg-elevated);
  border-radius: 16px 16px 0 0;
  border-top: 1px solid var(--border-subtle);
  box-shadow: 0 -10px 30px rgba(0, 0, 0, 0.16);
  display: flex;
  flex-direction: column;
  padding-bottom: env(safe-area-inset-bottom);
  transition: transform 140ms ease;
}

.sheet-head {
  padding: 10px 16px 12px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 8px;
  flex-shrink: 0;
  touch-action: none;
}

.sheet-handle {
  width: 38px;
  height: 4px;
  border-radius: 999px;
  background: var(--border-strong);
  margin: 0 auto;
}

.entity-title-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.title-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.icon-badge {
  width: 26px;
  height: 26px;
  border-radius: 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.icon-badge.tone-location {
  background: var(--entity-location-bg);
  color: var(--entity-location-fg);
}

.icon-badge.tone-faction {
  background: var(--entity-faction-bg);
  color: var(--entity-faction-fg);
}

.icon-badge.tone-artifact {
  background: var(--entity-artifact-bg);
  color: var(--entity-artifact-fg);
}

.title-left h3 {
  margin: 0;
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.edit-btn {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12.5px;
  font-weight: 600;
  flex-shrink: 0;
}

.alias-line {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--text-muted);
}

.meta-lbl {
  margin-right: 1px;
  font-size: 11.5px;
  color: var(--text-muted);
}

.alias-chip {
  display: inline-flex;
  align-items: center;
  padding: 2px 7px;
  border-radius: 5px;
  font-size: 11.5px;
  line-height: 1.4;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border: 1px solid var(--border-subtle);
  word-break: break-word;
}

.alias-chip.is-matched {
  background: var(--accent-soft);
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  font-weight: 600;
}

.sheet-body {
  flex: 1;
  overflow-y: auto;
  padding: 14px 16px 22px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.summary-grid {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
}

.summary-item {
  display: flex;
  gap: 10px;
  font-size: 13px;
  line-height: 1.5;
}

.sf-label {
  width: 72px;
  flex-shrink: 0;
  color: var(--text-muted);
}

.sf-val {
  flex: 1;
  color: var(--text-primary);
}

.tag-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
}

.tag-pill {
  font-size: 11.5px;
  padding: 2px 8px;
  border-radius: 999px;
  font-weight: 500;
  background: var(--accent-soft);
  color: var(--accent);
  border: 1px solid color-mix(in srgb, var(--accent) 22%, transparent);
}

.detail-box {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.detail-title {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-muted);
}

.pk-markdown {
  font-size: 13.5px;
  line-height: 1.7;
  color: var(--text-primary);
  word-break: break-word;
}

.pk-markdown :deep(p) {
  margin: 0.4em 0;
}

.pk-markdown :deep(p:first-child) {
  margin-top: 0;
}

.empty-hint {
  text-align: center;
  color: var(--text-muted);
  font-size: 13px;
  padding: 14px 0;
}
</style>
