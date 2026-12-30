<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import {
  ArrowLeft,
  ExternalLink,
  FileText,
  FolderOpen,
  History,
  MoreHorizontal,
  NotebookPen,
  Pencil,
  ScrollText,
  Search,
  Trash2,
  Upload,
  Users,
} from "@lucide/vue";
import CatalogSidebar from "@/components/CatalogSidebar.vue";
import MoveToVolumeModal from "@/components/catalog/MoveToVolumeModal.vue";
import AppDialogPortal from "@/components/common/AppDialogPortal.vue";
import MobileDrawerChapterPreview from "@/components/mobile/MobileDrawerChapterPreview.vue";
import BookSearchSidebar from "@/components/workspace/BookSearchSidebar.vue";
import EntityAppearancesView from "@/components/workspace/EntityAppearancesView.vue";
import EntityListSidebar from "@/components/workspace/EntityListSidebar.vue";
import EntityTabEditor from "@/components/workspace/EntityTabEditor.vue";
import NoteListSidebar from "@/components/workspace/NoteListSidebar.vue";
import NoteTabEditor from "@/components/workspace/NoteTabEditor.vue";
import OutlineListSidebar from "@/components/workspace/OutlineListSidebar.vue";
import OutlineTabEditor from "@/components/workspace/OutlineTabEditor.vue";
import { useDrawerSwipeGesture } from "@/composables/useDrawerSwipeGesture";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore, type BookLeftTool } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { ChapterMeta, SnapshotModalRequest } from "@/types/models";
import { popDialog, pushDialog, restoreFocusSafely } from "@/utils/dialogStack";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "open-conflict", chapterId: string): void;
  (e: "open-snapshots", request: SnapshotModalRequest): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

const drawerChapterRef = ref<InstanceType<typeof MobileDrawerChapterPreview> | null>(null);
const drawerEntityEditorRef = ref<InstanceType<typeof EntityTabEditor> | null>(null);
const drawerOutlineEditorRef = ref<InstanceType<typeof OutlineTabEditor> | null>(null);
const drawerNoteEditorRef = ref<InstanceType<typeof NoteTabEditor> | null>(null);
const moveVolumeChapter = ref<ChapterMeta | null>(null);

// Stable instance keys preserve editor state across `"new" -> savedId` promotion
// while isolating distinct entity/note documents in the drawer.
const entityEditorInstanceKey = ref(0);
const noteEditorInstanceKey = ref(0);
let lastPromotedEntityId: string | null = null;
let lastPromotedNoteId: string | null = null;

watch(
  () => (ui.mobileLeftDetail?.kind === "entity" ? ui.mobileLeftDetail.id : null),
  (nextId, prevId) => {
    if (!nextId || !prevId || nextId === prevId) {
      if (nextId !== lastPromotedEntityId) {
        lastPromotedEntityId = null;
      }
      return;
    }
    if (prevId === "new" && nextId === lastPromotedEntityId) {
      lastPromotedEntityId = null;
      return;
    }
    lastPromotedEntityId = null;
    entityEditorInstanceKey.value += 1;
  },
);

watch(
  () => (ui.mobileLeftDetail?.kind === "note" ? ui.mobileLeftDetail.id : null),
  (nextId, prevId) => {
    if (!nextId || !prevId || nextId === prevId) {
      if (nextId !== lastPromotedNoteId) {
        lastPromotedNoteId = null;
      }
      return;
    }
    if (prevId === "new" && nextId === lastPromotedNoteId) {
      lastPromotedNoteId = null;
      return;
    }
    lastPromotedNoteId = null;
    noteEditorInstanceKey.value += 1;
  },
);

const mainActiveDocKey = computed<string | null>(() => {
  if (ui.mobileBookPage === "chapter" && ws.currentChapterId) {
    return `chapter:${ws.currentChapterId}`;
  }
  if (ui.mobileBookPage === "detail" && ui.mobileBookDetail) {
    const detail = ui.mobileBookDetail;
    if (detail.kind === "outline") return `outline:${detail.scopeKey}`;
    if (detail.kind === "note" && detail.id !== "new") return `note:${detail.id}`;
    if (detail.kind === "entity" && detail.id !== "new") return `entity:${detail.id}`;
  }
  return null;
});

