<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { resolveOutlineTarget } from "@/utils/outlineScope";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AlertTriangle, FolderOpen, Minimize2, RefreshCw, X } from "@lucide/vue";
import AppConfirmDialog from "@/components/common/AppConfirmDialog.vue";
import AppContextMenu from "@/components/common/AppContextMenu.vue";
import AppTooltip from "@/components/common/AppTooltip.vue";
import OperationLockOverlay from "@/components/common/OperationLockOverlay.vue";
import ConflictMergeModal from "@/components/ConflictMergeModal.vue";
import EntityPopover from "@/components/EntityPopover.vue";
import GlobalSearchModal from "@/components/GlobalSearchModal.vue";
import SnapshotModal from "@/components/SnapshotModal.vue";
import SyncPreviewModal from "@/components/SyncPreviewModal.vue";
import TransferDialog from "@/components/transfer/TransferDialog.vue";
import DesktopStatusBar from "@/components/shell/DesktopStatusBar.vue";
import DesktopTopBar from "@/components/shell/DesktopTopBar.vue";
import { api, getAppInfo, isTauriRuntime, type AppInfo } from "@/api/tauri";
import { useGlobalImeDomSync } from "@/composables/useAndroidImeState";
import { useAppBackNavigation } from "@/composables/useAppBackNavigation";
import type { EntityHoverPayload } from "@/editor/entityHighlight";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  EntityCard,
  SnapshotModalRequest,
  StartupStatus,
  WorkspaceSearchMatch,
} from "@/types/models";
import {
  getActiveDialogCount,
  subscribeDialogStack,
  tryCloseTopDialog,
} from "@/utils/dialogStack";
import { buildEditableContextMenu } from "@/utils/editorContextMenu";
import { formatErrorMessage } from "@/utils/error";
import BookWorkspaceView from "@/views/BookWorkspaceView.vue";
import LobbyView from "@/views/LobbyView.vue";

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();
const operationLock = useOperationLockStore();

useGlobalImeDomSync();

const appInfo = ref<AppInfo | null>(null);
const startupStatus = ref<StartupStatus | null>(null);
const rebuildingIndex = ref(false);
const recheckingStartup = ref(false);
const bookWorkspaceRef = ref<InstanceType<typeof BookWorkspaceView> | null>(null);

const isStartupDegraded = computed(() =>
  Boolean(startupStatus.value && !startupStatus.value.ok),
);
const isMobilePlatform = computed(
  () => appInfo.value?.platform === "android" || appInfo.value?.platform === "ios",
);

const surfaceTransitionName = computed(() => {
  if (!ui.isMobileViewport) return "";
  if (ui.navDirection === "forward") return "pk-page-forward";
  if (ui.navDirection === "back") return "pk-page-back";
  return "";
});

// Modals
const showGlobalSearch = ref(false);
const showConflictModal = ref(false);
const focusedConflictChapterId = ref<string | null>(null);
const activeDialogCount = ref(0);

let unregisterDialogStack: (() => void) | null = null;
let unregisterMutation: (() => void) | null = null;
let unlistenCloseRequested: (() => void) | null = null;
let isClosingWindow = false;

// Desktop entity hover card state
const hoveredEntity = ref<EntityHoverPayload | null>(null);
let popoverHideTimer: number | null = null;

const hoveredEntityCard = computed<EntityCard | null>(() => {
  if (!hoveredEntity.value) return null;
  return ws.entityById.get(hoveredEntity.value.entityId) ?? null;
});

function handleEntityHover(payload: EntityHoverPayload | null) {
  if (popoverHideTimer !== null) {
    window.clearTimeout(popoverHideTimer);
    popoverHideTimer = null;
  }
  if (payload) {
    hoveredEntity.value = payload;
  } else {
    popoverHideTimer = window.setTimeout(() => {
      hoveredEntity.value = null;
    }, 180);
  }
}

function keepPopoverOpen() {
  if (popoverHideTimer !== null) {
    window.clearTimeout(popoverHideTimer);
    popoverHideTimer = null;
  }
}

