// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SettingsSyncMaintenancePage from "@/components/lobby/settings/SettingsSyncMaintenancePage.vue";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createComponentGlobal,
  createDeferred,
  createTestPinia,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: {},
}));

describe("SettingsSyncMaintenancePage sync pause & confirm guards", () => {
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
    let activeDialogs = 0;
    try {
      while (wrappers.length > 0) {
        wrappers.pop()?.unmount();
      }
      activeDialogs = getActiveDialogCount();
    } finally {
      vi.restoreAllMocks();
      resetDialogEnvironment();
    }
    expect(activeDialogs).toBe(0);
  });

  function mountPage() {
    const pinia = createTestPinia();
    const sync = useSyncStore(pinia);
    const ws = useWorkspaceStore(pinia);
    const dialog = useDialogStore(pinia);
    const operationLock = useOperationLockStore(pinia);

    sync.config = {
      enabled: true,
      provider: "webdav",
      endpoint: "https://dav.example.com/dav",
      remoteBasePath: "PaperkiteTest",
      username: "user",
      hasPassword: true,
      autoSync: true,
      syncOnTyping: false,
      confirmBeforePull: true,
      debounceSecs: 15,
      minIntervalSecs: 60,
      device: {
        schemaVersion: 1,
        deviceId: "dev-1",
        deviceName: "测试设备",
        platform: "windows",
      },
      lastSyncedAt: null,
      lastRev: 0,
    };

    const wrapper = track(
      mount(SettingsSyncMaintenancePage, {
        global: createComponentGlobal(pinia),
        attachTo: document.body,
      }),
    );
    return { wrapper, sync, ws, dialog, operationLock };
  }

  function findButtonByText(wrapper: VueWrapper<any>, label: string) {
    const btn = wrapper.findAll("button").find((b) => b.text().includes(label));
    expect(btn).toBeDefined();
    return btn!;
  }

  it("pauses auto-sync while prune/reset confirmations are open and resumes after cancel", async () => {
    const { wrapper, sync, dialog } = mountPage();
    const pruneSpy = vi.spyOn(sync, "pruneRemoteBlobs").mockResolvedValue({
      scanned: 0,
      referenced: 0,
      deleted: 0,
      freedBytes: 0,
      skippedRecent: 0,
      skippedUnknownTime: 0,
      failed: 0,
      graceHours: 24,
      prunedTombstones: 0,
    });
    const resetSpy = vi.spyOn(sync, "resetSyncBaseline").mockResolvedValue();

    // 1. Prune remote blobs
    const pruneConfirm = createDeferred<boolean>();
    const confirmSpy = vi.spyOn(dialog, "confirm").mockReturnValueOnce(pruneConfirm.promise);
    expect(sync.autoSyncPaused).toBe(false);

    await findButtonByText(wrapper, "清理历史对象").trigger("click");
    await nextTick();
    expect(sync.autoSyncPaused).toBe(true);

    pruneConfirm.resolve(false);
    await flushPromises();
    expect(sync.autoSyncPaused).toBe(false);
    expect(pruneSpy).not.toHaveBeenCalled();

    // 2. Reset local baseline
    const resetConfirm = createDeferred<boolean>();
    confirmSpy.mockReturnValueOnce(resetConfirm.promise);

    await findButtonByText(wrapper, "重置同步基线").trigger("click");
    await nextTick();
    expect(sync.autoSyncPaused).toBe(true);

    resetConfirm.resolve(false);
    await flushPromises();
    expect(sync.autoSyncPaused).toBe(false);
    expect(resetSpy).not.toHaveBeenCalled();
  });

  it("aborts maintenance action with toast and releases pause when sync starts during confirmation", async () => {
    const { wrapper, sync, ws, dialog } = mountPage();
    const pruneSpy = vi.spyOn(sync, "pruneRemoteBlobs").mockResolvedValue({
      scanned: 0,
      referenced: 0,
      deleted: 0,
      freedBytes: 0,
      skippedRecent: 0,
      skippedUnknownTime: 0,
      failed: 0,
      graceHours: 24,
      prunedTombstones: 0,
    });
    const resetSpy = vi.spyOn(sync, "resetSyncBaseline").mockResolvedValue();
    const toastSpy = vi.spyOn(ws, "showToast").mockImplementation(() => {});

    // Prune flow
    const pruneConfirm = createDeferred<boolean>();
    const confirmSpy = vi.spyOn(dialog, "confirm").mockReturnValueOnce(pruneConfirm.promise);
    await findButtonByText(wrapper, "清理历史对象").trigger("click");
    await nextTick();
    expect(sync.autoSyncPaused).toBe(true);

    sync.syncing = true;
    pruneConfirm.resolve(true);
    await flushPromises();

    expect(pruneSpy).not.toHaveBeenCalled();
    expect(toastSpy).toHaveBeenCalledWith(expect.stringContaining("正在执行同步或关键操作"));
    expect(sync.autoSyncPaused).toBe(false);

    // Reset baseline flow
    sync.syncing = false;
    await nextTick();
    toastSpy.mockClear();
    const resetConfirm = createDeferred<boolean>();
    confirmSpy.mockReturnValueOnce(resetConfirm.promise);
    await findButtonByText(wrapper, "重置同步基线").trigger("click");
    await nextTick();
    expect(sync.autoSyncPaused).toBe(true);

    sync.syncing = true;
    resetConfirm.resolve(true);
    await flushPromises();

    expect(resetSpy).not.toHaveBeenCalled();
    expect(toastSpy).toHaveBeenCalledWith(expect.stringContaining("正在执行同步或关键操作"));
    expect(sync.autoSyncPaused).toBe(false);
  });

  it("releases auto-sync pause when unmounted while confirmation dialog is open", async () => {
    const { wrapper, sync, dialog } = mountPage();
    const pruneSpy = vi.spyOn(sync, "pruneRemoteBlobs").mockResolvedValue({
      scanned: 0,
      referenced: 0,
      deleted: 0,
      freedBytes: 0,
      skippedRecent: 0,
      skippedUnknownTime: 0,
      failed: 0,
      graceHours: 24,
      prunedTombstones: 0,
    });

    const confirmDeferred = createDeferred<boolean>();
    vi.spyOn(dialog, "confirm").mockReturnValueOnce(confirmDeferred.promise);

    await findButtonByText(wrapper, "清理历史对象").trigger("click");
    await nextTick();
    expect(sync.autoSyncPaused).toBe(true);

    unmountTracked(wrapper);
    expect(sync.autoSyncPaused).toBe(false);

    // Late confirmation after unmount must not invoke maintenance API or leave pause unbalanced
    confirmDeferred.resolve(true);
    await flushPromises();
    expect(pruneSpy).not.toHaveBeenCalled();
    expect(sync.autoSyncPaused).toBe(false);
  });
});
