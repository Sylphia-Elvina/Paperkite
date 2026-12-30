import { computed, onMounted, onUnmounted, ref, watch, type Ref } from "vue";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type { ConflictItem, ConflictResolutionChoice } from "@/types/models";
import { formatShortDateTime } from "@/utils/dateFormat";
import { computeLineDiffResult } from "@/utils/diff";
import { formatErrorMessage } from "@/utils/error";
import {
  formatDocumentForDisplay,
  resolveReadableDocKind,
  type ReadableDocKind,
} from "@/utils/readableContent";

const KIND_LABELS: Record<string, string> = {
  chapter: "正文",
  outline: "大纲",
  entity: "设定",
  note: "笔记",
  profile: "作者资料",
  other: "文件",
};

export interface UseConflictMergeModalOptions {
  focusChapterId: Ref<string | null | undefined>;
  onClose: () => void;
}

export function useConflictMergeModal(options: UseConflictMergeModalOptions) {
  const sync = useSyncStore();
  const ws = useWorkspaceStore();
  const dialog = useDialogStore();
  const launcher = useModalLauncherStore();
  const operationLock = useOperationLockStore();

  const selectedId = ref<string | null>(null);
  const viewMode = ref<"diff" | "fulltext">("diff");
  const mobileFulltextSide = ref<"local" | "remote">("local");
  const loading = ref(false);
  const loadError = ref<string | null>(null);
  const resolving = ref(false);

  let userSelectedConflict = false;
  let resolvedAny = false;
  let unmounted = false;

  const syncBusy = computed(() => sync.syncing);
  const closeDisabled = computed(() => resolving.value || operationLock.isLocked);
  const actionLocked = computed(
    () => resolving.value || loading.value || syncBusy.value || operationLock.isLocked,
  );

  const selectedConflict = computed<ConflictItem | null>(
    () => sync.conflicts.find((c) => c.id === selectedId.value) ?? sync.conflicts[0] ?? null,
  );

  const selectedDocKind = computed<ReadableDocKind>(() => {
    const c = selectedConflict.value;
    if (!c) return "other";
    return resolveReadableDocKind(c.kind, c.targetPath);
  });

  const localFormatted = computed(() => {
    const c = selectedConflict.value;
    if (!c || c.targetMissing) return { text: "", parseError: null };
    return formatDocumentForDisplay(c.currentContent, selectedDocKind.value);
  });

  const remoteFormatted = computed(() => {
    const c = selectedConflict.value;
    if (!c) return { text: "", parseError: null };
    return formatDocumentForDisplay(c.conflictContent, selectedDocKind.value);
  });

  const diffResult = computed(() => {
    if (!selectedConflict.value) return { lines: [], degraded: false };
    return computeLineDiffResult(localFormatted.value.text, remoteFormatted.value.text);
  });

  const localFulltextLines = computed(() => {
    const text = localFormatted.value.text;
    return text ? text.split("\n") : [];
  });

  const remoteFulltextLines = computed(() => {
    const text = remoteFormatted.value.text;
    return text ? text.split("\n") : [];
  });

  const canAdoptLocal = computed(() => {
    const c = selectedConflict.value;
    if (!c) return false;
    if (typeof c.canAdoptLocal === "boolean") return c.canAdoptLocal;
    return !c.targetMissing && !c.localError && !c.readError;
  });

  const canAdoptRemote = computed(() => {
    const c = selectedConflict.value;
    if (!c) return false;
    if (typeof c.canAdoptRemote === "boolean") return c.canAdoptRemote;
    return !c.remoteError && !c.readError;
  });

  // H4: Escape hatch is ONLY shown when BOTH sides are unadoptable (sync deadlock).
  const showAbnormalCleanup = computed(() => {
    const c = selectedConflict.value;
    if (!c) return false;
    return !canAdoptLocal.value && !canAdoptRemote.value;
  });

  const abnormalNoticeText = computed<string | null>(() => {
    const c = selectedConflict.value;
    if (!c) return null;
    const parts: string[] = [];
    if (c.targetMissing) {
      parts.push(
        canAdoptRemote.value
          ? "本地主文件已缺失，可点击「采用云端版本」直接恢复。"
          : "本地主文件或所属作品目录已不存在，仅支持清理此异常冲突副本以解除同步冻结。",
      );
    }
    if (c.localError) {
      parts.push(`本地文件异常：${c.localError}`);
    }
    if (c.remoteError) {
      parts.push(`云端副本异常：${c.remoteError}`);
    }
    if (!canAdoptLocal.value && !canAdoptRemote.value && !c.targetMissing && !c.remoteError && c.localError) {
      parts.push("为防止降级覆写更高版本本地文件，当前禁止采用云端覆盖，可清理此异常冲突副本解除同步冻结。");
    }
    if (parts.length === 0 && c.readError) {
      parts.push(c.readError);
    }
    return parts.length > 0 ? parts.join(" ") : null;
  });

  const supportsSnapshotBackup = computed(() => {
    const kind = selectedDocKind.value;
    return kind === "chapter" || kind === "outline" || kind === "entity" || kind === "note";
  });

  function getItemKindLabel(item: ConflictItem): string {
    const resolved = resolveReadableDocKind(item.kind, item.targetPath);
    return KIND_LABELS[resolved] ?? "文件";
  }

  function getItemDisplayTitle(item: ConflictItem): string {
    return item.itemTitle || item.chapterTitle || item.conflictFileName;
  }

  function hasItemAbnormalState(item: ConflictItem): boolean {
    return Boolean(item.targetMissing || item.localError || item.remoteError || item.readError);
  }

  watch(
    () => selectedConflict.value?.id ?? null,
    (nextId) => {
      if (nextId) {
        selectedId.value = nextId;
        mobileFulltextSide.value = "local";
      }
    },
    { immediate: true },
  );

  function selectConflictItem(conflictId: string) {
    if (actionLocked.value || conflictId === selectedConflict.value?.id) return;
    userSelectedConflict = true;
    selectedId.value = conflictId;
  }

  /**
   * M9: Single-source-of-truth workspace refresh after conflict choice:
   * - `local`: local primary files did not change; only refresh book tree badges to clear conflict dots
   *   without resetting open entity/note editor forms.
   * - `remote`: `sync.resolveConflict` already invoked `afterRemoteChangeCb` (`ws.reloadAfterSync()`),
   *   so here we only emit targeted cross-tab notifications for open secondary editors.
   */
  async function notifyViewsAfterChoice(
    conflict: ConflictItem,
    choice: ConflictResolutionChoice,
  ) {
    if (choice === "local") {
      if (conflict.bookId && ws.currentBook?.id === conflict.bookId) {
        await ws.refreshCurrentBookTree();
      }
      return;
    }

    if (conflict.kind === "chapter" && conflict.chapterId) {
      launcher.notifyChapterRestored(conflict.chapterId);
    } else if (conflict.kind === "outline") {
      const outlineMatch = /^books\/[^/]+\/outlines\/([^/.]+)\.md$/.exec(conflict.targetPath);
      if (outlineMatch) {
        launcher.notifyOutlineRestored(outlineMatch[1]);
      } else {
        launcher.notifyAllOutlinesUpdated();
      }
    } else if (conflict.kind === "note") {
      const noteMatch = /^books\/[^/]+\/notes\/([^/.]+)\.json$/.exec(conflict.targetPath);
      if (noteMatch) {
        launcher.notifyNoteRestored(noteMatch[1]);
      } else {
        launcher.notifyAllNotesUpdated();
      }
    } else if (conflict.kind === "entity") {
      const entityMatch = /^books\/[^/]+\/entities\/([^/.]+)\.json$/.exec(conflict.targetPath);
      if (entityMatch) {
        launcher.notifyEntityRestored(entityMatch[1]);
      } else {
        launcher.notifyEntityRestored("*");
      }
    }
  }

  async function handleChoose(choice: ConflictResolutionChoice) {
    const conflict = selectedConflict.value;
    if (!conflict || actionLocked.value) return;
    if (choice === "local" && !canAdoptLocal.value) return;
    if (choice === "remote" && !canAdoptRemote.value) return;

    resolving.value = true;
    try {
      await operationLock.runLocked(
        {
          title: choice === "local" ? "正在采用本地版本…" : "正在采用云端版本…",
          detail: "正在创建保护快照、写入文件并更新同步基线，请稍候",
          delayMs: 120,
        },
        async () => {
          const flushed = await ws.flushPendingSaves();
          if (!flushed) {
            ws.setError("当前存在未保存成功的修改，请先重试保存后再裁决冲突");
            return;
          }
          await sync.resolveConflict(conflict.id, choice);
          resolvedAny = true;
          await notifyViewsAfterChoice(conflict, choice);

          // L1: Only mention snapshot backup when the discarded side was actually valid and present.
          const backupHint = !supportsSnapshotBackup.value
            ? ""
            : choice === "local"
              ? !conflict.remoteError
                ? "（云端版本已存入历史快照）"
                : ""
              : !conflict.targetMissing && !conflict.localError
                ? "（原本地版本已存入历史快照）"
                : "";
          ws.showToast(
            choice === "local" ? `已采用本地版本${backupHint}` : `已采用云端版本${backupHint}`,
          );

          // L3: Use unified `sync.conflictCount === 0` criteria for auto-closing.
          if (sync.conflictCount === 0) {
            options.onClose();
          }
        },
      );
    } catch (err) {
      ws.setError(err);
    } finally {
      resolving.value = false;
    }
  }

  async function handleAbnormalCleanup() {
    const conflict = selectedConflict.value;
    if (!conflict || actionLocked.value || !showAbnormalCleanup.value) return;

    const ok = await dialog.confirm({
      title: "清理异常冲突副本",
      message: `当前冲突条目（${conflict.conflictFileName}）两侧均无法直接采用。此操作仅移除本地卡死同步的异常冲突副本，不改动本地主文件与云端数据。确认清理吗？`,
      confirmText: "确认清理",
      danger: true,
    });
    if (!ok || actionLocked.value) return;

    resolving.value = true;
    try {
      await operationLock.runLocked(
        {
          title: "正在清理异常冲突副本…",
          detail: "正在移除本地冲突副本并刷新同步状态，请稍候",
          delayMs: 120,
        },
        async () => {
          await sync.discardConflict(conflict.id);
          resolvedAny = true;
          ws.showToast("已清理异常冲突副本");
          if (sync.conflictCount === 0) {
            options.onClose();
          }
        },
      );
    } catch (err) {
      ws.setError(err);
    } finally {
      resolving.value = false;
    }
  }

  async function loadConflictList() {
    loading.value = true;
    loadError.value = null;
    try {
      await sync.loadConflicts();
      if (unmounted) return;
      if (options.focusChapterId.value && !userSelectedConflict) {
        const target = sync.conflicts.find((c) => c.chapterId === options.focusChapterId.value);
        if (target) {
          selectedId.value = target.id;
        }
      }
    } catch (err) {
      if (!unmounted) {
        loadError.value = formatErrorMessage(err, "加载同步冲突列表失败");
      }
    } finally {
      if (!unmounted) {
        loading.value = false;
      }
    }
  }

  function formatTime(iso: string): string {
    return formatShortDateTime(iso);
  }

  function handleRequestClose() {
    if (closeDisabled.value) return;
    options.onClose();
  }

  onMounted(() => {
    sync.pauseAutoSync();
    void loadConflictList();
  });

  onUnmounted(() => {
    unmounted = true;
    const willTriggerAfterCleared = resolvedAny && sync.conflictCount === 0;
    // L3: Skip scheduling a transient debounce timer when we immediately trigger post-clear sync.
    sync.resumeAutoSync({ skipSchedule: willTriggerAfterCleared });
    if (willTriggerAfterCleared) {
      const outcome = sync.triggerSyncAfterConflictsCleared();
      if (outcome === "manual_ready") {
        ws.showToast("全部冲突已解决，已恢复同步（点击同步即可上传）");
      } else if (outcome === "auto_triggered") {
        ws.showToast("全部冲突已解决，正在后台自动同步…");
      }
    }
  });

  return {
    sync,
    selectedId,
    viewMode,
    mobileFulltextSide,
    loading,
    loadError,
    resolving,
    syncBusy,
    closeDisabled,
    actionLocked,
    selectedConflict,
    diffResult,
    localFulltextLines,
    remoteFulltextLines,
    canAdoptLocal,
    canAdoptRemote,
    showAbnormalCleanup,
    abnormalNoticeText,
    supportsSnapshotBackup,
    getItemKindLabel,
    getItemDisplayTitle,
    hasItemAbnormalState,
    selectConflictItem,
    handleChoose,
    handleAbnormalCleanup,
    loadConflictList,
    formatTime,
    handleRequestClose,
  };
}
