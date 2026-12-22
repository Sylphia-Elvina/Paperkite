<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  ArrowLeft,
  BookOpen,
  ChevronDown,
  ChevronUp,
  FileText,
  MoreHorizontal,
  NotebookPen,
  Pin,
  PinOff,
  Redo2,
  RefreshCw,
  ScrollText,
  Search,
  Undo2,
  Users,
} from "@lucide/vue";
import CatalogSidebar from "@/components/CatalogSidebar.vue";
import NovelEditor from "@/components/NovelEditor.vue";
import MobileBottomSheet from "@/components/mobile/MobileBottomSheet.vue";
import MobileEntityPreviewSheet from "@/components/mobile/MobileEntityPreviewSheet.vue";
import MobilePunctuationBar from "@/components/mobile/MobilePunctuationBar.vue";
import BookSearchSidebar from "@/components/workspace/BookSearchSidebar.vue";
import EntityAppearancesView from "@/components/workspace/EntityAppearancesView.vue";
import EntityListSidebar from "@/components/workspace/EntityListSidebar.vue";
import EntityTabEditor from "@/components/workspace/EntityTabEditor.vue";
import NoteListSidebar from "@/components/workspace/NoteListSidebar.vue";
import NoteTabEditor from "@/components/workspace/NoteTabEditor.vue";
import OutlineListSidebar from "@/components/workspace/OutlineListSidebar.vue";
import OutlineTabEditor from "@/components/workspace/OutlineTabEditor.vue";
import type { EntityCursorPayload } from "@/editor/entityHighlight";
import type { PrivacyEditorConfig } from "@/editor/privacyMode";
import { useSyncStore } from "@/stores/sync";
import { useUiStore, type BookLeftTool } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard } from "@/types/models";

const emit = defineEmits<{
  (e: "open-snapshots"): void;
  (e: "open-transfer"): void;
  (e: "open-trash"): void;
  (e: "open-conflict", chapterId: string): void;
  (e: "trigger-sync"): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();

const chapterTitleDraft = ref("");
const novelEditorRef = ref<InstanceType<typeof NovelEditor> | null>(null);
const canUndo = ref(false);
const canRedo = ref(false);
const cursorEntityHit = ref<EntityCursorPayload | null>(null);
const privacyFocusTarget = ref<"body" | "title" | "plot">("body");

const bodyPrivacyConfig = computed<PrivacyEditorConfig>(() => ({
  active: ui.isPrivacyActive,
  fadeEnabled: ui.privacy.fadeEnabled,
  blurEnabled: ui.privacy.blurEnabled,
  focusScope: ui.privacy.focusScope,
  dimWhenUnfocused: false,
  forceDimAll: privacyFocusTarget.value !== "body",
}));

const plotPrivacyConfig = computed<PrivacyEditorConfig>(() => ({
  active: ui.isPrivacyActive,
  fadeEnabled: ui.privacy.fadeEnabled,
  blurEnabled: ui.privacy.blurEnabled,
  focusScope: ui.privacy.focusScope,
  dimWhenUnfocused: true,
  forceDimAll: false,
}));

function handleChapterTitleBlur() {
  if (privacyFocusTarget.value === "title") {
    privacyFocusTarget.value = "body";
  }
  void commitChapterTitle();
}

function handlePlotFocusOut(event: FocusEvent) {
  const host = event.currentTarget as HTMLElement | null;
  const next = event.relatedTarget as Node | null;
  if (!host || !next || !host.contains(next)) {
    if (privacyFocusTarget.value === "plot") {
      privacyFocusTarget.value = "body";
    }
  }
}

const cursorEntityCard = computed<EntityCard | null>(() => {
  if (!cursorEntityHit.value) return null;
  return ws.entityById.get(cursorEntityHit.value.entityId) ?? null;
});

const mobilePreviewCard = computed<EntityCard | null>(() => {
  if (!ui.mobileEntityPreview) return null;
  return ws.entityById.get(ui.mobileEntityPreview.entityId) ?? null;
});

const drawerEntityEditorRef = ref<InstanceType<typeof EntityTabEditor> | null>(null);
const drawerOutlineEditorRef = ref<InstanceType<typeof OutlineTabEditor> | null>(null);
const drawerNoteEditorRef = ref<InstanceType<typeof NoteTabEditor> | null>(null);

const canShowDrawerDetailMoreMenu = computed(() => {
  const detail = ui.mobileLeftDetail;
  if (!detail) return false;
  if (detail.kind === "outline") return true;
  if (detail.kind === "entity" || detail.kind === "note") {
    return detail.id !== "new";
  }
  return false;
});

function openDrawerDetailMoreMenu(event: MouseEvent) {
  const detail = ui.mobileLeftDetail;
  if (!detail) return;
  if (detail.kind === "entity") {
    drawerEntityEditorRef.value?.openMoreMenu(event);
  } else if (detail.kind === "outline") {
    drawerOutlineEditorRef.value?.openMoreMenu(event);
  } else if (detail.kind === "note") {
    drawerNoteEditorRef.value?.openMoreMenu(event);
  }
}

const mobileLeftDetailTitle = computed(() => {
  const detail = ui.mobileLeftDetail;
  if (!detail) return "";
  if (detail.kind === "entity") {
    if (detail.id === "new") return "新建设定";
    return ws.entityById.get(detail.id)?.name || "设定详情";
  }
  if (detail.kind === "entity-appearances") {
    return `出场章节 · ${detail.name}`;
  }
  if (detail.kind === "outline") return detail.title;
  if (detail.id === "new") return "新建笔记";
  return ws.bookNotes.find((n) => n.id === detail.id)?.title || "笔记详情";
});

async function handleDrawerOpenAppearanceChapter(chapterId: string) {
  await ws.selectChapter(chapterId);
  ui.closeMobileLeftDrawer();
}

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
    cursorEntityHit.value = null;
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
  await ws.renameChapter(ws.currentChapter.id, trimmed);
}