function schedulePopoverClose() {
  popoverHideTimer = window.setTimeout(() => {
    hoveredEntity.value = null;
  }, 160);
}

function openEntityFromPopover(entityId: string) {
  hoveredEntity.value = null;
  void ws.openEntityTab(entityId);
}

let openingConflictMerger = false;

async function openConflictMerger(chapterId: string | null = null) {
  if (openingConflictMerger || operationLock.isLocked) return;
  openingConflictMerger = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      ws.setError("当前存在未保存成功的修改，请先重试保存后再处理冲突");
      return;
    }
    focusedConflictChapterId.value = chapterId;
    showConflictModal.value = true;
  } finally {
    openingConflictMerger = false;
  }
}

async function handleStatusSyncClick() {
  if (operationLock.isLocked || ui.meSubpageBackLocked) return;
  if (sync.uiState === "conflict" || sync.conflictCount > 0) {
    await openConflictMerger(null);
    return;
  }
  if (sync.uiState === "pending_pull") {
    sync.openPendingPreview();
    return;
  }
  if (!sync.isConfigured) {
    const moved = await ws.goToLobby("me");
    if (moved) {
      ui.navigateMeSubpage("sync");
    }
    return;
  }
  if (sync.syncing || sync.manualCooldownActive) return;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      ws.setError("当前存在未保存成功的修改，请先重试保存后再同步");
      return;
    }
    if (operationLock.isLocked || sync.syncing) return;
    const report = await operationLock.runLocked(
      {
        title: "正在同步云端数据",
        detail: "请稍候，同步完成后即可继续操作",
        delayMs: 0,
      },
      () => sync.triggerSync(true, "manual"),
    );
    if (report) ws.showToast(report.message);
  } catch (err) {
    ws.setError(err);
  }
}

async function handleGlobalSearchNavigate(match: WorkspaceSearchMatch) {
  showGlobalSearch.value = false;
  try {
    await ws.openBookInTab(match.bookId);

    if (ui.isMobileViewport) {
      if (match.scope === "chapters") {
        await ws.openMobileChapter(match.targetId);
      } else if (match.scope === "entities") {
        await ws.openMobileDetail({ kind: "entity", id: match.targetId });
      } else if (match.scope === "notes") {
        await ws.openMobileDetail({ kind: "note", id: match.targetId });
      } else if (match.scope === "outlines") {
        const target = resolveOutlineTarget(match.targetId, ws.currentBook);
        if (target) await ws.openMobileDetail({ kind: "outline", ...target });
      }
      return;
    }

    if (match.scope === "chapters") {
      await ws.openChapterTab(match.targetId);
    } else if (match.scope === "entities") {
      await ws.openEntityTab(match.targetId);
    } else if (match.scope === "notes") {
      await ws.openNoteTab(match.targetId);
    } else if (match.scope === "outlines") {
      const target = resolveOutlineTarget(match.targetId, ws.currentBook);
      if (target) await ws.openOutlineTab(target.scope, target.title);
    }
  } catch (err) {
    ws.setError(err);
  }
}

async function openSnapshotModal(request?: SnapshotModalRequest) {
  if (request) {
    await launcher.openSnapshotModal(request);
    return;
  }
  if (!ws.currentBook || !ws.currentChapterId || !ws.currentChapter) {
    ws.showToast("请先打开章节、大纲、设定或笔记后再查看历史快照");
    return;
  }
  const chapterId = ws.currentChapterId;
  await launcher.openSnapshotModal({
    targetKind: "chapter",
    bookId: ws.currentBook.id,
    targetId: chapterId,
    title: ws.currentChapter.title,
    currentContent: ws.chapterContent,
    onRestored: async (content) => {
      ws.applyRestoredChapterContent(content);
      launcher.notifyChapterRestored(chapterId);
      await ws.refreshCurrentBookTree();
      ws.notifyMutation();
    },
  });
}

