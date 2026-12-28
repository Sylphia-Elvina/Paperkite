import { computed, ref, watch } from "vue";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  PendingSyncAction,
  PendingSyncItemDetail,
  PendingSyncItemSummary,
} from "@/types/models";
import { computeLineDiffResult, type DiffLine } from "@/utils/diff";
import { formatErrorMessage } from "@/utils/error";

export interface DisplayDiffRow {
  kind: "line" | "fold";
  type?: DiffLine["type"];
  text?: string;
  foldedCount?: number;
}

export function actionLabel(action: PendingSyncAction): string {
  switch (action) {
    case "add":
      return "新增";
    case "modify":
      return "修改";
    case "delete":
      return "删除";
    case "merge":
      return "合并";
    case "conflict":
      return "冲突";
  }
}

export function formatSyncBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function useSyncPreviewModal(options: { onOpenConflicts?: () => void } = {}) {
  const sync = useSyncStore();
  const ws = useWorkspaceStore();
  const dialog = useDialogStore();
  const operationLock = useOperationLockStore();

  const selectedRelPath = ref<string | null>(null);
  const detail = ref<PendingSyncItemDetail | null>(null);
  const detailLoading = ref(false);
  const detailError = ref<string | null>(null);
  const onlyChangedLines = ref(true);
  const actionBusy = ref(false);
  const actionError = ref<string | null>(null);

  let detailSeq = 0;

  const summary = computed(() => sync.pendingPlan);
  const isDetailView = computed(() => selectedRelPath.value !== null);

  const selectedItem = computed<PendingSyncItemSummary | null>(() => {
    if (!selectedRelPath.value || !summary.value) return null;
    return summary.value.items.find((item) => item.relPath === selectedRelPath.value) ?? null;
  });

  const diffResult = computed(() => {
    if (!detail.value || detail.value.isBinary) {
      return { lines: [] as DiffLine[], degraded: false };
    }
    return computeLineDiffResult(detail.value.localContent, detail.value.remoteContent);
  });

  const displayDiffRows = computed<DisplayDiffRow[]>(() => {
    const lines = diffResult.value.lines;
    if (!onlyChangedLines.value) {
      return lines.map((line) => ({ kind: "line", type: line.type, text: line.text }));
    }

    const hasChanges = lines.some((l) => l.type !== "same");
    if (!hasChanges) {
      return lines.map((line) => ({ kind: "line", type: line.type, text: line.text }));
    }

    const contextRadius = 3;
    const visible = new Array<boolean>(lines.length).fill(false);
    for (let i = 0; i < lines.length; i += 1) {
      if (lines[i].type !== "same") {
        const start = Math.max(0, i - contextRadius);
        const end = Math.min(lines.length - 1, i + contextRadius);
        for (let j = start; j <= end; j += 1) {
          visible[j] = true;
        }
      }
    }

    const rows: DisplayDiffRow[] = [];
    let hiddenRun = 0;
    for (let i = 0; i < lines.length; i += 1) {
      if (visible[i]) {
        if (hiddenRun > 0) {
          rows.push({ kind: "fold", foldedCount: hiddenRun });
          hiddenRun = 0;
        }
        rows.push({ kind: "line", type: lines[i].type, text: lines[i].text });
      } else {
        hiddenRun += 1;
      }
    }
    if (hiddenRun > 0) {
      rows.push({ kind: "fold", foldedCount: hiddenRun });
    }
    return rows;
  });

  watch(
    () => summary.value?.planId,
    () => {
      detailSeq += 1;
      selectedRelPath.value = null;
      detail.value = null;
      detailError.value = null;
      detailLoading.value = false;
    },
  );

  async function openItemDetail(item: PendingSyncItemSummary) {
    if (actionBusy.value) return;
    selectedRelPath.value = item.relPath;
    detail.value = null;
    detailError.value = null;
    detailLoading.value = true;
    onlyChangedLines.value = true;

    const seq = ++detailSeq;
    try {
      const res = await sync.loadPendingItemDetail(item.relPath);
      if (seq !== detailSeq || selectedRelPath.value !== item.relPath) return;
      detail.value = res;
    } catch (err) {
      if (seq !== detailSeq || selectedRelPath.value !== item.relPath) return;
      detailError.value = formatErrorMessage(err, "加载变更详情失败");
    } finally {
      if (seq === detailSeq) {
        detailLoading.value = false;
      }
    }
  }

  function retryLoadDetail() {
    if (selectedItem.value) {
      void openItemDetail(selectedItem.value);
    }
  }

  function backToList() {
    if (actionBusy.value) return;
    detailSeq += 1;
    selectedRelPath.value = null;
    detail.value = null;
    detailError.value = null;
    detailLoading.value = false;
  }

  async function handleApply() {
    if (actionBusy.value || !summary.value) return;
    actionBusy.value = true;
    actionError.value = null;
    try {
      const flushed = await ws.flushPendingSaves();
      if (!flushed) {
        actionError.value = "当前存在未保存成功的修改，请先重试保存后再应用同步";
        return;
      }

      const result = await operationLock.runLocked(
        {
          title: "正在应用云端同步变更",
          detail: "正在校验文件完整性、创建同步前快照并写入本地工作区，请稍候…",
        },
        async () => sync.commitPendingPlan(),
      );

      if (!result) return;

      if (result.status === "stale") {
        detailSeq += 1;
        selectedRelPath.value = null;
        detail.value = null;
        detailError.value = null;
        detailLoading.value = false;
        ws.showToast("云端内容已更新，正在重新获取最新变更清单");
        const refreshed = await sync.refreshPendingPlanAfterStale();
        if (refreshed.status === "completed") {
          ws.showToast(refreshed.report.message);
          if (refreshed.report.conflictsCreated > 0) {
            options.onOpenConflicts?.();
          }
        }
        return;
      }

      ws.showToast(result.report.message);
      if (result.report.conflictsCreated > 0) {
        options.onOpenConflicts?.();
      }
    } catch (err) {
      actionError.value = formatErrorMessage(err, "应用云端同步变更失败");
    } finally {
      actionBusy.value = false;
    }
  }

  async function handleExportZip() {
    if (actionBusy.value || !summary.value) return;
    const ok = await dialog.confirm({
      title: "另存云端变更并切换为仅手动同步",
      message:
        "将把本次待同步的云端变更打包为可读 .zip 文件另存至指定位置，不会改动本地工作区或云端文件。\n\n另存完成后将自动关闭 WebDAV 自动同步、切换为仅手动同步（保留服务器配置），避免后台自动同步再次弹窗。确认继续吗？",
      confirmText: "选择保存位置",
    });
    if (!ok) return;

    actionBusy.value = true;
    actionError.value = null;
    try {
      const res = await sync.exportPendingPlanZip();
      if (res.saved && !res.cancelled) {
        ws.showToast(`已另存云端变更包（${res.itemCount} 项），并已切换为仅手动同步`);
      }
    } catch (err) {
      actionError.value = formatErrorMessage(err, "导出云端变更包失败");
    } finally {
      actionBusy.value = false;
    }
  }

  async function handleCancel() {
    if (actionBusy.value) return;
    const ok = await dialog.confirm({
      title: "取消本次同步并切换为仅手动同步",
      message:
        "本次云端变更不会写入本地工作区，本地所有稿件保持原样。\n\n为避免后台自动同步再次弹出确认窗口，取消后将自动关闭 WebDAV 自动同步、切换为仅手动同步（保留服务器配置，随时可在同步设置中重新开启）。确认取消吗？",
      confirmText: "确认取消同步",
      danger: true,
    });
    if (!ok) return;

    actionBusy.value = true;
    actionError.value = null;
    try {
      await sync.cancelPendingPlan(true);
      ws.showToast("已取消本次云端同步，并切换为仅手动同步");
    } catch (err) {
      actionError.value = formatErrorMessage(err, "取消同步失败");
    } finally {
      actionBusy.value = false;
    }
  }

  function handleHeaderClose() {
    if (actionBusy.value) return;
    void handleCancel();
  }

  function handleBackPress(): boolean {
    if (actionBusy.value) return true;
    if (isDetailView.value) {
      backToList();
      return true;
    }
    void handleCancel();
    return true;
  }

  return {
    summary,
    selectedRelPath,
    selectedItem,
    isDetailView,
    detail,
    detailLoading,
    detailError,
    onlyChangedLines,
    actionBusy,
    actionError,
    diffResult,
    displayDiffRows,
    openItemDetail,
    retryLoadDetail,
    backToList,
    handleApply,
    handleExportZip,
    handleCancel,
    handleHeaderClose,
    handleBackPress,
    isBusy: () => actionBusy.value,
  };
}