function openCurrentChapterOutlineInDrawer() {
  if (!ws.currentChapter) return;
  ui.openMobileLeftDetail({
    kind: "outline",
    scope: { chapter: { chapterId: ws.currentChapter.id } },
    scopeKey: `chap:${ws.currentChapter.id}`,
    title: `章纲 · ${ws.currentChapter.title}`,
  });
}

function handleHistoryChange(state: { canUndo: boolean; canRedo: boolean }) {
  canUndo.value = state.canUndo;
  canRedo.value = state.canRedo;
}

function handleMobileUndo() {
  novelEditorRef.value?.undo();
}

function handleMobileRedo() {
  novelEditorRef.value?.redo();
}

function handleInsertPunctuation(snippet: string, cursorOffsetFromEnd: number) {
  novelEditorRef.value?.insertSnippet(snippet, cursorOffsetFromEnd);
}

function handleFormatChapter() {
  if (!novelEditorRef.value) return;
  const changed = novelEditorRef.value.formatContent({
    firstLineIndent: ui.typography.firstLineIndent,
    paragraphBlankLine: ui.typography.paragraphBlankLine,
  });
  ws.showToast(changed ? "已完成一键排版（可点击撤销还原）" : "当前排版已规范，无需调整");
}

function handleCursorEntityHit(payload: EntityCursorPayload | null) {
  cursorEntityHit.value = payload;
  emit("entity-cursor-hit", payload);
}

// Android-only non-edge swipe right gesture to open left drawer
let stageTouchActive = false;
let stageStartX = 0;
let stageStartY = 0;
const EDGE_GUARD_PX = 36;

