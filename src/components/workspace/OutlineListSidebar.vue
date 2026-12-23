<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  ArrowUpDown,
  BookOpen,
  Check,
  CheckSquare,
  ChevronDown,
  ChevronRight,
  Download,
  Eraser,
  FileText,
  FolderInput,
  FolderOpen,
  GripVertical,
  History,
  ListChecks,
  MinusSquare,
  MoreHorizontal,
  MoreVertical,
  Pencil,
  Plus,
  Square,
  Trash2,
  Upload,
  X,
} from "@lucide/vue";
import { api } from "@/api/tauri";
import MoveToVolumeModal from "@/components/catalog/MoveToVolumeModal.vue";
import BatchMoveVolumeModal from "@/components/workspace/BatchMoveVolumeModal.vue";
import CreateItemModal, {
  type CreateModalKind,
  type CreateModalPayload,
} from "@/components/workspace/CreateItemModal.vue";
import ListBatchActionBar, {
  type BatchActionItem,
} from "@/components/workspace/ListBatchActionBar.vue";
import { useCatalogDrag } from "@/composables/useCatalogDrag";
import { useListDragReorder } from "@/composables/useListDragReorder";
import { useListSelection } from "@/composables/useListSelection";
import { type ContextMenuEntry, useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { type OutlineGroupTab, useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookOutlineMeta, ChapterMeta, OutlineScope, VolumeMeta } from "@/types/models";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

const treeRef = ref<HTMLElement | null>(null);
const createModalKind = ref<CreateModalKind | null>(null);
const renamingOutlineId = ref<string | null>(null);
const renameDraft = ref("");
const renameInputRef = ref<HTMLInputElement[] | null>(null);
const moveTargetChapter = ref<ChapterMeta | null>(null);
const showBatchMoveModal = ref(false);
const sortMode = ref(false);
const menuTargetKey = ref<string | null>(null);

watch(
  () => ctxMenu.menu,
  (m) => {
    if (!m) menuTargetKey.value = null;
  },
);

const activeGroup = computed<OutlineGroupTab>({
  get: () => ui.getBookSidebarState(ws.currentBook?.id).outlineGroup,
  set: (tab) => {
    if (ws.currentBook) {
      ui.setOutlineGroup(ws.currentBook.id, tab);
    }
  },
});

const selection = useListSelection({
  longPressEnabled: () => ui.isMobileViewport && !sortMode.value && renamingOutlineId.value === null,
});

watch(activeGroup, () => {
  selection.exit();
});

const currentGroupAllIds = computed<string[]>(() => {
  if (activeGroup.value === "book") {
    return ws.orderedBookOutlines.map((o) => o.id);
  }
  if (activeGroup.value === "volume") {
    return ws.orderedVolumes.map((v) => v.id);
  }
  return (ws.currentBook?.chapters ?? []).map((c) => c.id);
});

watch(currentGroupAllIds, (ids) => {
  selection.pruneToValid(ids);
});

const chapterTotalCount = computed(() => ws.currentBook?.chapters.length ?? 0);

const createButtonTitle = computed(() => {
  if (activeGroup.value === "book") return "新建总纲";
  if (activeGroup.value === "volume") return "新建分卷并打开卷纲";
  return "新建章节并打开章纲";
});

const createSubtitleHint = computed(() => {
  if (createModalKind.value === "volume") return "创建新分卷后，将立即打开对应卷纲编辑。";
  if (createModalKind.value === "chapter") return "创建新章节后，将立即打开对应章纲编辑。";
  return undefined;
});

function isVolumeCollapsed(volumeId: string): boolean {
  return ui.isOutlineVolumeCollapsed(ws.currentBook?.id, volumeId);
}

function toggleVolumeCollapse(volumeId: string) {
  if (!ws.currentBook) return;
  ui.toggleOutlineVolumeCollapse(ws.currentBook.id, volumeId);
}

function volumeChapterIds(volumeId: string): string[] {
  return ws.chaptersInVolume(volumeId).map((c) => c.id);
}

// Drag-to-reorder for Book Outlines (independent list order)
const bookOutlineDrag = useListDragReorder({
  listRef: treeRef,
  getOrderedIds: () => ws.orderedBookOutlines.map((o) => o.id),
  isDisabled: () =>
    selection.active.value || renamingOutlineId.value !== null || activeGroup.value !== "book",
  disableTouchBodyDrag: () => true,
  onReorder: async (nextIds) => {
    await ws.reorderBookOutlines(nextIds);
  },
});

// Drag-to-reorder for Volume Outlines & Chapter Outlines (linked to catalog volumes & chapters)
const catalogDrag = useCatalogDrag({
  listRef: treeRef,
  isDisabled: () => selection.active.value || activeGroup.value === "book",
  disableTouchBodyDrag: () => true,
  onDragActivated: () => {
    ctxMenu.close();
  },
  getCurrentBook: () => ws.currentBook,
  getOrderedVolumes: () => ws.orderedVolumes,
  getRootChapters: () => ws.rootChapters,
  getChaptersInVolume: (vid) => ws.chaptersInVolume(vid),
  applyReorder: async (volumes, chapters) => {
    const movedIntoVol = catalogDrag.dropIndicator.value;
    await ws.applyCatalogReorder(volumes, chapters);
    if (ws.currentBook && movedIntoVol?.targetKind === "volume") {
      ui.expandOutlineVolume(ws.currentBook.id, movedIntoVol.targetId);
    }
  },
});

onBeforeUnmount(() => {
  bookOutlineDrag.cleanupDrag();
  catalogDrag.cleanupDrag();
});

function isActiveOutline(scopeKey: string): boolean {
  if (selection.active.value) return false;
  if (ui.isMobileViewport) {
    const active = ui.mobileLeftDrawerOpen ? ui.mobileLeftDetail : ui.mobileBookDetail;
    return active?.kind === "outline" && active.scopeKey === scopeKey;
  }
  return ws.activeTab?.kind === "outline" && ws.activeTab.scopeKey === scopeKey;
}

function openOutline(scope: OutlineScope, scopeKey: string, title: string, itemId: string) {
  if (
    bookOutlineDrag.consumeSuppressedClick() ||
    catalogDrag.consumeSuppressedClick() ||
    selection.shouldSuppressClick()
  ) {
    return;
  }
  if (sortMode.value) return;
  if (selection.active.value) {
    selection.toggle(itemId);
    return;
  }
  if (ui.isMobileViewport) {
    if (ui.mobileLeftDrawerOpen) {
      ui.openMobileLeftDetail({ kind: "outline", scope, scopeKey, title });
    } else {
      ui.openMobileDetailPage({ kind: "outline", scope, scopeKey, title });
    }
  } else {
    void ws.openOutlineTab(scope, title);
  }
}

function enterSelectionMode() {
  sortMode.value = false;
  selection.enter();
}

function enterSortMode() {
  selection.exit();
  sortMode.value = true;
}

function exitActiveMode(): boolean {
  if (showBatchMoveModal.value) {
    showBatchMoveModal.value = false;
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

function openImportOutlines() {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "import-outlines",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
  });
}

function openExportAllOutlines() {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-outlines",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    scopes: null,
    scopeLabel: "全部大纲",
  });
}

