<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  AlertTriangle,
  AlignLeft,
  ArrowUpDown,
  Check,
  CheckSquare,
  ChevronDown,
  ChevronRight,
  Download,
  FilePlus,
  FileText,
  FolderInput,
  FolderOpen,
  FolderPlus,
  GripVertical,
  Hash,
  History,
  ListChecks,
  ListOrdered,
  MinusSquare,
  MoreHorizontal,
  MoreVertical,
  Pencil,
  Sparkles,
  Square,
  Trash2,
  Upload,
} from "@lucide/vue";
import AppDialogPortal from "@/components/common/AppDialogPortal.vue";
import CatalogNumberingPopover from "@/components/catalog/CatalogNumberingPopover.vue";
import CatalogRenumberModal from "@/components/catalog/CatalogRenumberModal.vue";
import MoveToVolumeModal from "@/components/catalog/MoveToVolumeModal.vue";
import BatchMoveVolumeModal from "@/components/workspace/BatchMoveVolumeModal.vue";
import CreateItemModal, {
  type CreateModalKind,
  type CreateModalPayload,
} from "@/components/workspace/CreateItemModal.vue";
import ListBatchActionBar, {
  type BatchActionItem,
} from "@/components/workspace/ListBatchActionBar.vue";
import { useBatchFormatting } from "@/composables/useBatchFormatting";
import { useCatalogDrag } from "@/composables/useCatalogDrag";
import { useListSelection } from "@/composables/useListSelection";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { ChapterMeta, VolumeMeta } from "@/types/models";
import type { BookNumberingOverride, RenumberChangeItem } from "@/utils/numbering";

const props = withDefaults(
  defineProps<{
    embedded?: boolean;
  }>(),
  {
    embedded: false,
  },
);