const transferModalKey = computed(() => {
  const req = launcher.transferRequest;
  if (!req) return "";
  const bookId = "bookId" in req ? req.bookId : "";
  const chapterId = "chapterId" in req && req.chapterId ? req.chapterId : "";
  const volumeId = "volumeId" in req && req.volumeId ? req.volumeId : "";
  return `${req.mode}:${bookId}:${chapterId}:${volumeId}`;
});

function closeSnapshotModal() {
  launcher.closeSnapshotModal();
}

const hasActiveBackLayer = computed(
  () =>
    operationLock.isLocked ||
    ui.meSubpageBackLocked ||
    Boolean(dialog.active) ||
    Boolean(ctxMenu.menu) ||
    activeDialogCount.value > 0 ||
    Boolean(sync.showPreviewModal && sync.pendingPlan) ||
    showConflictModal.value ||
    showGlobalSearch.value ||
    Boolean(launcher.snapshotRequest) ||
    Boolean(launcher.transferRequest) ||
    ui.mobilePunctuationCustomizeOpen ||
    Boolean(ui.mobileEntityPreview) ||
    ui.mobileBottomSheetOpen ||
    ui.mobileLeftDrawerOpen ||
    (ui.isMobileViewport && ui.surface === "book") ||
    (ui.isMobileViewport && ui.surface === "lobby" && ui.lobbyTab !== "books"),
);

function handleAppBackNavigation(): boolean {
  if (operationLock.isLocked) {
    return true;
  }
  if (ctxMenu.menu) {
    ctxMenu.close();
    return true;
  }
  if (dialog.active) {
    dialog.cancel();
    return true;
  }
  if (tryCloseTopDialog()) {
    return true;
  }
  if (ui.meSubpageBackLocked) {
    return true;
  }
  if (ui.mobilePunctuationCustomizeOpen) {
    ui.mobilePunctuationCustomizeOpen = false;
    return true;
  }

  if (ui.isMobileViewport) {
    if (ui.surface === "book") {
      if (bookWorkspaceRef.value?.handleMobileBackPress()) {
        return true;
      }
      void ws.goToLobby();
      return true;
    }
    if (ui.surface === "lobby" && ui.lobbyTab === "me" && ui.goBackMeSubpage()) {
      return true;
    }
    if (ui.surface === "lobby" && ui.lobbyTab !== "books") {
      ui.lobbyTab = "books";
      return true;
    }
  }

  return false;
}

useAppBackNavigation({
  isMobileViewport: computed(() => ui.isMobileViewport),
  hasActiveBackLayer,
  handleBackNavigation: handleAppBackNavigation,
});

async function handleTopbarDblClick(event: MouseEvent) {
  if (!isTauriRuntime()) return;
  if (appInfo.value?.platform === "android" || appInfo.value?.platform === "ios") return;
  const target = event.target as HTMLElement | null;
  if (target?.closest("button, input, select")) return;
  try {
    await getCurrentWindow().toggleMaximize();
  } catch {
    // Ignore when unavailable
  }
}

let mobileBackgroundFlushInFlight = false;

async function flushAndSyncOnMobileBackground() {
  // Desktop handles exit sync via window close interception; only mobile uses background hook.
  const isMobilePlatform =
    appInfo.value?.platform === "android" ||
    appInfo.value?.platform === "ios" ||
    (!appInfo.value &&
      (ui.isMobileViewport || /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent)));
  if (!isMobilePlatform || mobileBackgroundFlushInFlight || operationLock.isLocked) return;
  mobileBackgroundFlushInFlight = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) return;
    if (
      !operationLock.isLocked &&
      !sync.autoSyncPaused &&
      sync.isConfigured &&
      sync.config?.autoSync
    ) {
      void sync.syncBeforeLeave(5000);
    }
  } finally {
    mobileBackgroundFlushInFlight = false;
  }
}

async function handleVisibilityChange() {
  if (document.visibilityState === "hidden") {
    await flushAndSyncOnMobileBackground();
  }
}

function handlePageHide() {
  void flushAndSyncOnMobileBackground();
}