const drawerDetailDocKey = computed<string | null>(() => {
  const detail = ui.mobileLeftDetail;
  if (!detail) return null;
  if (detail.kind === "chapter") return `chapter:${detail.chapterId}`;
  if (detail.kind === "outline") return `outline:${detail.scopeKey}`;
  if (detail.kind === "note" && detail.id !== "new") return `note:${detail.id}`;
  if (detail.kind === "entity" && detail.id !== "new") return `entity:${detail.id}`;
  return null;
});

const isDrawerSameAsMain = computed(
  () => Boolean(mainActiveDocKey.value && drawerDetailDocKey.value === mainActiveDocKey.value),
);

function pruneStaleDrawerDetail() {
  const detail = ui.mobileLeftDetail;
  if (!detail || !ws.currentBook) return;
  if (detail.kind === "chapter") {
    if (!ws.currentBook.chapters.some((c) => c.id === detail.chapterId)) {
      ui.mobileLeftDetail = null;
    }
    return;
  }
  if (detail.kind === "entity") {
    if (detail.id !== "new" && !ws.entityById.has(detail.id)) {
      ui.mobileLeftDetail = null;
    }
    return;
  }
  if (detail.kind === "entity-appearances") {
    if (!ws.entityById.has(detail.id)) {
      ui.mobileLeftDetail = null;
    }
    return;
  }
  if (detail.kind === "note") {
    if (detail.id !== "new" && !ws.bookNotes.some((n) => n.id === detail.id)) {
      ui.mobileLeftDetail = null;
    }
    return;
  }
  if ("book" in detail.scope) {
    const outlineId = detail.scope.book.outlineId;
    if (!(ws.currentBook.bookOutlines ?? []).some((o) => o.id === outlineId)) {
      ui.mobileLeftDetail = null;
    }
  } else if ("volume" in detail.scope) {
    const volumeId = detail.scope.volume.volumeId;
    if (!ws.currentBook.volumes.some((v) => v.id === volumeId)) {
      ui.mobileLeftDetail = null;
    }
  } else {
    const chapterId = detail.scope.chapter.chapterId;
    if (!ws.currentBook.chapters.some((c) => c.id === chapterId)) {
      ui.mobileLeftDetail = null;
    }
  }
}

async function flushCurrentDrawerDetail(): Promise<boolean> {
  const detail = ui.mobileLeftDetail;
  if (!detail || isDrawerSameAsMain.value) return true;
  if (detail.kind === "chapter" && drawerChapterRef.value?.flushSave) {
    return await drawerChapterRef.value.flushSave();
  }
  if (detail.kind === "outline" && drawerOutlineEditorRef.value) {
    return await drawerOutlineEditorRef.value.flushSave();
  }
  if (detail.kind === "note" && drawerNoteEditorRef.value) {
    return await drawerNoteEditorRef.value.flushSave();
  }
  if (detail.kind === "entity" && drawerEntityEditorRef.value) {
    return await drawerEntityEditorRef.value.flushSave();
  }
  return true;
}

function handleDrawerEntitySaved(id: string) {
  lastPromotedEntityId = id;
  ui.openMobileLeftDetail({ kind: "entity", id });
}

function handleDrawerNoteSaved(id: string) {
  lastPromotedNoteId = id;
  ui.openMobileLeftDetail({ kind: "note", id });
}

let drawerNavBusy = false;

async function runDrawerNavLocked(task: () => Promise<void>) {
  if (drawerNavBusy) return;
  drawerNavBusy = true;
  try {
    await task();
  } finally {
    drawerNavBusy = false;
  }
}

async function handleBackFromDrawerDetail() {
  await runDrawerNavLocked(async () => {
    const ok = await flushCurrentDrawerDetail();
    if (!ok) return;
    ui.backFromMobileLeftDetail();
  });
}

