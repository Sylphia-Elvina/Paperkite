<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  BookOpen,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  FileText,
  NotebookPen,
  Pin,
  PinOff,
  ScrollText,
  Search,
  Users,
  X,
} from "@lucide/vue";
import CatalogSidebar from "@/components/CatalogSidebar.vue";
import NovelEditor from "@/components/NovelEditor.vue";
import BookSearchSidebar from "@/components/workspace/BookSearchSidebar.vue";
import EntityListSidebar from "@/components/workspace/EntityListSidebar.vue";
import EntityTabEditor from "@/components/workspace/EntityTabEditor.vue";
import NoteListSidebar from "@/components/workspace/NoteListSidebar.vue";
import NoteTabEditor from "@/components/workspace/NoteTabEditor.vue";
import OutlineListSidebar from "@/components/workspace/OutlineListSidebar.vue";
import OutlineTabEditor from "@/components/workspace/OutlineTabEditor.vue";
import RightAssistPanel from "@/components/workspace/RightAssistPanel.vue";
import { usePrivacyFocusArbitration } from "@/composables/usePrivacyFocusArbitration";
import type { EntityCursorPayload, EntityHoverPayload } from "@/editor/entityHighlight";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useUiStore, type BookLeftTool } from "@/stores/ui";
import { useWorkspaceStore, type EditorTab } from "@/stores/workspace";
import type { SnapshotModalRequest } from "@/types/models";
import { copyTextToClipboard } from "@/utils/clipboard";