const emit = defineEmits<{
  (e: "openConflict", chapterId: string): void;
  (e: "chapterSelected"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();
const operationLock = useOperationLockStore();

const listRef = ref<HTMLElement | null>(null);
const renameInputRef = ref<HTMLInputElement | null>(null);

// Standalone modal creation state
const createModalState = ref<{ kind: CreateModalKind; defaultVolumeId?: string | null } | null>(null);

const renamingTarget = ref<{ kind: "volume" | "chapter"; id: string } | null>(null);
const renameValue = ref("");
let submittingRename = false;

// Popover, menu, sort & batch selection states
const menuTargetKey = ref<string | null>(null);
const showNumberingPopover = ref(false);
const renumberPreviewItems = ref<RenumberChangeItem[] | null>(null);
const applyingRenumber = ref(false);
const sortMode = ref(false);
const showBatchMoveModal = ref(false);

watch(
  () => ctxMenu.menu,
  (m) => {
    if (!m) menuTargetKey.value = null;
  },
);

const selection = useListSelection({
  longPressEnabled: () =>
    ui.isMobileViewport &&
    !sortMode.value &&
    !renamingTarget.value &&
    !createModalState.value,
});

const isBookOverrideActive = computed(() => ws.currentBookNumberingOverride.enabled);

const allChapterIds = computed(() => (ws.currentBook?.chapters ?? []).map((c) => c.id));

watch(allChapterIds, (ids) => {
  selection.pruneToValid(ids);
});

const {
  dragSession,
  startPointerTrack,
  isDropState,
  consumeSuppressedClick,
  cleanupDrag,
} = useCatalogDrag({
  listRef,
  isDisabled: () =>
    Boolean(renamingTarget.value) ||
    Boolean(createModalState.value) ||
    selection.active.value,
  disableTouchBodyDrag: () => true,
  onDragActivated: () => {
    ctxMenu.close();
    showNumberingPopover.value = false;
  },
  getCurrentBook: () => ws.currentBook,
  getOrderedVolumes: () => ws.orderedVolumes,
  getRootChapters: () => ws.rootChapters,
  getChaptersInVolume: (vid) => ws.chaptersInVolume(vid),
  applyReorder: (volumes, chapters) => ws.applyCatalogReorder(volumes, chapters),
});

function volumeWordCount(volumeId: string): number {
  return ws.chaptersInVolume(volumeId).reduce((sum, ch) => {
    if (ch.id === ws.currentChapterId) return sum + ws.currentChapterWords;
    return sum + ch.wordCount;
  }, 0);
}

function chapterDisplayWords(ch: ChapterMeta): number {
  return ch.id === ws.currentChapterId ? ws.currentChapterWords : ch.wordCount;
}

function volumeChapterIds(volumeId: string): string[] {
  return ws.chaptersInVolume(volumeId).map((c) => c.id);
}

function enterSelectionMode() {
  ctxMenu.close();
  showNumberingPopover.value = false;
  sortMode.value = false;
  selection.enter();
}

function enterSortMode() {
  ctxMenu.close();
  showNumberingPopover.value = false;
  selection.exit();
  sortMode.value = true;
}

function exitSortMode() {
  sortMode.value = false;
}

function exitActiveMode(): boolean {
  if (showBatchMoveModal.value) {
    showBatchMoveModal.value = false;
    return true;
  }
  if (showNumberingPopover.value) {
    showNumberingPopover.value = false;
    return true;
  }
  if (selection.active.value) {
    selection.exit();
    return true;
  }
  if (sortMode.value) {
    sortMode.value = false;
    return true;
  }
  return false;
}

function openImportChapters() {
  if (!ws.currentBook) return;
  ctxMenu.close();
  launcher.openTransfer({
    mode: "import-chapters",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
  });
}

function openExportAllChapters() {
  if (!ws.currentBook) return;
  ctxMenu.close();
  launcher.openTransfer({
    mode: "export-chapters",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    scope: "bookChapters",
    scopeLabel: "全部章节",
  });
}

const { formatBookChapters } = useBatchFormatting();

function handleBatchFormatChapters() {
  ctxMenu.close();
  void formatBookChapters();
}

function toggleNumberingPopover() {
  ctxMenu.close();
  showNumberingPopover.value = !showNumberingPopover.value;
}

function buildCatalogMoreItems(): ContextMenuEntry[] {
  return [
    {
      id: "cat-batch-format",
      label: "一键排版",
      icon: AlignLeft,
      disabled: allChapterIds.value.length === 0,
      action: () => handleBatchFormatChapters(),
    },
    { type: "divider" },
    {
      id: "cat-import-chapters",
      label: "导入章节",
      icon: Download,
      action: () => openImportChapters(),
    },
    {
      id: "cat-export-chapters",
      label: "导出章节",
      icon: Upload,
      disabled: allChapterIds.value.length === 0,
      action: () => openExportAllChapters(),
    },
    { type: "divider" },
    {
      id: "cat-batch-select",
      label: "批量选择",
      icon: ListChecks,
      disabled: allChapterIds.value.length === 0,
      action: () => enterSelectionMode(),
    },
    {
      id: "cat-sort-mode",
      label: "调整顺序",
      icon: ArrowUpDown,
      disabled: allChapterIds.value.length === 0 && ws.orderedVolumes.length <= 1,
      action: () => enterSortMode(),
    },
    { type: "divider" },
    {
      id: "cat-sort-ordinal",
      label: "按序号归位",
      icon: ListOrdered,
      action: () => handleSortByOrdinal(),
    },
    {
      id: "cat-renumber",
      label: "一键重编号",
      icon: Sparkles,
      action: () => handleOpenRenumberPreview(),
    },
    {
      id: "cat-numbering",
      label: isBookOverrideActive.value ? "自动编号设置（已独立）" : "自动编号设置",
      icon: Hash,
      action: () => toggleNumberingPopover(),
    },
  ];
}

function openDesktopCatalogMenu(event: MouseEvent) {
  showNumberingPopover.value = false;
  menuTargetKey.value = null;
  const btn = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(btn, buildCatalogMoreItems(), { align: "right", menuWidth: 196 });
}

function openDrawerCatalogMenu(event: MouseEvent) {
  showNumberingPopover.value = false;
  menuTargetKey.value = null;
  const btn = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(btn, buildCatalogMoreItems(), { align: "right", menuWidth: 196 });
}

async function handleSortByOrdinal() {
  await ws.sortCatalogByOrdinal();
}

function handleOpenRenumberPreview() {
  const plan = ws.previewCatalogRenumber();
  if (plan.length === 0) {
    ws.showToast("当前卷章编号均已与顺序一致，无需重编号");
    return;
  }
  renumberPreviewItems.value = plan;
}

async function handleConfirmRenumber() {
  if (!renumberPreviewItems.value || applyingRenumber.value) return;
  applyingRenumber.value = true;
  try {
    await ws.applyCatalogRenumber(renumberPreviewItems.value);
    renumberPreviewItems.value = null;
  } finally {
    applyingRenumber.value = false;
  }
}

async function handleSaveNumberingOverride(next: BookNumberingOverride) {
  await ws.saveBookNumberingOverride(next);
  showNumberingPopover.value = false;
}

function openCreateVolumeModal() {
  ctxMenu.close();
  showNumberingPopover.value = false;
  createModalState.value = { kind: "volume" };
}

function openCreateChapterModal(volumeId?: string | null) {
  ctxMenu.close();
  showNumberingPopover.value = false;
  createModalState.value = { kind: "chapter", defaultVolumeId: volumeId };
}

async function handleCreateModalSubmit(payload: CreateModalPayload) {
  createModalState.value = null;
  if (payload.kind === "volume") {
    await ws.createVolume(payload.title);
  } else if (payload.kind === "chapter") {
    if (payload.volumeId) {
      const vol = ws.currentBook?.volumes.find((v) => v.id === payload.volumeId);
      if (vol?.collapsed) {
        void ws.toggleVolumeCollapse(vol.id);
      }
    }
    const ch = await ws.createChapter(payload.volumeId, payload.title);
    if (ui.isMobileViewport && ch) {
      if (ui.mobileLeftDrawerOpen) {
        ui.openMobileLeftDetail({ kind: "chapter", chapterId: ch.id });
      } else {
        await ws.openMobileChapter(ch.id);
      }
    }
    emit("chapterSelected");
  }
}

async function startRename(kind: "volume" | "chapter", id: string, currentTitle: string) {
  ctxMenu.close();
  renamingTarget.value = { kind, id };
  renameValue.value = currentTitle;
  submittingRename = false;
  await nextTick();
  const el = renameInputRef.value;
  if (el) {
    el.focus();
    el.select();
  }
}

function cancelRename() {
  renamingTarget.value = null;
}

async function confirmRename() {
  if (submittingRename || !renamingTarget.value) return;
  submittingRename = true;
  const title = renameValue.value.trim();
  const target = renamingTarget.value;
  renamingTarget.value = null;
  try {
    if (!title) return;
    if (target.kind === "volume") {
      await ws.renameVolume(target.id, title);
    } else {
      await ws.renameChapter(target.id, title);
    }
  } finally {
    submittingRename = false;
  }
}

async function handleSelectChapter(ch: ChapterMeta) {
  if (consumeSuppressedClick() || selection.shouldSuppressClick()) return;
  if (sortMode.value) return;
  if (selection.active.value) {
    selection.toggle(ch.id);
    return;
  }
  ctxMenu.close();
  if (ui.isMobileViewport) {
    if (ui.mobileLeftDrawerOpen) {
      ui.openMobileLeftDetail({ kind: "chapter", chapterId: ch.id });
      return;
    }
    await ws.openMobileChapter(ch.id);
    emit("chapterSelected");
    return;
  }
  await ws.openChapterTab(ch.id);
  emit("chapterSelected");
}

function handleToggleVolume(vol: VolumeMeta) {
  if (consumeSuppressedClick()) return;
  ctxMenu.close();
  void ws.toggleVolumeCollapse(vol.id);
}

async function handleDeleteVolume(vol: VolumeMeta) {
  ctxMenu.close();
  const chs = ws.chaptersInVolume(vol.id);
  if (chs.length === 0) {
    const ok = await dialog.confirm({
      title: "删除分卷",
      message: `确定删除空分卷「${vol.title}」吗？`,
      confirmText: "删除分卷",
      danger: true,
    });
    if (!ok) return;
    await ws.deleteVolume(vol.id, false);
    return;
  }
  const choice = await dialog.choose({
    title: "删除分卷",
    message: `分卷「${vol.title}」下共有 ${chs.length} 个章节，请选择处理方式：`,
    cancelId: "cancel",
    actions: [
      { id: "drop_all", label: "连同章节一起移入回收站", variant: "danger" },
      { id: "keep_chapters", label: "仅删除分卷（保留章节为无卷直属）", variant: "outline" },
      { id: "cancel", label: "取消", variant: "ghost" },
    ],
  });
  if (choice === "drop_all") {
    await ws.deleteVolume(vol.id, true);
  } else if (choice === "keep_chapters") {
    await ws.deleteVolume(vol.id, false);
  }
}

async function handleDeleteChapter(ch: ChapterMeta) {
  ctxMenu.close();
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将章节「${ch.title}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteChapter(ch.id);
}

function handleOpenChapterSnapshots(ch: ChapterMeta) {
  ctxMenu.close();
  if (!ws.currentBook) return;
  void launcher.openChapterSnapshots(ws.currentBook.id, ch.id, ch.title);
}

function handleExportVolume(vol: VolumeMeta) {
  ctxMenu.close();
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-chapters",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    scope: { volume: { volumeId: vol.id } },
    scopeLabel: `分卷：${vol.title}`,
  });
}