function onStageTouchStart(e: TouchEvent) {
  if (e.touches.length !== 1) return;
  if (ui.mobileLeftDrawerOpen || ui.mobileBottomSheetOpen || ui.mobileEntityPreview) return;
  const target = e.target as HTMLElement | null;
  if (target?.closest(".punct-bar-wrap")) return;
  const t = e.touches[0];
  if (t.clientX <= EDGE_GUARD_PX || t.clientX >= window.innerWidth - 20) {
    stageTouchActive = false;
    return;
  }
  stageTouchActive = true;
  stageStartX = t.clientX;
  stageStartY = t.clientY;
}

function onStageTouchMove(e: TouchEvent) {
  if (!stageTouchActive || e.touches.length !== 1) return;
  const t = e.touches[0];
  const dx = t.clientX - stageStartX;
  const dy = t.clientY - stageStartY;
  if (Math.abs(dy) > 18 && Math.abs(dy) > Math.abs(dx)) {
    stageTouchActive = false;
    return;
  }
  if (dx > 54 && dx > Math.abs(dy) * 1.55) {
    stageTouchActive = false;
    ui.openMobileLeftDrawer();
  }
}

function onStageTouchEnd() {
  stageTouchActive = false;
}

// Left drawer swipe left to close
let drawerTouchActive = false;
let drawerStartX = 0;
let drawerStartY = 0;

function onDrawerTouchStart(e: TouchEvent) {
  if (e.touches.length !== 1) return;
  const t = e.touches[0];
  drawerTouchActive = true;
  drawerStartX = t.clientX;
  drawerStartY = t.clientY;
}

function onDrawerTouchMove(e: TouchEvent) {
  if (!drawerTouchActive || e.touches.length !== 1) return;
  const t = e.touches[0];
  const dx = t.clientX - drawerStartX;
  const dy = t.clientY - drawerStartY;
  if (Math.abs(dy) > 20 && Math.abs(dy) > Math.abs(dx)) {
    drawerTouchActive = false;
    return;
  }
  if (dx < -54 && Math.abs(dx) > Math.abs(dy) * 1.5) {
    drawerTouchActive = false;
    ui.closeMobileLeftDrawer();
  }
}

function onDrawerTouchEnd() {
  drawerTouchActive = false;
}

function handleMobileLeftToolClick(tool: BookLeftTool) {
  ui.bookLeftTool = tool;
  ui.mobileLeftDetail = null;
}

function handleMobileConflictFromCatalog(chapterId: string) {
  ui.closeMobileLeftDrawer();
  emit("open-conflict", chapterId);
}
</script>

