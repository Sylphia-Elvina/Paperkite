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
  Maximize2,
  Palette,
  PanelTopClose,
  PanelTopOpen,
  RotateCcw,
  Search,
  Shield,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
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
    activeDocKind?: "chapter" | "outline" | "note" | "entity" | null;
    activeDocWordCount?: number;
    activeDocContent?: string;
    canOpenSnapshots?: boolean;
    canFormatDoc?: boolean;
    canCopyDoc?: boolean;
  }>(),
  {
    activeDocKind: null,
    activeDocWordCount: 0,
    activeDocContent: "",
    canOpenSnapshots: false,
    canFormatDoc: false,
    canCopyDoc: false,
  },
);

const emit = defineEmits<{
  (e: "open-snapshots"): void;
  (e: "open-transfer"): void;
  (e: "format-doc"): void;
  (e: "copy-doc"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const railTabs: Array<{ id: BookRightTab; label: string; icon: typeof LayoutGrid }> = [
  { id: "general", label: "通用", icon: LayoutGrid },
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
const generalSubpage = ref<"root" | "privacy">("root");

const effectiveDocKind = computed(() => props.activeDocKind ?? ws.activeTab?.kind ?? null);

const isChapterDoc = computed(() => effectiveDocKind.value === "chapter" && Boolean(ws.currentChapter));
const isOutlineDoc = computed(() => effectiveDocKind.value === "outline");
const isNoteDoc = computed(() => effectiveDocKind.value === "note");
const isWritableTextDoc = computed(() => isChapterDoc.value || isOutlineDoc.value || isNoteDoc.value);

const docWordLabel = computed(() => {
  if (isOutlineDoc.value) return "大纲字数";
  if (isNoteDoc.value) return "笔记字数";
  return "本章字数";
});

const docWordCount = computed(() => {
  if (isChapterDoc.value) return ws.currentChapterWords;
  if (isOutlineDoc.value || isNoteDoc.value) return props.activeDocWordCount;
  return 0;
});

const appearancesTitle = computed(() => {
  if (isOutlineDoc.value) return "大纲出场设定";
  if (isNoteDoc.value) return "笔记出场设定";
  return "本章出场设定";
});

const mentionedEntities = computed<Array<{ card: EntityCard; count: number }>>(() => {
  if (isChapterDoc.value) {
    return ws.mentionedEntitiesInCurrentChapter;
  }
  if (!isOutlineDoc.value && !isNoteDoc.value) return [];
  const counts = countMentionedEntities(ws.entityMatcher, props.activeDocContent);
  const items: Array<{ card: EntityCard; count: number }> = [];
  for (const [id, count] of counts.entries()) {
    const card = ws.entityById.get(id);
    if (card) items.push({ card, count });
  }
  items.sort((a, b) => b.count - a.count);
  return items;
});

watch(
  () => [ui.bookRightTab, ui.rightSidebarOpen, isChapterDoc.value] as const,
  ([tab, open, chapterActive]) => {
    if (!open || tab !== "general" || !chapterActive) {
      generalSubpage.value = "root";
    }
  },
);

interface DesktopQuickToolItem extends QuickToolMeta {
  title: string;
  disabled?: boolean;
  active?: boolean;
  displayLabel?: string;
  displayIcon?: Component;
  onClick: () => void;
}

async function handleQuickCopyChapter() {
  if (!isChapterDoc.value) {
    if (isOutlineDoc.value || isNoteDoc.value) {
      emit("copy-doc");
      return;
    }
    ws.showToast("请先打开章节、大纲或笔记再复制");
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
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

function openBookSearch() {
  ui.bookLeftTool = "search";
  ui.leftSidebarOpen = true;
}

const desktopToolRegistry = computed<Record<QuickToolId, DesktopQuickToolItem | undefined>>(() => ({
  copy: {
    id: "copy",
    label: "一键复制",
    icon: Copy,
    title: isOutlineDoc.value
      ? "一键复制当前大纲内容"
      : isNoteDoc.value
        ? "一键复制当前笔记内容"
        : "一键复制当前章节正文",
    disabled: !(isChapterDoc.value || props.canCopyDoc),
    onClick: () => void handleQuickCopyChapter(),
  },
  snapshots: {
    id: "snapshots",
    label: "历史快照",
    icon: History,
    title: "查看当前文档历史快照与差异对比",
    disabled: !(isChapterDoc.value || props.canOpenSnapshots),
    onClick: () => emit("open-snapshots"),
  },
  pure: {
    id: "pure",
    label: "纯净模式",
    displayLabel: ui.pureMode ? "纯净已开" : "纯净模式",
    icon: Eye,
    displayIcon: ui.pureMode ? EyeOff : Eye,
    active: ui.pureMode && (isChapterDoc.value || isOutlineDoc.value),
    disabled: !(isChapterDoc.value || isOutlineDoc.value),
    title: "纯净模式：一键隐藏或恢复设定词高亮（适用于章节与大纲）",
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
    title: "隐私模式：配置淡色隐身、景深模糊与焦点范围（仅正文页生效）",
    onClick: () => {
      generalSubpage.value = "privacy";
    },
  },
  plot: {
    id: "plot",
    label: "章纲",
    icon: PanelTopOpen,
    displayIcon: ui.plotCardHidden ? PanelTopClose : PanelTopOpen,
    active: !ui.plotCardHidden && isChapterDoc.value,
    disabled: !isChapterDoc.value,
    title: "章纲：显示或隐藏正文顶部的「章纲」栏（仅正文页生效）",
    onClick: () => {
      ui.plotCardHidden = !ui.plotCardHidden;
    },
  },
  transfer: {
    id: "transfer",
    label: "导入导出",
    icon: ArrowLeftRight,
    title: "导入章节或导出 TXT/Markdown",
    onClick: () => emit("open-transfer"),
  },
  focus: {
    id: "focus",
    label: "专注模式",
    icon: Maximize2,
    title: "沉浸专注写作模式 (Esc 退出)",
    onClick: () => ui.toggleFocusMode(),
  },
  search: {
    id: "search",
    label: "本书查找",
    icon: Search,
    title: "在本书内查找或批量替换",
    onClick: () => openBookSearch(),
  },
  format: {
    id: "format",
    label: "一键排版",
    icon: AlignLeft,
    title: "按当前缩进与段间空行设置规范排版当前文档（支持 Ctrl+Z 撤销）",
    disabled: !(isChapterDoc.value || props.canFormatDoc),
    onClick: () => emit("format-doc"),
  },
  theme: undefined,
  trash: undefined,
}));

const desktopToolMetas = computed<QuickToolMeta[]>(() =>
  Object.values(desktopToolRegistry.value)
    .filter((item): item is DesktopQuickToolItem => Boolean(item))
    .map(({ id, label, icon }) => ({ id, label, icon })),
);

const visibleDesktopTools = computed<DesktopQuickToolItem[]>(() => {
  const hidden = new Set(ui.hiddenQuickTools);
  const items: DesktopQuickToolItem[] = [];
  for (const id of ui.quickToolOrder) {
    if (hidden.has(id)) continue;
    const item = desktopToolRegistry.value[id];
    if (item) items.push(item);
  }
  return items;
});
</script>

<template>
  <div class="right-dock">
    <!-- Collapsible Content Drawer -->
    <aside v-if="ui.rightSidebarOpen" class="right-panel">
      <!-- Tab 1: General (Minimal 2x2 stats + Quick Tools grid / Privacy Subpanel) -->
      <div v-if="ui.bookRightTab === 'general'" class="panel-sub-wrap">
        <Transition
          :name="generalSubpage === 'privacy' ? 'pk-subslide' : 'pk-subslide-back'"
          mode="out-in"
        >
          <PrivacyModePanel
            v-if="generalSubpage === 'privacy'"
            key="privacy"
            compact
            @back="generalSubpage = 'root'"
          />

          <div v-else key="root" class="panel-scroll">
            <div class="block-head">
              <span>码字数据</span>
              <button
                class="tiny-link"
                title="前往大厅查看完整码字数据"
                @click="ws.goToLobby('stats')"
              >
                详情
              </button>
            </div>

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

            <div class="block-head tools-head">
              <span>常用功能</span>
              <button
                class="tiny-link"
                title="自定义常用功能的显示隐藏与排序"
                @click="showToolsConfig = true"
              >
                <SlidersHorizontal :size="12" />
                <span>自定义</span>
              </button>
            </div>

            <div v-if="visibleDesktopTools.length === 0" class="muted-note">
              已隐藏全部常用功能，点击右上角「自定义」重新开启。
            </div>
            <div v-else class="tools-grid">
              <button
                v-for="tool in visibleDesktopTools"
                :key="tool.id"
                class="tool-tile"
                :class="{ active: tool.active }"
                :disabled="tool.disabled"
                :title="tool.title"
                @click="tool.onClick()"
              >
                <component :is="tool.displayIcon ?? tool.icon" :size="16" />
                <span>{{ tool.displayLabel ?? tool.label }}</span>
              </button>
            </div>
          </div>
        </Transition>
      </div>

      <!-- Tab 2: Appearances (Current document mentioned settings) -->
      <div v-else-if="ui.bookRightTab === 'appearances'" class="panel-scroll">
        <div class="block-head">
          <span>{{ appearancesTitle }}</span>
          <span class="badge-num">{{ mentionedEntities.length }}</span>
        </div>

        <div v-if="!isWritableTextDoc" class="muted-note">
          当前未打开章节、大纲或笔记文档。
        </div>
        <div v-else-if="mentionedEntities.length === 0" class="muted-note">
          当前文档中暂未命中已开启高亮的设定词。可在左侧「设定」中添加角色与别名。
        </div>
        <div v-else class="mention-list">
          <button
            v-for="item in mentionedEntities"
            :key="item.card.id"
            class="mention-card"
            @click="ws.openEntityTab(item.card.id)"
          >
            <div class="m-top">
              <span class="m-name">{{ item.card.name }}</span>
              <span class="m-cnt">{{ item.count }} 次</span>
            </div>
            <div v-if="item.card.summaryFields[0]" class="m-sub">
              {{ item.card.summaryFields[0].label }}：{{ item.card.summaryFields[0].value }}
            </div>
          </button>
        </div>
      </div>

      <!-- Tab 3: Appearance (Inline Typography & Daytime Theme preference) -->
      <div v-else class="panel-scroll">
        <div class="block-head">
          <span>外观与排版</span>
          <button class="tiny-link" title="恢复默认排版" @click="ui.resetTypography()">
            <RotateCcw :size="12" />
            <span>重置</span>
          </button>
        </div>

        <div class="ctrl-group">
          <span class="ctrl-lbl">主题</span>
          <div class="seg-row">
            <button
              class="seg-btn"
              :class="{ active: ui.theme === 'light' }"
              @click="ui.setTheme('light')"
            >
              纯白
            </button>
            <button
              class="seg-btn"
              :class="{ active: ui.theme === 'paper' }"
              @click="ui.setTheme('paper')"
            >
              暖纸
            </button>
            <button
              class="seg-btn"
              :class="{ active: ui.theme === 'dark' }"
              @click="ui.setTheme('dark')"
            >
              暗黑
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
          <div class="ctrl-row-head">
            <span>字号</span>
            <strong>{{ ui.typography.fontSize }}px</strong>
          </div>
          <input v-model.number="ui.typography.fontSize" type="range" min="13" max="24" step="1" />
        </label>

        <label class="ctrl-group">
          <div class="ctrl-row-head">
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
          <div class="ctrl-row-head">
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

        <label class="ctrl-group">
          <div class="ctrl-row-head">
            <span>版心宽度</span>
            <strong>{{ ui.typography.maxWidth }}px</strong>
          </div>
          <input
            v-model.number="ui.typography.maxWidth"
            type="range"
            min="560"
            max="960"
            step="20"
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
    </aside>

    <!-- Far-Right Vertical Tab Rail -->
    <div class="right-rail" aria-label="右侧辅助栏切换">
      <button
        v-for="tab in railTabs"
        :key="tab.id"
        class="rail-btn"
        :class="{ active: ui.rightSidebarOpen && ui.bookRightTab === tab.id }"
        :title="tab.label"
        @click="ui.selectRightTab(tab.id)"
      >
        <component :is="tab.icon" :size="16" />
        <span>{{ tab.label }}</span>
      </button>
    </div>

    <QuickToolsConfigModal
      v-if="showToolsConfig"
      :tools="desktopToolMetas"
      @close="showToolsConfig = false"
    />
  </div>
</template>

<style scoped>
.right-dock {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-shrink: 0;
  background: var(--bg-sidebar);
  border-left: 1px solid var(--border-subtle);
}

.right-panel {
  width: var(--right-sidebar-width);
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--border-subtle);
  overflow: hidden;
}

.panel-sub-wrap {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.panel-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 14px 12px 18px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.block-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.tools-head {
  margin-top: 6px;
}

.tiny-link {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 11.5px;
  color: var(--text-muted);
}

.tiny-link:hover {
  color: var(--accent);
}

.badge-num {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
}

.stats-2x2 {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.mini-stat {
  padding: 12px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  text-align: center;
}

.ms-val {
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.ms-val span {
  font-size: 11px;
  font-weight: 400;
  color: var(--text-secondary);
  margin-left: 1px;
}

.ms-lbl {
  margin-top: 4px;
  font-size: 11px;
  color: var(--text-muted);
}

.tools-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 7px;
}

.tool-tile {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 10px 4px;
  border-radius: var(--radius-sm);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
  font-size: 11px;
  transition: background var(--transition-fast), color var(--transition-fast), border-color var(--transition-fast);
}

.tool-tile:hover:not(:disabled) {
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
  cursor: not-allowed;
}

.muted-note {
  font-size: 12px;
  color: var(--text-muted);
  line-height: 1.6;
  padding: 6px 2px;
}

.mention-list {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.mention-card {
  text-align: left;
  padding: 9px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
}

.mention-card:hover {
  border-color: var(--accent);
  background: var(--bg-hover);
}

.m-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.m-name {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.m-cnt {
  font-size: 11px;
  color: var(--accent);
}

.m-sub {
  margin-top: 3px;
  font-size: 11.5px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ctrl-group {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
}

.ctrl-lbl {
  font-size: 12px;
  color: var(--text-secondary);
}

.ctrl-row-head {
  display: flex;
  justify-content: space-between;
}

.ctrl-row-head strong {
  color: var(--text-primary);
  font-weight: 500;
}

.seg-row {
  display: flex;
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-card);
}

.seg-btn {
  flex: 1;
  padding: 5px 4px;
  border-radius: 4px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.seg-btn.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.check-row {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 12px;
  color: var(--text-secondary);
  cursor: pointer;
  padding-top: 4px;
}

.right-rail {
  width: var(--right-rail-width);
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 10px 4px;
  gap: 8px;
  background: var(--bg-chrome);
}

.rail-btn {
  width: 34px;
  padding: 8px 2px;
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
  font-size: 11px;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.rail-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.rail-btn.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 600;
}
</style>