function handleExportChapter(ch: ChapterMeta) {
  ctxMenu.close();
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-chapters",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    scope: { chapter: { chapterId: ch.id } },
    scopeLabel: `章节：${ch.title}`,
  });
}

// ---------- Batch Actions ----------
const batchActions = computed<BatchActionItem[]>(() => [
  {
    id: "batch-move-vol",
    label: "移至分卷",
    icon: FolderInput,
    onClick: () => {
      showBatchMoveModal.value = true;
    },
  },
  {
    id: "batch-export",
    label: "导出",
    icon: Upload,
    onClick: () => {
      if (!ws.currentBook || selection.selectedCount.value === 0) return;
      const ids = Array.from(selection.selectedIds.value);
      launcher.openTransfer({
        mode: "export-chapters",
        bookId: ws.currentBook.id,
        bookTitle: ws.currentBook.title,
        scope: { chapters: { chapterIds: ids } },
        scopeLabel: `已选 ${ids.length} 个章节`,
      });
    },
  },
  {
    id: "batch-delete",
    label: "删除",
    icon: Trash2,
    danger: true,
    onClick: () => handleBatchDeleteChapters(),
  },
]);

async function handleBatchMoveConfirm(targetVolumeId: string | null) {
  showBatchMoveModal.value = false;
  const ids = Array.from(selection.selectedIds.value);
  if (ids.length === 0) return;
  await ws.batchMoveChaptersToVolume(ids, targetVolumeId);
  selection.exit();
}

