<script setup lang="ts">
import { computed, ref, watch, type Component } from "vue";
import { copyTextToClipboard } from "@/utils/clipboard";
import { formatErrorMessage } from "@/utils/error";
import {
  AlignLeft,
  ArrowLeftRight,
  Copy,
  Eye,
  EyeOff,
  History,
  LayoutGrid,
  Moon,
  Palette,
  PanelTopClose,
  PanelTopOpen,
  Pencil,
  RotateCcw,
  Shield,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Trash2,
} from "@lucide/vue";
import { api } from "@/api/tauri";
import PrivacyModePanel from "@/components/workspace/PrivacyModePanel.vue";
import QuickToolsConfigModal, {
  type QuickToolMeta,
} from "@/components/workspace/QuickToolsConfigModal.vue";
import { countMentionedEntities } from "@/editor/entityMatcher";
import {
  useUiStore,
  type BookRightTab,
  type FontPreset,
  type QuickToolId,
} from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard } from "@/types/models";

const props = withDefaults(
  defineProps<{
    docKind?: "chapter" | "outline" | "note";
    docWordCount?: number;
    docContent?: string;
    canOpenSnapshots?: boolean;
    canFormatDoc?: boolean;
    canCopyDoc?: boolean;
  }>(),
  {
    docKind: "chapter",
    docWordCount: 0,
    docContent: "",
    canOpenSnapshots: true,
    canFormatDoc: true,
    canCopyDoc: true,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
  (e: "open-snapshots"): void;
  (e: "open-transfer"): void;
  (e: "open-trash"): void;
  (e: "format-doc"): void;
  (e: "copy-doc"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const tabs: Array<{ id: BookRightTab; label: string; icon: typeof LayoutGrid }> = [
  { id: "general", label: "常用", icon: LayoutGrid },
  { id: "appearances", label: "出场", icon: Sparkles },
  { id: "appearance", label: "外观", icon: Palette },
];

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "黑体" },
  { value: "serif", label: "宋体" },
  { value: "kai", label: "文楷" },
];

const MIN_HEIGHT_VH = 34;
const MAX_HEIGHT_VH = 80;
const CLOSE_OVERSHOOT_PX = 64;
const FLING_VELOCITY_PX_MS = 0.65;

function clampHeightVh(vh: number): number {
  return Math.max(MIN_HEIGHT_VH, Math.min(MAX_HEIGHT_VH, vh));
}

const isChapterDoc = computed(() => props.docKind === "chapter" && Boolean(ws.currentChapter));
const isOutlineDoc = computed(() => props.docKind === "outline");
const isNoteDoc = computed(() => props.docKind === "note");

const docWordLabel = computed(() => {
  if (isOutlineDoc.value) return "大纲字数";
  if (isNoteDoc.value) return "笔记字数";
  return "本章字数";
});

const docWordCount = computed(() =>
  isChapterDoc.value ? ws.currentChapterWords : props.docWordCount,
);

const mentionedEntities = computed<Array<{ card: EntityCard; count: number }>>(() => {
  if (isChapterDoc.value) {
    return ws.mentionedEntitiesInCurrentChapter;
  }
  const counts = countMentionedEntities(ws.entityMatcher, props.docContent);
  const items: Array<{ card: EntityCard; count: number }> = [];
  for (const [id, count] of counts.entries()) {
    const card = ws.entityById.get(id);
    if (card) items.push({ card, count });
  }
  items.sort((a, b) => b.count - a.count);
  return items;
});

const todayMinutes = computed(() => Math.floor(ws.todayActiveSeconds / 60));
const showToolsConfig = ref(false);
const isPrivacySubpage = computed(
  () => isChapterDoc.value && ui.mobileBottomSheetSubpage === "privacy",
);

// Directional tab transition state
const activeTabIndex = computed(() =>
  Math.max(
    0,
    tabs.findIndex((t) => t.id === ui.bookRightTab),
  ),
);
const tabTransitionName = ref<"pk-sheet-tab-left" | "pk-sheet-tab-right">("pk-sheet-tab-left");

function selectTab(nextTab: BookRightTab) {
  if (nextTab === ui.bookRightTab) return;
  const prevIdx = activeTabIndex.value;
  const nextIdx = tabs.findIndex((t) => t.id === nextTab);
  tabTransitionName.value = nextIdx >= prevIdx ? "pk-sheet-tab-left" : "pk-sheet-tab-right";
  ui.bookRightTab = nextTab;
}

watch(
  () => ui.bookRightTab,
  (nextTab, prevTab) => {
    if (!prevTab || nextTab === prevTab) return;
    const prevIdx = tabs.findIndex((t) => t.id === prevTab);
    const nextIdx = tabs.findIndex((t) => t.id === nextTab);
    if (prevIdx >= 0 && nextIdx >= 0) {
      tabTransitionName.value = nextIdx >= prevIdx ? "pk-sheet-tab-left" : "pk-sheet-tab-right";
    }
  },
);

// Unified resizable height + drag-below-minimum-to-dismiss gesture
const panelHeightVh = ref(clampHeightVh(ui.mobileBottomSheetHeightVh));
const dragDismissOffsetY = ref(0);
const isDraggingSheet = ref(false);

let touchTracking = false;
let dragStartY = 0;
let dragStartHeightPx = 0;
let lastTouchY = 0;
let lastTouchTime = 0;
let lastVelocityY = 0;

const sheetPanelStyle = computed(() => {
  const style: Record<string, string> = {
    height: `${panelHeightVh.value}vh`,
  };
  if (dragDismissOffsetY.value > 0) {
    style.transform = `translate3d(0, ${dragDismissOffsetY.value}px, 0)`;
  }
  return style;
});

function onResizeTouchStart(e: TouchEvent) {
  if (e.touches.length !== 1) return;
  const viewportH = Math.max(window.innerHeight || 0, 320);
  touchTracking = true;
  isDraggingSheet.value = false;
  dragStartY = e.touches[0].clientY;
  dragStartHeightPx = (panelHeightVh.value / 100) * viewportH;
  lastTouchY = dragStartY;
  lastTouchTime = performance.now();
  lastVelocityY = 0;
  dragDismissOffsetY.value = 0;
}

function onResizeTouchMove(e: TouchEvent) {
  if (!touchTracking || e.touches.length !== 1) return;
  const now = performance.now();
  const y = e.touches[0].clientY;
  const dy = y - dragStartY;

  if (!isDraggingSheet.value) {
    if (Math.abs(dy) < 5) return;
    isDraggingSheet.value = true;
  }

  const dt = Math.max(1, now - lastTouchTime);
  lastVelocityY = (y - lastTouchY) / dt;
  lastTouchY = y;
  lastTouchTime = now;

  const viewportH = Math.max(window.innerHeight || 0, 320);
  const minPx = (viewportH * MIN_HEIGHT_VH) / 100;
  const maxPx = (viewportH * MAX_HEIGHT_VH) / 100;
  const targetPx = dragStartHeightPx - dy;

  if (targetPx >= minPx) {
    const clampedPx = Math.min(maxPx, targetPx);
    panelHeightVh.value = (clampedPx / viewportH) * 100;
    dragDismissOffsetY.value = 0;
  } else {
    panelHeightVh.value = MIN_HEIGHT_VH;
    dragDismissOffsetY.value = minPx - targetPx;
  }
}

function onResizeTouchEnd() {
  if (!touchTracking) return;
  touchTracking = false;

  if (!isDraggingSheet.value) {
    dragDismissOffsetY.value = 0;
    return;
  }

  const totalDy = lastTouchY - dragStartY;
  const shouldClose =
    dragDismissOffsetY.value >= CLOSE_OVERSHOOT_PX ||
    (dragDismissOffsetY.value > 12 && lastVelocityY >= FLING_VELOCITY_PX_MS) ||
    (totalDy > 90 && lastVelocityY >= 1.05);

  isDraggingSheet.value = false;
  dragDismissOffsetY.value = 0;

  if (shouldClose) {
    emit("close");
    return;
  }

  const snappedVh = Math.round(clampHeightVh(panelHeightVh.value) * 10) / 10;
  panelHeightVh.value = snappedVh;
  ui.mobileBottomSheetHeightVh = snappedVh;
}

interface MobileQuickToolItem extends QuickToolMeta {
  disabled?: boolean;
  active?: boolean;
  displayLabel?: string;
  displayIcon?: Component;
  onClick: () => void;
}

async function handleQuickCopyChapter() {
  if (!isChapterDoc.value) {
    emit("copy-doc");
    emit("close");
    return;
  }
  if (!ws.currentBook || !ws.currentChapterId) {
    ws.showToast("请先打开一个章节再复制");
    return;
  }
  await ws.flushPendingSaves();
  try {
    const out = await api.exportBook({
      bookId: ws.currentBook.id,
      scope: { chapter: { chapterId: ws.currentChapterId } },
      format: "txt",
      options: {
        indentParagraphs: ui.typography.firstLineIndent,
        blankLineBetweenParagraphs: ui.typography.paragraphBlankLine,
        includeTitles: true,
      },
    });
    const copied = await copyTextToClipboard(out.content);
    if (!copied) {
      throw new Error("写入剪贴板失败，请重试");
    }
    ws.showToast(`已复制本章全文（${out.wordCount.toLocaleString()} 字）`);
    emit("close");
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

function openSnapshots() {
  emit("close");
  emit("open-snapshots");
}

function openTransfer() {
  emit("close");
  emit("open-transfer");
}

function openTrash() {
  emit("close");
  emit("open-trash");
}

function handleFormatDoc() {
  emit("format-doc");
  emit("close");
}

function previewEntity(entityId: string, name: string) {
  ui.openMobileEntityPreview({ entityId, term: name });
}

function editEntity(entityId: string) {
  ui.openMobileLeftDetail({ kind: "entity", id: entityId });
}

const mobileToolRegistry = computed<Record<QuickToolId, MobileQuickToolItem | undefined>>(() => ({
  copy: {
    id: "copy",
    label: "一键复制",
    icon: Copy,
    disabled: !(isChapterDoc.value || props.canCopyDoc),
    onClick: () => void handleQuickCopyChapter(),
  },
  snapshots: {
    id: "snapshots",
    label: "历史快照",
    icon: History,
    disabled: !(isChapterDoc.value || props.canOpenSnapshots),
    onClick: () => openSnapshots(),
  },
  pure: {
    id: "pure",
    label: "纯净模式",
    displayLabel: ui.pureMode ? "纯净已开" : "纯净模式",
    icon: Eye,
    displayIcon: ui.pureMode ? EyeOff : Eye,
    active: ui.pureMode && (isChapterDoc.value || isOutlineDoc.value),
    disabled: !(isChapterDoc.value || isOutlineDoc.value),
    onClick: () => {
      ui.pureMode = !ui.pureMode;
    },
  },
  privacy: {
    id: "privacy",
    label: "隐私模式",
    displayLabel: ui.isPrivacyActive ? "隐私已开" : "隐私模式",
    icon: Shield,
    displayIcon: ui.isPrivacyActive ? ShieldCheck : Shield,
    active: ui.isPrivacyActive && isChapterDoc.value,
    disabled: !isChapterDoc.value,
    onClick: () => {
      ui.mobileBottomSheetSubpage = "privacy";
    },
  },
  plot: {
    id: "plot",
    label: "章纲",
    icon: PanelTopOpen,
    displayIcon: ui.plotCardHidden ? PanelTopClose : PanelTopOpen,
    active: !ui.plotCardHidden && isChapterDoc.value,
    disabled: !isChapterDoc.value,
    onClick: () => {
      ui.plotCardHidden = !ui.plotCardHidden;
    },
  },
  transfer: {
    id: "transfer",
    label: "导入导出",
    icon: ArrowLeftRight,
    onClick: () => openTransfer(),
  },
  theme: {
    id: "theme",
    label: "昼夜切换",
    displayLabel: ui.isDark ? "切回白天" : "夜间模式",
    icon: Moon,
    displayIcon: ui.isDark ? Sun : Moon,
    onClick: () => ui.toggleTheme(),
  },
  trash: {
    id: "trash",
    label: "回收站",
    icon: Trash2,
    onClick: () => openTrash(),
  },
  format: {
    id: "format",
    label: "一键排版",
    icon: AlignLeft,
    disabled: !(isChapterDoc.value || props.canFormatDoc),
    onClick: () => handleFormatDoc(),
  },
  focus: undefined,
  search: undefined,
}));

const mobileToolMetas = computed<QuickToolMeta[]>(() =>
  Object.values(mobileToolRegistry.value)
    .filter((item): item is MobileQuickToolItem => Boolean(item))
    .map(({ id, label, icon }) => ({ id, label, icon })),
);

const visibleMobileTools = computed<MobileQuickToolItem[]>(() => {
  const hidden = new Set(ui.hiddenQuickTools);
  const items: MobileQuickToolItem[] = [];
  for (const id of ui.quickToolOrder) {
    if (hidden.has(id)) continue;
    const item = mobileToolRegistry.value[id];
    if (item) items.push(item);
  }
  return items;
});
</script>

<template>
  <div
    class="sheet-mask"
    :class="{ 'preview-clear': isPrivacySubpage }"
    v-backdrop-close="() => emit('close')"
  >
    <div
      class="sheet-panel"
      :class="{ dragging: isDraggingSheet, 'preview-elevated': isPrivacySubpage }"
      :style="sheetPanelStyle"
    >
      <!-- Persistent drag handle strip for height resizing & pull-down dismiss -->
      <div
        class="sheet-handle-bar"
        @touchstart="onResizeTouchStart"
        @touchmove="onResizeTouchMove"
        @touchend="onResizeTouchEnd"
        @touchcancel="onResizeTouchEnd"
      >
        <div class="sheet-handle" />
      </div>

      <div class="sheet-view-stage">
        <Transition
          :name="isPrivacySubpage ? 'pk-subslide' : 'pk-subslide-back'"
          mode="out-in"
        >
          <!-- Subpage: Privacy Mode Settings (transparent backdrop for live preview) -->
          <div v-if="isPrivacySubpage" key="privacy" class="sheet-view-pane">
            <PrivacyModePanel @back="ui.mobileBottomSheetSubpage = 'root'" />
          </div>

          <!-- Root: 3-tab drawer with sliding indicator & directional tab transitions -->
          <div v-else key="root" class="sheet-view-pane">
            <div
              class="sheet-head"
              @touchstart="onResizeTouchStart"
              @touchmove="onResizeTouchMove"
              @touchend="onResizeTouchEnd"
              @touchcancel="onResizeTouchEnd"
            >
              <div class="sheet-tabs" role="tablist">
                <div
                  class="sheet-tab-indicator"
                  aria-hidden="true"
                  :style="{ transform: `translate3d(${activeTabIndex * 100}%, 0, 0)` }"
                />
                <button
                  v-for="t in tabs"
                  :key="t.id"
                  class="sheet-tab"
                  :class="{ active: ui.bookRightTab === t.id }"
                  role="tab"
                  :aria-selected="ui.bookRightTab === t.id"
                  @click="selectTab(t.id)"
                >
                  <component :is="t.icon" :size="15" />
                  <span>{{ t.label }}</span>
                  <span
                    v-if="t.id === 'appearances' && mentionedEntities.length > 0"
                    class="tab-cnt"
                  >
                    {{ mentionedEntities.length }}
                  </span>
                </button>
              </div>
            </div>

            <div class="sheet-body-stage">
              <Transition :name="tabTransitionName">
                <!-- Tab 1: General (Stats + Tools) -->
                <div v-if="ui.bookRightTab === 'general'" key="general" class="sheet-body">
                  <div class="stats-2x2">
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{
                          ws.todayNetWords >= 0
                            ? ws.todayNetWords.toLocaleString()
                            : ws.todayNetWords
                        }}
                        <span>字</span>
                      </div>
                      <div class="ms-lbl">今日字数</div>
                    </div>
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{ docWordCount.toLocaleString() }}
                        <span>字</span>
                      </div>
                      <div class="ms-lbl">{{ docWordLabel }}</div>
                    </div>
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{ todayMinutes }}
                        <span>分钟</span>
                      </div>
                      <div class="ms-lbl">今日时长</div>
                    </div>
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{ ws.todaySpeed }}
                        <span>字/分</span>
                      </div>
                      <div class="ms-lbl">今日速度</div>
                    </div>
                  </div>

                  <div class="tools-head">
                    <span>常用功能</span>
                    <button class="reset-link" @click="showToolsConfig = true">
                      <SlidersHorizontal :size="12" />
                      <span>自定义</span>
                    </button>
                  </div>

                  <div v-if="visibleMobileTools.length === 0" class="muted-note">
                    已隐藏全部常用功能，点击右上角「自定义」重新开启。
                  </div>
                  <div v-else class="tools-grid">
                    <button
                      v-for="tool in visibleMobileTools"
                      :key="tool.id"
                      class="tool-tile"
                      :class="{ active: tool.active }"
                      :disabled="tool.disabled"
                      @click="tool.onClick()"
                    >
                      <component :is="tool.displayIcon ?? tool.icon" :size="18" />
                      <span>{{ tool.displayLabel ?? tool.label }}</span>
                    </button>
                  </div>
                </div>

                <!-- Tab 2: Current Document Appearances -->
                <div
                  v-else-if="ui.bookRightTab === 'appearances'"
                  key="appearances"
                  class="sheet-body"
                >
                  <div v-if="docKind === 'chapter' && !ws.currentChapter" class="muted-note">
                    当前未打开章节正文。
                  </div>
                  <div
                    v-else-if="mentionedEntities.length === 0"
                    class="muted-note"
                  >
                    当前文档中暂未命中已开启高亮的设定词。可在左抽屉「设定」中添加角色与别名。
                  </div>
                  <div v-else class="mention-list">
                    <div
                      v-for="item in mentionedEntities"
                      :key="item.card.id"
                      class="mention-row"
                      @click="previewEntity(item.card.id, item.card.name)"
                    >
                      <div class="m-info">
                        <div class="m-top">
                          <span class="m-name">{{ item.card.name }}</span>
                          <span class="m-cnt">{{ item.count }} 次</span>
                        </div>
                        <div v-if="item.card.summaryFields[0]" class="m-sub">
                          {{ item.card.summaryFields[0].label }}：{{
                            item.card.summaryFields[0].value
                          }}
                        </div>
                      </div>
                      <button
                        class="m-edit-btn"
                        title="在左抽屉中编辑设定"
                        @click.stop="editEntity(item.card.id)"
                      >
                        <Pencil :size="15" />
                      </button>
                    </div>
                  </div>
                </div>

                <!-- Tab 3: Appearance & Typography -->
                <div v-else key="appearance" class="sheet-body">
                  <div class="ctrl-group">
                    <div class="ctrl-head">
                      <span>主题</span>
                      <button class="reset-link" @click="ui.resetTypography()">
                        <RotateCcw :size="12" />
                        <span>恢复默认</span>
                      </button>
                    </div>
                    <div class="seg-row">
                      <button
                        class="seg-btn"
                        :class="{ active: ui.theme === 'light' }"
                        @click="ui.setTheme('light')"
                      >
                        极简纯白
                      </button>
                      <button
                        class="seg-btn"
                        :class="{ active: ui.theme === 'paper' }"
                        @click="ui.setTheme('paper')"
                      >
                        护眼暖纸
                      </button>
                      <button
                        class="seg-btn"
                        :class="{ active: ui.theme === 'dark' }"
                        @click="ui.setTheme('dark')"
                      >
                        深灰暗黑
                      </button>
                    </div>
                  </div>

                  <div class="ctrl-group">
                    <span class="ctrl-lbl">正文字体</span>
                    <div class="seg-row">
                      <button
                        v-for="opt in fontOptions"
                        :key="opt.value"
                        class="seg-btn"
                        :class="{ active: ui.typography.fontPreset === opt.value }"
                        @click="ui.typography.fontPreset = opt.value"
                      >
                        {{ opt.label }}
                      </button>
                    </div>
                  </div>

                  <label class="ctrl-group">
                    <div class="ctrl-head">
                      <span>字号</span>
                      <strong>{{ ui.typography.fontSize }}px</strong>
                    </div>
                    <input
                      v-model.number="ui.typography.fontSize"
                      type="range"
                      min="13"
                      max="24"
                      step="1"
                    />
                  </label>

                  <label class="ctrl-group">
                    <div class="ctrl-head">
                      <span>行距</span>
                      <strong>{{ ui.typography.lineHeight.toFixed(2) }}</strong>
                    </div>
                    <input
                      v-model.number="ui.typography.lineHeight"
                      type="range"
                      min="1.4"
                      max="2.4"
                      step="0.05"
                    />
                  </label>

                  <label class="ctrl-group">
                    <div class="ctrl-head">
                      <span>段距</span>
                      <strong>{{ ui.typography.paragraphSpacing.toFixed(1) }}em</strong>
                    </div>
                    <input
                      v-model.number="ui.typography.paragraphSpacing"
                      type="range"
                      min="0"
                      max="2.0"
                      step="0.1"
                    />
                  </label>

                  <label class="check-row">
                    <input v-model="ui.typography.firstLineIndent" type="checkbox" />
                    <span>首行缩进</span>
                  </label>

                  <label class="check-row">
                    <input v-model="ui.typography.paragraphBlankLine" type="checkbox" />
                    <span>段间空行</span>
                  </label>
                </div>
              </Transition>
            </div>
          </div>
        </Transition>
      </div>
    </div>

    <QuickToolsConfigModal
      v-if="showToolsConfig"
      :tools="mobileToolMetas"
      @close="showToolsConfig = false"
    />
  </div>