<template>
  <div class="mobile-chapter-editor">
    <!-- Minimal Mobile Top Bar: Back to Book Hub + Title/Words + Undo/Redo + Sync -->
    <header class="mobile-book-topbar">
      <button class="mb-icon-btn" title="返回书籍信息页" @click="ws.exitMobileChapterToHub()">
        <ArrowLeft :size="19" />
      </button>

      <div class="mb-title-col">
        <div
          class="mb-ch-title"
          :class="{ 'pk-privacy-surface-dim': ui.isPrivacyActive && Boolean(ws.currentChapter) }"
        >
          {{ ws.currentChapter?.title || ws.currentBook?.title || "未选择章节" }}
        </div>
        <div class="mb-ch-sub">
          <span v-if="ws.currentChapter">{{ ws.currentChapterWords.toLocaleString() }} 字</span>
          <span v-if="ws.currentChapter" class="mb-dot">·</span>
          <span>
            {{
              ws.saveState === "saving"
                ? "存盘中…"
                : ws.saveState === "dirty"
                  ? "编辑中"
                  : "已保存"
            }}
          </span>
        </div>
      </div>

      <div class="mb-right-actions">
        <button
          class="mb-icon-btn"
          :disabled="!canUndo"
          title="撤销"
          @pointerdown.prevent="handleMobileUndo"
        >
          <Undo2 :size="18" />
        </button>
        <button
          class="mb-icon-btn"
          :disabled="!canRedo"
          title="重做"
          @pointerdown.prevent="handleMobileRedo"
        >
          <Redo2 :size="18" />
        </button>
        <button
          class="mb-icon-btn mb-sync-btn"
          :class="`state-${sync.uiState}`"
          title="立即同步"
          @click="emit('trigger-sync')"
        >
          <RefreshCw :size="17" :class="{ spin: sync.uiState === 'syncing' }" />
          <span v-if="sync.uiState === 'conflict'" class="mb-sync-dot" />
        </button>
      </div>
    </header>

    <!-- Mobile Pure Chapter Stage -->
    <main
      class="mobile-stage"
      @touchstart="onStageTouchStart"
      @touchmove="onStageTouchMove"
      @touchend="onStageTouchEnd"
    >
      <div v-if="ws.currentChapter" class="chapter-scroll-stage">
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
                  title="在左抽屉打开章纲"
                  @click="openCurrentChapterOutlineInDrawer"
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
                  variant="compact"
                  placeholder="记录本章大纲要点……"
                  :pure-mode="ui.pureMode || ui.isPrivacyActive"
                  :privacy-config="plotPrivacyConfig"
                  :entity-matcher="ws.entityMatcher"
                  @update:model-value="ws.updateChapterOutlineDraft"
                  @entity-cursor-hit="handleCursorEntityHit"
                />
              </div>
            </Transition>
          </div>
        </div>

        <NovelEditor
          ref="novelEditorRef"
          :model-value="ws.chapterContent"
          variant="novel"
          :pure-mode="ui.pureMode || ui.isPrivacyActive"
          :privacy-config="bodyPrivacyConfig"
          :first-line-indent="ui.typography.firstLineIndent"
          :paragraph-blank-line="ui.typography.paragraphBlankLine"
          :entity-matcher="ws.entityMatcher"
          @focusin="privacyFocusTarget = 'body'"
          @update:model-value="ws.updateChapterDraft"
          @history-change="handleHistoryChange"
          @entity-cursor-hit="handleCursorEntityHit"
        />
      </div>

      <div v-else class="empty-stage">
        <p>返回书籍信息页选择章节，或立即新建章节开始写作。</p>
        <button class="primary-ghost-btn" @click="ws.exitMobileChapterToHub()">
          返回书籍页
        </button>
      </div>
    </main>

    <!-- Persistent Punctuation Bar + Floating Entity Capsule + Bottom Sheet Trigger -->
    <MobilePunctuationBar
      :cursor-entity-card="cursorEntityCard"
      :cursor-term="cursorEntityHit?.term"
      @insert="handleInsertPunctuation"
      @open-bottom-sheet="ui.openMobileBottomSheet()"
      @open-entity-preview="(id, term) => ui.openMobileEntityPreview({ entityId: id, term })"
    />

    <!-- Android Swipe-Right Left Drawer (with smooth slide animation) -->
    <Transition name="pk-drawer-left">
      <div
        v-if="ui.mobileLeftDrawerOpen"
        class="mobile-drawer-mask"
        v-backdrop-close="() => ui.closeMobileLeftDrawer()"
      >
        <aside
          class="mobile-left-drawer"
          @touchstart="onDrawerTouchStart"
          @touchmove="onDrawerTouchMove"
          @touchend="onDrawerTouchEnd"
        >
          <Transition name="pk-subslide" mode="out-in">
            <!-- Secondary Detail Page inside Left Drawer -->
            <div v-if="ui.mobileLeftDetail" key="detail" class="drawer-pane">
              <div class="drawer-detail-head">
                <button class="drawer-back-btn" @click="ui.backFromMobileLeftDetail()">
                  <ArrowLeft :size="17" />
                  <span>{{ ui.mobileLeftDetail.kind === "entity-appearances" ? "返回设定" : "返回列表" }}</span>
                </button>
                <span class="drawer-detail-title">{{ mobileLeftDetailTitle }}</span>
                <button
                  v-if="canShowDrawerDetailMoreMenu"
                  type="button"
                  class="drawer-more-btn"
                  title="更多操作"
                  @click.stop="openDrawerDetailMoreMenu"
                >
                  <MoreHorizontal :size="18" />
                </button>
              </div>
              <div class="drawer-detail-body">
                <EntityTabEditor
                  v-if="ui.mobileLeftDetail.kind === 'entity'"
                  ref="drawerEntityEditorRef"
                  :entity-id="ui.mobileLeftDetail.id"
                  @saved="(id) => ui.openMobileLeftDetail({ kind: 'entity', id })"
                  @deleted="ui.mobileLeftDetail = null"
                  @open-appearances="(p) => ui.openMobileLeftDetail({ kind: 'entity-appearances', id: p.id, name: p.name })"
                />
                <EntityAppearancesView
                  v-else-if="ui.mobileLeftDetail.kind === 'entity-appearances'"
                  :entity-id="ui.mobileLeftDetail.id"
                  :entity-name="ui.mobileLeftDetail.name"
                  :show-header="false"
                  @open-chapter="handleDrawerOpenAppearanceChapter"
                />
                <OutlineTabEditor
                  v-else-if="ui.mobileLeftDetail.kind === 'outline'"
                  ref="drawerOutlineEditorRef"
                  :scope-key="ui.mobileLeftDetail.scopeKey"
                  :scope="ui.mobileLeftDetail.scope"
                  :title="ui.mobileLeftDetail.title"
                />
                <NoteTabEditor
                  v-else-if="ui.mobileLeftDetail.kind === 'note'"
                  ref="drawerNoteEditorRef"
                  :note-id="ui.mobileLeftDetail.id"
                  @saved="(id) => ui.openMobileLeftDetail({ kind: 'note', id })"
                  @deleted="ui.mobileLeftDetail = null"
                />
              </div>
            </div>

            <!-- Primary List View inside Left Drawer -->
            <div v-else key="list" class="drawer-pane">
              <div class="drawer-tool-tabs" role="tablist">
                <button
                  v-for="tool in leftTools"
                  :key="tool.id"
                  class="drawer-tool-tab"
                  :class="{ active: ui.bookLeftTool === tool.id }"
                  role="tab"
                  @click="handleMobileLeftToolClick(tool.id)"
                >
                  <component :is="tool.icon" :size="16" />
                  <span>{{ tool.label }}</span>
                </button>
              </div>
              <div class="drawer-list-body">
                <CatalogSidebar
                  v-if="ui.bookLeftTool === 'catalog'"
                  @open-conflict="handleMobileConflictFromCatalog"
                  @chapter-selected="ui.closeMobileLeftDrawer()"
                />
                <EntityListSidebar v-else-if="ui.bookLeftTool === 'entities'" />
                <OutlineListSidebar v-else-if="ui.bookLeftTool === 'outlines'" />
                <NoteListSidebar v-else-if="ui.bookLeftTool === 'notes'" />
                <BookSearchSidebar v-else />
              </div>
            </div>
          </Transition>
        </aside>
      </div>
    </Transition>

    <!-- Bottom Half-Screen Drawer (with smooth rise animation) -->
    <Transition name="pk-sheet-up">
      <MobileBottomSheet
        v-if="ui.mobileBottomSheetOpen"
        @close="ui.closeMobileBottomSheet()"
        @open-snapshots="emit('open-snapshots')"
        @open-transfer="emit('open-transfer')"
        @open-trash="emit('open-trash')"
        @format-chapter="handleFormatChapter"
      />
    </Transition>

    <!-- Entity Preview Bottom Sheet (with smooth rise animation) -->
    <Transition name="pk-sheet-up">
      <MobileEntityPreviewSheet
        v-if="mobilePreviewCard"
        :card="mobilePreviewCard"
        :matched-term="ui.mobileEntityPreview?.term"
        @close="ui.closeMobileEntityPreview()"
        @edit="(id) => ui.openMobileLeftDetail({ kind: 'entity', id })"
      />
    </Transition>
  </div>
