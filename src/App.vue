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
import SyncSettingsModal from "@/components/SyncSettingsModal.vue";
import TransferDialog from "@/components/transfer/TransferDialog.vue";
import TrashModal from "@/components/TrashModal.vue";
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
import { buildEditableContextMenu } from "@/utils/editorContextMenu";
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
const bookWorkspaceRef = ref<InstanceType<typeof BookWorkspaceView> | null>(null);

const surfaceTransitionName = computed(() => {
  if (!ui.isMobileViewport) return "";
  if (ui.navDirection === "forward") return "pk-page-forward";
  if (ui.navDirection === "back") return "pk-page-back";
  return "";
});

// Modals
const showGlobalSearch = ref(false);
const snapshotModalRef = ref<InstanceType<typeof SnapshotModal> | null>(null);
const showTrashModal = ref(false);
const trashModalRef = ref<InstanceType<typeof TrashModal> | null>(null);
const transferDialogRef = ref<InstanceType<typeof TransferDialog> | null>(null);
const showSyncModal = ref(false);
const syncModalRef = ref<InstanceType<typeof SyncSettingsModal> | null>(null);
const syncPreviewModalRef = ref<InstanceType<typeof SyncPreviewModal> | null>(null);
const showConflictModal = ref(false);
const conflictModalRef = ref<InstanceType<typeof ConflictMergeModal> | null>(null);
const focusedConflictChapterId = ref<string | null>(null);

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

function openConflictMerger(chapterId: string | null = null) {
  focusedConflictChapterId.value = chapterId;
  showConflictModal.value = true;
}

async function handleStatusSyncClick() {
  if (sync.uiState === "pending_pull") {
    sync.openPendingPreview();
    return;
  }
  if (sync.uiState === "conflict") {
    openConflictMerger(null);
    return;
  }
  if (!sync.isConfigured) {
    showSyncModal.value = true;
    return;
  }
  if (sync.syncing || sync.manualCooldownActive) return;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      ws.setError("当前存在未保存成功的修改，请先重试保存后再同步");
      return;
    }
    const report = await sync.triggerSync(true, "manual");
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
        ui.openMobileDetailPage({ kind: "entity", id: match.targetId });
      } else if (match.scope === "notes") {
        ui.openMobileDetailPage({ kind: "note", id: match.targetId });
      } else if (match.scope === "outlines") {
        const target = resolveOutlineTarget(match.targetId, ws.currentBook);
        if (target) ui.openMobileDetailPage({ kind: "outline", ...target });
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
    ws.showToast("请先打开章节、大纲或笔记后再查看历史快照");
    return;
  }
  await launcher.openSnapshotModal({
    targetKind: "chapter",
    bookId: ws.currentBook.id,
    targetId: ws.currentChapterId,
    title: ws.currentChapter.title,
    currentContent: ws.chapterContent,
    onRestored: async (content) => {
      ws.applyRestoredChapterContent(content);
      await ws.refreshCurrentBookTree();
      ws.notifyMutation();
    },
  });
}

function closeSnapshotModal() {
  launcher.closeSnapshotModal();
}

const hasActiveBackLayer = computed(
  () =>
    operationLock.isLocked ||
    Boolean(dialog.active) ||
    Boolean(ctxMenu.menu) ||
    Boolean(sync.showPreviewModal && sync.pendingPlan) ||
    showConflictModal.value ||
    showSyncModal.value ||
    showGlobalSearch.value ||
    Boolean(launcher.snapshotRequest) ||
    showTrashModal.value ||
    Boolean(launcher.transferRequest) ||
    ui.mobilePunctuationCustomizeOpen ||
    Boolean(ui.mobileEntityPreview) ||
    ui.mobileBottomSheetOpen ||
    Boolean(ui.mobileLeftDetail) ||
    ui.mobileLeftDrawerOpen ||
    (ui.isMobileViewport && ui.surface === "book") ||
    (ui.isMobileViewport && ui.surface === "lobby" && ui.lobbyTab !== "books"),
);