function exportSingleOutline(scope: OutlineScope, label: string) {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-outlines",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    scopes: [scope],
    scopeLabel: label,
  });
}

function openOutlineSnapshots(scope: OutlineScope, title: string) {
  if (!ws.currentBook) return;
  void launcher.openOutlineSnapshots(ws.currentBook.id, scope, title);
}

function openDesktopMoreMenu(event: MouseEvent) {
  const btn = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(
    btn,
    [
      {
        id: "out-import",
        label: "导入大纲",
        icon: Download,
        action: () => openImportOutlines(),
      },
      {
        id: "out-export-all",
        label: "导出大纲",
        icon: Upload,
        action: () => openExportAllOutlines(),
      },
      { type: "divider" },
      {
        id: "out-batch-select",
        label: "批量选择",
        icon: ListChecks,
        disabled: currentGroupAllIds.value.length === 0,
        action: () => enterSelectionMode(),
      },
      {
        id: "out-sort-mode",
        label: "调整顺序",
        icon: ArrowUpDown,
        disabled: currentGroupAllIds.value.length === 0,
        action: () => enterSortMode(),
      },
    ],
    { align: "right", menuWidth: 176 },
  );
}

function openCreateModal() {
  if (activeGroup.value === "book") {
    createModalKind.value = "book-outline";
  } else if (activeGroup.value === "volume") {
    createModalKind.value = "volume";
  } else {
    createModalKind.value = "chapter";
  }
}

async function handleCreateSubmit(payload: CreateModalPayload) {
  createModalKind.value = null;
  if (payload.kind === "book-outline") {
    const created = await ws.createBookOutline(payload.title);
    if (created) {
      openOutline(
        { book: { outlineId: created.id } },
        `book:${created.id}`,
        `总纲 · ${created.title}`,
        created.id,
      );
    }
  } else if (payload.kind === "volume") {
    const vol = await ws.createVolume(payload.title);
    if (vol) {
      openOutline(
        { volume: { volumeId: vol.id } },
        `vol:${vol.id}`,
        `卷纲 · ${vol.title}`,
        vol.id,
      );
    }
  } else if (payload.kind === "chapter") {
    const ch = await ws.createChapter(payload.volumeId, payload.title, { openTab: false });
    if (ch) {
      if (ws.currentBook && ch.volumeId) {
        ui.expandOutlineVolume(ws.currentBook.id, ch.volumeId);
      }
      openOutline(
        { chapter: { chapterId: ch.id } },
        `chap:${ch.id}`,
        `章纲 · ${ch.title}`,
        ch.id,
      );
    }
  }
}

async function startRenameOutline(item: BookOutlineMeta) {
  renamingOutlineId.value = item.id;
  renameDraft.value = item.title;
  await nextTick();
  const el = renameInputRef.value?.[0];
  if (el) {
    el.focus();
    el.select();
  }
}

async function submitRenameOutline(item: BookOutlineMeta) {
  const next = renameDraft.value.trim();
  renamingOutlineId.value = null;
  if (!next || next === item.title) return;
  await ws.renameBookOutline(item.id, next);
}

function cancelRenameOutline() {
  renamingOutlineId.value = null;
  renameDraft.value = "";
}