</template>

<style scoped>
.mobile-chapter-editor {
  position: relative;
  display: flex;
  flex-direction: column;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
  background: var(--bg-canvas);
  overflow: hidden;
}

.mobile-book-topbar {
  height: 48px;
  width: 100%;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 6px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  user-select: none;
}

.mb-icon-btn {
  position: relative;
  width: 38px;
  height: 38px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary);
  flex-shrink: 0;
  transition: background 140ms ease, transform 120ms ease;
}

.mb-icon-btn:active:not(:disabled) {
  background: var(--bg-hover);
  transform: scale(0.94);
}

.mb-icon-btn:disabled {
  opacity: 0.34;
}

.mb-title-col {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  justify-content: center;
}

.mb-ch-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  line-height: 1.25;
}

.mb-ch-sub {
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.2;
}

.mb-dot {
  opacity: 0.6;
}

.mb-right-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.mb-sync-btn.state-synced {
  color: var(--status-ok);
}

.mb-sync-btn.state-syncing {
  color: var(--accent);
}

.mb-sync-btn.state-conflict,
.mb-sync-btn.state-error {
  color: var(--status-danger);
}

.mb-sync-btn.state-backoff,
.mb-sync-btn.state-offline {
  color: var(--status-warn);
}

.mb-sync-dot {
  position: absolute;
  top: 7px;
  right: 7px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--status-danger);
}