function handleAppBackNavigation(): boolean {
  if (operationLock.isLocked) {
    return true;
  }
  if (dialog.active) {
    dialog.cancel();
    return true;
  }
  if (ctxMenu.menu) {
    ctxMenu.close();
    return true;
  }
  if (sync.showPreviewModal && sync.pendingPlan) {
    if (syncPreviewModalRef.value?.isBusy()) {
      return true;
    }
    if (syncPreviewModalRef.value?.handleBackPress()) {
      return true;
    }
    return true;
  }
  if (showConflictModal.value) {
    if (conflictModalRef.value?.isResolving()) {
      return true;
    }
    showConflictModal.value = false;
    return true;
  }
  if (showSyncModal.value) {
    if (syncModalRef.value?.isBusy()) {
      return true;
    }
    showSyncModal.value = false;
    return true;
  }
  if (showGlobalSearch.value) {
    showGlobalSearch.value = false;
    return true;
  }
  if (launcher.snapshotRequest) {
    if (snapshotModalRef.value?.isBusy()) {
      return true;
    }
    if (snapshotModalRef.value?.handleBackPress()) {
      return true;
    }
    closeSnapshotModal();
    return true;
  }
  if (showTrashModal.value) {
    if (trashModalRef.value?.isBusy()) {
      return true;
    }
    showTrashModal.value = false;
    return true;
  }
  if (launcher.transferRequest) {
    if (transferDialogRef.value?.isBusy()) {
      return true;
    }
    launcher.closeTransfer();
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

async function handleVisibilityChange() {
  // Desktop handles exit sync via window close interception; only mobile uses background hook.
  const isMobilePlatform =
    appInfo.value?.platform === "android" ||
    appInfo.value?.platform === "ios" ||
    (!appInfo.value &&
      (ui.isMobileViewport || /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent)));
  if (!isMobilePlatform) return;
  if (document.visibilityState === "hidden") {
    await ws.flushPendingSaves();
    if (sync.isConfigured && sync.config?.autoSync) {
      void sync.syncBeforeLeave(5000);
    }
  }
}

async function handleGlobalKeydown(event: KeyboardEvent) {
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
    if (dialog.active) dialog.cancel();
    else if (ctxMenu.menu) ctxMenu.close();
    else if (sync.showPreviewModal && sync.pendingPlan) {
      if (!syncPreviewModalRef.value?.isBusy()) {
        syncPreviewModalRef.value?.handleBackPress();
      }
    } else if (showConflictModal.value) {
      if (!conflictModalRef.value?.isResolving()) {
        showConflictModal.value = false;
      }
    } else if (showSyncModal.value) {
      if (!syncModalRef.value?.isBusy()) {
        showSyncModal.value = false;
      }
    } else if (showGlobalSearch.value) {
      showGlobalSearch.value = false;
    } else if (launcher.snapshotRequest) {
      if (!snapshotModalRef.value?.isBusy()) {
        closeSnapshotModal();
      }
    } else if (showTrashModal.value) {
      if (!trashModalRef.value?.isBusy()) {
        showTrashModal.value = false;
      }
    } else if (launcher.transferRequest) {
      if (!transferDialogRef.value?.isBusy()) {
        launcher.closeTransfer();
      }
    } else if (ui.mobilePunctuationCustomizeOpen) {
      ui.mobilePunctuationCustomizeOpen = false;
    } else if (ui.focusMode) {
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
  await ws.init();
  sync.setAfterRemoteChangeCallback(async () => {
    await ws.reloadAfterSync();
  });
  unregisterMutation?.();
  unregisterMutation = ws.registerMutationListener((kind) => {
    sync.notifyLocalChange(kind);
  });
  await sync.init();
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
  window.addEventListener("keydown", handleGlobalKeydown, true);
  document.addEventListener("visibilitychange", handleVisibilityChange);
  try {
    appInfo.value = await getAppInfo();
  } catch {
    appInfo.value = null;
  }

  if (isTauriRuntime()) {
    try {
      startupStatus.value = await api.getStartupStatus();
    } catch {
      startupStatus.value = null;
    }
  }

  if (!startupStatus.value || startupStatus.value.ok) {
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
          shouldDestroy = true;
          if (
            flushedOk &&
            sync.isConfigured &&
            sync.config?.autoSync &&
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
  window.removeEventListener("keydown", handleGlobalKeydown, true);
  document.removeEventListener("visibilitychange", handleVisibilityChange);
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
      v-if="!ui.focusMode && !ui.isMobileViewport"
      :platform="appInfo?.platform"
      @open-global-search="showGlobalSearch = true"
      @dblclick-topbar="handleTopbarDblClick"
    />

    <!-- Focus Mode Subtle Drag Strip & Exit Pill -->
    <template v-if="ui.focusMode && !ui.isMobileViewport">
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

          <p v-if="!startupStatus.canRebuildIndex" class="recovery-hint">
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
              type="button"
              class="recovery-btn"
              @click="handleOpenRecoveryFolder('workspace')"
            >
              <FolderOpen :size="15" />
              <span>打开工作区目录</span>
            </button>
            <button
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
          @open-sync-modal="showSyncModal = true"
          @open-conflicts="openConflictMerger(null)"
          @open-trash="showTrashModal = true"
          @open-global-search="showGlobalSearch = true"
          @trigger-sync="handleStatusSyncClick"
        />
        <BookWorkspaceView
          v-else
          ref="bookWorkspaceRef"
          key="book"
          @open-snapshots="(req) => void openSnapshotModal(req)"
          @open-trash="showTrashModal = true"
          @open-conflict="openConflictMerger"
          @trigger-sync="handleStatusSyncClick"
          @entity-hover="handleEntityHover"
        />
      </Transition>
    </div>

    <!-- Minimalist Global Bottom Status Bar (Desktop only) -->
    <DesktopStatusBar
      v-if="!ui.focusMode && !ui.isMobileViewport"
      @click-sync="handleStatusSyncClick"
      @open-sync-settings="showSyncModal = true"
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
    <Transition name="pk-modal">
      <GlobalSearchModal
        v-if="showGlobalSearch"
        @close="showGlobalSearch = false"
        @navigate="handleGlobalSearchNavigate"
      />
    </Transition>
    <Transition name="pk-modal">
      <SnapshotModal
        v-if="launcher.snapshotRequest"
        ref="snapshotModalRef"
        :request="launcher.snapshotRequest"
        @close="closeSnapshotModal"
      />
    </Transition>
    <Transition name="pk-modal">
      <TrashModal v-if="showTrashModal" ref="trashModalRef" @close="showTrashModal = false" />
    </Transition>
    <Transition name="pk-modal">
      <TransferDialog
        v-if="launcher.transferRequest"
        ref="transferDialogRef"
        :request="launcher.transferRequest"
        @close="launcher.closeTransfer()"
      />
    </Transition>
    <Transition name="pk-modal">
      <SyncSettingsModal
        v-if="showSyncModal"
        ref="syncModalRef"
        @close="showSyncModal = false"
        @open-conflicts="openConflictMerger(null)"
      />
    </Transition>
    <Transition name="pk-modal">
      <ConflictMergeModal
        v-if="showConflictModal"
        ref="conflictModalRef"
        :focus-chapter-id="focusedConflictChapterId"
        @close="showConflictModal = false"
      />
    </Transition>
    <Transition name="pk-modal">
      <SyncPreviewModal
        v-if="sync.showPreviewModal && sync.pendingPlan"
        ref="syncPreviewModalRef"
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

.focus-exit-btn:hover {
  color: var(--text-primary);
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
  left: 50%;
  transform: translateX(-50%);
  z-index: 120;
  max-width: min(620px, calc(100vw - 32px));
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 14px;
  border-radius: var(--radius-md);
  background: var(--status-danger);
  color: #ffffff;
  font-size: 12.5px;
  box-shadow: var(--shadow-popover);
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

.error-close-btn:hover {
  background: rgba(255, 255, 255, 0.2);
}

.toast-banner {
  position: fixed;
  bottom: 42px;
  right: 18px;
  z-index: 110;
  display: inline-flex;
  align-items: center;
  gap: 10px;
  padding: 8px 14px;
  border-radius: var(--radius-md);
  background: var(--text-primary);
  color: var(--bg-canvas);
  font-size: 12.5px;
  box-shadow: var(--shadow-popover);
}

.toast-action-btn {
  padding: 2px 8px;
  border-radius: 4px;
  background: var(--accent);
  color: #ffffff;
  font-size: 12px;
  font-weight: 600;
}

.toast-action-btn:hover {
  opacity: 0.9;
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

.recovery-btn:hover:not(:disabled) {
  background: var(--bg-hover);
}

.recovery-btn.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: #ffffff;
}

.recovery-btn.primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.recovery-btn:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.recovery-btn .spin {
  animation: recovery-spin 1s linear infinite;
}

@keyframes recovery-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 767px) {
  .toast-banner {
    right: auto;
    left: 50%;
    transform: translateX(-50%);
    bottom: calc(62px + env(safe-area-inset-bottom));
    max-width: calc(100vw - 28px);
  }

  .error-banner {
    bottom: calc(62px + env(safe-area-inset-bottom));
  }
}
</style>