async function handleBatchDeleteChapters() {
  const ids = Array.from(selection.selectedIds.value);
  if (ids.length === 0) return;
  const ok = await dialog.confirm({
    title: "批量移入回收站",
    message: `确定将已选的 ${ids.length} 个章节移入回收站吗？可随时在回收站还原。`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await operationLock.runLocked(
    {
      title: `正在将 ${ids.length} 个章节移入回收站…`,
      delayMs: 180,
    },
    async () => {
      await ws.batchDeleteChapters(ids);
      selection.exit();
    },
  );
}

// ---------- Row Context Menu ----------
function buildVolumeMenuItems(vol: VolumeMeta): ContextMenuEntry[] {
  return [
    {
      id: "cat-vol-new-chapter",
      label: "在此卷新建章节",
      icon: FilePlus,
      action: () => openCreateChapterModal(vol.id),
    },
    {
      id: "cat-vol-rename",
      label: "重命名分卷",
      icon: Pencil,
      action: () => startRename("volume", vol.id, vol.title),
    },
    {
      id: "cat-vol-export",
      label: "导出分卷",
      icon: Upload,
      action: () => handleExportVolume(vol),
    },
    { type: "divider" },
    {
      id: "cat-vol-delete",
      label: "删除分卷",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteVolume(vol),
    },
  ];
}

function buildChapterMenuItems(ch: ChapterMeta): ContextMenuEntry[] {
  const items: ContextMenuEntry[] = [
    {
      id: "cat-ch-rename",
      label: "重命名章节",
      icon: Pencil,
      action: () => startRename("chapter", ch.id, ch.title),
    },
  ];
  if (ws.orderedVolumes.length > 0 || ch.volumeId !== null) {
    items.push({
      id: "cat-ch-move-vol",
      label: "移至分卷",
      icon: FolderInput,
      action: () => openMoveToVolumeModal(ch),
    });
  }
  items.push(
    {
      id: "cat-ch-snapshots",
      label: "历史快照",
      icon: History,
      action: () => handleOpenChapterSnapshots(ch),
    },
    {
      id: "cat-ch-export",
      label: "导出章节",
      icon: Upload,
      action: () => handleExportChapter(ch),
    },
    { type: "divider" },
    {
      id: "cat-ch-delete",
      label: "移入回收站",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteChapter(ch),
    },
  );
  return items;
}

function resolveRowMenuItems(kind: "volume" | "chapter", id: string): ContextMenuEntry[] {
  if (!ws.currentBook) return [];
  if (kind === "volume") {
    const vol = ws.currentBook.volumes.find((v) => v.id === id);
    return vol ? buildVolumeMenuItems(vol) : [];
  }
  const ch = ws.currentBook.chapters.find((c) => c.id === id);
  return ch ? buildChapterMenuItems(ch) : [];
}

function handleRowContextMenu(event: MouseEvent, kind: "volume" | "chapter", id: string) {
  if (ui.isMobileViewport || selection.active.value || sortMode.value) {
    event.preventDefault();
    return;
  }
  showNumberingPopover.value = false;
  const items = resolveRowMenuItems(kind, id);
  if (items.length === 0) {
    event.preventDefault();
    return;
  }
  menuTargetKey.value = kind === "volume" ? `vol:${id}` : `chap:${id}`;
  ctxMenu.open(event, items);
}

function openRowMobileMenu(event: MouseEvent, kind: "volume" | "chapter", id: string) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  showNumberingPopover.value = false;
  const items = resolveRowMenuItems(kind, id);
  if (items.length === 0) return;
  menuTargetKey.value = kind === "volume" ? `vol:${id}` : `chap:${id}`;
  ctxMenu.toggleNearElement(el, items, { align: "right" });
  if (!ctxMenu.menu) menuTargetKey.value = null;
}

function handleBlankContextMenu(event: MouseEvent) {
  if (ui.isMobileViewport || selection.active.value || sortMode.value) {
    event.preventDefault();
    return;
  }
  showNumberingPopover.value = false;
  menuTargetKey.value = null;
  ctxMenu.open(event, [
    {
      id: "cat-blank-new-chapter",
      label: "新建章节",
      icon: FilePlus,
      action: () => openCreateChapterModal(),
    },
    {
      id: "cat-blank-new-volume",
      label: "新建分卷",
      icon: FolderPlus,
      action: () => openCreateVolumeModal(),
    },
  ]);
}

const moveTargetChapter = ref<ChapterMeta | null>(null);

function openMoveToVolumeModal(ch: ChapterMeta) {
  ctxMenu.close();
  moveTargetChapter.value = ch;
}

async function handleSelectTargetVolume(targetVolumeId: string | null) {
  const ch = moveTargetChapter.value;
  moveTargetChapter.value = null;
  if (!ch) return;
  ctxMenu.close();
  await ws.moveChapterToVolume(ch.id, targetVolumeId);
}

function handleChapterPointerDown(event: PointerEvent, ch: ChapterMeta) {
  if (selection.active.value) return;
  if (ui.isMobileViewport && !sortMode.value) {
    selection.onItemPointerDown(event, ch.id);
    return;
  }
  if (!sortMode.value) {
    startPointerTrack(event, "chapter", ch.id, ch.title, ch.volumeId);
  }
}

function handleVolumePointerDown(event: PointerEvent, vol: VolumeMeta) {
  if (selection.active.value || sortMode.value) return;
  startPointerTrack(event, "volume", vol.id, vol.title, null);
}

function handlePopoverOutsidePointerDown(event: PointerEvent) {
  const target = event.target as HTMLElement | null;
  if (!target) return;
  if (target.closest(".numbering-popover") || target.closest(".app-select-dropdown")) return;
  showNumberingPopover.value = false;
}

watch(showNumberingPopover, (open) => {
  if (open) {
    window.addEventListener("pointerdown", handlePopoverOutsidePointerDown, true);
  } else {
    window.removeEventListener("pointerdown", handlePopoverOutsidePointerDown, true);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", handlePopoverOutsidePointerDown, true);
  cleanupDrag();
});

defineExpose({
  openCreateVolumeModal,
  openImportChapters,
  openExportAllChapters,
  handleBatchFormatChapters,
  enterSelectionMode,
  enterSortMode,
  exitActiveMode,
  handleSortByOrdinal,
  handleOpenRenumberPreview,
  toggleNumberingPopover,
});
</script>

<template>
  <div class="catalog-root" :class="{ 'is-embedded': props.embedded }">
    <!-- Fixed-height Top Header: transforms in-place into Root Drop Zone or Sort Mode Banner with 0px shift -->
    <div
      v-if="
        dragSession?.active &&
        dragSession.kind === 'chapter' &&
        dragSession.sourceVolumeId !== null
      "
      class="sidebar-head head-root-drop"
      :class="{ 'drop-inside': isDropState('root-zone', '__root__', 'inside') }"
      data-drop-kind="root-zone"
      data-drop-id="__root__"
    >
      <span>拖至此处移出分卷（无卷直属）</span>
    </div>

    <div v-else-if="sortMode" class="sidebar-head head-mode-bar">
      <span class="mode-label">按住右侧抓手拖动排序</span>
      <button class="mode-done-btn" @click="exitSortMode">
        <Check :size="14" />
        <span>完成</span>
      </button>
    </div>

    <div v-else class="sidebar-head">
      <span class="sidebar-title" :title="props.embedded ? '章节目录' : ws.currentBook?.title">
        {{ props.embedded ? "章节目录" : (ws.currentBook?.title ?? "作品目录") }}
      </span>
      <div class="head-actions">
        <template v-if="ui.isMobileViewport">
          <button class="mobile-new-btn" title="新建章节或分卷" @click="openCreateChapterModal()">
            <FilePlus :size="14" />
            <span>新建</span>
          </button>
          <button
            v-if="!props.embedded"
            class="tiny-btn mobile-more-btn"
            :class="{ active: showNumberingPopover || isBookOverrideActive }"
            title="目录更多操作"
            @click.stop="openDrawerCatalogMenu($event)"
          >
            <MoreHorizontal :size="16" />
          </button>
        </template>
        <template v-else>
          <button class="tiny-btn" title="新建章节" @click="openCreateChapterModal()">
            <FilePlus :size="14" />
          </button>
          <button class="tiny-btn" title="新建分卷" @click="openCreateVolumeModal()">
            <FolderPlus :size="14" />
          </button>
          <button
            class="tiny-btn"
            :class="{ active: showNumberingPopover }"
            title="目录更多操作"
            @click.stop="openDesktopCatalogMenu($event)"
          >
            <MoreHorizontal :size="15" />
          </button>
        </template>
      </div>
    </div>

    <!-- Per-book Auto-Numbering Override Popover -->
    <CatalogNumberingPopover
      v-if="showNumberingPopover"
      :override="ws.currentBookNumberingOverride"
      :global-config="ui.numbering"
      @save="handleSaveNumberingOverride"
      @close="showNumberingPopover = false"
    />

    <div ref="listRef" class="catalog-list" @contextmenu.self="handleBlankContextMenu">
      <!-- Root (unassigned) chapters -->
      <div v-for="ch in ws.rootChapters" :key="ch.id" class="chapter-wrap">
        <div
          class="catalog-item"
          :class="{
            active: !selection.active.value && ws.activeTab?.kind === 'chapter' && ws.activeTab.id === ch.id,
            selected: selection.active.value && selection.isSelected(ch.id),
            'is-menu-target': menuTargetKey === `chap:${ch.id}`,
            dragging:
              dragSession?.active && dragSession.kind === 'chapter' && dragSession.id === ch.id,
            'drop-before': isDropState('chapter', ch.id, 'before'),
            'drop-after': isDropState('chapter', ch.id, 'after'),
          }"
          data-drop-kind="chapter"
          :data-drop-id="ch.id"
          @pointerdown="handleChapterPointerDown($event, ch)"
          @pointermove="selection.onItemPointerMove($event)"
          @pointerup="selection.onItemPointerEnd($event)"
          @pointercancel="selection.onItemPointerEnd($event)"
          @click="handleSelectChapter(ch)"
          @contextmenu="handleRowContextMenu($event, 'chapter', ch.id)"
        >
          <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(ch.id) }">
            <CheckSquare v-if="selection.isSelected(ch.id)" :size="15" />
            <Square v-else :size="15" />
          </span>
          <FileText v-else :size="14" class="item-icon" />
          <input
            v-if="renamingTarget?.kind === 'chapter' && renamingTarget.id === ch.id"
            ref="renameInputRef"
            v-model="renameValue"
            class="inline-input"
            @click.stop
            @pointerdown.stop
            @keyup.enter="confirmRename"
            @keyup.esc="cancelRename"
            @blur="confirmRename"
          />
          <span v-else class="item-title" :title="ch.title">{{ ch.title }}</span>
          <button
            v-if="!selection.active.value && !sortMode && ch.hasConflict"
            class="conflict-chip"
            title="存在同步冲突，点击打开左右对比合并"
            @click.stop="emit('openConflict', ch.id)"
          >
            <AlertTriangle :size="11" />
            <span>冲突</span>
          </button>
          <span class="item-words">{{ chapterDisplayWords(ch) }}字</span>
          <button
            v-if="sortMode"
            type="button"
            class="drag-handle-btn"
            title="按住拖动排序"
            @click.stop
            @pointerdown.stop="startPointerTrack($event, 'chapter', ch.id, ch.title, null, { fromHandle: true })"
          >
            <GripVertical :size="15" />
          </button>
          <button
            v-else-if="ui.isMobileViewport && !selection.active.value"
            type="button"
            class="row-more-btn"
            title="章节操作"
            @pointerdown.stop
            @click.stop="openRowMobileMenu($event, 'chapter', ch.id)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>
      </div>

      <!-- Volumes and their chapters -->
      <div v-for="vol in ws.orderedVolumes" :key="vol.id" class="volume-group">
        <div
          class="volume-row"
          :class="{
            'is-menu-target': menuTargetKey === `vol:${vol.id}`,
            dragging:
              dragSession?.active && dragSession.kind === 'volume' && dragSession.id === vol.id,
            'drop-before': isDropState('volume', vol.id, 'before'),
            'drop-after': isDropState('volume', vol.id, 'after'),
            'drop-inside': isDropState('volume', vol.id, 'inside'),
          }"
          data-drop-kind="volume"
          :data-drop-id="vol.id"
          @pointerdown="handleVolumePointerDown($event, vol)"
          @click="handleToggleVolume(vol)"
          @contextmenu="handleRowContextMenu($event, 'volume', vol.id)"
        >
          <button
            v-if="selection.active.value"
            type="button"
            class="vol-select-btn"
            :class="{
              checked:
                selection.isGroupFullySelected(volumeChapterIds(vol.id)) ||
                selection.isGroupPartiallySelected(volumeChapterIds(vol.id)),
            }"
            title="全选或取消本卷章节"
            @pointerdown.stop
            @click.stop="selection.toggleGroup(volumeChapterIds(vol.id))"
          >
            <CheckSquare v-if="selection.isGroupFullySelected(volumeChapterIds(vol.id))" :size="15" />
            <MinusSquare v-else-if="selection.isGroupPartiallySelected(volumeChapterIds(vol.id))" :size="15" />
            <Square v-else :size="15" />
          </button>
          <ChevronRight v-if="vol.collapsed" :size="13" class="item-icon" />
          <ChevronDown v-else :size="13" class="item-icon" />
          <FolderOpen :size="14" class="item-icon" />
          <input
            v-if="renamingTarget?.kind === 'volume' && renamingTarget.id === vol.id"
            ref="renameInputRef"
            v-model="renameValue"
            class="inline-input"
            @click.stop
            @pointerdown.stop
            @keyup.enter="confirmRename"
            @keyup.esc="cancelRename"
            @blur="confirmRename"
          />
          <span v-else class="item-title" :title="vol.title">{{ vol.title }}</span>
          <span class="item-words">{{ volumeWordCount(vol.id) }}字</span>
          <button
            v-if="sortMode"
            type="button"
            class="drag-handle-btn"
            title="按住拖动分卷排序"
            @click.stop
            @pointerdown.stop="startPointerTrack($event, 'volume', vol.id, vol.title, null, { fromHandle: true })"
          >
            <GripVertical :size="15" />
          </button>
          <button
            v-else-if="ui.isMobileViewport && !selection.active.value"
            type="button"
            class="row-more-btn"
            title="分卷操作"
            @pointerdown.stop
            @click.stop="openRowMobileMenu($event, 'volume', vol.id)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>

        <template v-if="!vol.collapsed">
          <div v-for="ch in ws.chaptersInVolume(vol.id)" :key="ch.id" class="chapter-wrap">
            <div
              class="catalog-item indented"
              :class="{
                active: !selection.active.value && ws.activeTab?.kind === 'chapter' && ws.activeTab.id === ch.id,
                selected: selection.active.value && selection.isSelected(ch.id),
                'is-menu-target': menuTargetKey === `chap:${ch.id}`,
                dragging:
                  dragSession?.active && dragSession.kind === 'chapter' && dragSession.id === ch.id,
                'drop-before': isDropState('chapter', ch.id, 'before'),
                'drop-after': isDropState('chapter', ch.id, 'after'),
              }"
              data-drop-kind="chapter"
              :data-drop-id="ch.id"
              @pointerdown="handleChapterPointerDown($event, ch)"
              @pointermove="selection.onItemPointerMove($event)"
              @pointerup="selection.onItemPointerEnd($event)"
              @pointercancel="selection.onItemPointerEnd($event)"
              @click="handleSelectChapter(ch)"
              @contextmenu="handleRowContextMenu($event, 'chapter', ch.id)"
            >
              <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(ch.id) }">
                <CheckSquare v-if="selection.isSelected(ch.id)" :size="15" />
                <Square v-else :size="15" />
              </span>
              <FileText v-else :size="13" class="item-icon" />
              <input
                v-if="renamingTarget?.kind === 'chapter' && renamingTarget.id === ch.id"
                ref="renameInputRef"
                v-model="renameValue"
                class="inline-input"
                @click.stop
                @pointerdown.stop
                @keyup.enter="confirmRename"
                @keyup.esc="cancelRename"
                @blur="confirmRename"
              />
              <span v-else class="item-title" :title="ch.title">{{ ch.title }}</span>
              <button
                v-if="!selection.active.value && !sortMode && ch.hasConflict"
                class="conflict-chip"
                title="存在同步冲突，点击打开左右对比合并"
                @click.stop="emit('openConflict', ch.id)"
              >
                <AlertTriangle :size="11" />
                <span>冲突</span>
              </button>
              <span class="item-words">{{ chapterDisplayWords(ch) }}字</span>
              <button
                v-if="sortMode"
                type="button"
                class="drag-handle-btn"
                title="按住拖动排序"
                @click.stop
                @pointerdown.stop="startPointerTrack($event, 'chapter', ch.id, ch.title, vol.id, { fromHandle: true })"
              >
                <GripVertical :size="15" />
              </button>
              <button
                v-else-if="ui.isMobileViewport && !selection.active.value"
                type="button"
                class="row-more-btn"
                title="章节操作"
                @pointerdown.stop
                @click.stop="openRowMobileMenu($event, 'chapter', ch.id)"
              >
                <MoreVertical :size="14" />
              </button>
            </div>
          </div>
        </template>
      </div>
    </div>

    <!-- Batch Selection Action Bar -->
    <ListBatchActionBar
      v-if="selection.active.value"
      :class="{ 'sticky-embedded': props.embedded }"
      :selected-count="selection.selectedCount.value"
      :all-selected="selection.isAllSelected(allChapterIds)"
      :total-count="allChapterIds.length"
      :actions="batchActions"
      @toggle-all="selection.toggleAll(allChapterIds)"
      @exit="selection.exit()"
    />

    <AppDialogPortal>
      <MoveToVolumeModal
        v-if="moveTargetChapter"
        :chapter-title="moveTargetChapter.title"
        :current-volume-id="moveTargetChapter.volumeId"
        :volumes="ws.orderedVolumes"
        @close="moveTargetChapter = null"
        @select="handleSelectTargetVolume"
      />
    </AppDialogPortal>

    <AppDialogPortal>
      <BatchMoveVolumeModal
        v-if="showBatchMoveModal"
        :volumes="ws.orderedVolumes"
        :selected-count="selection.selectedCount.value"
        @confirm="handleBatchMoveConfirm"
        @close="showBatchMoveModal = false"
      />
    </AppDialogPortal>

    <!-- Standalone Create Volume / Chapter Modal -->
    <AppDialogPortal>
      <CreateItemModal
        v-if="createModalState"
        :kind="createModalState.kind"
        :default-volume-id="createModalState.defaultVolumeId"
        allow-catalog-kind-switch
        @close="createModalState = null"
        @submit="handleCreateModalSubmit"
      />
    </AppDialogPortal>

    <!-- Floating Drag Ghost Pill -->
    <Teleport to="body">
      <div
        v-if="dragSession?.active"
        class="pk-drag-ghost"
        :style="{ left: `${dragSession.x + 12}px`, top: `${dragSession.y + 10}px` }"
      >
        <FolderOpen v-if="dragSession.kind === 'volume'" :size="13" />
        <FileText v-else :size="13" />
        <span>{{ dragSession.title }}</span>
      </div>
    </Teleport>

    <!-- Renumber Preview Confirmation Modal -->
    <AppDialogPortal>
      <CatalogRenumberModal
        v-if="renumberPreviewItems"
        :items="renumberPreviewItems"
        :applying="applyingRenumber"
        @confirm="handleConfirmRenumber"
        @close="renumberPreviewItems = null"
      />
    </AppDialogPortal>
  </div>