</template>

<style scoped>
.sheet-mask {
  position: fixed;
  inset: 0;
  z-index: 80;
  background: rgba(15, 23, 42, 0.42);
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
  transition: background-color 220ms ease;
}

.sheet-mask.preview-clear {
  background: rgba(15, 23, 42, 0);
}

.sheet-panel {
  width: 100%;
  min-height: 34vh;
  max-height: 80vh;
  background: var(--bg-elevated);
  border-radius: 16px 16px 0 0;
  border-top: 1px solid var(--border-subtle);
  box-shadow: 0 -10px 30px rgba(0, 0, 0, 0.16);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  padding-bottom: env(safe-area-inset-bottom);
  transition:
    height 180ms cubic-bezier(0.22, 1, 0.36, 1),
    transform 180ms cubic-bezier(0.22, 1, 0.36, 1),
    box-shadow 200ms ease;
}

.sheet-panel.preview-elevated {
  border-top-color: var(--border-strong);
  box-shadow: 0 -12px 34px rgba(15, 23, 42, 0.2);
}

.sheet-panel.dragging {
  transition: none;
}

.sheet-handle-bar {
  padding: 10px 0 6px;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  touch-action: none;
  cursor: ns-resize;
}

.sheet-handle {
  width: 40px;
  height: 4px;
  border-radius: 999px;
  background: var(--border-strong);
}