async function handleGlobalKeydown(event: KeyboardEvent) {
  if (isStartupDegraded.value) {
    return;
  }
  if (operationLock.isLocked) {
    const target = event.target as HTMLElement | null;
    const isOverlayActionBtn = Boolean(target?.closest(".op-lock-action-btn"));
    if (!isOverlayActionBtn || (event.key !== "Enter" && event.key !== " ")) {
      event.preventDefault();
      event.stopPropagation();
    }
    return;
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    const ok = await ws.flushPendingSaves();
    if (ok) {
      ws.showToast("已保存当前内容");
    }
  } else if (
    (event.ctrlKey || event.metaKey) &&
    event.shiftKey &&
    event.key.toLowerCase() === "f"
  ) {
    event.preventDefault();
    showGlobalSearch.value = true;
  } else if (event.key === "Escape") {
    if (ctxMenu.menu) {
      event.preventDefault();
      ctxMenu.close();
    } else if (getActiveDialogCount() === 0 && ui.focusMode) {
      event.preventDefault();
      ui.toggleFocusMode();
    }
  }
}

function handleRootContextMenu(event: MouseEvent) {
  event.preventDefault();
  const editItems = buildEditableContextMenu(event);
  if (editItems) {
    ctxMenu.open(event, editItems);
  } else {
    ctxMenu.close();
  }
}

async function initializeRuntimeStores() {
  if (isTauriRuntime()) {
    void ui.initCustomFont({
      onFallback: (msg) => ws.showToast(msg),
    });
  }
  await ws.init();
  sync.setBeforeSyncFlushCallback(() => ws.flushPendingSaves());
  sync.setAfterRemoteChangeCallback(async () => {
    await ws.reloadAfterSync();
  });
  unregisterMutation?.();
  unregisterMutation = ws.registerMutationListener((kind) => {
    sync.notifyLocalChange(kind);
  });
  await sync.init();
}

async function fetchStartupStatus(): Promise<void> {
  try {
    startupStatus.value = await api.getStartupStatus();
  } catch (err) {
    startupStatus.value = {
      ok: false,
      errorCode: "STARTUP_STATUS_FETCH_FAILED",
      errorMessage: `无法确认工作区启动状态，已自动进入保护模式防止误写：${formatErrorMessage(err)}`,
      canRebuildIndex: false,
      workspacePath: appInfo.value?.workspacePath ?? "",
    };
  }
}

async function handleRecheckStartupStatus() {
  if (recheckingStartup.value) return;
  recheckingStartup.value = true;
  try {
    await fetchStartupStatus();
    if (startupStatus.value?.ok) {
      await initializeRuntimeStores();
      ws.showToast("工作区启动状态已恢复正常");
    }
  } catch (err) {
    ws.setError(err);
  } finally {
    recheckingStartup.value = false;
  }
}

async function handleRebuildWorkspaceIndex() {
  if (rebuildingIndex.value) return;
  rebuildingIndex.value = true;
  try {
    await api.rebuildWorkspaceIndex();
    startupStatus.value = await api.getStartupStatus();
    if (startupStatus.value.ok) {
      await initializeRuntimeStores();
      ws.showToast("已备份损坏索引并成功重建工作区书目");
    }
  } catch (err) {
    ws.setError(err);
  } finally {
    rebuildingIndex.value = false;
  }
}

async function handleOpenRecoveryFolder(kind: "workspace" | "logs") {
  try {
    if (kind === "workspace") {
      await api.openWorkspaceFolder();
    } else {
      await api.openLogsFolder();
    }
  } catch (err) {
    ws.setError(err);
  }
}

