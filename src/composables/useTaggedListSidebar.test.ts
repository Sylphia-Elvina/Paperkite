import { computed, effectScope, nextTick, reactive, ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useTaggedListSidebar } from "@/composables/useTaggedListSidebar";

interface MockItem {
  id: string;
  name: string;
  tags: string[];
}

const mockUi = reactive({
  isMobileViewport: false,
});

const mockWs = {
  setError: vi.fn(),
  showToast: vi.fn(),
};

const mockDialog = {
  confirm: vi.fn<() => Promise<boolean>>().mockResolvedValue(true),
};

const mockCtxMenu = reactive({
  menu: null as null | { x: number; y: number; items: unknown[] },
  open: vi.fn((_event: MouseEvent, items: unknown[]) => {
    mockCtxMenu.menu = { x: 0, y: 0, items };
  }),
  toggleNearElement: vi.fn((_el: HTMLElement | null, items: unknown[]) => {
    mockCtxMenu.menu = mockCtxMenu.menu ? null : { x: 0, y: 0, items };
  }),
});

let capturedReorderHandler: ((nextVisibleIds: string[]) => Promise<void>) | null = null;
let lastSuppressedClick = false;
let lastDragDisabled: (() => boolean) | undefined;

vi.mock("@/stores/ui", () => ({
  useUiStore: () => mockUi,
}));
vi.mock("@/stores/workspace", () => ({
  useWorkspaceStore: () => mockWs,
}));
vi.mock("@/stores/dialog", () => ({
  useDialogStore: () => mockDialog,
}));
vi.mock("@/stores/contextMenu", () => ({
  useContextMenuStore: () => mockCtxMenu,
}));
vi.mock("@/stores/operationLock", () => ({
  useOperationLockStore: () => ({
    runLocked: async <T,>(_opts: unknown, task: () => Promise<T>) => task(),
  }),
}));
vi.mock("@/composables/useListDragReorder", () => ({
  useListDragReorder: (opts: {
    onReorder: (nextVisibleIds: string[]) => Promise<void>;
    isDisabled?: () => boolean;
  }) => {
    capturedReorderHandler = opts.onReorder;
    lastDragDisabled = opts.isDisabled;
    return {
      dragSession: ref(null),
      startPointerTrack: vi.fn(),
      isDragging: () => false,
      isDropState: () => false,
      consumeSuppressedClick: () => {
        const val = lastSuppressedClick;
        lastSuppressedClick = false;
        return val;
      },
    };
  },
}));

function setupSidebar(initialItems?: MockItem[]) {
  const items = ref<MockItem[]>(
    initialItems ?? [
      { id: "1", name: "角色甲", tags: ["人物"] },
      { id: "2", name: "地点乙", tags: ["地点"] },
      { id: "3", name: "角色丙", tags: ["人物"] },
      { id: "4", name: "无标签项", tags: [] },
    ],
  );
  const tagOrder = ref<string[]>(["地点", "人物"]);
  const tagGroupRef = ref("__all__");
  const filterRef = ref("");

  const activeTagGroup = computed({
    get: () => tagGroupRef.value,
    set: (v: string) => {
      tagGroupRef.value = v;
    },
  });
  const filterText = computed({
    get: () => filterRef.value,
    set: (v: string) => {
      filterRef.value = v;
    },
  });

  const callbacks = {
    onOpen: vi.fn(),
    onReorder: vi.fn<(nextAll: string[]) => Promise<void>>().mockResolvedValue(undefined),
    onImport: vi.fn(),
    onExportAll: vi.fn(),
    onExportBatch: vi.fn(),
    onBatchUpdateTags: vi.fn().mockResolvedValue(undefined),
    onBatchDelete: vi.fn().mockResolvedValue(undefined),
    buildRowMenuItems: vi.fn(() => []),
    onCreate: vi.fn().mockResolvedValue("new-id"),
    onAfterCreate: vi.fn(),
  };

  const scope = effectScope();
  const sidebar = scope.run(() =>
    useTaggedListSidebar<MockItem>({
      idPrefix: "ent",
      itemLabel: "设定",
      getItems: () => items.value,
      getSavedTagOrder: () => tagOrder.value,
      activeTagGroup,
      filterText,
      getDisplayName: (item) => item.name || "无标题",
      matchesQuery: (item, q) =>
        item.name.toLowerCase().includes(q) || item.tags.some((t) => t.toLowerCase().includes(q)),
      ...callbacks,
    }),
  )!;

  return { scope, sidebar, items, tagGroupRef, filterRef, callbacks };
}

