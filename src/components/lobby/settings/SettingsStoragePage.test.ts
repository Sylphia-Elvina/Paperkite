// @vitest-environment jsdom
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SettingsStoragePage from "@/components/lobby/settings/SettingsStoragePage.vue";
import SettingsSelectRow from "@/components/lobby/settings/SettingsSelectRow.vue";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createDeferred,
  createTestPinia,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import type { SnapshotConfig } from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  getSnapshotConfig: vi.fn(),
  setSnapshotConfig: vi.fn(),
  getLogInfo: vi.fn(),
  clearLogs: vi.fn(),
  openWorkspaceFolder: vi.fn(),
  openLogsFolder: vi.fn(),
  writeClientLog: vi.fn(async () => {}),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMocks,
}));

describe("SettingsStoragePage auto-save and snapshot interval settings", () => {
  const wrappers: Array<VueWrapper<any>> = [];

  beforeEach(() => {
    vi.clearAllMocks();
    window.localStorage.clear();
    resetDialogEnvironment();
    apiMocks.getSnapshotConfig.mockResolvedValue({ schemaVersion: 1, autoIntervalMins: 5 });
    apiMocks.getLogInfo.mockResolvedValue({
      dirPath: "/tmp/logs",
      totalBytes: 0,
      maxTotalBytes: 4 * 1024 * 1024,
      fileCount: 0,
    });
  });

  afterEach(() => {
    while (wrappers.length > 0) {
      wrappers.pop()?.unmount();
    }
    vi.restoreAllMocks();
    resetDialogEnvironment();
  });

  function mountPage() {
    const pinia = createTestPinia();
    const busyEvents: boolean[] = [];
    const wrapper = mount(SettingsStoragePage, {
      props: {
        appInfo: {
          name: "Paperkite",
          version: "1.5.0",
          platform: "windows",
          schemaVersion: 1,
          rustBackendReady: true,
          workspacePath: "F:/ws",
        },
        onBusyChange: (busy: boolean) => busyEvents.push(busy),
      },
      global: { plugins: [pinia] },
      attachTo: document.body,
    });
    wrappers.push(wrapper);
    return {
      wrapper,
      ui: useUiStore(),
      ws: useWorkspaceStore(),
      busyEvents,
    };
  }

  it("loads snapshot config, updates local auto-save delay immediately, and persists snapshot interval with busy lock", async () => {
    const { wrapper, ui, ws, busyEvents } = mountPage();
    await flushPromises();

    expect(apiMocks.getSnapshotConfig).toHaveBeenCalledTimes(1);
    const selectRows = wrapper.findAllComponents(SettingsSelectRow);
    expect(selectRows).toHaveLength(2);

    const toastSpy = vi.spyOn(ws, "showToast");
    // Change local auto-save delay from default 2s to 1s
    selectRows[0].vm.$emit("update:modelValue", "1");
    await flushPromises();
    expect(ui.autoSaveDelaySecs).toBe(1);
    expect(ui.autoSaveDelayMs).toBe(1000);
    expect(toastSpy).toHaveBeenCalledWith("已将本地停笔自动保存调整为 1 秒");

    // Change snapshot auto interval from 5m to 0 (disabled) while tracking busy-change
    const saveDeferred = createDeferred<SnapshotConfig>();
    apiMocks.setSnapshotConfig.mockReturnValueOnce(saveDeferred.promise);
    selectRows[1].vm.$emit("update:modelValue", "0");
    await flushPromises();
    expect(busyEvents).toContain(true);
    expect(selectRows[1].props("disabled")).toBe(true);

    saveDeferred.resolve({ schemaVersion: 1, autoIntervalMins: 0 });
    await flushPromises();
    expect(apiMocks.setSnapshotConfig).toHaveBeenCalledWith(0);
    expect(busyEvents.at(-1)).toBe(false);
    expect(selectRows[1].props("modelValue")).toBe("0");
    expect(toastSpy).toHaveBeenCalledWith(
      "已关闭日常自动快照（手动与系统保护快照仍照常生效）",
    );
  });

  it("shows error notice and releases busy lock when setSnapshotConfig fails", async () => {
    const { wrapper, busyEvents } = mountPage();
    await flushPromises();

    apiMocks.setSnapshotConfig.mockRejectedValueOnce(new Error("配置文件写入失败"));
    const selectRows = wrapper.findAllComponents(SettingsSelectRow);
    selectRows[1].vm.$emit("update:modelValue", "15");
    await flushPromises();

    expect(busyEvents.at(-1)).toBe(false);
    expect(selectRows[1].props("modelValue")).toBe("5");
    expect(wrapper.text()).toContain("配置文件写入失败");
  });

  it("shows retry action on initial getSnapshotConfig failure, allows re-selecting 5m, and blocks concurrent saves", async () => {
    apiMocks.getSnapshotConfig.mockRejectedValueOnce(new Error("读取快照配置失败"));

    const { wrapper } = mountPage();
    await flushPromises();

    expect(wrapper.text()).toContain("读取快照配置失败");
    const retryBtn = wrapper.findAll("button").find((b) => b.text().includes("重试"));
    expect(retryBtn).toBeTruthy();

    // Even when initial load failed and local value stayed at 5, re-selecting 5m must still persist
    const saveDeferred = createDeferred<SnapshotConfig>();
    apiMocks.setSnapshotConfig.mockReturnValueOnce(saveDeferred.promise);
    const selectRows = wrapper.findAllComponents(SettingsSelectRow);
    selectRows[1].vm.$emit("update:modelValue", "5");
    await flushPromises();
    expect(apiMocks.setSnapshotConfig).toHaveBeenCalledTimes(1);
    expect(apiMocks.setSnapshotConfig).toHaveBeenCalledWith(5);

    // Concurrent emission while saving is ignored
    selectRows[1].vm.$emit("update:modelValue", "15");
    await flushPromises();
    expect(apiMocks.setSnapshotConfig).toHaveBeenCalledTimes(1);

    saveDeferred.resolve({ schemaVersion: 1, autoIntervalMins: 5 });
    await flushPromises();

    // Retry flow on a fresh mount with load error
    apiMocks.getSnapshotConfig.mockRejectedValueOnce(new Error("再次失败"));
    const second = mountPage();
    await flushPromises();
    const secondRetry = second.wrapper.findAll("button").find((b) => b.text().includes("重试"));
    expect(secondRetry).toBeTruthy();
    apiMocks.getSnapshotConfig.mockResolvedValueOnce({ schemaVersion: 1, autoIntervalMins: 15 });
    await secondRetry!.trigger("click");
    await flushPromises();
    expect(second.wrapper.findAllComponents(SettingsSelectRow)[1].props("modelValue")).toBe("15");
    expect(second.wrapper.text()).not.toContain("再次失败");
  });
});