</template>

<style scoped>
.catalog-root {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  min-width: 0;
}

.catalog-root.is-embedded {
  height: auto;
  min-height: auto;
}

.catalog-root.is-embedded .sidebar-head {
  padding: 0 14px;
  height: 44px;
  background: var(--bg-canvas);
  position: sticky;
  top: 0;
  z-index: 8;
}

.catalog-root.is-embedded .sidebar-head.head-root-drop {
  height: 44px;
  margin: 0;
  padding: 0 14px;
  border-radius: 0;
  border: none;
  border-bottom: 1.5px dashed var(--accent);
}

.catalog-root.is-embedded .catalog-list {
  flex: none;
  overflow: visible;
  padding: 8px 10px 18px;
}

.catalog-root.is-embedded .volume-row,
.catalog-root.is-embedded .catalog-item {
  height: 40px;
  font-size: 14px;
  padding: 0 10px;
  border-radius: var(--radius-md);
}

.catalog-root.is-embedded .catalog-item {
  contain-intrinsic-size: auto 40px;
}

.catalog-root.is-embedded .catalog-item.indented {
  padding-left: 26px;
}

.catalog-root.is-embedded .catalog-item:active:not(:has(.row-more-btn:active)):not(:has(.drag-handle-btn:active)),
.catalog-root.is-embedded .volume-row:active:not(:has(.row-more-btn:active)):not(:has(.drag-handle-btn:active)) {
  background: var(--bg-hover);
  transition: none;
}