const emit = defineEmits<{
  (e: "open-snapshots", request?: SnapshotModalRequest): void;
  (e: "open-conflict", chapterId: string): void;
  (e: "entity-hover", payload: EntityHoverPayload | null): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const ctxMenu = useContextMenuStore();

const chapterTitleDraft = ref("");
const chapterEditorRef = ref<InstanceType<typeof NovelEditor> | null>(null);
const entityEditorRef = ref<InstanceType<typeof EntityTabEditor> | null>(null);
const outlineEditorRef = ref<InstanceType<typeof OutlineTabEditor> | null>(null);
const noteEditorRef = ref<InstanceType<typeof NoteTabEditor> | null>(null);
const activeDocWordCount = ref(0);
const activeDocContent = ref("");
const docTabsRef = ref<HTMLElement | null>(null);
const canScrollTabsLeft = ref(false);
const canScrollTabsRight = ref(false);
let tabsResizeObserver: ResizeObserver | null = null;
const {
  privacyFocusTarget,
  bodyPrivacyConfig,
  plotPrivacyConfig,
  handleChapterTitleBlur,
  handlePlotFocusOut,
} = usePrivacyFocusArbitration(() => commitChapterTitle());

const leftTools: Array<{ id: BookLeftTool; label: string; icon: typeof FileText }> = [
  { id: "catalog", label: "章节", icon: FileText },
  { id: "entities", label: "设定", icon: Users },
  { id: "outlines", label: "大纲", icon: ScrollText },
  { id: "notes", label: "笔记", icon: NotebookPen },
  { id: "search", label: "查找", icon: Search },
];

watch(
  () => ws.currentChapter,
  (ch) => {
    chapterTitleDraft.value = ch?.title ?? "";
  },
  { immediate: true },
);

async function commitChapterTitle() {
  if (!ws.currentChapter) return;
  const trimmed = chapterTitleDraft.value.trim();
  if (!trimmed || trimmed === ws.currentChapter.title) {
    chapterTitleDraft.value = ws.currentChapter.title;
    return;
  }
  try {
    await ws.renameChapter(ws.currentChapter.id, trimmed);
  } catch (err) {
    ws.setError(err);
  }
}

async function handleActivateTab(tabKey: string) {
  try {
    await ws.activateTab(tabKey);
  } catch (err) {
    ws.setError(err);
  }
}

async function handleCloseTab(tabKey: string) {
  try {
    await ws.closeTab(tabKey);
  } catch (err) {
    ws.setError(err);
  }
}

async function handleCreateFirstChapter() {
  try {
    const volId = ws.orderedVolumes[0]?.id ?? null;
    await ws.createChapter(volId, ws.getNextChapterTitlePrefix(volId) || "新章节");
  } catch (err) {
    ws.setError(err);
  }
}

function tabIcon(kind: EditorTab["kind"]) {
  switch (kind) {
    case "chapter":
      return FileText;
    case "entity":
      return Users;
    case "outline":
      return ScrollText;
    case "note":
      return NotebookPen;
  }
}

function updateDocTabScrollState() {
  const el = docTabsRef.value;
  if (!el) {
    canScrollTabsLeft.value = false;
    canScrollTabsRight.value = false;
    return;
  }
  canScrollTabsLeft.value = el.scrollLeft > 2;
  canScrollTabsRight.value = el.scrollLeft + el.clientWidth < el.scrollWidth - 2;
}

function scrollDocTabsBy(delta: number) {
  docTabsRef.value?.scrollBy({ left: delta, behavior: "smooth" });
}

function handleDocTabsWheel(event: WheelEvent) {
  const el = docTabsRef.value;
  if (!el) return;
  if (el.scrollWidth <= el.clientWidth) return;
  const delta = Math.abs(event.deltaY) >= Math.abs(event.deltaX) ? event.deltaY : event.deltaX;
  if (delta !== 0) {
    event.preventDefault();
    el.scrollLeft += delta;
    updateDocTabScrollState();
  }
}

function handleTabMiddleDown(event: MouseEvent) {
  if (event.button === 1) {
    event.preventDefault();
  }
}

function handleTabAuxClick(event: MouseEvent, key: string) {
  if (event.button === 1) {
    event.preventDefault();
    event.stopPropagation();
    void handleCloseTab(key);
  }
}

function handleDocTabContextMenu(event: MouseEvent, key: string) {
  ctxMenu.open(event, [
    {
      id: "dt-close-current",
      label: "关闭当前标签",
      icon: X,
      action: () => handleCloseTab(key),
    },
    {
      id: "dt-close-others",
      label: "关闭其他标签",
      disabled: ws.currentBookTabs.length <= 1,
      action: async () => {
        try {
          await ws.closeOtherTabs(key);
        } catch (err) {
          ws.setError(err);
        }
      },
    },
    {
      id: "dt-close-all",
      label: "关闭所有标签",
      action: async () => {
        try {
          await ws.closeAllTabs();
        } catch (err) {
          ws.setError(err);
        }
      },
    },
  ]);
}

function handleAuxDocStateChange(state: { content: string; wordCount: number }) {
  activeDocContent.value = state.content;
  activeDocWordCount.value = state.wordCount;
}

watch(
  () => ws.activeTabKey,
  () => {
    activeDocContent.value = "";
    activeDocWordCount.value = 0;
  },
);

const canCopyActiveDoc = computed(
  () =>
    ws.activeTab?.kind === "chapter" ||
    ws.activeTab?.kind === "outline" ||
    ws.activeTab?.kind === "note",
);

const canFormatActiveDoc = computed(
  () =>
    ws.activeTab?.kind === "chapter" ||
    ws.activeTab?.kind === "outline" ||
    ws.activeTab?.kind === "note",
);

const canOpenActiveSnapshots = computed(() => {
  const tab = ws.activeTab;
  if (!tab) return false;
  if (tab.kind === "chapter" || tab.kind === "outline") return true;
  if (tab.kind === "note" || tab.kind === "entity") {
    return Boolean(tab.id && tab.id !== "new");
  }
  return false;
});

async function handleCopyActiveDoc() {
  const kind = ws.activeTab?.kind;
  const payload =
    kind === "outline"
      ? outlineEditorRef.value?.getCopyPayload()
      : kind === "note"
        ? noteEditorRef.value?.getCopyPayload()
        : null;
  if (!payload) {
    ws.showToast("请先打开章节、大纲或笔记再复制");
    return;
  }
  const fullText = payload.title ? `${payload.title}\n\n${payload.content}` : payload.content;
  const copied = await copyTextToClipboard(fullText);
  if (!copied) {
    ws.errorMessage = "写入剪贴板失败，请重试";
    return;
  }
  const kindLabel = kind === "outline" ? "大纲" : "笔记";
  ws.showToast(`已复制当前${kindLabel}（${payload.wordCount.toLocaleString()} 字）`);
}

function handleFormatActiveDoc() {
  const kind = ws.activeTab?.kind;
  let changed = false;
  if (kind === "chapter") {
    if (!chapterEditorRef.value) {
      ws.showToast("请先打开一个章节再排版");
      return;
    }
    changed = chapterEditorRef.value.formatContent(ui.typography.docFormatting.chapter);
  } else if (kind === "outline") {
    if (!outlineEditorRef.value) return;
    changed = outlineEditorRef.value.formatContent(ui.typography.docFormatting.outline);
  } else if (kind === "note") {
    if (!noteEditorRef.value) return;
    changed = noteEditorRef.value.formatContent(ui.typography.docFormatting.note);
  } else {
    ws.showToast("当前文档不支持一键排版");
    return;
  }
  ws.showToast(changed ? "已完成一键排版（可 Ctrl+Z 撤销）" : "当前排版已规范，无需调整");
}

async function handleOpenActiveSnapshots() {
  const kind = ws.activeTab?.kind;
  if (kind === "chapter") {
    emit("open-snapshots");
    return;
  }
  if (kind === "outline") {
    const req = await outlineEditorRef.value?.getSnapshotRequest();
    if (req) emit("open-snapshots", req);
    return;
  }
  if (kind === "note") {
    const req = await noteEditorRef.value?.getSnapshotRequest();
    if (req) emit("open-snapshots", req);
    return;
  }
  if (kind === "entity") {
    const req = await entityEditorRef.value?.getSnapshotRequest();
    if (req) emit("open-snapshots", req);
  }
}

function openCurrentChapterOutlineTab() {
  if (!ws.currentChapter) return;
  const scope = { chapter: { chapterId: ws.currentChapter.id } };
  const title = `章纲 · ${ws.currentChapter.title}`;
  void ws.openOutlineTab(scope, title).catch((err) => ws.setError(err));
}

watch(
  () => [ws.currentBookTabs.length, ws.activeTabKey] as const,
  async () => {
    await nextTick();
    const el = docTabsRef.value;
    if (el) {
      const activeEl = el.querySelector(".doc-tab.active") as HTMLElement | null;
      activeEl?.scrollIntoView({ behavior: "smooth", inline: "nearest", block: "nearest" });
    }
    updateDocTabScrollState();
  },
);

onMounted(() => {
  updateDocTabScrollState();
  if (docTabsRef.value && typeof ResizeObserver !== "undefined") {
    tabsResizeObserver = new ResizeObserver(() => updateDocTabScrollState());
    tabsResizeObserver.observe(docTabsRef.value);
  }
});

onBeforeUnmount(() => {
  tabsResizeObserver?.disconnect();
});
</script>

<template>
  <div class="desktop-book-workspace">
    <!-- 1. Far-Left Activity Rail -->
    <nav v-if="!ui.focusMode" class="left-rail" aria-label="书籍功能栏">
      <div class="rail-top">
        <button
          v-for="tool in leftTools"
          :key="tool.id"
          class="rail-btn"
          :class="{ active: ui.leftSidebarOpen && ui.bookLeftTool === tool.id }"
          :title="tool.label"
          @click="ui.selectLeftTool(tool.id)"
        >
          <component :is="tool.icon" :size="17" />
          <span>{{ tool.label }}</span>
        </button>
      </div>
    </nav>

    <!-- 2. Secondary Left Panel -->
    <aside v-if="!ui.focusMode && ui.leftSidebarOpen" class="secondary-sidebar">
      <CatalogSidebar
        v-if="ui.bookLeftTool === 'catalog'"
        @open-conflict="(chId) => emit('open-conflict', chId)"
      />
      <EntityListSidebar v-else-if="ui.bookLeftTool === 'entities'" />
      <OutlineListSidebar v-else-if="ui.bookLeftTool === 'outlines'" />
      <NoteListSidebar v-else-if="ui.bookLeftTool === 'notes'" />
      <BookSearchSidebar v-else />
    </aside>

    <!-- 3. Center Column: Multi-Document Tab Bar + Pure Writing Stage -->
    <section class="center-column">
      <div v-if="!ui.focusMode" class="doc-tabs-shell">
        <button
          v-if="canScrollTabsLeft"
          class="doc-tab-scroll-btn"
          title="向左滚动标签页"
          @click="scrollDocTabsBy(-200)"
        >
          <ChevronLeft :size="14" />
        </button>

        <div
          ref="docTabsRef"
          class="doc-tabs-bar"
          role="tablist"
          aria-label="已打开文档标签"
          @scroll="updateDocTabScrollState"
          @wheel="handleDocTabsWheel"
        >
          <div
            v-for="tab in ws.currentBookTabs"
            :key="tab.key"
            class="doc-tab"
            :class="{ active: ws.activeTabKey === tab.key }"
            role="tab"
            :aria-selected="ws.activeTabKey === tab.key"
            @click="handleActivateTab(tab.key)"
            @mousedown="handleTabMiddleDown"
            @auxclick="handleTabAuxClick($event, tab.key)"
            @contextmenu="handleDocTabContextMenu($event, tab.key)"
          >
            <component :is="tabIcon(tab.kind)" :size="13" class="tab-icon" />
            <span
              class="tab-title"
              :class="{ 'pk-privacy-surface-dim': ui.isPrivacyActive && tab.kind === 'chapter' }"
            >
              {{ tab.title }}
            </span>
            <span
              v-if="tab.kind === 'chapter' && ws.currentChapterId === tab.id && ws.saveState === 'dirty'"
              class="dirty-dot"
              title="有未保存更改"
            />
            <button class="tab-close" title="关闭标签" @click.stop="handleCloseTab(tab.key)">
              <X :size="12" />
            </button>
          </div>
        </div>

        <button
          v-if="canScrollTabsRight"
          class="doc-tab-scroll-btn"
          title="向右滚动标签页"
          @click="scrollDocTabsBy(200)"
        >
          <ChevronRight :size="14" />
        </button>
      </div>

      <main class="stage-body">
        <div
          v-if="ws.activeTab?.kind === 'chapter' && ws.currentChapter"
          class="chapter-scroll-stage"
        >
          <div class="chapter-title-wrap">
            <input
              v-model="chapterTitleDraft"
              class="chapter-title-input"
              :class="{ 'pk-privacy-editable-title': ui.isPrivacyActive }"
              type="text"
              placeholder="输入章节标题"
              @focus="privacyFocusTarget = 'title'"
              @blur="handleChapterTitleBlur"
              @keyup.enter="commitChapterTitle"
            />
          </div>

          <div
            v-if="!ui.plotCardHidden"
            class="plot-card-slot"
            :class="{ pinned: ui.plotCardPinned }"
          >
            <div
              class="plot-card"
              :class="{ collapsed: ui.plotCardCollapsed, pinned: ui.plotCardPinned }"
            >
              <div class="plot-card-head">
                <button
                  class="plot-toggle"
                  @click="ui.plotCardCollapsed = !ui.plotCardCollapsed"
                >
                  <span class="plot-title">章纲</span>
                </button>
                <div class="plot-actions">
                  <button
                    class="plot-icon-btn"
                    :class="{ active: ui.plotCardPinned }"
                    :title="ui.plotCardPinned ? '取消置顶' : '置顶章纲'"
                    @click="ui.plotCardPinned = !ui.plotCardPinned"
                  >
                    <Pin v-if="ui.plotCardPinned" :size="13" />
                    <PinOff v-else :size="13" />
                  </button>
                  <button
                    class="plot-icon-btn"
                    title="在独立标签页中打开章纲"
                    @click="openCurrentChapterOutlineTab"
                  >
                    <BookOpen :size="13" />
                  </button>
                  <button
                    class="plot-icon-btn"
                    :title="ui.plotCardCollapsed ? '展开章纲' : '折叠章纲'"
                    @click="ui.plotCardCollapsed = !ui.plotCardCollapsed"
                  >
                    <ChevronDown v-if="ui.plotCardCollapsed" :size="14" />
                    <ChevronUp v-else :size="14" />
                  </button>
                </div>
              </div>

              <Transition name="pk-collapse">
                <div
                  v-show="!ui.plotCardCollapsed"
                  class="plot-card-body"
                  @focusin="privacyFocusTarget = 'plot'"
                  @focusout="handlePlotFocusOut"
                >
                  <NovelEditor
                    :model-value="ws.chapterOutline"
                    :doc-key="`${ws.currentBook?.id ?? ''}:${ws.currentChapterId ?? ''}:plot`"
                    variant="compact"
                    placeholder="记录本章大纲要点……"
                    :pure-mode="ui.pureMode || ui.isPrivacyActive"
                    :privacy-config="plotPrivacyConfig"
                    :format-rule="ui.typography.docFormatting.outline"
                    :entity-matcher="ws.entityMatcher"
                    @update:model-value="ws.updateChapterOutlineDraft"
                    @entity-hover="(p) => emit('entity-hover', p)"
                    @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
                  />
                </div>
              </Transition>
            </div>
          </div>

          <NovelEditor
            ref="chapterEditorRef"
            :model-value="ws.chapterContent"
            :doc-key="`${ws.currentBook?.id ?? ''}:${ws.currentChapterId ?? ''}`"
            variant="novel"
            :pure-mode="ui.pureMode || ui.isPrivacyActive"
            :privacy-config="bodyPrivacyConfig"
            :format-rule="ui.typography.docFormatting.chapter"
            :entity-matcher="ws.entityMatcher"
            @focusin="privacyFocusTarget = 'body'"
            @update:model-value="ws.updateChapterDraft"
            @entity-hover="(p) => emit('entity-hover', p)"
            @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
          />
        </div>

        <EntityTabEditor
          v-else-if="ws.activeTab?.kind === 'entity'"
          :key="ws.activeTab.instanceKey"
          ref="entityEditorRef"
          :entity-id="ws.activeTab.id"
          @open-snapshots="(req) => emit('open-snapshots', req)"
        />

        <OutlineTabEditor
          v-else-if="ws.activeTab?.kind === 'outline'"
          :key="ws.activeTab.instanceKey"
          ref="outlineEditorRef"
          :scope-key="ws.activeTab.scopeKey"
          :scope="ws.activeTab.scope"
          :title="ws.activeTab.title"
          @entity-hover="(p) => emit('entity-hover', p)"
          @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
          @open-snapshots="(req) => emit('open-snapshots', req)"
          @state-change="handleAuxDocStateChange"
        />

        <NoteTabEditor
          v-else-if="ws.activeTab?.kind === 'note'"
          :key="ws.activeTab.instanceKey"
          ref="noteEditorRef"
          :note-id="ws.activeTab.id"
          @open-snapshots="(req) => emit('open-snapshots', req)"
          @state-change="handleAuxDocStateChange"
        />

        <div v-else class="empty-stage">
          <p>在左侧选择章节、设定、大纲或笔记打开标签页，或新建一章开始创作。</p>
          <button
            v-if="ws.currentBook"
            class="primary-ghost-btn"
            @click="handleCreateFirstChapter"
          >
            新建章节
          </button>
        </div>
      </main>
    </section>

    <!-- 4. Right Collapsible Panel -->
    <RightAssistPanel
      v-if="!ui.focusMode"
      :active-doc-kind="ws.activeTab?.kind ?? null"
      :active-doc-word-count="activeDocWordCount"
      :active-doc-content="activeDocContent"
      :can-copy-doc="canCopyActiveDoc"
      :can-format-doc="canFormatActiveDoc"
      :can-open-snapshots="canOpenActiveSnapshots"
      @open-snapshots="handleOpenActiveSnapshots"
      @format-doc="handleFormatActiveDoc"
      @copy-doc="handleCopyActiveDoc"
    />
  </div>
</template>

<style scoped>
.desktop-book-workspace {
  display: flex;
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  background: var(--bg-canvas);
}

.left-rail {
  width: var(--activity-rail-width);
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  align-items: center;
  padding: 8px 4px;
  background: var(--bg-chrome);
  border-right: 1px solid var(--border-subtle);
}

.rail-top {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}

.rail-btn {
  width: 38px;
  padding: 7px 2px;
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
  font-size: 10.5px;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .rail-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.rail-btn.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 600;
}

.secondary-sidebar {
  width: var(--left-sidebar-width);
  flex-shrink: 0;
  height: 100%;
  min-height: 0;
  background: var(--bg-sidebar);
  border-right: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
}

.center-column {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-canvas);
}