describe("useTaggedListSidebar", () => {
  beforeEach(() => {
    mockUi.isMobileViewport = false;
    mockWs.setError.mockClear();
    mockWs.showToast.mockClear();
    mockDialog.confirm.mockReset().mockResolvedValue(true);
    mockCtxMenu.menu = null;
    mockCtxMenu.open.mockClear();
    mockCtxMenu.toggleNearElement.mockClear();
    capturedReorderHandler = null;
    lastSuppressedClick = false;
    lastDragDisabled = undefined;
  });

  it("computes ordered tags, untagged count, and filters items by tag group and query", () => {
    const { scope, sidebar, tagGroupRef, filterRef } = setupSidebar();

    expect(sidebar.orderedTags.value).toEqual([
      { name: "地点", count: 1 },
      { name: "人物", count: 2 },
    ]);
    expect(sidebar.allTagNames.value).toEqual(["地点", "人物"]);
    expect(sidebar.untaggedCount.value).toBe(1);
    expect(sidebar.visibleIds.value).toEqual(["1", "2", "3", "4"]);

    tagGroupRef.value = "__untagged__";
    expect(sidebar.visibleIds.value).toEqual(["4"]);

    tagGroupRef.value = "人物";
    expect(sidebar.visibleIds.value).toEqual(["1", "3"]);

    filterRef.value = "丙";
    expect(sidebar.isSearchFiltering.value).toBe(true);
    expect(sidebar.visibleIds.value).toEqual(["3"]);

    sidebar.handleTagDeleted("人物");
    expect(tagGroupRef.value).toBe("__all__");

    scope.stop();
  });

  it("prunes invalid selections when visible items change and handles mode transitions", async () => {
    const { scope, sidebar, tagGroupRef, filterRef } = setupSidebar();

    sidebar.enterSelectionMode();
    sidebar.selection.toggle("1");
    sidebar.selection.toggle("2");
    expect(sidebar.selection.selectedCount.value).toBe(2);

    tagGroupRef.value = "人物";
    await nextTick();
    expect(sidebar.selection.selectedIds.value.has("1")).toBe(true);
    expect(sidebar.selection.selectedIds.value.has("2")).toBe(false);

    filterRef.value = "角色";
    sidebar.enterSortMode();
    expect(mockWs.showToast).toHaveBeenCalledWith("请先清空筛选关键词再调整顺序");
    expect(sidebar.sortMode.value).toBe(false);

    filterRef.value = "";
    sidebar.enterSortMode();
    expect(sidebar.selection.active.value).toBe(false);
    expect(sidebar.sortMode.value).toBe(true);
    expect(sidebar.exitActiveMode()).toBe(true);
    expect(sidebar.sortMode.value).toBe(false);
    expect(sidebar.exitActiveMode()).toBe(false);

    scope.stop();
  });

  it("reorders subset within global list and forwards errors to ws.setError", async () => {
    const { scope, tagGroupRef, callbacks } = setupSidebar();
    tagGroupRef.value = "人物";

    expect(lastDragDisabled?.()).toBe(false);
    await capturedReorderHandler?.(["3", "1"]);
    expect(callbacks.onReorder).toHaveBeenCalledWith(["3", "2", "1", "4"]);

    callbacks.onReorder.mockRejectedValueOnce(new Error("save failed"));
    await capturedReorderHandler?.(["3", "1"]);
    expect(mockWs.setError).toHaveBeenCalledTimes(1);

    scope.stop();
  });

  it("clears menuTargetId when context menu closes and handles batch actions with error reporting", async () => {
    const { scope, sidebar, callbacks } = setupSidebar();

    sidebar.handleOpenMobileMenu({ currentTarget: {} } as MouseEvent, {
      id: "1",
      name: "角色甲",
      tags: ["人物"],
    });
    expect(sidebar.menuTargetId.value).toBe("1");
    await nextTick();
    mockCtxMenu.menu = null;
    await nextTick();
    expect(sidebar.menuTargetId.value).toBeNull();

    sidebar.enterSelectionMode();
    sidebar.selection.toggle("1");
    await sidebar.handleBatchTagConfirm({ mode: "add", tags: ["标签一"] });
    expect(callbacks.onBatchUpdateTags).toHaveBeenCalledWith(["1"], "add", ["标签一"]);
    expect(sidebar.selection.active.value).toBe(false);

    sidebar.enterSelectionMode();
    sidebar.selection.toggle("2");
    callbacks.onBatchDelete.mockRejectedValueOnce(new Error("delete failed"));
    await sidebar.handleBatchDelete();
    expect(callbacks.onBatchDelete).toHaveBeenCalledWith(["2"]);
    expect(mockWs.setError).toHaveBeenCalledTimes(1);

    scope.stop();
  });

  it("opens items on row click unless suppressed or in sort mode, and runs create callbacks", async () => {
    const { scope, sidebar, callbacks } = setupSidebar();

    sidebar.handleRowClick("1");
    expect(callbacks.onOpen).toHaveBeenCalledWith("1");

    lastSuppressedClick = true;
    sidebar.handleRowClick("2");
    expect(callbacks.onOpen).toHaveBeenCalledTimes(1);

    sidebar.enterSortMode();
    sidebar.handleRowClick("3");
    expect(callbacks.onOpen).toHaveBeenCalledTimes(1);

    await sidebar.handleCreateSubmit({ kind: "entity", title: "新设定", tags: ["标签一"] });
    expect(callbacks.onCreate).toHaveBeenCalledWith({
      kind: "entity",
      title: "新设定",
      tags: ["标签一"],
    });
    expect(callbacks.onAfterCreate).toHaveBeenCalledWith("new-id");
    expect(callbacks.onOpen).toHaveBeenCalledWith("new-id");

    scope.stop();
  });
});
