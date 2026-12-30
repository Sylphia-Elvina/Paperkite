// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SettingsTrashPage from "@/components/lobby/settings/SettingsTrashPage.vue";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createDeferred,
  createTestPinia,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => false,
  api: {},
}));

describe("SettingsTrashPage busy-change lock & failure recovery", () => {
  const wrappers: Array<VueWrapper<any>> = [];

  function track<T extends VueWrapper<any>>(w: T): T {
    wrappers.push(w);
    return w;
  }

  function unmountTracked(w: VueWrapper<any>) {
    w.unmount();
    const idx = wrappers.indexOf(w);
    if (idx >= 0) wrappers.splice(idx, 1);
  }

  beforeEach(() => {
    vi.clearAllMocks();
    resetDialogEnvironment();
  });

  afterEach(() => {
    while (wrappers.length > 0) {
      wrappers.pop()?.unmount();
    }
    vi.restoreAllMocks();
    resetDialogEnvironment();
  });

  function mountTrashPage() {
    const pinia = createTestPinia();
    const events: boolean[] = [];
    const wrapper = track(
      mount(SettingsTrashPage, {
        props: {
          onBusyChange: (busy: boolean) => {
            events.push(busy);
          },
        },
        global: { plugins: [pinia] },
        attachTo: document.body,
      }),
    );
    return {
      wrapper,
      ws: useWorkspaceStore(),
      dialog: useDialogStore(),
      busyEvents: () => events,
    };
  }

  it("emits busy-change true while emptying trash and releases on completion, skipping when cancelled", async () => {
    const { wrapper, ws, dialog, busyEvents } = mountTrashPage();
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

    const vm = wrapper.vm as unknown as {
      handleEmpty: () => Promise<void>;
      isBusy: () => boolean;
    };

    // Cancelled confirmation should not lock or invoke emptyTrash
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false);
    await vm.handleEmpty();
    expect(emptySpy).not.toHaveBeenCalled();
    expect(vm.isBusy()).toBe(false);

    // Confirmed empty transitions busy true -> false
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    const pending = vm.handleEmpty();
    await nextTick();
    await nextTick();
    expect(vm.isBusy()).toBe(true);
    expect(busyEvents()).toContain(true);

    resolveEmpty();
    await pending;
    await nextTick();
    expect(vm.isBusy()).toBe(false);
    expect(busyEvents().at(-1)).toBe(false);

    unmountTracked(wrapper);
  });

  it("releases busy lock and reports error when restore or purge fails, and resets on unmount", async () => {
    const { wrapper, ws, dialog, busyEvents } = mountTrashPage();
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

    const vm = wrapper.vm as unknown as { isBusy: () => boolean };
    const setErrorSpy = vi.spyOn(ws, "setError").mockImplementation(() => {});
    const restoreError = new Error("disk busy");
    vi.spyOn(ws, "restoreTrashItem").mockRejectedValueOnce(restoreError);

    await wrapper.find(".restore-btn").trigger("click");
    await flushPromises();

    expect(setErrorSpy).toHaveBeenCalledTimes(1);
    expect(setErrorSpy).toHaveBeenNthCalledWith(1, restoreError);
    expect(vm.isBusy()).toBe(false);
    expect(busyEvents().at(-1)).toBe(false);

    // Purge emits busy-change true -> false and reports exact error on failure
    const purgeError = new Error("permission denied");
    const purgeDeferred = createDeferred<void>();
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    vi.spyOn(ws, "purgeTrashItem").mockReturnValueOnce(purgeDeferred.promise);
    const countBeforePurge = busyEvents().length;

    await wrapper.find(".purge-btn").trigger("click");
    await flushPromises();
    expect(vm.isBusy()).toBe(true);
    expect(busyEvents().slice(countBeforePurge)).toEqual([true]);

    purgeDeferred.reject(purgeError);
    await flushPromises();

    expect(setErrorSpy).toHaveBeenCalledTimes(2);
    expect(setErrorSpy).toHaveBeenNthCalledWith(2, purgeError);
    expect(vm.isBusy()).toBe(false);
    expect(busyEvents().slice(countBeforePurge)).toEqual([true, false]);

    // Unmount emits final busy-change(false)
    const countBeforeUnmount = busyEvents().length;
    unmountTracked(wrapper);
    expect(busyEvents().length).toBeGreaterThan(countBeforeUnmount);
    expect(busyEvents().at(-1)).toBe(false);
  });
});