.doc-tabs-shell {
  height: var(--doctabs-height);
  flex-shrink: 0;
  display: flex;
  align-items: flex-end;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  min-width: 0;
}

.doc-tab-scroll-btn {
  width: 24px;
  height: 30px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
  margin-bottom: 2px;
}

@media (hover: hover) and (pointer: fine) {
  .doc-tab-scroll-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.doc-tabs-bar {
  flex: 1;
  min-width: 0;
  height: 100%;
  display: flex;
  align-items: flex-end;
  gap: 2px;
  padding: 4px 8px 0;
  overflow-x: auto;
  scrollbar-width: none;
}

.doc-tabs-bar::-webkit-scrollbar {
  display: none;
}

.doc-tab {
  height: 30px;
  max-width: 196px;
  min-width: 88px;
  padding: 0 8px 0 10px;
  border-radius: 7px 7px 0 0;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
  background: transparent;
  cursor: pointer;
  user-select: none;
  flex-shrink: 0;
  border: 1px solid transparent;
  border-bottom: none;
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .doc-tab:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.doc-tab.active {
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-weight: 500;
  border-color: var(--border-subtle);
  position: relative;
  top: 1px;
  padding-bottom: 1px;
}

.tab-icon {
  flex-shrink: 0;
  opacity: 0.72;
}

.tab-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dirty-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  flex-shrink: 0;
}

.tab-close {
  width: 18px;
  height: 18px;
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
  opacity: 0.65;
}

@media (hover: hover) and (pointer: fine) {
  .tab-close:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
    opacity: 1;
  }
}

