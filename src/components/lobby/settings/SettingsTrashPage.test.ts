import { createRenderer, defineComponent, h, nextTick, ref } from "vue";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SettingsTrashPage from "@/components/lobby/settings/SettingsTrashPage.vue";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => false,
  api: {},
}));

interface MiniNode {
  tag?: string;
  props: Record<string, unknown>;
  children: MiniNode[];
  parent: MiniNode | null;
}

function createNoopMount() {
  const teleportBody: MiniNode = { tag: "body", props: {}, children: [], parent: null };
  const renderer = createRenderer<MiniNode, MiniNode>({
    createElement: (tag) => ({ tag, props: {}, children: [], parent: null }),
    createText: () => ({ props: {}, children: [], parent: null }),
    createComment: () => ({ props: {}, children: [], parent: null }),
    setText: () => {},
    setElementText: () => {},
    querySelector: () => teleportBody,
    insert: (child, parent, anchor) => {
      child.parent = parent;
      const idx = anchor ? parent.children.indexOf(anchor) : -1;
      if (idx >= 0) parent.children.splice(idx, 0, child);
      else parent.children.push(child);
    },
    remove: (child) => {
      if (!child.parent) return;
      const idx = child.parent.children.indexOf(child);
      if (idx >= 0) child.parent.children.splice(idx, 1);
      child.parent = null;
    },
    parentNode: (node) => node.parent,
    nextSibling: (node) => {
      if (!node.parent) return null;
      const idx = node.parent.children.indexOf(node);
      return idx >= 0 ? (node.parent.children[idx + 1] ?? null) : null;
    },
    patchProp: (el, key, _prev, next) => {
      el.props[key] = next;
    },
  });

  return function mountTrashPage() {
    const busyEvents: boolean[] = [];
    const pageRef = ref<InstanceType<typeof SettingsTrashPage> | null>(null);
    const pinia = createPinia();
    setActivePinia(pinia);

    const Host = defineComponent({
      setup() {
        return () =>
          h(SettingsTrashPage, {
            ref: pageRef,
            onBusyChange: (busy: boolean) => {
              busyEvents.push(busy);
            },
          });
      },
    });

    const container: MiniNode = { tag: "div", props: {}, children: [], parent: null };
    const app = renderer.createApp(Host);
    app.use(pinia);
    app.mount(container);

    return {
      container,
      busyEvents,
      pageRef,
      ws: useWorkspaceStore(),
      dialog: useDialogStore(),
      unmount: () => app.unmount(),
    };
  };
}

function findNodesByClass(root: MiniNode, cls: string): MiniNode[] {
  const result: MiniNode[] = [];
  const walk = (node: MiniNode) => {
    const raw = String(node.props.class ?? "");
    if (raw.split(/\s+/).includes(cls)) result.push(node);
    for (const child of node.children) walk(child);
  };
  walk(root);
  return result;
}

describe("SettingsTrashPage busy-change lock & failure recovery", () => {
  const mountTrashPage = createNoopMount();

  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("emits busy-change true while emptying trash and releases on completion, skipping when cancelled", async () => {
    const { busyEvents, pageRef, ws, dialog, unmount } = mountTrashPage();
    ws.trashItems = [
      {
        schemaVersion: 1,
        id: "t1",
        kind: "chapter",
        title: "第一章",
        bookId: "b1",
        bookTitle: "测试作品",
        deletedAt: "2026-12-28T00:00:00Z",
      },
    ];
    await nextTick();

    let resolveEmpty!: () => void;
    const emptySpy = vi.spyOn(ws, "emptyTrash").mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          resolveEmpty = resolve;
        }),
    );

    // Cancelled confirmation should not lock or invoke emptyTrash
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false);
    await pageRef.value?.handleEmpty();
    expect(emptySpy).not.toHaveBeenCalled();
    expect(pageRef.value?.isBusy()).toBe(false);

    // Confirmed empty transitions busy true -> false
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    const pending = pageRef.value?.handleEmpty();
    await nextTick();
    await nextTick();
    expect(pageRef.value?.isBusy()).toBe(true);
    expect(busyEvents).toContain(true);

    resolveEmpty();
    await pending;
    await nextTick();
    expect(pageRef.value?.isBusy()).toBe(false);
    expect(busyEvents[busyEvents.length - 1]).toBe(false);

    unmount();
  });

  it("releases busy lock and reports error when restore or purge fails, and resets on unmount", async () => {
    const { container, busyEvents, pageRef, ws, dialog, unmount } = mountTrashPage();
    ws.trashItems = [
      {
        schemaVersion: 1,
        id: "t2",
        kind: "note",
        title: "设定笔记",
        bookId: "b1",
        bookTitle: "测试作品",
        deletedAt: "2026-12-28T00:00:00Z",
      },
    ];
    await nextTick();

    const setErrorSpy = vi.spyOn(ws, "setError");
    vi.spyOn(ws, "restoreTrashItem").mockRejectedValueOnce(new Error("disk busy"));

    const restoreBtn = findNodesByClass(container, "restore-btn")[0];
    expect(restoreBtn).toBeDefined();
    const onClick = restoreBtn.props.onClick as (() => Promise<void>) | undefined;
    await onClick?.();
    await nextTick();

    expect(setErrorSpy).toHaveBeenCalledTimes(1);
    expect(pageRef.value?.isBusy()).toBe(false);
    expect(busyEvents[busyEvents.length - 1]).toBe(false);

    // Purge failure also releases lock
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    vi.spyOn(ws, "purgeTrashItem").mockRejectedValueOnce(new Error("permission denied"));
    const purgeBtn = findNodesByClass(container, "purge-btn")[0];
    const onPurgeClick = purgeBtn.props.onClick as (() => Promise<void>) | undefined;
    await onPurgeClick?.();
    await nextTick();

    expect(setErrorSpy).toHaveBeenCalledTimes(2);
    expect(pageRef.value?.isBusy()).toBe(false);

    // Unmount emits final busy-change(false)
    const countBeforeUnmount = busyEvents.length;
    unmount();
    expect(busyEvents.length).toBeGreaterThan(countBeforeUnmount);
    expect(busyEvents[busyEvents.length - 1]).toBe(false);
  });
});