.sidebar-head {
  height: 40px;
  padding: 0 10px 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
  box-sizing: border-box;
}

.sidebar-head.head-mode-bar {
  background: var(--accent-soft);
  border-bottom-color: var(--border-subtle);
}

.mode-label {
  font-size: 12px;
  font-weight: 500;
  color: var(--accent);
}

.mode-done-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 26px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #fff;
  font-size: 12px;
  font-weight: 500;
}

.sidebar-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.head-actions {
  display: flex;
  gap: 2px;
  flex-shrink: 0;
}

.tiny-btn {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .tiny-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.tiny-btn.active {
  background: var(--accent-soft);
  color: var(--accent);
}

.mobile-new-btn {
  height: 28px;
  padding: 0 9px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--accent);
  background: var(--accent-soft);
}

.mobile-more-btn {
  width: 28px;
  height: 28px;
}

.inline-input {
  width: 100%;
  height: 24px;
  padding: 0 7px;
  border-radius: 4px;
  border: 1px solid var(--accent);
  background: var(--bg-canvas);
  font-size: 12.5px;
  color: var(--text-primary);
  line-height: 22px;
}

.head-root-drop {
  justify-content: center;
  border: none;
  border-bottom: 1.5px dashed var(--border-strong);
  height: 40px;
  margin: 0;
  padding: 0 10px;
  font-size: 12px;
  color: var(--text-secondary);
  background: var(--bg-canvas);
  transition: border-color var(--transition-fast), background var(--transition-fast),
    color var(--transition-fast);
}

