// @vitest-environment happy-dom
import { nextTick } from "vue";
import { createPinia, setActivePinia } from "pinia";
import { mount } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SettingsTrashPage from "@/components/lobby/settings/SettingsTrashPage.vue";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => false,
  api: {},
}));

describe("SettingsTrashPage busy-change lock & failure recovery", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    document.body.innerHTML = "";
  });

  afterEach(() => {
    vi.restoreAllMocks();
    document.body.innerHTML = "";
  });

  function mountTrashPage() {
    const pinia = createPinia();
    setActivePinia(pinia);
    const events: boolean[] = [];
    const wrapper = mount(SettingsTrashPage, {
      props: {
        onBusyChange: (busy: boolean) => {
          events.push(busy);
        },
      },
      global: { plugins: [pinia] },
      attachTo: document.body,
    });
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

    wrapper.unmount();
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
    const setErrorSpy = vi.spyOn(ws, "setError");
    vi.spyOn(ws, "restoreTrashItem").mockRejectedValueOnce(new Error("disk busy"));

    await wrapper.find(".restore-btn").trigger("click");
    await nextTick();

    expect(setErrorSpy).toHaveBeenCalledTimes(1);
    expect(vm.isBusy()).toBe(false);
    expect(busyEvents().at(-1)).toBe(false);

    // Purge failure also releases lock
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    vi.spyOn(ws, "purgeTrashItem").mockRejectedValueOnce(new Error("permission denied"));
    await wrapper.find(".purge-btn").trigger("click");
    await nextTick();

    expect(setErrorSpy).toHaveBeenCalledTimes(2);
    expect(vm.isBusy()).toBe(false);

    // Unmount emits final busy-change(false)
    const countBeforeUnmount = busyEvents().length;
    wrapper.unmount();
    expect(busyEvents().length).toBeGreaterThan(countBeforeUnmount);
    expect(busyEvents().at(-1)).toBe(false);
  });
});
