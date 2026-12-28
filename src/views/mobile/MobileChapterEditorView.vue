<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  ArrowLeft,
  BookOpen,
  ChevronDown,
  ChevronUp,
  FolderOpen,
  History,
  MoreHorizontal,
  Pencil,
  Pin,
  PinOff,
  Redo2,
  RefreshCw,
  Trash2,
  Undo2,
  Upload,
} from "@lucide/vue";
import MoveToVolumeModal from "@/components/catalog/MoveToVolumeModal.vue";
import NovelEditor from "@/components/NovelEditor.vue";
import MobileBottomSheet from "@/components/mobile/MobileBottomSheet.vue";
import MobileEntityPreviewSheet from "@/components/mobile/MobileEntityPreviewSheet.vue";
import MobileLeftDrawer from "@/components/mobile/MobileLeftDrawer.vue";
import MobilePunctuationBar from "@/components/mobile/MobilePunctuationBar.vue";
import { useMobileEdgeSwipe } from "@/composables/useMobileEdgeSwipe";
import { usePrivacyFocusArbitration } from "@/composables/usePrivacyFocusArbitration";
import type { EntityCursorPayload } from "@/editor/entityHighlight";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { ChapterMeta, EntityCard, SnapshotModalRequest } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "open-snapshots", request?: SnapshotModalRequest): void;
  (e: "open-trash"): void;
  (e: "open-conflict", chapterId: string): void;
  (e: "trigger-sync"): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

const { onStageTouchStart, onStageTouchMove, onStageTouchEnd } = useMobileEdgeSwipe();

const chapterTitleDraft = ref("");
const novelEditorRef = ref<InstanceType<typeof NovelEditor> | null>(null);
const leftDrawerRef = ref<InstanceType<typeof MobileLeftDrawer> | null>(null);
const canUndo = ref(false);
const canRedo = ref(false);
const cursorEntityHit = ref<EntityCursorPayload | null>(null);
const moveVolumeChapter = ref<ChapterMeta | null>(null);
const {
  privacyFocusTarget,
  bodyPrivacyConfig,
  plotPrivacyConfig,
  handleChapterTitleBlur,
  handlePlotFocusOut,
} = usePrivacyFocusArbitration(() => commitChapterTitle());

const cursorEntityCard = computed<EntityCard | null>(() => {
  if (!cursorEntityHit.value) return null;
  return ws.entityById.get(cursorEntityHit.value.entityId) ?? null;
});

const mobilePreviewCard = computed<EntityCard | null>(() => {
  if (!ui.mobileEntityPreview) return null;
  return ws.entityById.get(ui.mobileEntityPreview.entityId) ?? null;
});