async function handleCloseDrawer(): Promise<boolean> {
  let closed = false;
  await runDrawerNavLocked(async () => {
    const ok = await flushCurrentDrawerDetail();
    if (!ok) return;
    ui.closeMobileLeftDrawer();
    closed = true;
  });
  return closed;
}

const leftTools: Array<{ id: BookLeftTool; label: string; icon: typeof FileText }> = [
  { id: "catalog", label: "章节", icon: FileText },
  { id: "entities", label: "设定", icon: Users },
  { id: "outlines", label: "大纲", icon: ScrollText },
  { id: "notes", label: "笔记", icon: NotebookPen },
  { id: "search", label: "查找", icon: Search },
];

const canShowDrawerDetailMoreMenu = computed(() => {
  const detail = ui.mobileLeftDetail;
  if (!detail) return false;
  if (detail.kind === "entity-appearances") return false;
  return true;
});

const mobileLeftDetailTitle = computed(() => {
  const detail = ui.mobileLeftDetail;
  if (!detail) return "";
  if (detail.kind === "chapter") {
    return ws.currentBook?.chapters.find((c) => c.id === detail.chapterId)?.title || "章节详情";
  }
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
    return detail.title;
  }
  if (detail.id === "new") return "新建笔记";
  return ws.bookNotes.find((n) => n.id === detail.id)?.title || "笔记详情";
});

async function openCurrentDetailInMainEditor() {
  await runDrawerNavLocked(async () => {
    const detail = ui.mobileLeftDetail;
    if (!detail) return;
    if (isDrawerSameAsMain.value) {
      ui.closeMobileLeftDrawer();
      return;
    }
    if (detail.kind === "chapter") {
      const ok = await drawerChapterRef.value?.flushSave();
      if (ok === false) return;
      await ws.openMobileChapter(detail.chapterId, null, true);
      return;
    }
    if (detail.kind === "outline") {
      const ok = await drawerOutlineEditorRef.value?.flushSave();
      if (ok === false) return;
      ui.pushMobilePage({ page: "detail", detail: { ...detail, title: mobileLeftDetailTitle.value } });
      return;
    }
    if (detail.kind === "note") {
      const ok = await drawerNoteEditorRef.value?.flushSave();
      if (ok === false) return;
      const updatedDetail = ui.mobileLeftDetail ?? detail;
      ui.pushMobilePage({ page: "detail", detail: updatedDetail });
      return;
    }
    if (detail.kind === "entity") {
      const ok = await drawerEntityEditorRef.value?.flushSave();
      if (ok === false) return;
      const updatedDetail = ui.mobileLeftDetail ?? detail;
      ui.pushMobilePage({ page: "detail", detail: updatedDetail });
    }
  });
}