.head-root-drop.drop-inside {
  border-bottom-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.catalog-list {
  flex: 1;
  overflow-y: auto;
  padding: 8px 6px 16px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.volume-group {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-top: 4px;
}

.volume-row,
.catalog-item {
  position: relative;
  height: 32px;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
  -webkit-touch-callout: none;
  transition: background-color 120ms ease;
}

.catalog-item {
  content-visibility: auto;
  contain-intrinsic-size: auto 32px;
}

.volume-row {
  color: var(--text-primary);
  font-weight: 500;
}

@media (hover: hover) and (pointer: fine) {
  .volume-row:hover,
  .catalog-item:hover {
    background-color: var(--bg-hover);
  }
}

.catalog-item.indented {
  padding-left: 22px;
}

.catalog-item.active {
  background-color: var(--bg-active);
  color: var(--accent);
  font-weight: 500;
}

.catalog-item.selected {
  background-color: var(--accent-soft);
}

.volume-row.is-menu-target,
.catalog-item.is-menu-target {
  background-color: var(--bg-hover) !important;
  transition: none !important;
}

.volume-row.dragging,
.catalog-item.dragging {
  opacity: 0.42;
  content-visibility: visible;
}

.catalog-item.drop-before,
.catalog-item.drop-after {
  content-visibility: visible;
}

.volume-row.drop-before::before,
.catalog-item.drop-before::before,
.volume-row.drop-after::after,
.catalog-item.drop-after::after {
  content: "";
  position: absolute;
  left: 6px;
  right: 6px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
  pointer-events: none;
  z-index: 5;
}

.volume-row.drop-before::before,
.catalog-item.drop-before::before {
  top: -1px;
}

.volume-row.drop-after::after,
.catalog-item.drop-after::after {
  bottom: -1px;
}

.volume-row.drop-inside {
  background-color: var(--accent-soft);
  box-shadow: inset 0 0 0 1.5px var(--accent);
}

.select-check,
.vol-select-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.select-check.checked,
.vol-select-btn.checked {
  color: var(--accent);
}

.item-icon {
  flex-shrink: 0;
  opacity: 0.75;
}

.item-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.item-words {
  font-size: 11px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.conflict-chip {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  height: 18px;
  padding: 0 5px;
  border-radius: 999px;
  background: rgba(220, 38, 38, 0.14);
  color: var(--status-danger);
  font-size: 10.5px;
  font-weight: 600;
  flex-shrink: 0;
}

@media (hover: hover) and (pointer: fine) {
  .conflict-chip:hover {
    background: var(--status-danger);
    color: #ffffff;
  }
}

.row-more-btn,
.drag-handle-btn {
  width: 26px;
  height: 26px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.drag-handle-btn {
  cursor: grab;
  touch-action: none;
  color: var(--text-secondary);
}

.drag-handle-btn:active {
  cursor: grabbing;
  color: var(--accent);
}

.sticky-embedded {
  position: sticky;
  bottom: 0;
  z-index: 12;
}
</style>