async function handleRenameCurrentChapter() {
  const ch = ws.currentChapter;
  if (!ch) return;
  const nextTitle = await dialog.prompt({
    title: "重命名章节",
    message: "请输入新的章节标题：",
    defaultValue: ch.title,
    placeholder: "章节标题",
    confirmText: "确认修改",
    maxLength: 100,
  });
  if (nextTitle === null) return;
  const trimmed = nextTitle.trim();
  if (!trimmed || trimmed === ch.title) return;
  try {
    await ws.renameChapter(ch.id, trimmed);
    ws.showToast("已更新章节标题");
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleDeleteCurrentChapter() {
  const ch = ws.currentChapter;
  if (!ch) return;
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将章节「${ch.title}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  try {
    await ws.deleteChapter(ch.id);
    await ws.exitMobileChapterToHub();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleSelectTargetVolume(targetVolumeId: string | null) {
  const ch = moveVolumeChapter.value;
  moveVolumeChapter.value = null;
  if (!ch) return;
  try {
    await ws.moveChapterToVolume(ch.id, targetVolumeId);
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

function openChapterMoreMenu(event: MouseEvent) {
  const ch = ws.currentChapter;
  if (!ch) return;
  const el = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(
    el,
    [
      {
        id: "ch-rename",
        label: "重命名章节",
        icon: Pencil,
        action: () => handleRenameCurrentChapter(),
      },
      {
        id: "ch-move-volume",
        label: "移至分卷",
        icon: FolderOpen,
        action: () => {
          moveVolumeChapter.value = ch;
        },
      },
      {
        id: "ch-snapshots",
        label: "历史快照",
        icon: History,
        action: () => emit("open-snapshots"),
      },
      {
        id: "ch-export",
        label: "导出章节",
        icon: Upload,
        action: () => {
          if (!ws.currentBook) return;
          launcher.openTransfer({
            mode: "export-chapters",
            bookId: ws.currentBook.id,
            bookTitle: ws.currentBook.title,
            scope: { chapter: { chapterId: ch.id } },
            scopeLabel: `章节：${ch.title}`,
          });
        },
      },
      { type: "divider" },
      {
        id: "ch-delete",
        label: "删除本章",
        icon: Trash2,
        danger: true,
        action: () => handleDeleteCurrentChapter(),
      },
    ],
    { align: "right", menuWidth: 172 },
  );
}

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
  try {
    await ws.renameChapter(ws.currentChapter.id, trimmed);
  } catch (err) {
    ws.setError(err);
  }
}

async function handleExitChapterToHub() {
  try {
    await ws.exitMobileChapterToHub();
  } catch (err) {
    ws.setError(err);
  }
}

async function openCurrentChapterOutlineInDrawer() {
  if (!ws.currentChapter) return;
  const ok = await ws.flushPendingSaves();
  if (!ok || !ws.currentChapter) return;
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
  const changed = novelEditorRef.value.formatContent(ui.typography.docFormatting.chapter);
  ws.showToast(changed ? "已完成一键排版（可点击撤销还原）" : "当前排版已规范，无需调整");
}

function handleCursorEntityHit(payload: EntityCursorPayload | null) {
  cursorEntityHit.value = payload;
  emit("entity-cursor-hit", payload);
}

defineExpose({
  handleBackFromDrawerDetail: () => leftDrawerRef.value?.handleBackFromDrawerDetail(),
  handleCloseDrawer: () => leftDrawerRef.value?.handleCloseDrawer(),
});
</script>

<template>
  <div class="mobile-chapter-editor">
    <!-- Minimal Mobile Top Bar: Back to Book Hub + Title/Words + Undo/Redo + Sync -->
    <header class="mobile-book-topbar">
      <button class="mb-icon-btn" title="返回书籍信息页" @click="handleExitChapterToHub">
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
          :title="sync.uiState === 'pending_pull' ? '有云端更新待确认' : '立即同步'"
          @click="emit('trigger-sync')"
        >
          <RefreshCw :size="17" :class="{ spin: sync.uiState === 'syncing' }" />
          <span
            v-if="sync.uiState === 'conflict' || sync.uiState === 'pending_pull'"
            class="mb-sync-dot"
            :class="{ pending: sync.uiState === 'pending_pull' }"
          />
        </button>
        <button
          v-if="ws.currentChapter"
          type="button"
          class="mb-icon-btn"
          title="更多操作"
          @click.stop="openChapterMoreMenu"
        >
          <MoreHorizontal :size="18" />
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
                  :doc-key="`${ws.currentBook?.id ?? ''}:${ws.currentChapterId ?? ''}:plot`"
                  variant="compact"
                  placeholder="记录本章大纲要点……"
                  :pure-mode="ui.pureMode || ui.isPrivacyActive"
                  :privacy-config="plotPrivacyConfig"
                  :format-rule="ui.typography.docFormatting.outline"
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
          :doc-key="`${ws.currentBook?.id ?? ''}:${ws.currentChapterId ?? ''}`"
          variant="novel"
          :pure-mode="ui.pureMode || ui.isPrivacyActive"
          :privacy-config="bodyPrivacyConfig"
          :format-rule="ui.typography.docFormatting.chapter"
          :entity-matcher="ws.entityMatcher"
          @focusin="privacyFocusTarget = 'body'"
          @update:model-value="ws.updateChapterDraft"
          @history-change="handleHistoryChange"
          @entity-cursor-hit="handleCursorEntityHit"
        />
      </div>

      <div v-else class="empty-stage">
        <p>返回书籍信息页选择章节，或立即新建章节开始写作。</p>
        <button class="primary-ghost-btn" @click="handleExitChapterToHub">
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

    <!-- Android Swipe-Right Left Drawer -->
    <MobileLeftDrawer
      ref="leftDrawerRef"
      @open-conflict="(chId) => emit('open-conflict', chId)"
      @open-snapshots="(req) => emit('open-snapshots', req)"
    />

    <!-- Bottom Half-Screen Drawer (with smooth rise animation) -->
    <Transition name="pk-sheet-up">
      <MobileBottomSheet
        v-if="ui.mobileBottomSheetOpen"
        doc-kind="chapter"
        @close="ui.closeMobileBottomSheet()"
        @open-snapshots="emit('open-snapshots')"
        @open-trash="emit('open-trash')"
        @format-doc="handleFormatChapter"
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

    <MoveToVolumeModal
      v-if="moveVolumeChapter"
      :chapter-title="moveVolumeChapter.title"
      :current-volume-id="moveVolumeChapter.volumeId"
      :volumes="ws.orderedVolumes"
      @close="moveVolumeChapter = null"
      @select="handleSelectTargetVolume"
    />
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
  width: 34px;
  height: 36px;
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

.mb-sync-btn.state-pending_pull {
  color: var(--accent);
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

.mb-sync-dot.pending {
  background: var(--accent);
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
