<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ArrowLeft, MoreHorizontal, Redo2, RefreshCw, Undo2 } from "@lucide/vue";
import MobileBottomSheet from "@/components/mobile/MobileBottomSheet.vue";
import MobileEntityPreviewSheet from "@/components/mobile/MobileEntityPreviewSheet.vue";
import MobileLeftDrawer from "@/components/mobile/MobileLeftDrawer.vue";
import MobilePunctuationBar from "@/components/mobile/MobilePunctuationBar.vue";
import BookSearchSidebar from "@/components/workspace/BookSearchSidebar.vue";
import EntityAppearancesView from "@/components/workspace/EntityAppearancesView.vue";
import EntityTabEditor from "@/components/workspace/EntityTabEditor.vue";
import NoteTabEditor from "@/components/workspace/NoteTabEditor.vue";
import OutlineTabEditor from "@/components/workspace/OutlineTabEditor.vue";
import { useMobileEdgeSwipe } from "@/composables/useMobileEdgeSwipe";
import type { EntityCursorPayload } from "@/editor/entityHighlight";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard, SnapshotModalRequest } from "@/types/models";
import { copyTextToClipboard } from "@/utils/clipboard";
import { getSyncStatusTooltip } from "@/utils/syncStatusTooltip";
import MobileBookHubView from "@/views/mobile/MobileBookHubView.vue";
import MobileChapterEditorView from "@/views/mobile/MobileChapterEditorView.vue";