onMounted(async () => {
  unregisterDialogStack = subscribeDialogStack((count) => {
    activeDialogCount.value = count;
  });
  window.addEventListener("keydown", handleGlobalKeydown, true);
  document.addEventListener("visibilitychange", handleVisibilityChange);
  window.addEventListener("pagehide", handlePageHide);
  try {
    appInfo.value = await getAppInfo();
  } catch {
    appInfo.value = null;
  }

  if (isTauriRuntime()) {
    await fetchStartupStatus();
  }

  if (!isTauriRuntime() || startupStatus.value?.ok) {
    await initializeRuntimeStores();
  }

  if (
    isTauriRuntime() &&
    appInfo.value?.platform !== "android" &&
    appInfo.value?.platform !== "ios"
  ) {
    try {
      const win = getCurrentWindow();
      unlistenCloseRequested = await win.onCloseRequested(async (event) => {
        // Prevent immediate destruction before re-entrancy guard so repeated close clicks
        // during confirm dialog or exit sync can never bypass protection and kill the window.
        event.preventDefault();
        if (isClosingWindow) return;
        if (operationLock.isLocked) {
          ws.showToast("正在执行关键数据操作，请等待完成后再关闭窗口");
          return;
        }
        if (sync.syncing) {
          ws.showToast("正在同步云端数据，请等待完成后再关闭窗口");
          return;
        }
        isClosingWindow = true;
        let shouldDestroy = false;
        let lockToken: number | undefined;
        try {
          const flushedOk = await ws.flushPendingSaves();
          if (!flushedOk) {
            const forceExit = await dialog.confirm({
              title: "存在未保存成功的内容",
              message: "当前有修改尚未写入磁盘，强制退出可能导致最新编辑丢失。是否仍要强制退出？",
              confirmText: "仍要退出",
              cancelText: "返回保存",
              danger: true,
            });
            if (!forceExit) {
              return;
            }
          }
          if (operationLock.isLocked) {
            ws.showToast("正在执行关键数据操作，请等待完成后再关闭窗口");
            return;
          }
          if (sync.syncing) {
            ws.showToast("正在同步云端数据，请等待完成后再关闭窗口");
            return;
          }
          shouldDestroy = true;
          if (
            flushedOk &&
            sync.isConfigured &&
            sync.config?.autoSync &&
            sync.conflictCount === 0 &&
            (sync.dirtySinceLastSync || sync.syncing)
          ) {
            let resolveSkip: (() => void) | null = null;
            const skipPromise = new Promise<void>((resolve) => {
              resolveSkip = resolve;
            });
            lockToken = operationLock.beginLock({
              title: "正在退出前同步最新稿件…",
              detail: "所有本地改动已保存，等待云端同步完成后自动关闭窗口。",
              delayMs: 0,
              actionButton: {
                label: "跳过同步直接退出",
                onClick: () => {
                  sync.clearScheduledSync();
                  resolveSkip?.();
                },
              },
            });
            try {
              await Promise.race([
                sync.syncBeforeLeave(5000).catch(() => undefined),
                skipPromise,
              ]);
            } catch {
              // Exit sync error must not block user-confirmed window destruction
            }
          }
        } catch (err) {
          ws.setError(err);
        } finally {
          if (shouldDestroy) {
            await win.destroy();
          } else {
            if (lockToken !== undefined) {
              operationLock.endLock(lockToken);
            }
            isClosingWindow = false;
          }
        }
      });
    } catch {
      // Ignore if window close listener is unavailable
    }
  }
});

onBeforeUnmount(() => {
  unregisterDialogStack?.();
  unregisterDialogStack = null;
  window.removeEventListener("keydown", handleGlobalKeydown, true);
  document.removeEventListener("visibilitychange", handleVisibilityChange);
  window.removeEventListener("pagehide", handlePageHide);
  unregisterMutation?.();
  unlistenCloseRequested?.();
  sync.clearScheduledSync();
  ws.stopActivityTimer();
  void ws.flushPendingSaves();
});
</script>