async function handleDrawerChapterRename(ch: ChapterMeta) {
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

async function handleDrawerChapterDelete(ch: ChapterMeta) {
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将章节「${ch.title}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  try {
    const deletingCurrent = ws.currentChapterId === ch.id;
    await ws.deleteChapter(ch.id);
    ui.mobileLeftDetail = null;
    if (deletingCurrent && ui.mobileBookPage === "chapter") {
      await ws.exitMobileChapterToHub();
    }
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

function openDrawerDetailMoreMenu(event: MouseEvent) {
  const detail = ui.mobileLeftDetail;
  if (!detail) return;
  const leadingItems: ContextMenuEntry[] = isDrawerSameAsMain.value
    ? []
    : [
        {
          id: "drawer-open-in-main",
          label: "在主编辑页打开",
          icon: ExternalLink,
          action: () => openCurrentDetailInMainEditor(),
        },
      ];

  if (detail.kind === "chapter") {
    const ch = ws.currentBook?.chapters.find((c) => c.id === detail.chapterId);
    if (!ch) return;
    const el = event.currentTarget as HTMLElement | null;
    const items: ContextMenuEntry[] = [];
    if (leadingItems.length > 0) {
      items.push(...leadingItems, { type: "divider" });
    }
    if (!isDrawerSameAsMain.value) {
      items.push(
        {
          id: "drawer-ch-rename",
          label: "重命名章节",
          icon: Pencil,
          action: () => handleDrawerChapterRename(ch),
        },
        {
          id: "drawer-ch-move",
          label: "移至分卷",
          icon: FolderOpen,
          action: () => {
            moveVolumeChapter.value = ch;
          },
        },
      );
    }
    items.push(
      {
        id: "drawer-ch-snapshots",
        label: "历史快照",
        icon: History,
        action: async () => {
          const req = await drawerChapterRef.value?.getSnapshotRequest();
          if (req) emit("open-snapshots", req);
        },
      },
      {
        id: "drawer-ch-export",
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
    );
    if (!isDrawerSameAsMain.value) {
      items.push(
        { type: "divider" },
        {
          id: "drawer-ch-delete",
          label: "删除本章",
          icon: Trash2,
          danger: true,
          action: () => handleDrawerChapterDelete(ch),
        },
      );
    }
    ctxMenu.toggleNearElement(el, items, { align: "right", menuWidth: 180 });
    return;
  }

  if (detail.kind === "entity") {
    drawerEntityEditorRef.value?.openMoreMenu(event, {
      extraLeadingItems: leadingItems,
      onOpenSnapshots: (req) => emit("open-snapshots", req),
    });
  } else if (detail.kind === "outline") {
    drawerOutlineEditorRef.value?.openMoreMenu(event, {
      extraLeadingItems: leadingItems,
      onOpenSnapshots: (req) => emit("open-snapshots", req),
    });
  } else if (detail.kind === "note") {
    drawerNoteEditorRef.value?.openMoreMenu(event, {
      extraLeadingItems: leadingItems,
      onOpenSnapshots: (req) => emit("open-snapshots", req),
    });
  }
}

function handleDrawerOpenAppearanceChapter(chapterId: string) {
  ui.openMobileLeftDetail({ kind: "chapter", chapterId });
}

// Left drawer swipe left to close + dialogStack focus/Escape integration
const DRAWER_SWIPE_IGNORE_SELECTOR =
  "input, textarea, select, [contenteditable='true'], .cm-editor, [data-drag-item-id], [role='slider']";

const drawerMaskRef = ref<HTMLElement | null>(null);
const drawerPanelRef = ref<HTMLElement | null>(null);
let dialogId: number | null = null;
let previousFocus: HTMLElement | null = null;

function hasHorizontalScrollableAncestor(
  target: HTMLElement | null,
  boundary: HTMLElement | null,
): boolean {
  let el: HTMLElement | null = target;
  while (el && el !== boundary) {
    if (el.scrollWidth > el.clientWidth + 1 && el.scrollLeft > 0) {
      return true;
    }
    el = el.parentElement;
  }
  return false;
}

function shouldIgnoreDrawerSwipeStart(event: TouchEvent): boolean {
  if (ui.mobileLeftDetail) return true;
  const target = event.target instanceof HTMLElement ? event.target : null;
  if (!target) return false;
  if (target.closest(DRAWER_SWIPE_IGNORE_SELECTOR)) return true;
  return hasHorizontalScrollableAncestor(target, drawerPanelRef.value);
}

function isLeavingDrawer(): boolean {
  return Boolean(drawerMaskRef.value?.classList.contains("pk-drawer-left-leave-active"));
}

function handleBackdropCloseDrawer() {
  if (isLeavingDrawer()) return;
  void handleCloseDrawer();
}

const {
  isDragging: isDraggingDrawer,
  panelStyle: drawerPanelStyle,
  reset: resetDrawerSwipe,
  onTouchStart: onDrawerTouchStart,
  onTouchMove: onDrawerTouchMove,
  onTouchEnd: onDrawerTouchEnd,
  onTouchCancel: onDrawerTouchCancel,
} = useDrawerSwipeGesture({
  direction: "left",
  dismissDistancePx: 54,
  axisRatio: 1.5,
  shouldIgnoreStart: shouldIgnoreDrawerSwipeStart,
  onClose: () => {
    void handleCloseDrawer()
      .then((closed) => {
        if (!closed) resetDrawerSwipe();
      })
      .catch(() => {
        resetDrawerSwipe();
      });
  },
});

function releaseDrawerDialog() {
  const container = drawerMaskRef.value;
  const activeInside =
    container && document.activeElement instanceof HTMLElement
      ? container.contains(document.activeElement)
      : false;
  if (dialogId !== null) {
    popDialog(dialogId);
    dialogId = null;
  }
  if (activeInside) {
    restoreFocusSafely(previousFocus, { skipEditable: ui.isMobileViewport });
  }
  previousFocus = null;
}

watch(
  () => ui.mobileLeftDrawerOpen,
  (open) => {
    if (open) {
      pruneStaleDrawerDetail();
      resetDrawerSwipe();
      if (dialogId !== null) return;
      previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      dialogId = pushDialog({
        getContainer: () => drawerMaskRef.value,
        canClose: () => true,
        onClose: () => {
          if (ui.mobileLeftDetail) {
            void handleBackFromDrawerDetail();
          } else {
            void handleCloseDrawer();
          }
        },
      });
    } else {
      lastPromotedEntityId = null;
      lastPromotedNoteId = null;
      releaseDrawerDialog();
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  resetDrawerSwipe();
  releaseDrawerDialog();
});

async function handleMobileLeftToolClick(tool: BookLeftTool) {
  await runDrawerNavLocked(async () => {
    const ok = await flushCurrentDrawerDetail();
    if (!ok) return;
    ui.bookLeftTool = tool;
    ui.mobileLeftDetail = null;
  });
}

async function handleMobileConflictFromCatalog(chapterId: string) {
  const closed = await handleCloseDrawer();
  if (!closed) return;
  emit("open-conflict", chapterId);
}

defineExpose({
  handleBackFromDrawerDetail,
  handleCloseDrawer,
});
</script>

<template>
  <Transition name="pk-drawer-left" @after-leave="resetDrawerSwipe">
    <div
      v-if="ui.mobileLeftDrawerOpen"
      ref="drawerMaskRef"
      role="dialog"
      aria-modal="true"
      aria-label="导航抽屉"
      tabindex="-1"
      class="mobile-drawer-mask"
      v-backdrop-close="handleBackdropCloseDrawer"
    >
      <aside
        ref="drawerPanelRef"
        class="mobile-left-drawer"
        :class="{ dragging: isDraggingDrawer }"
        :style="drawerPanelStyle"
        @touchstart="onDrawerTouchStart"
        @touchmove="onDrawerTouchMove"
        @touchend="onDrawerTouchEnd"
        @touchcancel="onDrawerTouchCancel"
      >
        <div class="drawer-stack">
          <!-- Primary List Layer (Always mounted to eliminate blank flicker) -->
          <div class="drawer-pane">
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
              />
              <EntityListSidebar v-else-if="ui.bookLeftTool === 'entities'" />
              <OutlineListSidebar v-else-if="ui.bookLeftTool === 'outlines'" />
              <NoteListSidebar v-else-if="ui.bookLeftTool === 'notes'" />
              <BookSearchSidebar v-else />
            </div>
          </div>

          <!-- Secondary Detail Overlay (Right-in / Right-out, zero blank gap) -->
          <Transition name="pk-drawer-detail">
            <div v-if="ui.mobileLeftDetail" class="drawer-detail-overlay">
              <div class="drawer-detail-head">
                <button class="drawer-back-btn" @click="void handleBackFromDrawerDetail()">
                  <ArrowLeft :size="17" />
                  <span>
                    {{ ui.mobileLeftDetail.kind === "entity-appearances" ? "返回设定" : "返回列表" }}
                  </span>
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
                <MobileDrawerChapterPreview
                  v-if="ui.mobileLeftDetail.kind === 'chapter'"
                  ref="drawerChapterRef"
                  :chapter-id="ui.mobileLeftDetail.chapterId"
                  :readonly="isDrawerSameAsMain"
                />
                <EntityTabEditor
                  v-else-if="ui.mobileLeftDetail.kind === 'entity'"
                  :key="`drawer-ent-${entityEditorInstanceKey}`"
                  ref="drawerEntityEditorRef"
                  :entity-id="ui.mobileLeftDetail.id"
                  :readonly="isDrawerSameAsMain"
                  @saved="handleDrawerEntitySaved"
                  @deleted="ui.mobileLeftDetail = null"
                  @open-snapshots="(req) => emit('open-snapshots', req)"
                  @open-appearances="
                    (p) =>
                      ui.openMobileLeftDetail({
                        kind: 'entity-appearances',
                        id: p.id,
                        name: p.name,
                      })
                  "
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
                  :key="`drawer-out-${ui.mobileLeftDetail.scopeKey}`"
                  ref="drawerOutlineEditorRef"
                  :scope-key="ui.mobileLeftDetail.scopeKey"
                  :scope="ui.mobileLeftDetail.scope"
                  :title="ui.mobileLeftDetail.title"
                  :readonly="isDrawerSameAsMain"
                  @open-snapshots="(req) => emit('open-snapshots', req)"
                />
                <NoteTabEditor
                  v-else-if="ui.mobileLeftDetail.kind === 'note'"
                  :key="`drawer-note-${noteEditorInstanceKey}`"
                  ref="drawerNoteEditorRef"
                  :note-id="ui.mobileLeftDetail.id"
                  :readonly="isDrawerSameAsMain"
                  @saved="handleDrawerNoteSaved"
                  @deleted="ui.mobileLeftDetail = null"
                  @open-snapshots="(req) => emit('open-snapshots', req)"
                />
              </div>
            </div>
          </Transition>
        </div>
      </aside>
    </div>
  </Transition>

  <AppDialogPortal>
    <MoveToVolumeModal
      v-if="moveVolumeChapter"
      :chapter-title="moveVolumeChapter.title"
      :current-volume-id="moveVolumeChapter.volumeId"
      :volumes="ws.orderedVolumes"
      @close="moveVolumeChapter = null"
      @select="handleSelectTargetVolume"
    />
  </AppDialogPortal>
</template>

<style scoped>
.mobile-drawer-mask {
  position: fixed;
  inset: 0;
  z-index: var(--z-drawer);
  background: rgba(15, 23, 42, 0.42);
  display: flex;
}

.mobile-left-drawer {
  width: min(86vw, 350px);
  height: 100%;
  background: var(--bg-sidebar);
  border-right: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  padding-top: var(--pk-safe-top);
  padding-bottom: var(--pk-safe-bottom);
  padding-left: var(--pk-safe-left);
  touch-action: pan-y;
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.mobile-left-drawer.dragging {
  transition: none;
}

.mobile-drawer-mask.pk-drawer-left-leave-to .mobile-left-drawer {
  transform: translate3d(-100%, 0, 0) !important;
}

.drawer-stack {
  position: relative;
  flex: 1;
  min-height: 0;
  width: 100%;
  overflow: hidden;
}

.drawer-pane {
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  min-height: 0;
}

.drawer-detail-overlay {
  position: absolute;
  inset: 0;
  z-index: 4;
  display: flex;
  flex-direction: column;
  background: var(--bg-canvas);
  box-shadow: -8px 0 24px rgba(0, 0, 0, 0.12);
  min-height: 0;
}

.drawer-tool-tabs {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  padding: 6px;
  gap: 4px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-chrome);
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
}

.drawer-tool-tab.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 600;
}

.drawer-list-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.drawer-detail-head {
  height: 46px;
  padding: 0 8px 0 6px;
  display: flex;
  align-items: center;
  gap: 6px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-chrome);
  flex-shrink: 0;
}

.drawer-back-btn {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--accent);
  font-weight: 500;
  white-space: nowrap;
  flex-shrink: 0;
}

.drawer-detail-title {
  flex: 1;
  min-width: 0;
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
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

.drawer-detail-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
</style>