async function handleDeleteOutline(item: BookOutlineMeta) {
  const ok = await dialog.confirm({
    title: "删除总纲",
    message: `确定删除总纲「${item.title}」吗？该总纲的内容将被永久移除。`,
    confirmText: "确认删除",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteBookOutline(item.id);
}

async function handleClearScopedOutline(scope: OutlineScope, label: string) {
  if (!ws.currentBook) return;
  const ok = await dialog.confirm({
    title: "清空大纲内容",
    message: `确定清空「${label}」的正文内容吗？此操作不会删除对应的分卷或章节。`,
    confirmText: "确认清空",
    danger: true,
  });
  if (!ok) return;
  await api.saveOutline(ws.currentBook.id, scope, "");
  if ("chapter" in scope) {
    ws.syncChapterOutlineFromTab(scope.chapter.chapterId, "");
  }
  ws.showToast("已清空大纲内容");
}

async function handleSelectTargetVolume(targetVolumeId: string | null) {
  const ch = moveTargetChapter.value;
  moveTargetChapter.value = null;
  if (!ch || ch.volumeId === targetVolumeId) return;
  await ws.moveChapterToVolume(ch.id, targetVolumeId);
  if (ws.currentBook && targetVolumeId) {
    ui.expandOutlineVolume(ws.currentBook.id, targetVolumeId);
  }
}

// ---------- Batch Actions ----------
const batchActions = computed<BatchActionItem[]>(() => {
  if (activeGroup.value === "book") {
    return [
      {
        id: "bo-batch-export",
        label: "导出",
        icon: Upload,
        onClick: () => handleBatchExportOutlines(),
      },
      {
        id: "bo-batch-delete",
        label: "删除",
        icon: Trash2,
        danger: true,
        onClick: () => handleBatchDeleteBookOutlines(),
      },
    ];
  }
  if (activeGroup.value === "volume") {
    return [
      {
        id: "vo-batch-export",
        label: "导出",
        icon: Upload,
        onClick: () => handleBatchExportOutlines(),
      },
      {
        id: "vo-batch-clear",
        label: "清空",
        icon: Eraser,
        danger: true,
        onClick: () => handleBatchClearOutlines(),
      },
    ];
  }
  return [
    {
      id: "co-batch-move-vol",
      label: "移至分卷",
      icon: FolderInput,
      onClick: () => {
        showBatchMoveModal.value = true;
      },
    },
    {
      id: "co-batch-export",
      label: "导出",
      icon: Upload,
      onClick: () => handleBatchExportOutlines(),
    },
    {
      id: "co-batch-clear",
      label: "清空",
      icon: Eraser,
      danger: true,
      onClick: () => handleBatchClearOutlines(),
    },
  ];
});

function buildSelectedOutlineScopes(): OutlineScope[] {
  const ids = Array.from(selection.selectedIds.value);
  if (activeGroup.value === "book") {
    return ids.map((outlineId) => ({ book: { outlineId } }));
  }
  if (activeGroup.value === "volume") {
    return ids.map((volumeId) => ({ volume: { volumeId } }));
  }
  return ids.map((chapterId) => ({ chapter: { chapterId } }));
}

function handleBatchExportOutlines() {
  if (!ws.currentBook || selection.selectedCount.value === 0) return;
  const scopes = buildSelectedOutlineScopes();
  const groupLabel =
    activeGroup.value === "book" ? "总纲" : activeGroup.value === "volume" ? "卷纲" : "章纲";
  launcher.openTransfer({
    mode: "export-outlines",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    scopes,
    scopeLabel: `已选 ${scopes.length} 篇${groupLabel}`,
  });
}

async function handleBatchDeleteBookOutlines() {
  const ids = Array.from(selection.selectedIds.value);
  if (ids.length === 0) return;
  const ok = await dialog.confirm({
    title: "批量删除总纲",
    message: `确定永久删除已选的 ${ids.length} 份总纲吗？此操作无法撤销。`,
    confirmText: "确认删除",
    danger: true,
  });
  if (!ok) return;
  await ws.batchDeleteBookOutlines(ids);
  selection.exit();
}

async function handleBatchClearOutlines() {
  const scopes = buildSelectedOutlineScopes();
  if (scopes.length === 0) return;
  const ok = await dialog.confirm({
    title: "批量清空大纲",
    message: `确定清空已选的 ${scopes.length} 篇大纲正文内容吗？此操作不会删除对应分卷或章节。`,
    confirmText: "确认清空",
    danger: true,
  });
  if (!ok) return;
  await ws.batchClearOutlines(scopes);
  selection.exit();
}

async function handleBatchMoveChapters(targetVolumeId: string | null) {
  showBatchMoveModal.value = false;
  const ids = Array.from(selection.selectedIds.value);
  if (ids.length === 0) return;
  await ws.batchMoveChaptersToVolume(ids, targetVolumeId);
  if (ws.currentBook && targetVolumeId) {
    ui.expandOutlineVolume(ws.currentBook.id, targetVolumeId);
  }
  selection.exit();
}

// ---------- Row Menus ----------
function buildBookOutlineMenuItems(item: BookOutlineMeta, isMobileMenu: boolean): ContextMenuEntry[] {
  const scope: OutlineScope = { book: { outlineId: item.id } };
  const title = `总纲 · ${item.title}`;
  const items: ContextMenuEntry[] = [];
  if (!isMobileMenu) {
    items.push({
      id: "bo-open",
      label: "打开总纲",
      icon: BookOpen,
      action: () => openOutline(scope, `book:${item.id}`, title, item.id),
    });
  }
  items.push(
    {
      id: "bo-rename",
      label: "重命名总纲",
      icon: Pencil,
      action: () => startRenameOutline(item),
    },
    {
      id: "bo-snapshots",
      label: "历史快照",
      icon: History,
      action: () => openOutlineSnapshots(scope, title),
    },
    {
      id: "bo-export",
      label: "导出大纲",
      icon: Upload,
      action: () => exportSingleOutline(scope, title),
    },
    { type: "divider" },
    {
      id: "bo-delete",
      label: "删除总纲",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteOutline(item),
    },
  );
  return items;
}

function buildVolumeOutlineMenuItems(vol: VolumeMeta, isMobileMenu: boolean): ContextMenuEntry[] {
  const scope: OutlineScope = { volume: { volumeId: vol.id } };
  const title = `卷纲 · ${vol.title}`;
  const items: ContextMenuEntry[] = [];
  if (!isMobileMenu) {
    items.push({
      id: "vo-open",
      label: "打开卷纲",
      icon: FolderOpen,
      action: () => openOutline(scope, `vol:${vol.id}`, title, vol.id),
    });
  }
  items.push(
    {
      id: "vo-snapshots",
      label: "历史快照",
      icon: History,
      action: () => openOutlineSnapshots(scope, title),
    },
    {
      id: "vo-export",
      label: "导出大纲",
      icon: Upload,
      action: () => exportSingleOutline(scope, title),
    },
    { type: "divider" },
    {
      id: "vo-clear",
      label: "清空卷纲内容",
      icon: Eraser,
      danger: true,
      action: () => handleClearScopedOutline(scope, title),
    },
  );
  return items;
}

function buildChapterOutlineMenuItems(ch: ChapterMeta, isMobileMenu: boolean): ContextMenuEntry[] {
  const scope: OutlineScope = { chapter: { chapterId: ch.id } };
  const title = `章纲 · ${ch.title}`;
  const items: ContextMenuEntry[] = [];
  if (!isMobileMenu) {
    items.push({
      id: "co-open",
      label: "打开章纲",
      icon: FileText,
      action: () => openOutline(scope, `chap:${ch.id}`, title, ch.id),
    });
  }
  if (ws.orderedVolumes.length > 0 || ch.volumeId !== null) {
    items.push({
      id: "co-move-vol",
      label: "移至分卷",
      icon: FolderInput,
      action: () => {
        moveTargetChapter.value = ch;
      },
    });
  }
  items.push(
    {
      id: "co-snapshots",
      label: "历史快照",
      icon: History,
      action: () => openOutlineSnapshots(scope, title),
    },
    {
      id: "co-export",
      label: "导出大纲",
      icon: Upload,
      action: () => exportSingleOutline(scope, title),
    },
    { type: "divider" },
    {
      id: "co-clear",
      label: "清空章纲内容",
      icon: Eraser,
      danger: true,
      action: () => handleClearScopedOutline(scope, title),
    },
  );
  return items;
}

function handleBookOutlineContextMenu(event: MouseEvent, item: BookOutlineMeta) {
  if (ui.isMobileViewport || selection.active.value || sortMode.value) {
    event.preventDefault();
    return;
  }
  menuTargetKey.value = `book:${item.id}`;
  ctxMenu.open(event, buildBookOutlineMenuItems(item, false));
}

function openBookOutlineMobileMenu(event: MouseEvent, item: BookOutlineMeta) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  menuTargetKey.value = `book:${item.id}`;
  ctxMenu.toggleNearElement(el, buildBookOutlineMenuItems(item, true), { align: "right" });
  if (!ctxMenu.menu) menuTargetKey.value = null;
}

function handleVolumeOutlineContextMenu(event: MouseEvent, vol: VolumeMeta) {
  if (ui.isMobileViewport || selection.active.value || sortMode.value) {
    event.preventDefault();
    return;
  }
  menuTargetKey.value = `vol:${vol.id}`;
  ctxMenu.open(event, buildVolumeOutlineMenuItems(vol, false));
}

function openVolumeOutlineMobileMenu(event: MouseEvent, vol: VolumeMeta) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  menuTargetKey.value = `vol:${vol.id}`;
  ctxMenu.toggleNearElement(el, buildVolumeOutlineMenuItems(vol, true), { align: "right" });
  if (!ctxMenu.menu) menuTargetKey.value = null;
}