<template>
  <div
    class="app-shell"
    :class="{ 'is-focus': ui.focusMode, 'is-mobile': ui.isMobileViewport }"
    @contextmenu="handleRootContextMenu"
  >
    <!-- Global Frameless Desktop Top Bar -->
    <DesktopTopBar
      v-if="!ui.focusMode && !ui.isMobileViewport && !isStartupDegraded"
      :platform="appInfo?.platform"
      @open-global-search="showGlobalSearch = true"
      @click-sync="handleStatusSyncClick"
      @dblclick-topbar="handleTopbarDblClick"
    />

    <!-- Focus Mode Subtle Drag Strip & Exit Pill -->
    <template v-if="ui.focusMode && !ui.isMobileViewport && !isStartupDegraded">
      <div class="focus-drag-strip" data-tauri-drag-region @dblclick="handleTopbarDblClick" />
      <button class="focus-exit-btn" title="退出专注模式 (Esc)" @click="ui.toggleFocusMode()">
        <Minimize2 :size="14" />
        <span>退出专注</span>
      </button>
    </template>

    <!-- Main View Surface: Degraded Startup Recovery vs Lobby / Book Workspace -->
    <div class="surface-body">
      <div v-if="startupStatus && !startupStatus.ok" class="startup-recovery-screen">
        <div class="startup-recovery-card">
          <div class="recovery-head">
            <AlertTriangle :size="22" class="recovery-icon" />
            <div class="recovery-titles">
              <h2>工作区初始化异常，已进入安全保护模式</h2>
              <span v-if="startupStatus.errorCode" class="recovery-code">
                错误码：{{ startupStatus.errorCode }}
              </span>
            </div>
          </div>

          <p class="recovery-msg">
            {{ startupStatus.errorMessage || "工作区索引文件无法正常读取，已暂停自动写入以保护本地稿件。" }}
          </p>

          <div v-if="startupStatus.workspacePath" class="recovery-path">
            <span>工作区路径</span>
            <code>{{ startupStatus.workspacePath }}</code>
          </div>

          <p
            v-if="!startupStatus.canRebuildIndex && startupStatus.errorCode !== 'STARTUP_STATUS_FETCH_FAILED'"
            class="recovery-hint"
          >
            当前工作区由更高版本的纸鸢创建，为避免降级覆写数据，请升级至最新版本后再打开。
          </p>

          <div class="recovery-actions">
            <button
              v-if="startupStatus.canRebuildIndex"
              type="button"
              class="recovery-btn primary"
              :disabled="rebuildingIndex"
              @click="handleRebuildWorkspaceIndex"
            >
              <RefreshCw :size="15" :class="{ spin: rebuildingIndex }" />
              <span>{{ rebuildingIndex ? "正在重建索引…" : "备份损坏索引并自动重建" }}</span>
            </button>
            <button
              v-else-if="startupStatus.errorCode === 'STARTUP_STATUS_FETCH_FAILED'"
              type="button"
              class="recovery-btn primary"
              :disabled="recheckingStartup"
              @click="handleRecheckStartupStatus"
            >
              <RefreshCw :size="15" :class="{ spin: recheckingStartup }" />
              <span>{{ recheckingStartup ? "正在重新检查…" : "重新检查状态" }}</span>
            </button>
            <button
              v-if="!isMobilePlatform"
              type="button"
              class="recovery-btn"
              @click="handleOpenRecoveryFolder('workspace')"
            >
              <FolderOpen :size="15" />
              <span>打开工作区目录</span>
            </button>
            <button
              v-if="!isMobilePlatform"
              type="button"
              class="recovery-btn"
              @click="handleOpenRecoveryFolder('logs')"
            >
              <FolderOpen :size="15" />
              <span>打开日志目录</span>
            </button>
          </div>
        </div>
      </div>

      <Transition v-else :name="surfaceTransitionName">
        <LobbyView
          v-if="ui.surface === 'lobby'"
          key="lobby"
          :app-info="appInfo"
          @open-conflicts="openConflictMerger(null)"
          @open-global-search="showGlobalSearch = true"
          @trigger-sync="handleStatusSyncClick"
        />
        <BookWorkspaceView
          v-else
          ref="bookWorkspaceRef"
          key="book"
          @open-snapshots="(req) => void openSnapshotModal(req)"
          @open-conflict="openConflictMerger"
          @trigger-sync="handleStatusSyncClick"
          @entity-hover="handleEntityHover"
        />
      </Transition>
    </div>

    <!-- Minimalist Global Bottom Status Bar (Desktop only) -->
    <DesktopStatusBar
      v-if="!ui.focusMode && !ui.isMobileViewport && !isStartupDegraded"
      @click-sync="handleStatusSyncClick"
    />

    <!-- Desktop Entity Hover Card -->
    <EntityPopover
      v-if="
        !ui.isMobileViewport &&
        hoveredEntity &&
        hoveredEntityCard &&
        !ui.pureMode &&
        !(ui.isPrivacyActive && ws.activeTab?.kind === 'chapter') &&
        ui.surface === 'book'
      "
      :card="hoveredEntityCard"
      :matched-term="hoveredEntity.term"
      :rect="hoveredEntity.rect"
      @mouseenter="keepPopoverOpen"
      @mouseleave="schedulePopoverClose"
      @edit="openEntityFromPopover"
    />

    <!-- Modals -->
    <Transition name="pk-workflow-page">
      <GlobalSearchModal
        v-if="showGlobalSearch"
        @close="showGlobalSearch = false"
        @navigate="handleGlobalSearchNavigate"
      />
    </Transition>
    <Transition name="pk-workflow-page">
      <SnapshotModal
        v-if="launcher.snapshotRequest"
        :key="`${launcher.snapshotRequest.targetKind}:${launcher.snapshotRequest.bookId}:${launcher.snapshotRequest.targetId}`"
        :request="launcher.snapshotRequest"
        @close="closeSnapshotModal"
      />
    </Transition>
    <Transition name="pk-workflow-page">
      <TransferDialog
        v-if="launcher.transferRequest"
        :key="transferModalKey"
        :request="launcher.transferRequest"
        @close="launcher.closeTransfer()"
      />
    </Transition>
    <Transition name="pk-workflow-page">
      <ConflictMergeModal
        v-if="showConflictModal"
        :focus-chapter-id="focusedConflictChapterId"
        @close="showConflictModal = false"
      />
    </Transition>
    <Transition name="pk-workflow-page">
      <SyncPreviewModal
        v-if="sync.showPreviewModal && sync.pendingPlan"
        @open-conflicts="openConflictMerger(null)"
      />
    </Transition>

    <!-- Global Operation Lock Overlay, Confirm Dialog, Context Menu & Custom Tooltip -->
    <OperationLockOverlay />
    <AppConfirmDialog />
    <AppContextMenu />
    <AppTooltip />

    <!-- Error & Toast Notifications -->
    <Transition name="pk-pop-up">
      <div v-if="ws.errorMessage" class="error-banner" role="alert">
        <span>{{ ws.errorMessage }}</span>
        <button class="error-close-btn" title="关闭提示" @click="ws.errorMessage = null">
          <X :size="14" />
        </button>
      </div>
    </Transition>
    <Transition name="pk-pop-up">
      <div v-if="ws.toastMessage" class="toast-banner">
        <span>{{ ws.toastMessage }}</span>
        <button
          v-if="ws.toastAction"
          class="toast-action-btn"
          @click="ws.triggerToastAction()"
        >
          {{ ws.toastAction.label }}
        </button>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.app-shell {
  position: relative;
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  background: var(--bg-canvas);
  color: var(--text-primary);
  padding-top: env(safe-area-inset-top);
  padding-bottom: env(safe-area-inset-bottom);
}

