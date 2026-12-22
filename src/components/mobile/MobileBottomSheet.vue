<script setup lang="ts">
import { computed, ref, type Component } from "vue";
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
  SlidersHorizontal,
  Sparkles,
  Sun,
  Trash2,
} from "@lucide/vue";
import { api } from "@/api/tauri";
import QuickToolsConfigModal, {
  type QuickToolMeta,
} from "@/components/workspace/QuickToolsConfigModal.vue";
import {
  useUiStore,
  type BookRightTab,
  type FontPreset,
  type QuickToolId,
} from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";

const emit = defineEmits<{
  (e: "close"): void;
  (e: "open-snapshots"): void;
  (e: "open-transfer"): void;
  (e: "open-trash"): void;
  (e: "format-chapter"): void;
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

const todayMinutes = computed(() => Math.floor(ws.todayActiveSeconds / 60));
const showToolsConfig = ref(false);

interface MobileQuickToolItem extends QuickToolMeta {
  disabled?: boolean;
  active?: boolean;
  displayLabel?: string;
  displayIcon?: Component;
  onClick: () => void;
}

// Drag-down-to-close gesture on sheet header / handle
const dragOffsetY = ref(0);
let dragStartY = 0;
let isDraggingSheet = false;

function onHeaderTouchStart(e: TouchEvent) {
  if (e.touches.length !== 1) return;
  dragStartY = e.touches[0].clientY;
  dragOffsetY.value = 0;
  isDraggingSheet = true;
}

function onHeaderTouchMove(e: TouchEvent) {
  if (!isDraggingSheet || e.touches.length !== 1) return;
  const dy = e.touches[0].clientY - dragStartY;
  if (dy > 0) {
    dragOffsetY.value = dy;
  }
}

function onHeaderTouchEnd() {
  if (!isDraggingSheet) return;
  isDraggingSheet = false;
  if (dragOffsetY.value > 68) {
    dragOffsetY.value = 0;
    emit("close");
  } else {
    dragOffsetY.value = 0;
  }
}

async function handleQuickCopyChapter() {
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

function handleFormatChapter() {
  emit("format-chapter");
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
    onClick: () => void handleQuickCopyChapter(),
  },
  snapshots: {
    id: "snapshots",
    label: "历史快照",
    icon: History,
    disabled: !ws.currentChapter,
    onClick: () => openSnapshots(),
  },
  pure: {
    id: "pure",
    label: "纯净模式",
    displayLabel: ui.pureMode ? "纯净已开" : "纯净模式",
    icon: Eye,
    displayIcon: ui.pureMode ? EyeOff : Eye,
    active: ui.pureMode,
    onClick: () => {
      ui.pureMode = !ui.pureMode;
    },
  },
  plot: {
    id: "plot",
    label: "章纲",
    icon: PanelTopOpen,
    displayIcon: ui.plotCardHidden ? PanelTopClose : PanelTopOpen,
    active: !ui.plotCardHidden,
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
    disabled: !ws.currentChapter,
    onClick: () => handleFormatChapter(),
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
  <div class="sheet-mask" v-backdrop-close="() => emit('close')">
    <div
      class="sheet-panel"
      :style="dragOffsetY > 0 ? { transform: `translateY(${dragOffsetY}px)` } : undefined"
    >
      <!-- Swipe-down handle & segmented tabs -->
      <div
        class="sheet-head"
        @touchstart="onHeaderTouchStart"
        @touchmove="onHeaderTouchMove"
        @touchend="onHeaderTouchEnd"
      >
        <div class="sheet-handle" />
        <div class="sheet-tabs" role="tablist">
          <button
            v-for="t in tabs"
            :key="t.id"
            class="sheet-tab"
            :class="{ active: ui.bookRightTab === t.id }"
            role="tab"
            @click="ui.bookRightTab = t.id"
          >
            <component :is="t.icon" :size="15" />
            <span>{{ t.label }}</span>
            <span
              v-if="t.id === 'appearances' && ws.mentionedEntitiesInCurrentChapter.length > 0"
              class="tab-cnt"
            >
              {{ ws.mentionedEntitiesInCurrentChapter.length }}
            </span>
          </button>
        </div>
      </div>

      <!-- Tab 1: General (Stats + Tools) -->
      <div v-if="ui.bookRightTab === 'general'" class="sheet-body">
        <div class="stats-2x2">
          <div class="mini-stat">
            <div class="ms-val">
              {{ ws.todayNetWords >= 0 ? ws.todayNetWords.toLocaleString() : ws.todayNetWords }}
              <span>字</span>
            </div>
            <div class="ms-lbl">今日字数</div>
          </div>
          <div class="mini-stat">
            <div class="ms-val">
              {{ ws.currentChapterWords.toLocaleString() }}
              <span>字</span>
            </div>
            <div class="ms-lbl">本章字数</div>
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

      <!-- Tab 2: Current Chapter Appearances -->
      <div v-else-if="ui.bookRightTab === 'appearances'" class="sheet-body">
        <div v-if="!ws.currentChapter" class="muted-note">当前未打开章节正文。</div>
        <div v-else-if="ws.mentionedEntitiesInCurrentChapter.length === 0" class="muted-note">
          本章正文中暂未命中已开启高亮的设定词。可在左抽屉「设定」中添加角色与别名。
        </div>
        <div v-else class="mention-list">
          <div
            v-for="item in ws.mentionedEntitiesInCurrentChapter"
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
                {{ item.card.summaryFields[0].label }}：{{ item.card.summaryFields[0].value }}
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
      <div v-else class="sheet-body">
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
          <input v-model.number="ui.typography.fontSize" type="range" min="13" max="24" step="1" />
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
}

.sheet-panel {
  width: 100%;
  max-height: 74vh;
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
  padding: 10px 14px 10px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
  touch-action: none;
}

.sheet-handle {
  width: 38px;
  height: 4px;
  border-radius: 999px;
  background: var(--border-strong);
}

.sheet-tabs {
  width: 100%;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
}

.sheet-tab {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 8px 6px;
  border-radius: 7px;
  font-size: 13px;
  color: var(--text-secondary);
}

.sheet-tab.active {
  background: var(--bg-elevated);
  color: var(--accent);
  font-weight: 600;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
}

.tab-cnt {
  font-size: 11px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
}

.sheet-body {
  flex: 1;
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
</style>