.sheet-view-stage {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.sheet-view-pane {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.sheet-head {
  padding: 4px 14px 10px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  align-items: center;
  flex-shrink: 0;
  touch-action: none;
}

.sheet-tabs {
  position: relative;
  width: 100%;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  padding: 3px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
}

.sheet-tab-indicator {
  position: absolute;
  top: 3px;
  bottom: 3px;
  left: 3px;
  width: calc((100% - 6px) / 3);
  border-radius: 7px;
  background: var(--bg-elevated);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
  pointer-events: none;
  will-change: transform;
}

.sheet-tab {
  position: relative;
  z-index: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 8px 6px;
  border-radius: 7px;
  font-size: 13px;
  color: var(--text-secondary);
  transition: color 180ms ease;
}

.sheet-tab.active {
  color: var(--accent);
  font-weight: 600;
}

.tab-cnt {
  font-size: 11px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
}

.sheet-body-stage {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.sheet-body {
  height: 100%;
  overflow-y: auto;
  padding: 14px 16px 20px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.stats-2x2 {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.mini-stat {
  padding: 11px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  text-align: center;
}

.ms-val {
  font-size: 17px;
  font-weight: 700;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.ms-val span {
  font-size: 11px;
  font-weight: 400;
  color: var(--text-secondary);
  margin-left: 2px;
}

.ms-lbl {
  margin-top: 3px;
  font-size: 11.5px;
  color: var(--text-muted);
}

.tools-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.tools-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.tool-tile {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 12px 6px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
  font-size: 12px;
}

.tool-tile:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tool-tile.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}

.tool-tile:disabled {
  opacity: 0.4;
}

.muted-note {
  font-size: 13px;
  color: var(--text-muted);
  line-height: 1.6;
  padding: 10px 4px;
  text-align: center;
}

.mention-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.mention-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  cursor: pointer;
}

.m-info {
  flex: 1;
  min-width: 0;
}

.m-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.m-name {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.m-cnt {
  font-size: 12px;
  color: var(--accent);
}

.m-sub {
  margin-top: 3px;
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.m-edit-btn {
  width: 34px;
  height: 34px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.ctrl-group {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.ctrl-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.ctrl-head strong {
  color: var(--text-primary);
  font-weight: 600;
}

.reset-link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--accent);
}

.seg-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-card);
}

.seg-btn {
  padding: 7px 4px;
  border-radius: 5px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.seg-btn.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
}

.check-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--text-primary);
  padding-top: 4px;
}

@media (prefers-reduced-motion: reduce) {
  .sheet-tab-indicator {
    transition-duration: 1ms !important;
  }
}
</style>