.app-shell.is-mobile {
  padding-bottom: 0;
}

/* Focus Mode */
.focus-drag-strip {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  height: 18px;
  z-index: 40;
}

.focus-exit-btn {
  position: fixed;
  top: 14px;
  right: 18px;
  z-index: 50;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 12px;
  border-radius: 999px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  font-size: 12px;
  color: var(--text-secondary);
}

.focus-exit-btn:active {
  color: var(--text-primary);
}

@media (hover: hover) and (pointer: fine) {
  .focus-exit-btn:hover {
    color: var(--text-primary);
  }
}

/* Surface Body */
.surface-body {
  position: relative;
  flex: 1;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

/* Notifications */
.error-banner {
  position: fixed;
  bottom: 42px;
  left: 16px;
  right: 16px;
  width: fit-content;
  margin: 0 auto;
  z-index: calc(var(--z-toast) + 1);
  max-width: min(620px, calc(100vw - 32px));
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 14px;
  border-radius: var(--radius-md);
  background: var(--status-danger);
  color: #ffffff;
  font-size: 12.5px;
  line-height: 1.45;
  box-shadow: var(--shadow-popover);
}

.error-banner > span {
  min-width: 0;
  word-break: break-word;
}

.error-close-btn {
  width: 22px;
  height: 22px;
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: #ffffff;
  flex-shrink: 0;
}

.error-close-btn:active {
  background: rgba(255, 255, 255, 0.2);
}

@media (hover: hover) and (pointer: fine) {
  .error-close-btn:hover {
    background: rgba(255, 255, 255, 0.2);
  }
}

.toast-banner {
  position: fixed;
  bottom: 42px;
  right: 18px;
  max-width: min(560px, calc(100vw - 36px));
  z-index: var(--z-toast);
  display: inline-flex;
  align-items: center;
  gap: 10px;
  padding: 8px 14px;
  border-radius: var(--radius-md);
  background: var(--text-primary);
  color: var(--bg-canvas);
  font-size: 12.5px;
  line-height: 1.45;
  box-shadow: var(--shadow-popover);
}

.toast-banner > span {
  min-width: 0;
  word-break: break-word;
}

.toast-action-btn {
  padding: 2px 8px;
  border-radius: 4px;
  background: var(--accent);
  color: #ffffff;
  font-size: 12px;
  font-weight: 600;
  flex-shrink: 0;
  white-space: nowrap;
}

.toast-action-btn:active {
  opacity: 0.9;
}

@media (hover: hover) and (pointer: fine) {
  .toast-action-btn:hover {
    opacity: 0.9;
  }
}

/* Startup Degraded Recovery */
.startup-recovery-screen {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  overflow-y: auto;
}

.startup-recovery-card {
  width: 100%;
  max-width: 540px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 24px;
  border-radius: var(--radius-lg);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-card);
}

