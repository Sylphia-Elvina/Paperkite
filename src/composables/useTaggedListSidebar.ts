import { computed, ref, watch, type WritableComputedRef } from "vue";
import { ArrowUpDown, Download, ListChecks, Tag, Trash2, Upload } from "@lucide/vue";
import type { BatchTagMode } from "@/components/workspace/BatchTagModal.vue";
import type { CreateModalPayload } from "@/components/workspace/CreateItemModal.vue";
import type { BatchActionItem } from "@/components/workspace/ListBatchActionBar.vue";
import { useListDragReorder } from "@/composables/useListDragReorder";
import { useListSelection } from "@/composables/useListSelection";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { reorderSubsetInGlobalList, resolveSubsetMoveIndices } from "@/utils/listReorder";
import { computeOrderedTags } from "@/utils/tags";

export interface TaggedListItemBase {
  id: string;
  tags: string[];
}

export interface UseTaggedListSidebarOptions<T extends TaggedListItemBase> {
  /** Prefix for context menu and batch action IDs (e.g. "ent", "note"). */
  idPrefix: string;
  /** Singular Chinese label used in menu entries and confirm dialogs. */
  itemLabel: string;
  /** Source items in persisted global order. */
  getItems: () => T[];
  /** Persisted custom tag ordering for the current book. */
  getSavedTagOrder: () => string[];
  /** Active tag filter ("__all__", "__untagged__", or tag name). */
  activeTagGroup: WritableComputedRef<string>;
  /** Search filter text. */
  filterText: WritableComputedRef<string>;
  /** Display title for drag ghost and dialogs. */
  getDisplayName: (item: T) => string;
  /** Keyword matcher receiving trimmed lowercase query string. */
  matchesQuery: (item: T, query: string) => boolean;
  /** Opens item detail tab or mobile detail route. */
  onOpen: (id: string) => void;
  /** Persists reordered global item IDs. */
  onReorder: (nextAllIds: string[]) => Promise<void>;
  /** Opens import flow for this item category. */
  onImport: () => void;
  /** Opens export flow for all items in this category. */
  onExportAll: () => void;
  /** Optional extra entries injected into the desktop/more dropdown menu. */
  extraMoreItems?: () => ContextMenuEntry[];
  /** Opens export flow for currently selected IDs. */
  onExportBatch: (ids: string[]) => void;
  /** Persists batch tag updates for selected IDs. */
  onBatchUpdateTags: (ids: string[], mode: BatchTagMode, tags: string[]) => Promise<void>;
  /** Persists batch deletion for selected IDs. */
  onBatchDelete: (ids: string[]) => Promise<void>;
  /** Builds desktop or mobile row context menu items. */
  buildRowMenuItems: (item: T, mobile: boolean) => ContextMenuEntry[];
  /** Optional creation handler returning the newly saved item ID. */
  onCreate?: (payload: CreateModalPayload) => Promise<string | null | undefined>;
  /** Optional hook executed right before opening a newly created item. */
  onAfterCreate?: (id: string) => void;
  /** Optional desktop header more-menu width (default 176). */
  desktopMenuWidth?: number;
}