const emit = defineEmits<{
  (e: "open-snapshots", request?: SnapshotModalRequest): void;
  (e: "open-conflict", chapterId: string): void;
  (e: "trigger-sync"): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();

const syncTooltip = computed(() =>
  getSyncStatusTooltip({
    uiState: sync.uiState,
    lastError: sync.lastError,
    isConfigured: sync.isConfigured,
    pendingPullCount: sync.pendingPullCount,
    conflictCount: sync.conflictCount,
  }),
);

const { onStageTouchStart, onStageTouchMove, onStageTouchEnd } = useMobileEdgeSwipe();

const hubRef = ref<InstanceType<typeof MobileBookHubView> | null>(null);
const entityEditorRef = ref<InstanceType<typeof EntityTabEditor> | null>(null);
const outlineEditorRef = ref<InstanceType<typeof OutlineTabEditor> | null>(null);
const noteEditorRef = ref<InstanceType<typeof NoteTabEditor> | null>(null);
const chapterViewRef = ref<InstanceType<typeof MobileChapterEditorView> | null>(null);
const detailLeftDrawerRef = ref<InstanceType<typeof MobileLeftDrawer> | null>(null);

const detailDocTitle = ref("");
const detailDocContent = ref("");
const detailDocWordCount = ref(0);
const detailDocSaveState = ref<"saved" | "dirty" | "saving">("saved");
const detailCanUndo = ref(false);
const detailCanRedo = ref(false);
const detailCursorEntityHit = ref<EntityCursorPayload | null>(null);

const isWritableDetail = computed(
  () =>
    ui.mobileBookPage === "detail" &&
    (ui.mobileBookDetail?.kind === "outline" || ui.mobileBookDetail?.kind === "note"),
);

const hasDrawerDetail = computed(
  () =>
    ui.mobileBookPage === "detail" &&
    (ui.mobileBookDetail?.kind === "outline" ||
      ui.mobileBookDetail?.kind === "note" ||
      ui.mobileBookDetail?.kind === "entity"),
);

const detailDocKind = computed<"outline" | "note">(() =>
  ui.mobileBookDetail?.kind === "note" ? "note" : "outline",
);

const detailCursorEntityCard = computed<EntityCard | null>(() => {
  if (ui.mobileBookDetail?.kind !== "outline" || !detailCursorEntityHit.value) return null;
  return ws.entityById.get(detailCursorEntityHit.value.entityId) ?? null;
});

const mobilePreviewCard = computed<EntityCard | null>(() => {
  if (!ui.mobileEntityPreview) return null;
  return ws.entityById.get(ui.mobileEntityPreview.entityId) ?? null;
});

watch(
  () => [ui.mobileBookPage, ui.mobileBookDetail, ui.mobilePageRevision] as const,
  () => {
    detailDocContent.value = "";
    detailDocWordCount.value = 0;
    detailDocSaveState.value = "saved";
    detailCanUndo.value = false;
    detailCanRedo.value = false;
    detailCursorEntityHit.value = null;
  },
);

const canShowDetailMoreMenu = computed(() => {
  const detail = ui.mobileBookDetail;
  if (!detail) return false;
  if (detail.kind === "outline") return true;
  if (detail.kind === "entity" || detail.kind === "note") {
    return detail.id !== "new";
  }
  return false;
});

function openDetailMoreMenu(event: MouseEvent) {
  const detail = ui.mobileBookDetail;
  if (!detail) return;
  if (detail.kind === "entity") {
    entityEditorRef.value?.openMoreMenu(event, {
      onOpenSnapshots: (req) => emit("open-snapshots", req),
    });
  } else if (detail.kind === "outline") {
    outlineEditorRef.value?.openMoreMenu(event, {
      onOpenSnapshots: (req) => emit("open-snapshots", req),
    });
  } else if (detail.kind === "note") {
    noteEditorRef.value?.openMoreMenu(event, {
      onOpenSnapshots: (req) => emit("open-snapshots", req),
    });
  }
}

const pageTransitionName = computed(() => {
  if (ui.mobileBookPageDirection === "forward") return "pk-page-forward";
  if (ui.mobileBookPageDirection === "back") return "pk-page-back";
  return "";
});

const activePageKey = computed(() => {
  if (ui.mobileBookPage === "hub") return "hub";
  return `${ui.mobileBookPage}-${ui.mobilePageRevision}`;
});

const detailTitle = computed(() => {
  const detail = ui.mobileBookDetail;
  if (!detail) return "";
  if (detail.kind === "entity") {
    if (detail.id === "new") return "新建设定";
    return ws.entityById.get(detail.id)?.name || "设定详情";
  }
  if (detail.kind === "entity-appearances") {
    return `出场章节 · ${detail.name}`;
  }
  if (detail.kind === "outline") {
    if ("book" in detail.scope) {
      const outlineId = detail.scope.book.outlineId;
      const found = ws.orderedBookOutlines.find((o) => o.id === outlineId);
      if (found) return found.title;
    }
    return detailDocTitle.value || detail.title;
  }
  if (detail.kind === "chapter") {
    return ws.currentBook?.chapters.find((c) => c.id === detail.chapterId)?.title || "章节详情";
  }
  if (detail.id === "new") return detailDocTitle.value || "新建笔记";
  return ws.bookNotes.find((n) => n.id === detail.id)?.title || detailDocTitle.value || "笔记详情";
});

function handleDetailStateChange(state: {
  title: string;
  content: string;
  wordCount: number;
  saveState: "saved" | "dirty" | "saving";
  canUndo: boolean;
  canRedo: boolean;
}) {
  detailDocTitle.value = state.title;
  detailDocContent.value = state.content;
  detailDocWordCount.value = state.wordCount;
  detailDocSaveState.value = state.saveState;
  detailCanUndo.value = state.canUndo;
  detailCanRedo.value = state.canRedo;
}

function handleDetailSaved(kind: "entity" | "note", id: string) {
  ui.updateCurrentMobileDetail({ kind, id });
}

function handleDetailDeleted() {
  void ws.popMobileWorkspacePage().catch((err) => ws.setError(err));
}

function handleOpenEntityAppearances(payload: { id: string; name: string }) {
  ui.openMobileDetailPage({ kind: "entity-appearances", id: payload.id, name: payload.name }, true);
}

async function handleOpenChapterFromAppearances(chapterId: string) {
  try {
    await ws.openMobileChapter(chapterId, null, true);
  } catch (err) {
    ws.setError(err);
  }
}

let mobileBackBusy = false;

async function handlePopMobilePage() {
  if (mobileBackBusy) return;
  mobileBackBusy = true;
  try {
    await ws.popMobileWorkspacePage();
  } catch (err) {
    ws.setError(err);
  } finally {
    mobileBackBusy = false;
  }
}

function handleDetailUndo() {
  if (ui.mobileBookDetail?.kind === "outline") {
    outlineEditorRef.value?.undo();
  } else if (ui.mobileBookDetail?.kind === "note") {
    noteEditorRef.value?.undo();
  }
}

function handleDetailRedo() {
  if (ui.mobileBookDetail?.kind === "outline") {
    outlineEditorRef.value?.redo();
  } else if (ui.mobileBookDetail?.kind === "note") {
    noteEditorRef.value?.redo();
  }
}

function handleDetailInsertPunctuation(snippet: string, cursorOffsetFromEnd: number) {
  if (ui.mobileBookDetail?.kind === "outline") {
    outlineEditorRef.value?.insertSnippet(snippet, cursorOffsetFromEnd);
  } else if (ui.mobileBookDetail?.kind === "note") {
    noteEditorRef.value?.insertSnippet(snippet, cursorOffsetFromEnd);
  }
}

function handleDetailFormat() {
  let changed = false;
  if (ui.mobileBookDetail?.kind === "outline") {
    changed = outlineEditorRef.value?.formatContent(ui.typography.docFormatting.outline) ?? false;
  } else if (ui.mobileBookDetail?.kind === "note") {
    changed = noteEditorRef.value?.formatContent(ui.typography.docFormatting.note) ?? false;
  }
  ws.showToast(changed ? "已完成一键排版（可点击撤销还原）" : "当前排版已规范，无需调整");
}

async function handleDetailCopy() {
  const kind = ui.mobileBookDetail?.kind;
  const payload =
    kind === "outline"
      ? outlineEditorRef.value?.getCopyPayload()
      : kind === "note"
        ? noteEditorRef.value?.getCopyPayload()
        : null;
  if (!payload) return;
  const fullText = payload.title ? `${payload.title}\n\n${payload.content}` : payload.content;
  const copied = await copyTextToClipboard(fullText);
  if (!copied) {
    ws.errorMessage = "写入剪贴板失败，请重试";
    return;
  }
  const kindLabel = kind === "outline" ? "大纲" : "笔记";
  ws.showToast(`已复制当前${kindLabel}（${payload.wordCount.toLocaleString()} 字）`);
}

async function handleDetailOpenSnapshots() {
  const kind = ui.mobileBookDetail?.kind;
  if (kind === "outline") {
    const req = await outlineEditorRef.value?.getSnapshotRequest();
    if (req) emit("open-snapshots", req);
  } else if (kind === "note") {
    const req = await noteEditorRef.value?.getSnapshotRequest();
    if (req) emit("open-snapshots", req);
  } else if (kind === "entity") {
    const req = await entityEditorRef.value?.getSnapshotRequest();
    if (req) emit("open-snapshots", req);
  }
}

function handleDetailCursorEntityHit(payload: EntityCursorPayload | null) {
  detailCursorEntityHit.value = payload;
  emit("entity-cursor-hit", payload);
}

function handleBackPress(): boolean {
  if (ui.mobileBookPage === "chapter" || ui.mobileBookPage === "detail") {
    if (ui.mobileEntityPreview) {
      ui.closeMobileEntityPreview();
      return true;
    }
    if (ui.mobileBottomSheetOpen) {
      if (ui.mobileBottomSheetSubpage !== "root") {
        ui.mobileBottomSheetSubpage = "root";
        return true;
      }
      ui.closeMobileBottomSheet();
      return true;
    }
    if (ui.mobileLeftDrawerOpen && ui.mobileLeftDetail) {
      if (ui.mobileBookPage === "chapter" && chapterViewRef.value) {
        void chapterViewRef.value.handleBackFromDrawerDetail();
      } else if (detailLeftDrawerRef.value) {
        void detailLeftDrawerRef.value.handleBackFromDrawerDetail();
      } else {
        ui.backFromMobileLeftDetail();
      }
      return true;
    }
    if (ui.mobileLeftDrawerOpen) {
      if (ui.mobileBookPage === "chapter" && chapterViewRef.value) {
        void chapterViewRef.value.handleCloseDrawer();
      } else if (detailLeftDrawerRef.value) {
        void detailLeftDrawerRef.value.handleCloseDrawer();
      } else {
        ui.closeMobileLeftDrawer();
      }
      return true;
    }
    void handlePopMobilePage();
    return true;
  }

  if (ui.mobileBookPage === "search") {
    void handlePopMobilePage();
    return true;
  }

  if (hubRef.value?.handleCloseInternalOverlay()) {
    return true;
  }

  if (mobileBackBusy) {
    return true;
  }
  mobileBackBusy = true;
  void ws
    .goToLobby()
    .catch((err) => ws.setError(err))
    .finally(() => {
      mobileBackBusy = false;
    });
  return true;
}

defineExpose({
  handleBackPress,
});
</script>

<template>
  <div class="mobile-book-workspace">
    <Transition :name="pageTransitionName">
      <!-- Level 2: Standalone Book Info & Navigation Hub -->
      <MobileBookHubView
        v-if="ui.mobileBookPage === 'hub'"
        ref="hubRef"
        key="hub"
        @open-conflict="(chId) => emit('open-conflict', chId)"
        @trigger-sync="emit('trigger-sync')"
      />

      <!-- Level 3A: Full-Screen Chapter Writing Stage -->
      <MobileChapterEditorView
        v-else-if="ui.mobileBookPage === 'chapter'"
        ref="chapterViewRef"
        :key="activePageKey"
        @open-snapshots="(req) => emit('open-snapshots', req)"
        @open-conflict="(chId) => emit('open-conflict', chId)"
        @trigger-sync="emit('trigger-sync')"
        @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
      />

      <!-- Level 3B: Full-Screen Entity / Appearances / Outline / Note Editor -->
      <div
        v-else-if="ui.mobileBookPage === 'detail' && ui.mobileBookDetail"
        :key="activePageKey"
        class="mobile-subpage"
      >
        <header class="subpage-topbar" :class="{ writing: isWritableDetail }">
          <button class="sub-back-btn" title="返回" @click="handlePopMobilePage">
            <ArrowLeft :size="20" />
          </button>

          <div v-if="isWritableDetail" class="sub-title-col">
            <div class="sub-doc-title">{{ detailTitle }}</div>
            <div class="sub-doc-sub">
              <span>{{ detailDocWordCount.toLocaleString() }} 字</span>
              <span class="sub-dot">·</span>
              <span>
                {{
                  detailDocSaveState === "saving"
                    ? "存盘中…"
                    : detailDocSaveState === "dirty"
                      ? "编辑中"
                      : "已保存"
                }}
              </span>
            </div>
          </div>
          <span v-else class="sub-title">{{ detailTitle }}</span>

          <div class="sub-right-actions">
            <template v-if="isWritableDetail">
              <button
                class="sub-icon-btn"
                :disabled="!detailCanUndo"
                title="撤销"
                @pointerdown.prevent="handleDetailUndo"
              >
                <Undo2 :size="18" />
              </button>
              <button
                class="sub-icon-btn"
                :disabled="!detailCanRedo"
                title="重做"
                @pointerdown.prevent="handleDetailRedo"
              >
                <Redo2 :size="18" />
              </button>
              <button
                class="sub-icon-btn sub-sync-btn"
                :class="`state-${sync.uiState}`"
                :title="syncTooltip"
                @click="emit('trigger-sync')"
              >
                <RefreshCw :size="17" :class="{ spin: sync.uiState === 'syncing' }" />
                <span
                  v-if="sync.uiState === 'conflict' || sync.uiState === 'pending_pull'"
                  class="sub-sync-dot"
                  :class="{ pending: sync.uiState === 'pending_pull' }"
                />
              </button>
            </template>

            <button
              v-if="canShowDetailMoreMenu"
              type="button"
              class="sub-icon-btn"
              title="更多操作"
              @click.stop="openDetailMoreMenu"
            >
              <MoreHorizontal :size="19" />
            </button>
          </div>
        </header>

        <div
          class="subpage-body"
          @touchstart="hasDrawerDetail ? onStageTouchStart($event) : undefined"
          @touchmove="hasDrawerDetail ? onStageTouchMove($event) : undefined"
          @touchend="hasDrawerDetail ? onStageTouchEnd() : undefined"
        >
          <EntityTabEditor
            v-if="ui.mobileBookDetail.kind === 'entity'"
            ref="entityEditorRef"
            :entity-id="ui.mobileBookDetail.id"
            @saved="(id) => handleDetailSaved('entity', id)"
            @deleted="handleDetailDeleted"
            @open-appearances="handleOpenEntityAppearances"
            @open-snapshots="(req) => emit('open-snapshots', req)"
          />
          <EntityAppearancesView
            v-else-if="ui.mobileBookDetail.kind === 'entity-appearances'"
            :entity-id="ui.mobileBookDetail.id"
            :entity-name="ui.mobileBookDetail.name"
            :show-header="false"
            @open-chapter="handleOpenChapterFromAppearances"
          />
          <OutlineTabEditor
            v-else-if="ui.mobileBookDetail.kind === 'outline'"
            ref="outlineEditorRef"
            :scope-key="ui.mobileBookDetail.scopeKey"
            :scope="ui.mobileBookDetail.scope"
            :title="ui.mobileBookDetail.title"
            @open-snapshots="(req) => emit('open-snapshots', req)"
            @entity-cursor-hit="handleDetailCursorEntityHit"
            @state-change="handleDetailStateChange"
          />
          <NoteTabEditor
            v-else-if="ui.mobileBookDetail.kind === 'note'"
            ref="noteEditorRef"
            :note-id="ui.mobileBookDetail.id"
            @saved="(id) => handleDetailSaved('note', id)"
            @deleted="handleDetailDeleted"
            @open-snapshots="(req) => emit('open-snapshots', req)"
            @state-change="handleDetailStateChange"
          />
        </div>

        <!-- Left Drawer across Entity / Outline / Note Main Detail Pages -->
        <MobileLeftDrawer
          v-if="hasDrawerDetail"
          ref="detailLeftDrawerRef"
          @open-conflict="(chId) => emit('open-conflict', chId)"
          @open-snapshots="(req) => emit('open-snapshots', req)"
        />

        <!-- Outline & Note Punctuation Bar + Bottom Sheets (Aligned with Chapter Editor) -->
        <template v-if="isWritableDetail">
          <MobilePunctuationBar
            :cursor-entity-card="detailCursorEntityCard"
            :cursor-term="detailCursorEntityHit?.term"
            @insert="handleDetailInsertPunctuation"
            @open-bottom-sheet="ui.openMobileBottomSheet()"
            @open-entity-preview="(id, term) => ui.openMobileEntityPreview({ entityId: id, term })"
          />

          <Transition name="pk-sheet-up">
            <MobileBottomSheet
              v-if="ui.mobileBottomSheetOpen"
              :doc-kind="detailDocKind"
              :doc-word-count="detailDocWordCount"
              :doc-content="detailDocContent"
              :can-open-snapshots="true"
              :can-format-doc="true"
              :can-copy-doc="true"
              @close="ui.closeMobileBottomSheet()"
              @open-snapshots="handleDetailOpenSnapshots"
              @format-doc="handleDetailFormat"
              @copy-doc="handleDetailCopy"
            />
          </Transition>

          <Transition name="pk-sheet-up">
            <MobileEntityPreviewSheet
              v-if="mobilePreviewCard"
              :card="mobilePreviewCard"
              :matched-term="ui.mobileEntityPreview?.term"
              @close="ui.closeMobileEntityPreview()"
              @edit="(id) => ui.openMobileLeftDetail({ kind: 'entity', id })"
            />
          </Transition>
        </template>
      </div>

      <!-- Level 3C: Full-Screen Book Search & Replace Page -->
      <div v-else :key="activePageKey" class="mobile-subpage">
        <header class="subpage-topbar">
          <button class="sub-back-btn" title="返回" @click="handlePopMobilePage">
            <ArrowLeft :size="20" />
          </button>
          <span class="sub-title">书内查找</span>
        </header>
        <div class="subpage-body">
          <BookSearchSidebar />
        </div>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.mobile-book-workspace {
  position: relative;
  display: flex;
  flex-direction: column;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  background: var(--bg-canvas);
}

.mobile-subpage {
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

.subpage-topbar {
  height: 48px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 8px 0 6px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  user-select: none;
}

.sub-back-btn,
.sub-icon-btn {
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

.sub-back-btn:active,
.sub-icon-btn:active:not(:disabled) {
  background: var(--bg-hover);
  transform: scale(0.94);
}

.sub-icon-btn:disabled {
  opacity: 0.34;
}

.sub-title {
  flex: 1;
  min-width: 0;
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sub-title-col {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  justify-content: center;
}

.sub-doc-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  line-height: 1.25;
}

.sub-doc-sub {
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.2;
}

.sub-dot {
  opacity: 0.6;
}

.sub-right-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.sub-sync-btn.state-synced {
  color: var(--status-ok);
}

.sub-sync-btn.state-syncing {
  color: var(--accent);
}

.sub-sync-btn.state-conflict,
.sub-sync-btn.state-error {
  color: var(--status-danger);
}

.sub-sync-btn.state-backoff,
.sub-sync-btn.state-offline {
  color: var(--status-warn);
}

.sub-sync-btn.state-pending_pull {
  color: var(--accent);
}

.sub-sync-dot {
  position: absolute;
  top: 7px;
  right: 7px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--status-danger);
}

.sub-sync-dot.pending {
  background: var(--accent);
}

.spin {
  animation: sub-spin 0.9s linear infinite;
}

@keyframes sub-spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}

.subpage-body {
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
</style>
