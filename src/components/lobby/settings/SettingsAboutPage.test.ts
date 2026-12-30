// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SettingsAboutPage from "@/components/lobby/settings/SettingsAboutPage.vue";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type { UpdateCheckResult } from "@/types/models";
import {
  createComponentGlobal,
  createTestPinia,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";

const apiMocks = vi.hoisted(() => ({
  checkAppUpdate: vi.fn(),
  downloadAndInstallUpdate: vi.fn(),
  openExternalUrl: vi.fn(),
}));

const unlistenMock = vi.hoisted(() => vi.fn());
const listenMock = vi.hoisted(() => vi.fn(async () => unlistenMock));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMocks,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: listenMock,
}));

function makeAvailableUpdate(): UpdateCheckResult {
  return {
    currentVersion: "0.9.0",
    latestVersion: "1.0.0",
    hasUpdate: true,
    status: "update_available",
    releaseUrl: "https://github.com/Sylphia-Elvina/Paperkite/releases/tag/v1.0.0",
    downloadUrl:
      "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.0/Paperkite_1.0.0_x64-setup.exe",
    assetName: "Paperkite_1.0.0_x64-setup.exe",
    publishedAt: "2026-12-28T00:00:00Z",
    releaseNotes: "修复若干问题",
  };
}

describe("SettingsAboutPage Windows auto-update locks", () => {
  const wrappers: Array<VueWrapper<any>> = [];

  function track<T extends VueWrapper<any>>(w: T): T {
    wrappers.push(w);
    return w;
  }

  beforeEach(() => {
    vi.clearAllMocks();
    apiMocks.checkAppUpdate.mockReset().mockResolvedValue(makeAvailableUpdate());
    apiMocks.downloadAndInstallUpdate.mockReset().mockResolvedValue(undefined);
    apiMocks.openExternalUrl.mockReset().mockResolvedValue(undefined);
    listenMock.mockReset().mockResolvedValue(unlistenMock);
    unlistenMock.mockReset();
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

  async function mountWithAvailableUpdate() {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore(pinia);
    const sync = useSyncStore(pinia);
    const operationLock = useOperationLockStore(pinia);
    const busyEvents: boolean[] = [];

    const wrapper = track(
      mount(SettingsAboutPage, {
        props: {
          appInfo: {
            name: "Paperkite",
            version: "0.9.0",
            platform: "windows",
            schemaVersion: 1,
            rustBackendReady: true,
            workspacePath: "F:/TestWorkspace",
          },
          onBusyChange: (busy: boolean) => {
            busyEvents.push(busy);
          },
        },
        global: createComponentGlobal(pinia),
        attachTo: document.body,
      }),
    );

    const checkBtn = wrapper.findAll("button").find((b) => b.text().includes("检查更新"));
    expect(checkBtn).toBeDefined();
    await checkBtn!.trigger("click");
    await flushPromises();

    const installBtn = wrapper
      .findAll("button")
      .find((b) => b.text().includes("立即更新（自动覆盖安装）"));
    expect(installBtn).toBeDefined();

    return { wrapper, ws, sync, operationLock, busyEvents, installBtn: installBtn! };
  }

  it("blocks Windows auto-update when sync.syncing is true without invoking downloadAndInstallUpdate", async () => {
    const { wrapper, sync, operationLock, installBtn } = await mountWithAvailableUpdate();
    sync.syncing = true;

    await installBtn.trigger("click");
    await flushPromises();

    expect(apiMocks.downloadAndInstallUpdate).not.toHaveBeenCalled();
    expect(wrapper.find(".update-status.is-error").text()).toContain("正在执行云端同步");
    expect(operationLock.isLocked).toBe(false);
    expect(sync.autoSyncPaused).toBe(false);
  });

  it("keeps operationLock and autoSyncPaused active after downloadAndInstallUpdate succeeds", async () => {
    const { ws, sync, operationLock, busyEvents, installBtn } = await mountWithAvailableUpdate();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    const toastSpy = vi.spyOn(ws, "showToast").mockImplementation(() => {});
    apiMocks.downloadAndInstallUpdate.mockResolvedValueOnce(undefined);

    await installBtn.trigger("click");
    await flushPromises();
    await nextTick();

    expect(apiMocks.downloadAndInstallUpdate).toHaveBeenCalledWith(
      "https://github.com/Sylphia-Elvina/Paperkite/releases/download/v1.0.0/Paperkite_1.0.0_x64-setup.exe",
      "Paperkite_1.0.0_x64-setup.exe",
    );
    expect(operationLock.isLocked).toBe(true);
    expect(sync.autoSyncPaused).toBe(true);
    expect(operationLock.activeLock?.detail).toContain("即将自动重启完成更新");
    expect(toastSpy).toHaveBeenCalledWith(expect.stringContaining("正在自动覆盖更新并重启"));
    expect(unlistenMock).toHaveBeenCalledTimes(1);
    expect(busyEvents.at(-1)).toBe(true);
  });

  it("releases operationLock, autoSyncPaused, and emits busy-change(false) when downloadAndInstallUpdate fails", async () => {
    const { wrapper, ws, sync, operationLock, busyEvents, installBtn } =
      await mountWithAvailableUpdate();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    apiMocks.downloadAndInstallUpdate.mockRejectedValueOnce(new Error("安装包校验失败"));

    await installBtn.trigger("click");
    await flushPromises();
    await nextTick();

    expect(operationLock.isLocked).toBe(false);
    expect(sync.autoSyncPaused).toBe(false);
    expect(busyEvents).toContain(true);
    expect(busyEvents.at(-1)).toBe(false);
    expect(unlistenMock).toHaveBeenCalledTimes(1);
    expect(wrapper.find(".update-status.is-error").text()).toContain("安装包校验失败");
  });
});