export function useTaggedListSidebar<T extends TaggedListItemBase>(
  options: UseTaggedListSidebarOptions<T>,
) {
  const ui = useUiStore();
  const ws = useWorkspaceStore();
  const dialog = useDialogStore();
  const ctxMenu = useContextMenuStore();
  const operationLock = useOperationLockStore();

  const showTagManager = ref(false);
  const showCreateModal = ref(false);
  const showBatchTagModal = ref(false);
  const sortMode = ref(false);
  const menuTargetId = ref<string | null>(null);
  const listRef = ref<HTMLElement | null>(null);

  watch(
    () => ctxMenu.menu,
    (menu) => {
      if (!menu) menuTargetId.value = null;
    },
  );

  const isSearchFiltering = computed(() => options.filterText.value.trim().length > 0);

  const selection = useListSelection({
    longPressEnabled: () => ui.isMobileViewport && !sortMode.value,
  });

  const orderedTags = computed(() =>
    computeOrderedTags(options.getItems(), options.getSavedTagOrder()),
  );

  const allTagNames = computed(() => orderedTags.value.map((tag) => tag.name));

  const untaggedCount = computed(
    () => options.getItems().filter((item) => item.tags.length === 0).length,
  );

  const filteredItems = computed(() => {
    const query = options.filterText.value.trim().toLowerCase();
    const activeGroup = options.activeTagGroup.value;
    return options.getItems().filter((item) => {
      if (activeGroup === "__untagged__") {
        if (item.tags.length > 0) return false;
      } else if (activeGroup !== "__all__") {
        if (!item.tags.includes(activeGroup)) return false;
      }
      if (!query) return true;
      return options.matchesQuery(item, query);
    });
  });

  const visibleIds = computed(() => filteredItems.value.map((item) => item.id));

  watch(visibleIds, (ids) => {
    selection.pruneToValid(ids);
  });

  const {
    dragSession,
    startPointerTrack,
    isDragging,
    isDropState,
    consumeSuppressedClick,
  } = useListDragReorder<string>({
    listRef,
    getOrderedIds: () => filteredItems.value.map((item) => item.id),
    isDisabled: () =>
      selection.active.value || isSearchFiltering.value || filteredItems.value.length <= 1,
    disableTouchBodyDrag: () => true,
    onReorder: async (nextVisibleIds) => {
      const allIds = options.getItems().map((item) => item.id);
      const currentVisibleIds = filteredItems.value.map((item) => item.id);
      const move = resolveSubsetMoveIndices(currentVisibleIds, nextVisibleIds);
      if (!move) return;
      const nextAll = reorderSubsetInGlobalList(allIds, currentVisibleIds, move[0], move[1]);
      try {
        await options.onReorder(nextAll);
      } catch (err) {
        ws.setError(err);
      }
    },
  });

  function enterSelectionMode() {
    sortMode.value = false;
    selection.enter();
  }

  function enterSortMode() {
    if (isSearchFiltering.value) {
      ws.showToast("请先清空筛选关键词再调整顺序");
      return;
    }
    selection.exit();
    sortMode.value = true;
  }

  function exitActiveMode(): boolean {
    if (showBatchTagModal.value) {
      showBatchTagModal.value = false;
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

  function openDesktopMoreMenu(event: MouseEvent) {
    const btn = event.currentTarget as HTMLElement | null;
    const prefix = options.idPrefix;
    const label = options.itemLabel;
    const extra = options.extraMoreItems?.() ?? [];
    ctxMenu.toggleNearElement(
      btn,
      [
        {
          id: `${prefix}-import`,
          label: `导入${label}`,
          icon: Download,
          action: () => options.onImport(),
        },
        {
          id: `${prefix}-export-all`,
          label: `导出${label}`,
          icon: Upload,
          disabled: options.getItems().length === 0,
          action: () => options.onExportAll(),
        },
        ...extra,
        { type: "divider" },
        {
          id: `${prefix}-batch-select`,
          label: "批量选择",
          icon: ListChecks,
          disabled: filteredItems.value.length === 0,
          action: () => enterSelectionMode(),
        },
        {
          id: `${prefix}-sort-mode`,
          label: "调整顺序",
          icon: ArrowUpDown,
          disabled: isSearchFiltering.value || filteredItems.value.length <= 1,
          action: () => enterSortMode(),
        },
      ],
      { align: "right", menuWidth: options.desktopMenuWidth ?? 176 },
    );
  }

  function handleRowPointerDown(event: PointerEvent, item: T) {
    if (selection.active.value) return;
    if (ui.isMobileViewport && !sortMode.value) {
      selection.onItemPointerDown(event, item.id);
      return;
    }
    if (!sortMode.value) {
      startPointerTrack(event, item.id, options.getDisplayName(item));
    }
  }

  function handleRowClick(id: string) {
    if (consumeSuppressedClick() || selection.shouldSuppressClick()) return;
    if (sortMode.value) return;
    if (selection.active.value) {
      selection.toggle(id);
      return;
    }
    options.onOpen(id);
  }

  function handleTagDeleted(tag: string) {
    if (options.activeTagGroup.value === tag) {
      options.activeTagGroup.value = "__all__";
    }
  }

  async function handleCreateSubmit(payload: CreateModalPayload) {
    showCreateModal.value = false;
    if (!options.onCreate) return;
    try {
      const savedId = await options.onCreate(payload);
      if (savedId) {
        options.onAfterCreate?.(savedId);
        options.onOpen(savedId);
      }
    } catch (err) {
      ws.setError(err);
    }
  }

  function handleItemContextMenu(event: MouseEvent, item: T) {
    if (ui.isMobileViewport || selection.active.value || sortMode.value) {
      event.preventDefault();
      return;
    }
    menuTargetId.value = item.id;
    ctxMenu.open(event, options.buildRowMenuItems(item, false));
  }

  function handleOpenMobileMenu(event: MouseEvent, item: T) {
    menuTargetId.value = item.id;
    ctxMenu.toggleNearElement(
      event.currentTarget as HTMLElement,
      options.buildRowMenuItems(item, true),
      { align: "right" },
    );
    if (!ctxMenu.menu) {
      menuTargetId.value = null;
    }
  }

  async function handleBatchTagConfirm(payload: { mode: BatchTagMode; tags: string[] }) {
    showBatchTagModal.value = false;
    const ids = Array.from(selection.selectedIds.value);
    if (ids.length === 0) return;
    try {
      await options.onBatchUpdateTags(ids, payload.mode, payload.tags);
      selection.exit();
    } catch (err) {
      ws.setError(err);
    }
  }

  async function handleBatchDelete() {
    const ids = Array.from(selection.selectedIds.value);
    if (ids.length === 0) return;
    const ok = await dialog.confirm({
      title: `批量删除${options.itemLabel}`,
      message: `确定将已选的 ${ids.length} 条${options.itemLabel}移入回收站吗？`,
      confirmText: "移入回收站",
      danger: true,
    });
    if (!ok) return;
    try {
      await operationLock.runLocked(
        {
          title: `正在将 ${ids.length} 条${options.itemLabel}移入回收站…`,
          delayMs: 180,
        },
        async () => {
          await options.onBatchDelete(ids);
          selection.exit();
        },
      );
    } catch (err) {
      ws.setError(err);
    }
  }

  const batchActions = computed<BatchActionItem[]>(() => [
    {
      id: `${options.idPrefix}-batch-tag`,
      label: "改标签",
      icon: Tag,
      onClick: () => {
        showBatchTagModal.value = true;
      },
    },
    {
      id: `${options.idPrefix}-batch-export`,
      label: "导出",
      icon: Upload,
      onClick: () => {
        if (selection.selectedCount.value === 0) return;
        options.onExportBatch(Array.from(selection.selectedIds.value));
      },
    },
    {
      id: `${options.idPrefix}-batch-delete`,
      label: "删除",
      icon: Trash2,
      danger: true,
      onClick: () => handleBatchDelete(),
    },
  ]);

  return {
    showTagManager,
    showCreateModal,
    showBatchTagModal,
    sortMode,
    menuTargetId,
    listRef,
    isSearchFiltering,
    selection,
    orderedTags,
    allTagNames,
    untaggedCount,
    filteredItems,
    visibleIds,
    dragSession,
    startPointerTrack,
    isDragging,
    isDropState,
    enterSelectionMode,
    enterSortMode,
    exitActiveMode,
    openDesktopMoreMenu,
    handleRowPointerDown,
    handleRowClick,
    handleTagDeleted,
    handleCreateSubmit,
    handleItemContextMenu,
    handleOpenMobileMenu,
    batchActions,
    handleBatchTagConfirm,
    handleBatchDelete,
  };
}
