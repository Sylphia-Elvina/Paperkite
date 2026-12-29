<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { ArrowUpRight } from "@lucide/vue";
import { useDrawerSwipeGesture } from "@/composables/useDrawerSwipeGesture";
import { useUiStore } from "@/stores/ui";
import type { EntityCard } from "@/types/models";
import { popDialog, pushDialog, restoreFocusSafely } from "@/utils/dialogStack";
import { resolveEntityIcon } from "@/utils/entityIcons";
import { handleSafeMarkdownLinkClick, renderSafeMarkdown } from "@/utils/markdown";

const props = defineProps<{
  card: EntityCard;
  matchedTerm?: string;
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "edit", entityId: string): void;
}>();

const ui = useUiStore();
const renderedDetailHtml = computed(() => renderSafeMarkdown(props.card.detailMarkdown));
const maskRef = ref<HTMLElement | null>(null);
let dialogId: number | null = null;
let previousFocus: HTMLElement | null = null;
let skipFocusRestore = false;

function handleEdit() {
  skipFocusRestore = true;
  emit("edit", props.card.id);
}

const {
  isDragging,
  panelStyle,
  reset: resetSwipe,
  onTouchStart: onHeadTouchStart,
  onTouchMove: onHeadTouchMove,
  onTouchEnd: onHeadTouchEnd,
  onTouchCancel: onHeadTouchCancel,
} = useDrawerSwipeGesture({
  direction: "down",
  dismissDistancePx: 64,
  onClose: () => emit("close"),
});

function isLeavingSheet(): boolean {
  return Boolean(maskRef.value?.classList.contains("pk-sheet-up-leave-active"));
}

function handleClose() {
  if (isLeavingSheet()) return;
  emit("close");
}

onMounted(() => {
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  dialogId = pushDialog({
    getContainer: () => maskRef.value,
    canClose: () => true,
    onClose: handleClose,
    isLeaving: isLeavingSheet,
  });
});

onBeforeUnmount(() => {
  resetSwipe();
  const container = maskRef.value;
  const activeInside =
    container && document.activeElement instanceof HTMLElement
      ? container.contains(document.activeElement)
      : false;
  if (dialogId !== null) {
    popDialog(dialogId);
    dialogId = null;
  }
  if (activeInside && !skipFocusRestore) {
    restoreFocusSafely(previousFocus, { skipEditable: ui.isMobileViewport });
  }
  previousFocus = null;
});
</script>

<template>
  <div
    ref="maskRef"
    role="dialog"
    aria-modal="true"
    aria-label="设定详情"
    tabindex="-1"
    class="pk-sheet-mask preview-sheet-mask"
    v-backdrop-close="handleClose"
  >
    <div
      class="pk-sheet-panel preview-sheet-panel"
      :class="{ dragging: isDragging }"
      :style="panelStyle"
    >
      <div
        class="pk-sheet-head preview-sheet-head"
        @touchstart="onHeadTouchStart"
        @touchmove="onHeadTouchMove"
        @touchend="onHeadTouchEnd"
        @touchcancel="onHeadTouchCancel"
      >
        <div class="pk-sheet-handle" />
        <div class="entity-title-row">
          <div class="title-left">
            <span class="icon-badge pk-entity-tone" :class="`tone-${card.colorToken || 'character'}`">
              <component :is="resolveEntityIcon(card.icon)" :size="15" />
            </span>
            <h3>{{ card.name }}</h3>
          </div>
          <button class="edit-btn" @click="handleEdit">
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

      <div class="pk-sheet-body">
        <div v-if="card.summaryFields.length > 0" class="summary-grid">
          <div v-for="(field, idx) in card.summaryFields" :key="idx" class="summary-item">
            <span class="sf-label">{{ field.label || "摘要" }}</span>
            <span class="sf-val">{{ field.value || "—" }}</span>
          </div>
        </div>

        <div v-if="card.detailMarkdown.trim()" class="detail-box">
          <div class="detail-title">详细设定</div>
          <div class="pk-markdown" @click="handleSafeMarkdownLinkClick" v-html="renderedDetailHtml" />
        </div>
        <div v-else-if="card.summaryFields.length === 0" class="empty-hint">
          暂无详细设定内容，点击右上角「编辑」补充。
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped src="../../styles/mobileSheetShared.css"></style>
<style scoped>
.preview-sheet-mask {
  z-index: var(--z-sheet-preview);
}

.preview-sheet-panel {
  max-height: 70vh;
}

.preview-sheet-head {
  padding: 10px 16px 12px;
  gap: 8px;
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
  flex-shrink: 0;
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

.pk-sheet-body {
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