function handleChapterOutlineContextMenu(event: MouseEvent, ch: ChapterMeta) {
  if (ui.isMobileViewport || selection.active.value || sortMode.value) {
    event.preventDefault();
    return;
  }
  menuTargetKey.value = `chap:${ch.id}`;
  ctxMenu.open(event, buildChapterOutlineMenuItems(ch, false));
}

function openChapterOutlineMobileMenu(event: MouseEvent, ch: ChapterMeta) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  menuTargetKey.value = `chap:${ch.id}`;
  ctxMenu.toggleNearElement(el, buildChapterOutlineMenuItems(ch, true), { align: "right" });
  if (!ctxMenu.menu) menuTargetKey.value = null;
}

function handleBookOutlinePointerDown(event: PointerEvent, item: BookOutlineMeta) {
  if (selection.active.value) return;
  if (ui.isMobileViewport && !sortMode.value) {
    selection.onItemPointerDown(event, item.id);
    return;
  }
  if (!sortMode.value) {
    bookOutlineDrag.startPointerTrack(event, item.id, item.title);
  }
}

function handleVolumePointerDown(event: PointerEvent, vol: VolumeMeta) {
  if (selection.active.value) return;
  if (ui.isMobileViewport && !sortMode.value) {
    selection.onItemPointerDown(event, vol.id);
    return;
  }
  if (!sortMode.value) {
    catalogDrag.startPointerTrack(event, "volume", vol.id, vol.title, null);
  }
}