.stage-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.chapter-scroll-stage {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
}

.chapter-title-wrap {
  width: 100%;
  max-width: min(100%, calc(var(--editor-max-width) + 48px));
  margin: 0 auto;
  padding: 20px 24px 6px;
  flex-shrink: 0;
}

.chapter-title-input {
  width: 100%;
  text-align: center;
  border: none;
  background: transparent;
  font-size: 21px;
  font-weight: 700;
  color: var(--text-primary);
  padding: 4px 0;
}

.chapter-title-input:focus {
  outline: none;
}

.plot-card-slot {
  width: 100%;
  max-width: min(100%, calc(var(--editor-max-width) + 48px));
  margin: 0 auto;
  padding: 6px 24px 0;
  flex-shrink: 0;
}

.plot-card-slot.pinned {
  position: sticky;
  top: 0;
  z-index: 15;
  padding-top: 8px;
  padding-bottom: 6px;
  background: linear-gradient(180deg, var(--bg-canvas) 84%, transparent 100%);
}

.plot-card {
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  padding: 8px 14px 10px;
  transition: padding var(--transition-fast), box-shadow var(--transition-fast);
}

.plot-card.pinned {
  box-shadow: var(--shadow-card);
}

.plot-card.collapsed {
  padding-bottom: 8px;
}

.plot-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.plot-toggle {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  text-align: left;
}

.plot-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.plot-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.plot-icon-btn {
  width: 24px;
  height: 24px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

@media (hover: hover) and (pointer: fine) {
  .plot-icon-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.plot-icon-btn.active {
  background: var(--accent-soft);
  color: var(--accent);
}

.plot-card-body {
  margin-top: 6px;
  border-top: 1px solid var(--border-subtle);
  padding-top: 4px;
}

.empty-stage {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  color: var(--text-muted);
  padding: 24px;
  text-align: center;
}

.primary-ghost-btn {
  padding: 8px 18px;
  border-radius: var(--radius-sm);
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 13px;
  font-weight: 500;
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .primary-ghost-btn:hover {
    background: var(--accent);
    color: #fff;
  }
}
</style>