.recovery-head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.recovery-icon {
  color: var(--status-warn);
  flex-shrink: 0;
  margin-top: 2px;
}

.recovery-titles {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.recovery-titles h2 {
  margin: 0;
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
}

.recovery-code {
  font-size: 12px;
  color: var(--text-muted);
}

.recovery-msg,
.recovery-hint {
  margin: 0;
  font-size: 13px;
  line-height: 1.65;
  color: var(--text-secondary);
  word-break: break-word;
}

.recovery-path {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
}

.recovery-path span {
  font-size: 11.5px;
  color: var(--text-muted);
}

.recovery-path code {
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--text-primary);
  word-break: break-all;
}

.recovery-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 4px;
}

.recovery-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 34px;
  padding: 0 14px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13px;
  font-weight: 500;
}

.recovery-btn:active:not(:disabled) {
  background: var(--bg-hover);
}

.recovery-btn.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: #ffffff;
}

.recovery-btn.primary:active:not(:disabled) {
  background: var(--accent-hover);
}

@media (hover: hover) and (pointer: fine) {
  .recovery-btn:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .recovery-btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
}

.recovery-btn:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.recovery-btn .spin {
  animation: pk-spin 1s linear infinite;
}

@media (max-width: 767px) {
  .toast-banner {
    left: 14px;
    right: 14px;
    width: fit-content;
    margin: 0 auto;
    bottom: calc(62px + env(safe-area-inset-bottom));
    max-width: calc(100vw - 28px);
  }

  .error-banner {
    left: 14px;
    right: 14px;
    max-width: calc(100vw - 28px);
    bottom: calc(62px + env(safe-area-inset-bottom));
  }
}
</style>