function handleChapterPointerDown(event: PointerEvent, ch: ChapterMeta) {
  if (selection.active.value) return;
  if (ui.isMobileViewport && !sortMode.value) {
    selection.onItemPointerDown(event, ch.id);
    return;
  }
  if (!sortMode.value) {
    catalogDrag.startPointerTrack(event, "chapter", ch.id, ch.title, ch.volumeId);
  }
}

defineExpose({
  enterSelectionMode,
  enterSortMode,
  exitActiveMode,
  openImportOutlines,
  openExportAllOutlines,
});
</script>

<template>
  <div class="side-panel">
    <!-- Fixed-height Top Bar: seamlessly switches to Root Drop Target (0px layout shift) or Sort Mode bar -->
    <div
      v-if="
        activeGroup === 'chapter' &&
        catalogDrag.dragSession.value?.active &&
        catalogDrag.dragSession.value.kind === 'chapter' &&
        catalogDrag.dragSession.value.sourceVolumeId !== null
      "
      data-drop-kind="root-zone"
      data-drop-id="__root__"
      class="panel-head head-root-drop"
      :class="{
        mobile: ui.isMobileViewport,
        'drop-inside': catalogDrag.isDropState('root-zone', '__root__', 'inside'),
      }"
    >
      <span>拖至此处移出分卷（无卷直属）</span>
    </div>

    <div v-else-if="sortMode" class="panel-head head-mode-bar" :class="{ mobile: ui.isMobileViewport }">
      <span class="mode-label">按住右侧抓手拖动排序</span>
      <button class="mode-done-btn" @click="sortMode = false">
        <Check :size="14" />
        <span>完成</span>
      </button>
    </div>

    <div v-else class="panel-head" :class="{ mobile: ui.isMobileViewport }">
      <span class="panel-title">大纲</span>
      <div class="head-actions">
        <button
          v-if="ui.isMobileViewport"
          class="mobile-head-btn primary"
          :title="createButtonTitle"
          @click="openCreateModal"
        >
          <Plus :size="14" />
          <span>新建</span>
        </button>
        <template v-else>
          <button class="tiny-btn" :title="createButtonTitle" @click="openCreateModal">
            <Plus :size="15" />
          </button>
          <button class="tiny-btn" title="大纲更多操作" @click.stop="openDesktopMoreMenu($event)">
            <MoreHorizontal :size="15" />
          </button>
        </template>
      </div>
    </div>

    <!-- Wrapping 3-Group Tabs -->
    <div class="group-tabs">
      <button
        class="group-tab"
        :class="{ active: activeGroup === 'book' }"
        @click="activeGroup = 'book'"
      >
        <span>总纲</span>
        <span class="tab-cnt">{{ ws.orderedBookOutlines.length }}</span>
      </button>
      <button
        class="group-tab"
        :class="{ active: activeGroup === 'volume' }"
        @click="activeGroup = 'volume'"
      >
        <span>卷纲</span>
        <span class="tab-cnt">{{ ws.orderedVolumes.length }}</span>
      </button>
      <button
        class="group-tab"
        :class="{ active: activeGroup === 'chapter' }"
        @click="activeGroup = 'chapter'"
      >
        <span>章纲</span>
        <span class="tab-cnt">{{ chapterTotalCount }}</span>
      </button>
    </div>

    <div ref="treeRef" class="outline-tree">
      <!-- Book Outlines -->
      <template v-if="activeGroup === 'book'">
        <div v-if="ws.orderedBookOutlines.length === 0" class="muted-empty">
          暂无总纲，点击右上角新建作品总纲。
        </div>
        <div
          v-for="item in ws.orderedBookOutlines"
          :key="item.id"
          :data-drag-item-id="item.id"
          role="button"
          tabindex="0"
          class="outline-row"
          :class="{
            active: isActiveOutline(`book:${item.id}`),
            selected: selection.active.value && selection.isSelected(item.id),
            'is-menu-target': menuTargetKey === `book:${item.id}`,
            dragging: bookOutlineDrag.isDragging(item.id),
            'drop-before': bookOutlineDrag.isDropState(item.id, 'before'),
            'drop-after': bookOutlineDrag.isDropState(item.id, 'after'),
          }"
          @pointerdown="handleBookOutlinePointerDown($event, item)"
          @pointermove="selection.onItemPointerMove($event)"
          @pointerup="selection.onItemPointerEnd($event)"
          @pointercancel="selection.onItemPointerEnd($event)"
          @click="
            renamingOutlineId !== item.id &&
              openOutline(
                { book: { outlineId: item.id } },
                `book:${item.id}`,
                `总纲 · ${item.title}`,
                item.id,
              )
          "
          @dblclick="!selection.active.value && !sortMode && renamingOutlineId !== item.id && startRenameOutline(item)"
          @contextmenu="handleBookOutlineContextMenu($event, item)"
        >
          <div v-if="renamingOutlineId === item.id" class="rename-box" @click.stop @pointerdown.stop>
            <input
              ref="renameInputRef"
              v-model="renameDraft"
              type="text"
              class="rename-input"
              @keyup.enter="submitRenameOutline(item)"
              @keyup.esc="cancelRenameOutline"
            />
            <button class="mini-icon-btn" title="保存" @click="submitRenameOutline(item)">
              <Check :size="13" />
            </button>
            <button class="mini-icon-btn" title="取消" @click="cancelRenameOutline">
              <X :size="13" />
            </button>
          </div>
          <template v-else>
            <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(item.id) }">
              <CheckSquare v-if="selection.isSelected(item.id)" :size="15" />
              <Square v-else :size="15" />
            </span>
            <BookOpen v-else :size="14" class="row-icon" />
            <span class="row-text" :title="item.title">{{ item.title }}</span>
            <button
              v-if="sortMode"
              type="button"
              class="drag-handle-btn"
              title="按住拖动排序"
              @click.stop
              @pointerdown.stop="bookOutlineDrag.startPointerTrack($event, item.id, item.title, { fromHandle: true })"
            >
              <GripVertical :size="15" />
            </button>
            <button
              v-else-if="ui.isMobileViewport && !selection.active.value"
              type="button"
              class="row-more-btn"
              title="总纲操作"
              @pointerdown.stop
              @click.stop="openBookOutlineMobileMenu($event, item)"
            >
              <MoreVertical :size="14" />
            </button>
          </template>
        </div>
      </template>

      <!-- Volume Outlines -->
      <template v-else-if="activeGroup === 'volume'">
        <div v-if="ws.orderedVolumes.length === 0" class="muted-empty">
          暂无分卷，点击右上角新建分卷并编辑卷纲。
        </div>
        <div
          v-for="vol in ws.orderedVolumes"
          :key="vol.id"
          data-drop-kind="volume"
          :data-drop-id="vol.id"
          role="button"
          tabindex="0"
          class="outline-row"
          :class="{
            active: isActiveOutline(`vol:${vol.id}`),
            selected: selection.active.value && selection.isSelected(vol.id),
            'is-menu-target': menuTargetKey === `vol:${vol.id}`,
            dragging: catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.id === vol.id,
            'drop-before': catalogDrag.isDropState('volume', vol.id, 'before'),
            'drop-after': catalogDrag.isDropState('volume', vol.id, 'after'),
          }"
          @pointerdown="handleVolumePointerDown($event, vol)"
          @pointermove="selection.onItemPointerMove($event)"
          @pointerup="selection.onItemPointerEnd($event)"
          @pointercancel="selection.onItemPointerEnd($event)"
          @click="
            openOutline({ volume: { volumeId: vol.id } }, `vol:${vol.id}`, `卷纲 · ${vol.title}`, vol.id)
          "
          @contextmenu="handleVolumeOutlineContextMenu($event, vol)"
        >
          <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(vol.id) }">
            <CheckSquare v-if="selection.isSelected(vol.id)" :size="15" />
            <Square v-else :size="15" />
          </span>
          <FolderOpen v-else :size="14" class="row-icon" />
          <span class="row-text" :title="vol.title">{{ vol.title }}</span>
          <button
            v-if="sortMode"
            type="button"
            class="drag-handle-btn"
            title="按住拖动分卷排序"
            @click.stop
            @pointerdown.stop="catalogDrag.startPointerTrack($event, 'volume', vol.id, vol.title, null, { fromHandle: true })"
          >
            <GripVertical :size="15" />
          </button>
          <button
            v-else-if="ui.isMobileViewport && !selection.active.value"
            type="button"
            class="row-more-btn"
            title="卷纲操作"
            @pointerdown.stop
            @click.stop="openVolumeOutlineMobileMenu($event, vol)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>
      </template>

      <!-- Chapter Outlines -->
      <template v-else>
        <div v-if="chapterTotalCount === 0" class="muted-empty">
          暂无章节，点击右上角新建章节并编辑章纲。
        </div>

        <div
          v-for="ch in ws.rootChapters"
          :key="ch.id"
          data-drop-kind="chapter"
          :data-drop-id="ch.id"
          role="button"
          tabindex="0"
          class="outline-row"
          :class="{
            active: isActiveOutline(`chap:${ch.id}`),
            selected: selection.active.value && selection.isSelected(ch.id),
            'is-menu-target': menuTargetKey === `chap:${ch.id}`,
            dragging: catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.id === ch.id,
            'drop-before': catalogDrag.isDropState('chapter', ch.id, 'before'),
            'drop-after': catalogDrag.isDropState('chapter', ch.id, 'after'),
          }"
          @pointerdown="handleChapterPointerDown($event, ch)"
          @pointermove="selection.onItemPointerMove($event)"
          @pointerup="selection.onItemPointerEnd($event)"
          @pointercancel="selection.onItemPointerEnd($event)"
          @click="
            openOutline({ chapter: { chapterId: ch.id } }, `chap:${ch.id}`, `章纲 · ${ch.title}`, ch.id)
          "
          @contextmenu="handleChapterOutlineContextMenu($event, ch)"
        >
          <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(ch.id) }">
            <CheckSquare v-if="selection.isSelected(ch.id)" :size="15" />
            <Square v-else :size="15" />
          </span>
          <FileText v-else :size="14" class="row-icon" />
          <span class="row-text" :title="ch.title">{{ ch.title }}</span>
          <button
            v-if="sortMode"
            type="button"
            class="drag-handle-btn"
            title="按住拖动排序"
            @click.stop
            @pointerdown.stop="catalogDrag.startPointerTrack($event, 'chapter', ch.id, ch.title, null, { fromHandle: true })"
          >
            <GripVertical :size="15" />
          </button>
          <button
            v-else-if="ui.isMobileViewport && !selection.active.value"
            type="button"
            class="row-more-btn"
            title="章纲操作"
            @pointerdown.stop
            @click.stop="openChapterOutlineMobileMenu($event, ch)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>

        <template v-for="vol in ws.orderedVolumes" :key="`chgrp-${vol.id}`">
          <div
            v-if="ws.chaptersInVolume(vol.id).length > 0 || sortMode"
            data-drop-kind="volume"
            :data-drop-id="vol.id"
            role="button"
            tabindex="0"
            class="sub-vol-header"
            :class="{ 'drop-inside': catalogDrag.isDropState('volume', vol.id, 'inside') }"
            @click="toggleVolumeCollapse(vol.id)"
          >
            <button
              v-if="selection.active.value && volumeChapterIds(vol.id).length > 0"
              type="button"
              class="vol-select-btn"
              :class="{
                checked:
                  selection.isGroupFullySelected(volumeChapterIds(vol.id)) ||
                  selection.isGroupPartiallySelected(volumeChapterIds(vol.id)),
              }"
              title="全选或取消本卷章纲"
              @pointerdown.stop
              @click.stop="selection.toggleGroup(volumeChapterIds(vol.id))"
            >
              <CheckSquare v-if="selection.isGroupFullySelected(volumeChapterIds(vol.id))" :size="15" />
              <MinusSquare v-else-if="selection.isGroupPartiallySelected(volumeChapterIds(vol.id))" :size="15" />
              <Square v-else :size="15" />
            </button>
            <ChevronRight v-if="isVolumeCollapsed(vol.id)" :size="14" class="vol-chevron" />
            <ChevronDown v-else :size="14" class="vol-chevron" />
            <span class="vol-title" :title="vol.title">{{ vol.title }}</span>
            <span class="vol-count">{{ ws.chaptersInVolume(vol.id).length }}</span>
          </div>

          <template v-if="!isVolumeCollapsed(vol.id)">
            <div
              v-for="ch in ws.chaptersInVolume(vol.id)"
              :key="ch.id"
              data-drop-kind="chapter"
              :data-drop-id="ch.id"
              role="button"
              tabindex="0"
              class="outline-row indented"
              :class="{
                active: isActiveOutline(`chap:${ch.id}`),
                selected: selection.active.value && selection.isSelected(ch.id),
                'is-menu-target': menuTargetKey === `chap:${ch.id}`,
                dragging:
                  catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.id === ch.id,
                'drop-before': catalogDrag.isDropState('chapter', ch.id, 'before'),
                'drop-after': catalogDrag.isDropState('chapter', ch.id, 'after'),
              }"
              @pointerdown="handleChapterPointerDown($event, ch)"
              @pointermove="selection.onItemPointerMove($event)"
              @pointerup="selection.onItemPointerEnd($event)"
              @pointercancel="selection.onItemPointerEnd($event)"
              @click="
                openOutline(
                  { chapter: { chapterId: ch.id } },
                  `chap:${ch.id}`,
                  `章纲 · ${ch.title}`,
                  ch.id,
                )
              "
              @contextmenu="handleChapterOutlineContextMenu($event, ch)"
            >
              <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(ch.id) }">
                <CheckSquare v-if="selection.isSelected(ch.id)" :size="15" />
                <Square v-else :size="15" />
              </span>
              <FileText v-else :size="14" class="row-icon" />
              <span class="row-text" :title="ch.title">{{ ch.title }}</span>
              <button
                v-if="sortMode"
                type="button"
                class="drag-handle-btn"
                title="按住拖动排序"
                @click.stop
                @pointerdown.stop="catalogDrag.startPointerTrack($event, 'chapter', ch.id, ch.title, vol.id, { fromHandle: true })"
              >
                <GripVertical :size="15" />
              </button>
              <button
                v-else-if="ui.isMobileViewport && !selection.active.value"
                type="button"
                class="row-more-btn"
                title="章纲操作"
                @pointerdown.stop
                @click.stop="openChapterOutlineMobileMenu($event, ch)"
              >
                <MoreVertical :size="14" />
              </button>
            </div>
          </template>
        </template>
      </template>
    </div>

    <ListBatchActionBar
      v-if="selection.active.value"
      :selected-count="selection.selectedCount.value"
      :all-selected="selection.isAllSelected(currentGroupAllIds)"
      :total-count="currentGroupAllIds.length"
      :actions="batchActions"
      @toggle-all="selection.toggleAll(currentGroupAllIds)"
      @exit="selection.exit()"
    />

    <CreateItemModal
      v-if="createModalKind"
      :kind="createModalKind"
      :subtitle-hint="createSubtitleHint"
      @close="createModalKind = null"
      @submit="handleCreateSubmit"
    />

    <MoveToVolumeModal
      v-if="moveTargetChapter"
      :chapter-title="moveTargetChapter.title"
      :current-volume-id="moveTargetChapter.volumeId"
      :volumes="ws.orderedVolumes"
      @close="moveTargetChapter = null"
      @select="handleSelectTargetVolume"
    />

    <BatchMoveVolumeModal
      v-if="showBatchMoveModal"
      :volumes="ws.orderedVolumes"
      :selected-count="selection.selectedCount.value"
      title="批量移至分卷"
      @confirm="handleBatchMoveChapters"
      @close="showBatchMoveModal = false"
    />

    <!-- Floating Drag Ghost Pill -->
    <Teleport to="body">
      <div
        v-if="bookOutlineDrag.dragSession.value?.active"
        class="outline-drag-ghost"
        :style="{
          left: `${bookOutlineDrag.dragSession.value.x + 12}px`,
          top: `${bookOutlineDrag.dragSession.value.y + 10}px`,
        }"
      >
        <BookOpen :size="13" />
        <span>{{ bookOutlineDrag.dragSession.value.label }}</span>
      </div>
      <div
        v-else-if="catalogDrag.dragSession.value?.active"
        class="outline-drag-ghost"
        :style="{
          left: `${catalogDrag.dragSession.value.x + 12}px`,
          top: `${catalogDrag.dragSession.value.y + 10}px`,
        }"
      >
        <FolderOpen v-if="catalogDrag.dragSession.value.kind === 'volume'" :size="13" />
        <FileText v-else :size="13" />
        <span>{{ catalogDrag.dragSession.value.title }}</span>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.side-panel {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
}

