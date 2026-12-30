import { computed, ref, watch } from "vue";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  PendingSyncAction,
  PendingSyncItemDetail,
  PendingSyncItemKind,
  PendingSyncItemSummary,
} from "@/types/models";
import { computeLineDiffResult, type DiffLine } from "@/utils/diff";
import { formatErrorMessage } from "@/utils/error";

export type PreviewCategoryKey = "all" | "chapter" | "entity" | "outline" | "note" | "other";

export interface PreviewCategoryTab {
  key: PreviewCategoryKey;
  label: string;
  count: number;
}

export interface PreviewCategoryStats {
  addCount: number;
  modifyCount: number;
  deleteCount: number;
  conflictCount: number;
}

export interface DisplayDiffRow {
  kind: "line" | "fold";
  type?: DiffLine["type"];
  text?: string;
  foldKey?: string;
  foldedCount?: number;
}

const CATEGORY_ORDER: ReadonlyArray<{ key: PreviewCategoryKey; label: string }> = [
  { key: "all", label: "全部" },
  { key: "chapter", label: "章节" },
  { key: "entity", label: "设定" },
  { key: "outline", label: "大纲" },
  { key: "note", label: "笔记" },
  { key: "other", label: "其他" },
];

export function itemCategory(kind: PendingSyncItemKind): Exclude<PreviewCategoryKey, "all"> {
  switch (kind) {
    case "chapter":
      return "chapter";
    case "entity":
      return "entity";
    case "outline":
      return "outline";
    case "note":
      return "note";
    default:
      return "other";
  }
}

export function displayActionKind(
  action: PendingSyncAction,
): Exclude<PendingSyncAction, "merge"> {
  return action === "merge" ? "modify" : action;
}