.mobile-stage {
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.chapter-scroll-stage {
  position: relative;
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
}

.chapter-title-wrap {
  width: 100%;
  max-width: 100%;
  min-width: 0;
  padding: 12px 14px 4px;
  flex-shrink: 0;
}

.chapter-title-input {
  width: 100%;
  min-width: 0;
  text-align: center;
  border: none;
  background: transparent;
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
  padding: 4px 0;
}

.chapter-title-input:focus {
  outline: none;
}

.plot-card-slot {
  width: 100%;
  max-width: 100%;
  min-width: 0;
  padding: 4px 14px 0;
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
  width: 100%;
  min-width: 0;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  padding: 8px 12px 10px;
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
  min-width: 0;
  text-align: left;
}

.plot-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.plot-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.plot-icon-btn {
  width: 26px;
  height: 26px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.plot-icon-btn:active {
  background: var(--bg-hover);
  color: var(--text-primary);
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
}

/* Mobile Left Drawer */
.mobile-drawer-mask {
  position: fixed;
  inset: 0;
  z-index: 75;
  background: rgba(15, 23, 42, 0.42);
  display: flex;
}

.mobile-left-drawer {
  width: min(86vw, 380px);
  max-width: 100%;
  height: 100%;
  background: var(--bg-sidebar);
  border-right: 1px solid var(--border-subtle);
  box-shadow: 6px 0 28px rgba(0, 0, 0, 0.18);
  display: flex;
  flex-direction: column;
  padding-top: env(safe-area-inset-top);
  padding-bottom: env(safe-area-inset-bottom);
  overflow: hidden;
}

.drawer-pane {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.drawer-tool-tabs {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  padding: 6px 6px 4px;
  gap: 3px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.drawer-tool-tab {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  padding: 6px 2px;
  border-radius: var(--radius-sm);
  font-size: 11px;
  color: var(--text-secondary);
  transition: background 140ms ease, color 140ms ease;
}

.drawer-tool-tab.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 600;
}

.drawer-list-body,
.drawer-detail-body {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-canvas);
}

.drawer-detail-head {
  height: 46px;
  padding: 0 8px 0 10px;
  display: flex;
  align-items: center;
  gap: 8px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.drawer-more-btn {
  width: 34px;
  height: 34px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary);
  flex-shrink: 0;
}

.drawer-more-btn:active {
  background: var(--bg-hover);
}

.drawer-back-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
  color: var(--accent);
  flex-shrink: 0;
}

.drawer-back-btn:active {
  background: var(--bg-hover);
}

.drawer-detail-title {
  flex: 1;
  min-width: 0;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