.panel-head {
  height: 40px;
  padding: 0 10px 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
  box-sizing: border-box;
}

.panel-head.mobile {
  height: 46px;
}

.panel-head.head-mode-bar {
  background: var(--accent-soft);
}

.panel-head.head-root-drop {
  justify-content: center;
  border-bottom: 1.5px dashed var(--border-strong);
  background: var(--bg-canvas);
  font-size: 12px;
  color: var(--text-secondary);
}

.panel-head.head-root-drop.drop-inside {
  border-bottom-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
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

.panel-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.tiny-btn {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.tiny-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.mobile-head-btn {
  min-height: 32px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  font-size: 12.5px;
  font-weight: 500;
  background: var(--accent-soft);
  color: var(--accent);
}

.group-tabs {
  display: flex;
  gap: 6px;
  padding: 8px 10px 6px;
  flex-shrink: 0;
}

.group-tab {
  flex: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  height: 28px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.group-tab:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.group-tab.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.tab-cnt {
  font-size: 10.5px;
  opacity: 0.72;
}

.outline-tree {
  flex: 1;
  overflow-y: auto;
  padding: 4px 8px 14px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.muted-empty {
  padding: 18px 8px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
}

.sub-vol-header {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 34px;
  padding: 4px 8px;
  margin-top: 4px;
  border-radius: var(--radius-sm);
  color: var(--text-primary);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
  user-select: none;
  transition: background var(--transition-fast);
}

.sub-vol-header:hover {
  background: var(--bg-hover);
}

.sub-vol-header.drop-inside {
  background: var(--accent-soft);
  box-shadow: inset 0 0 0 1.5px var(--accent);
}

.vol-chevron {
  flex-shrink: 0;
  color: var(--text-muted);
}

.vol-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.vol-count {
  font-size: 11px;
  color: var(--text-muted);
  font-weight: 400;
}

.outline-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 7px;
  min-height: 34px;
  padding: 5px 8px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
  -webkit-touch-callout: none;
  transition: background-color 120ms ease;
}

.outline-row.indented {
  padding-left: 22px;
}

.outline-row:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.outline-row.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 500;
}

.outline-row.selected {
  background: var(--accent-soft);
}

.outline-row.is-menu-target {
  background: var(--bg-hover) !important;
  transition: none !important;
}

.outline-row.dragging {
  opacity: 0.42;
}

.outline-row.drop-before::before,
.outline-row.drop-after::after {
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

.outline-row.drop-before::before {
  top: -1px;
}

.outline-row.drop-after::after {
  bottom: -1px;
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

.row-icon {
  flex-shrink: 0;
  opacity: 0.78;
}

.row-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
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

.rename-box {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 4px;
}

.rename-input {
  flex: 1;
  min-width: 0;
  height: 26px;
  padding: 0 7px;
  border-radius: 4px;
  border: 1px solid var(--accent);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 12.5px;
}

.mini-icon-btn {
  width: 24px;
  height: 24px;
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.mini-icon-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

@media (max-width: 767px) {
  .outline-tree {
    gap: 5px;
  }

  .sub-vol-header,
  .outline-row {
    min-height: 40px;
    font-size: 14px;
  }
}
</style>

<style>
.outline-drag-ghost {
  position: fixed;
  z-index: 9999;
  pointer-events: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 220px;
  padding: 6px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--accent);
  box-shadow: var(--shadow-popover);
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
</style>