export function actionLabel(action: PendingSyncAction): string {
  switch (displayActionKind(action)) {
    case "add":
      return "新增";
    case "modify":
      return "修改";
    case "delete":
      return "删除";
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

  const activeCategory = ref<PreviewCategoryKey>("all");
  const selectedRelPath = ref<string | null>(null);
  const detail = ref<PendingSyncItemDetail | null>(null);
  const detailLoading = ref(false);
  const detailError = ref<string | null>(null);
  const onlyChangedLines = ref(true);
  const expandedFoldKeys = ref<Set<string>>(new Set());
  const actionBusy = ref(false);
  const actionError = ref<string | null>(null);

  let detailSeq = 0;

  const summary = computed(() => sync.pendingPlan);
  const isDetailView = computed(() => selectedRelPath.value !== null);

  const categoryTabs = computed<PreviewCategoryTab[]>(() => {
    const items = summary.value?.items ?? [];
    const counts: Record<Exclude<PreviewCategoryKey, "all">, number> = {
      chapter: 0,
      entity: 0,
      outline: 0,
      note: 0,
      other: 0,
    };
    for (const item of items) {
      counts[itemCategory(item.kind)] += 1;
    }

    return CATEGORY_ORDER.map(({ key, label }) => ({
      key,
      label,
      count: key === "all" ? items.length : counts[key],
    })).filter((tab) => tab.key === "all" || tab.count > 0);
  });

  const filteredItems = computed<PendingSyncItemSummary[]>(() => {
    const items = summary.value?.items ?? [];
    if (activeCategory.value === "all") return items;
    return items.filter((item) => itemCategory(item.kind) === activeCategory.value);
  });

  const activeCategoryStats = computed<PreviewCategoryStats>(() => {
    const stats: PreviewCategoryStats = {
      addCount: 0,
      modifyCount: 0,
      deleteCount: 0,
      conflictCount: 0,
    };
    for (const item of filteredItems.value) {
      switch (displayActionKind(item.action)) {
        case "add":
          stats.addCount += 1;
          break;
        case "modify":
          stats.modifyCount += 1;
          break;
        case "delete":
          stats.deleteCount += 1;
          break;
        case "conflict":
          stats.conflictCount += 1;
          break;
      }
    }
    return stats;
  });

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

  const isFullTextDeletedPreview = computed<boolean>(() => detail.value?.action === "delete");

  const fullTextContent = computed<string>(() => {
    if (!detail.value || detail.value.isBinary) return "";
    return isFullTextDeletedPreview.value
      ? (detail.value.localContent ?? "")
      : (detail.value.remoteContent ?? "");
  });

  const fullTextLines = computed<string[]>(() => {
    if (!fullTextContent.value) return [];
    return fullTextContent.value.replace(/\r\n?/g, "\n").split("\n");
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

    const contextRadius = 1;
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
    let runStart: number | null = null;
    const flushHiddenRun = (endInclusive: number) => {
      if (runStart === null) return;
      const foldKey = `${runStart}-${endInclusive}`;
      if (expandedFoldKeys.value.has(foldKey)) {
        for (let k = runStart; k <= endInclusive; k += 1) {
          rows.push({ kind: "line", type: lines[k].type, text: lines[k].text });
        }
      } else {
        rows.push({
          kind: "fold",
          foldKey,
          foldedCount: endInclusive - runStart + 1,
        });
      }
      runStart = null;
    };

    for (let i = 0; i < lines.length; i += 1) {
      if (visible[i]) {
        flushHiddenRun(i - 1);
        rows.push({ kind: "line", type: lines[i].type, text: lines[i].text });
      } else if (runStart === null) {
        runStart = i;
      }
    }
    flushHiddenRun(lines.length - 1);
    return rows;
  });

  function clearExpandedFolds() {
    if (expandedFoldKeys.value.size > 0) {
      expandedFoldKeys.value = new Set();
    }
  }

  function expandFoldRange(foldKey: string) {
    if (!foldKey || expandedFoldKeys.value.has(foldKey)) return;
    const next = new Set(expandedFoldKeys.value);
    next.add(foldKey);
    expandedFoldKeys.value = next;
  }

  watch(
    () => summary.value?.planId,
    () => {
      detailSeq += 1;
      activeCategory.value = "all";
      selectedRelPath.value = null;
      detail.value = null;
      detailError.value = null;
      detailLoading.value = false;
      actionError.value = null;
      onlyChangedLines.value = true;
      clearExpandedFolds();
    },
  );

  watch(categoryTabs, (tabs) => {
    if (!tabs.some((tab) => tab.key === activeCategory.value)) {
      activeCategory.value = "all";
    }
  });

  watch(onlyChangedLines, () => {
    clearExpandedFolds();
  });

  async function openItemDetail(item: PendingSyncItemSummary) {
    if (actionBusy.value) return;
    selectedRelPath.value = item.relPath;
    detail.value = null;
    detailError.value = null;
    detailLoading.value = true;
    onlyChangedLines.value = true;
    clearExpandedFolds();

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
    clearExpandedFolds();
  }

  async function handleApply() {
    if (actionBusy.value || operationLock.isLocked || !summary.value) return;
    actionBusy.value = true;
    actionError.value = null;
    try {
      const flushed = await ws.flushPendingSaves();
      if (!flushed) {
        actionError.value = "当前存在未保存成功的修改，请先重试保存后再应用同步";
        return;
      }

      if (operationLock.isLocked) return;
      const lockToken = operationLock.beginLock({
        title: "正在应用云端同步变更",
        detail: "正在校验文件完整性、创建同步前快照并写入本地工作区，请稍候…",
      });
      try {
        const result = await sync.commitPendingPlan();
        if (result.status === "stale") {
          detailSeq += 1;
          selectedRelPath.value = null;
          detail.value = null;
          detailError.value = null;
          detailLoading.value = false;
          clearExpandedFolds();
          operationLock.updateDetail(
            lockToken,
            "云端内容已更新，正在重新获取最新变更清单…",
          );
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
      } finally {
        operationLock.endLock(lockToken);
      }
    } catch (err) {
      actionError.value = formatErrorMessage(err, "应用云端同步变更失败");
    } finally {
      actionBusy.value = false;
    }
  }

  let exportConfirmOpen = false;

  async function handleExportZip() {
    if (actionBusy.value || !summary.value || exportConfirmOpen) return;
    exportConfirmOpen = true;
    let ok = false;
    try {
      ok = await dialog.confirm({
        title: "另存云端变更并切换为手动同步",
        message:
          "将把本次待同步的云端变更打包为可读 .zip 文件另存至指定位置，不会改动本地工作区或云端文件。\n\n另存完成后将自动关闭 WebDAV 自动同步、切换为手动同步（保留服务器配置），避免后台自动同步再次弹窗。确认继续吗？",
        confirmText: "选择保存位置",
      });
    } finally {
      exportConfirmOpen = false;
    }
    if (!ok || actionBusy.value || !summary.value) return;

    actionBusy.value = true;
    actionError.value = null;
    try {
      const res = await sync.exportPendingPlanZip();
      if (res.saved && !res.cancelled) {
        ws.showToast(`已另存云端变更包（${res.itemCount} 项），并已切换为手动同步`);
      }
    } catch (err) {
      actionError.value = formatErrorMessage(err, "导出云端变更包失败");
    } finally {
      actionBusy.value = false;
    }
  }

  let cancelConfirmOpen = false;

  async function handleCancel() {
    if (actionBusy.value || cancelConfirmOpen) return;
    cancelConfirmOpen = true;
    let ok = false;
    try {
      ok = await dialog.confirm({
        title: "取消本次同步并切换为手动同步",
        message:
          "本次云端变更不会写入本地工作区，本地所有稿件保持原样。\n\n为避免后台自动同步再次弹出确认窗口，取消后将自动关闭 WebDAV 自动同步、切换为手动同步（保留服务器配置，随时可在同步设置中重新开启）。确认取消吗？",
        confirmText: "确认取消同步",
        danger: true,
      });
    } finally {
      cancelConfirmOpen = false;
    }
    if (!ok || actionBusy.value) return;

    actionBusy.value = true;
    actionError.value = null;
    try {
      await sync.cancelPendingPlan(true);
      ws.showToast("已取消本次云端同步，并切换为手动同步");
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
    activeCategory,
    categoryTabs,
    filteredItems,
    activeCategoryStats,
    selectedRelPath,
    selectedItem,
    isDetailView,
    detail,
    detailLoading,
    detailError,
    onlyChangedLines,
    expandedFoldKeys,
    actionBusy,
    actionError,
    diffResult,
    displayDiffRows,
    fullTextContent,
    fullTextLines,
    isFullTextDeletedPreview,
    expandFoldRange,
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
