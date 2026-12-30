<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Camera, ChevronRight, History, RotateCcw, Trash2 } from "@lucide/vue";
import { api } from "@/api/tauri";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import AppWorkflowShell from "@/components/common/AppWorkflowShell.vue";
import DiffDegradedBanner from "@/components/common/DiffDegradedBanner.vue";
import type { SnapshotMeta, SnapshotModalRequest, SnapshotRecord } from "@/types/models";
import { formatShortDateTime } from "@/utils/dateFormat";
import { computeLineDiffResult } from "@/utils/diff";
import {
  classifySnapshotBucket,
  formatEntitySnapshotReadable,
} from "@/utils/entitySnapshot";
import { formatErrorMessage } from "@/utils/error";

const MAX_MANUAL_QUOTA = 20;
const MAX_SYSTEM_QUOTA = 20;
const MAX_AUTO_QUOTA = 30;

const props = defineProps<{
  request: SnapshotModalRequest;
}>();

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const sync = useSyncStore();
const operationLock = useOperationLockStore();

type SnapshotFilter = "all" | "manual" | "system" | "auto";

const snapshots = ref<SnapshotMeta[]>([]);
const filterMode = ref<SnapshotFilter>("all");
const selectedSnapId = ref<string | null>(null);
const selectedRecord = ref<SnapshotRecord | null>(null);
const selectedRecordError = ref<string | null>(null);
const mobileDetailOpen = ref(false);
const viewMode = ref<"diff" | "raw">("diff");
const loadingList = ref(false);
const loadingRecord = ref(false);
const acting = ref(false);
let readSeq = 0;
let listSeq = 0;
let activePauseCount = 0;
let confirming = false;
let isUnmounted = false;

function acquireAutoSyncPause(): () => void {
  let released = false;
  activePauseCount += 1;
  sync.pauseAutoSync();
  return () => {
    if (released) return;
    released = true;
    if (activePauseCount <= 0) return;
    activePauseCount -= 1;
    sync.resumeAutoSync();
  };
}

const REASON_LABELS: Record<string, string> = {
  auto: "自动快照",
  manual: "手动留档",
  before_restore: "恢复前备份",
  before_replace: "替换前备份",
  before_drop: "骤减前保护",
  "pre-batch-format": "排版前备份",
  "pre-sync": "同步前备份",
  "pre-conflict-resolve": "冲突解决前备份",
};

function reasonLabel(reason: string): string {
  return REASON_LABELS[reason] ?? reason;
}

const modalTitlePrefix = computed(() => {
  switch (props.request.targetKind) {
    case "outline":
      return "大纲历史快照";
    case "note":
      return "笔记历史快照";
    case "entity":
      return "设定历史快照";
    default:
      return "章节历史快照";
  }
});

const liveCurrentContent = computed(() => {
  if (
    props.request.targetKind === "chapter" &&
    ws.currentBook?.id === props.request.bookId &&
    ws.currentChapterId === props.request.targetId
  ) {
    return ws.chapterContent;
  }
  return props.request.currentContent;
});

const displayCurrentContent = computed(() =>
  props.request.targetKind === "entity"
    ? formatEntitySnapshotReadable(liveCurrentContent.value)
    : liveCurrentContent.value,
);

const displaySnapshotContent = computed(() => {
  if (!selectedRecord.value) return "";
  return props.request.targetKind === "entity"
    ? formatEntitySnapshotReadable(selectedRecord.value.content)
    : selectedRecord.value.content;
});

const manualSnapshots = computed(() =>
  snapshots.value.filter((s) => classifySnapshotBucket(s.reason) === "manual"),
);
const systemSnapshots = computed(() =>
  snapshots.value.filter((s) => classifySnapshotBucket(s.reason) === "system"),
);
const autoSnapshots = computed(() =>
  snapshots.value.filter((s) => classifySnapshotBucket(s.reason) === "auto"),
);

const filteredSnapshots = computed(() => {
  if (filterMode.value === "manual") return manualSnapshots.value;
  if (filterMode.value === "system") return systemSnapshots.value;
  if (filterMode.value === "auto") return autoSnapshots.value;
  return snapshots.value;
});

const diffResult = computed(() => {
  if (!selectedRecord.value) return { lines: [], degraded: false };
  return computeLineDiffResult(displaySnapshotContent.value, displayCurrentContent.value);
});

const diffLines = computed(() => diffResult.value.lines);
const diffDegraded = computed(() => diffResult.value.degraded);

const diffSummary = computed(() => {
  let added = 0;
  let removed = 0;
  for (const line of diffLines.value) {
    if (line.type === "add") added += 1;
    else if (line.type === "del") removed += 1;
  }
  return { added, removed, identical: added === 0 && removed === 0 };
});

function syncWorkspaceSnapshotsCache(list: SnapshotMeta[]) {
  if (
    props.request.targetKind === "chapter" &&
    ws.currentBook?.id === props.request.bookId &&
    ws.currentChapterId === props.request.targetId
  ) {
    ws.setSnapshots(list);
  }
}

async function refreshSnapshots(preferSelectId?: string | null, forceSelect = false) {
  const seq = ++listSeq;
  loadingList.value = true;
  try {
    const list = await api.listSnapshots(
      props.request.bookId,
      props.request.targetId,
      props.request.targetKind,
    );
    if (seq !== listSeq) return;
    snapshots.value = list;
    syncWorkspaceSnapshotsCache(list);

    const visible = filteredSnapshots.value;
    if (ui.isMobileViewport) {
      if (preferSelectId && list.some((s) => s.id === preferSelectId)) {
        selectedSnapId.value = preferSelectId;
      } else if (selectedSnapId.value && !list.some((s) => s.id === selectedSnapId.value)) {
        readSeq += 1;
        loadingRecord.value = false;
        selectedSnapId.value = null;
        selectedRecord.value = null;
        selectedRecordError.value = null;
        mobileDetailOpen.value = false;
      }
      return;
    }

    const nextId =
      preferSelectId && visible.some((s) => s.id === preferSelectId)
        ? preferSelectId
        : selectedSnapId.value && visible.some((s) => s.id === selectedSnapId.value)
          ? selectedSnapId.value
          : visible[0]?.id ?? null;

    if (nextId) {
      await selectSnapshot(nextId, false, forceSelect);
    } else {
      readSeq += 1;
      loadingRecord.value = false;
      selectedSnapId.value = null;
      selectedRecord.value = null;
      selectedRecordError.value = null;
    }
  } catch (err) {
    if (seq !== listSeq) return;
    ws.errorMessage = formatErrorMessage(err);
  } finally {
    if (seq === listSeq) {
      loadingList.value = false;
    }
  }
}

async function selectSnapshot(id: string, openMobileDetail = true, force = false) {
  if (acting.value && !force) return;
  selectedSnapId.value = id;
  selectedRecord.value = null;
  selectedRecordError.value = null;
  if (ui.isMobileViewport && openMobileDetail) {
    mobileDetailOpen.value = true;
  }
  const seq = ++readSeq;
  loadingRecord.value = true;
  try {
    const rec = await api.readSnapshot(
      props.request.bookId,
      props.request.targetId,
      id,
      props.request.targetKind,
    );
    if (seq !== readSeq) return;
    selectedRecord.value = rec;
  } catch (err) {
    if (seq !== readSeq) return;
    selectedRecord.value = null;
    selectedRecordError.value = formatErrorMessage(err);
    ws.errorMessage = selectedRecordError.value;
  } finally {
    if (seq === readSeq) {
      loadingRecord.value = false;
    }
  }
}

function handleSnapItemKeydown(event: KeyboardEvent, id: string) {
  if (event.target !== event.currentTarget) return;
  event.preventDefault();
  void selectSnapshot(id, true);
}

watch(
  () => ui.isMobileViewport,
  (isMobile) => {
    if (!isMobile && mobileDetailOpen.value) {
      mobileDetailOpen.value = false;
    }
  },
);

watch(filterMode, async () => {
  if (ui.isMobileViewport) return;
  const visible = filteredSnapshots.value;
  if (visible.length === 0) {
    readSeq += 1;
    loadingRecord.value = false;
    selectedSnapId.value = null;
    selectedRecord.value = null;
    selectedRecordError.value = null;
    return;
  }
  if (!selectedSnapId.value || !visible.some((s) => s.id === selectedSnapId.value)) {
    await selectSnapshot(visible[0].id, false);
  }
});

async function handleManualSnapshot() {
  if (acting.value || operationLock.isLocked) return;
  if (sync.syncing) {
    ws.setError("当前正在执行云端同步，请稍后再操作历史快照");
    return;
  }
  acting.value = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      ws.setError("当前修改尚未保存成功，已中止创建快照以防漏存最新内容");
      return;
    }
    await api.createManualSnapshot(
      props.request.bookId,
      props.request.targetId,
      props.request.targetKind,
    );
    const seq = ++listSeq;
    const list = await api.listSnapshots(
      props.request.bookId,
      props.request.targetId,
      props.request.targetKind,
    );
    if (seq === listSeq) {
      snapshots.value = list;
      syncWorkspaceSnapshotsCache(list);
      const newestManual = list.find((s) => s.reason === "manual") ?? list[0] ?? null;
      if (newestManual && (filterMode.value === "auto" || filterMode.value === "system")) {
        filterMode.value = "all";
      }
      if (!ui.isMobileViewport && newestManual) {
        await selectSnapshot(newestManual.id, false, true);
      }
    }
    ws.showToast("已保存手动留档快照");
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  } finally {
    acting.value = false;
  }
}

async function handleDeleteSnapshot(snap: SnapshotMeta, event?: Event) {
  event?.stopPropagation();
  if (acting.value || operationLock.isLocked) return;
  if (sync.syncing) {
    ws.setError("当前正在执行云端同步，请稍后再操作历史快照");
    return;
  }
  const ok = await dialog.confirm({
    title: "删除历史快照",
    message: `确定删除这条「${reasonLabel(snap.reason)}」（${formatTime(snap.createdAt)}）吗？删除后无法恢复。`,
    confirmText: "删除快照",
    danger: true,
  });
  if (!ok || isUnmounted || acting.value || operationLock.isLocked) return;
  if (sync.syncing) {
    ws.setError("当前正在执行云端同步，请稍后再操作历史快照");
    return;
  }

  acting.value = true;
  try {
    await api.deleteSnapshot(
      props.request.bookId,
      props.request.targetId,
      snap.id,
      props.request.targetKind,
    );
    if (selectedSnapId.value === snap.id) {
      readSeq += 1;
      loadingRecord.value = false;
      selectedSnapId.value = null;
      selectedRecord.value = null;
      selectedRecordError.value = null;
      if (ui.isMobileViewport) {
        mobileDetailOpen.value = false;
      }
    }
    await refreshSnapshots(null, true);
    ws.showToast("已删除该历史快照");
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  } finally {
    acting.value = false;
  }
}

async function handleRestore() {
  if (!selectedRecord.value || acting.value || confirming || operationLock.isLocked) return;
  if (sync.syncing) {
    ws.setError("当前正在执行云端同步，请等待同步完成后再恢复快照");
    return;
  }
  const targetSnapId = selectedRecord.value.id;
  confirming = true;
  const releasePause = acquireAutoSyncPause();
  try {
    const ok = await dialog.confirm({
      title: "恢复历史快照",
      message: "确定恢复到此历史快照吗？当前最新稿件会自动先存一份「恢复前备份」快照。",
      confirmText: "确认恢复",
    });
    if (!ok || isUnmounted || acting.value || operationLock.isLocked) return;
    if (sync.syncing) {
      ws.setError("当前正在执行云端同步，请等待同步完成后再恢复快照");
      return;
    }

    acting.value = true;
    try {
      const flushed = await ws.flushPendingSaves();
      if (!flushed) {
        ws.setError("当前修改尚未保存成功，已中止恢复快照以防覆盖未落盘内容");
        return;
      }
      if (isUnmounted || operationLock.isLocked) return;
      if (sync.syncing) {
        ws.setError("当前正在执行云端同步，请等待同步完成后再恢复快照");
        return;
      }
      await operationLock.runLocked(
        {
          title: "正在恢复历史快照",
          detail: "请稍候，恢复完成后即可继续编辑…",
          delayMs: 0,
        },
        async () => {
          const restored = await api.restoreSnapshot(
            props.request.bookId,
            props.request.targetId,
            targetSnapId,
            props.request.targetKind,
          );
          await props.request.onRestored?.(restored);
          const seq = ++listSeq;
          const refreshed = await api.listSnapshots(
            props.request.bookId,
            props.request.targetId,
            props.request.targetKind,
          );
          if (seq === listSeq) {
            syncWorkspaceSnapshotsCache(refreshed);
          }
          ws.showToast("已恢复至选定历史快照（原稿已自动留档备份）");
          emit("close");
        },
      );
    } catch (err) {
      ws.errorMessage = formatErrorMessage(err);
    } finally {
      acting.value = false;
    }
  } finally {
    releasePause();
    confirming = false;
  }
}

const isBusy = computed(() => acting.value || operationLock.isLocked);

function handleClose() {
  if (isBusy.value) return;
  emit("close");
}

defineExpose({
  isBusy: () => isBusy.value,
});

function formatTime(iso: string): string {
  return formatShortDateTime(iso, { includeSeconds: true });
}

onMounted(() => {
  void refreshSnapshots();
});

onBeforeUnmount(() => {
  isUnmounted = true;
  listSeq += 1;
  readSeq += 1;
  while (activePauseCount > 0) {
    activePauseCount -= 1;
    sync.resumeAutoSync();
  }
});
</script>

<template>
  <AppWorkflowShell
    :title="`${modalTitlePrefix} · ${request.title}`"
    aria-label="历史快照"
    size="wide"
    height="tall"
    :z-index-offset="20"
    :close-disabled="isBusy"
    :custom-back="ui.isMobileViewport && mobileDetailOpen"
    :back-title="ui.isMobileViewport && mobileDetailOpen ? '返回快照列表' : '返回'"
    @close="handleClose"
    @back="mobileDetailOpen = false"
  >
    <template #icon>
      <History :size="16" />
    </template>

    <template #title>
      <template v-if="ui.isMobileViewport && mobileDetailOpen">
        <div class="detail-reason">
          {{ selectedRecord ? reasonLabel(selectedRecord.reason) : "快照详情" }}
        </div>
        <div v-if="selectedRecord" class="detail-time">
          {{ formatTime(selectedRecord.createdAt) }} · {{ selectedRecord.wordCount }} 字
        </div>
      </template>
      <div v-else class="modal-head-title">{{ modalTitlePrefix }} · {{ request.title }}</div>
    </template>

    <template #header-actions>
      <div v-if="ui.isMobileViewport && mobileDetailOpen" class="detail-head-actions">
        <button
          type="button"
          class="detail-icon-btn danger"
          title="删除快照"
          aria-label="删除快照"
          :disabled="isBusy || loadingRecord || !selectedRecord"
          @click="selectedRecord && handleDeleteSnapshot(selectedRecord)"
        >
          <Trash2 :size="16" />
        </button>
        <button
          type="button"
          class="primary-btn compact"
          :disabled="isBusy || loadingRecord || !selectedRecord"
          @click="handleRestore"
        >
          <RotateCcw :size="13" />
          <span>恢复</span>
        </button>
      </div>
      <button v-else type="button" class="secondary-btn" :disabled="isBusy" @click="handleManualSnapshot">
        <Camera :size="13" />
        <span>立即留档</span>
      </button>
    </template>

    <!-- Desktop Split Layout / Mobile Two-Level Stacked Layout -->
    <div class="modal-body" :class="{ split: !ui.isMobileViewport, 'mobile-stack': ui.isMobileViewport }">
        <!-- Snapshot List Pane -->
        <div class="snap-list-pane">
          <div class="filter-bar" role="tablist" aria-label="快照来源筛选">
            <button
              type="button"
              role="tab"
              :aria-selected="filterMode === 'all'"
              class="filter-tab"
              :class="{ active: filterMode === 'all' }"
              @click="filterMode = 'all'"
            >
              <span>全部</span>
              <em class="filter-count">{{ snapshots.length }}</em>
            </button>
            <button
              type="button"
              role="tab"
              :aria-selected="filterMode === 'manual'"
              class="filter-tab"
              :class="{ active: filterMode === 'manual' }"
              @click="filterMode = 'manual'"
            >
              <span>手动快照</span>
              <em class="filter-count">{{ manualSnapshots.length }}/{{ MAX_MANUAL_QUOTA }}</em>
            </button>
            <button
              type="button"
              role="tab"
              :aria-selected="filterMode === 'system'"
              class="filter-tab"
              :class="{ active: filterMode === 'system' }"
              @click="filterMode = 'system'"
            >
              <span>系统保护</span>
              <em class="filter-count">{{ systemSnapshots.length }}/{{ MAX_SYSTEM_QUOTA }}</em>
            </button>
            <button
              type="button"
              role="tab"
              :aria-selected="filterMode === 'auto'"
              class="filter-tab"
              :class="{ active: filterMode === 'auto' }"
              @click="filterMode = 'auto'"
            >
              <span>自动快照</span>
              <em class="filter-count">{{ autoSnapshots.length }}/{{ MAX_AUTO_QUOTA }}</em>
            </button>
          </div>

          <div class="snap-list">
            <div v-if="loadingList && snapshots.length === 0" class="empty-tip">
              正在加载历史快照…
            </div>
            <template v-else-if="filteredSnapshots.length > 0">
              <div
                v-for="snap in filteredSnapshots"
                :key="snap.id"
                class="snap-item"
                :class="{ active: !ui.isMobileViewport && selectedSnapId === snap.id }"
                role="button"
                tabindex="0"
                @click="selectSnapshot(snap.id, true)"
                @keydown.enter="handleSnapItemKeydown($event, snap.id)"
                @keydown.space="handleSnapItemKeydown($event, snap.id)"
              >
                <div class="snap-top">
                  <span
                    class="snap-reason"
                    :class="{
                      manual: classifySnapshotBucket(snap.reason) === 'manual',
                      system: classifySnapshotBucket(snap.reason) === 'system',
                    }"
                  >
                    {{ reasonLabel(snap.reason) }}
                  </span>
                  <div class="snap-top-right">
                    <span class="snap-words">{{ snap.wordCount }} 字</span>
                    <button
                      type="button"
                      class="snap-del-btn"
                      title="删除此快照"
                      :disabled="isBusy"
                      @click.stop="handleDeleteSnapshot(snap, $event)"
                    >
                      <Trash2 :size="13" />
                    </button>
                    <ChevronRight v-if="ui.isMobileViewport" :size="14" class="snap-chevron" />
                  </div>
                </div>
                <div class="snap-time">{{ formatTime(snap.createdAt) }}</div>
                <p class="snap-excerpt">{{ snap.excerpt || "（空内容）" }}</p>
              </div>
            </template>
            <div v-else class="empty-tip">
              <template v-if="snapshots.length === 0">
                暂无历史快照。可在「设置 → 本地存储」调整自动快照间隔，也可点击右上角手动留档。
              </template>
              <template v-else-if="filterMode === 'manual'">
                暂无手动快照记录，点击右上角「立即留档」可保存独立配额的手动版本（每篇最多保留 {{ MAX_MANUAL_QUOTA }} 份）。
              </template>
              <template v-else-if="filterMode === 'system'">
                暂无系统保护记录（恢复、替换、批量排版、同步、冲突裁决或字数骤减前会自动留存，独立保留 {{ MAX_SYSTEM_QUOTA }} 份）。
              </template>
              <template v-else>
                暂无日常自动快照记录（每篇最多滚动保留 {{ MAX_AUTO_QUOTA }} 份）。
              </template>
            </div>
          </div>
        </div>

        <!-- Desktop Right Preview Pane -->
        <div v-if="!ui.isMobileViewport" class="snap-preview">
          <template v-if="selectedSnapId">
            <div class="preview-bar">
              <div class="seg">
                <button
                  type="button"
                  class="seg-btn"
                  :class="{ active: viewMode === 'diff' }"
                  @click="viewMode = 'diff'"
                >
                  与当前稿件差异对比
                </button>
                <button
                  type="button"
                  class="seg-btn"
                  :class="{ active: viewMode === 'raw' }"
                  @click="viewMode = 'raw'"
                >
                  快照全文预览
                </button>
              </div>
              <div class="preview-actions">
                <button
                  type="button"
                  class="danger-ghost-btn"
                  title="删除此快照"
                  :disabled="isBusy || loadingRecord || !selectedRecord"
                  @click="selectedRecord && handleDeleteSnapshot(selectedRecord)"
                >
                  <Trash2 :size="13" />
                  <span>删除</span>
                </button>
                <button
                  type="button"
                  class="primary-btn"
                  :disabled="isBusy || loadingRecord || !selectedRecord"
                  @click="handleRestore"
                >
                  <RotateCcw :size="13" />
                  <span>恢复此版本</span>
                </button>
              </div>
            </div>

            <div v-if="selectedRecord && viewMode === 'diff'" class="diff-summary-bar">
              <span v-if="diffSummary.identical" class="diff-same-note">
                此快照与当前最新稿件内容完全一致
              </span>
              <span v-else class="diff-stat-note">
                相较此快照，当前稿件
                <strong class="stat-add">+{{ diffSummary.added }} 行</strong>
                ·
                <strong class="stat-del">-{{ diffSummary.removed }} 行</strong>
              </span>
            </div>
            <DiffDegradedBanner v-if="selectedRecord && viewMode === 'diff' && diffDegraded" />

            <div v-if="loadingRecord" class="empty-tip">正在读取快照内容…</div>
            <div v-else-if="selectedRecordError" class="empty-tip error-tip">
              <p>{{ selectedRecordError }}</p>
              <button
                type="button"
                class="secondary-btn retry-btn"
                :disabled="isBusy"
                @click="selectedSnapId && selectSnapshot(selectedSnapId, false)"
              >
                重新加载
              </button>
            </div>
            <div v-else-if="!selectedRecord" class="empty-tip">
              未读取到快照内容，请重试或选择其他快照。
            </div>
            <div v-else-if="viewMode === 'diff'" class="diff-box">
              <div
                v-for="(line, idx) in diffLines"
                :key="idx"
                class="diff-line"
                :class="`diff-${line.type}`"
              >
                <span class="diff-sign">
                  {{ line.type === "add" ? "+" : line.type === "del" ? "-" : " " }}
                </span>
                <span class="diff-text">{{ line.text || " " }}</span>
              </div>
            </div>
            <div v-else class="raw-box">{{ displaySnapshotContent }}</div>
          </template>
          <div v-else class="empty-tip">选择左侧快照以查看差异对比与恢复。</div>
        </div>

        <!-- Mobile Slide-Over Detail Subpage -->
        <Transition v-if="ui.isMobileViewport" name="pk-drawer-detail">
          <div v-if="mobileDetailOpen" class="mobile-detail-layer">
            <div class="mobile-detail-bar">
              <div class="seg full">
                <button
                  type="button"
                  class="seg-btn"
                  :class="{ active: viewMode === 'diff' }"
                  @click="viewMode = 'diff'"
                >
                  与当前稿件差异对比
                </button>
                <button
                  type="button"
                  class="seg-btn"
                  :class="{ active: viewMode === 'raw' }"
                  @click="viewMode = 'raw'"
                >
                  快照全文预览
                </button>
              </div>
            </div>

            <div v-if="selectedRecord && viewMode === 'diff'" class="diff-summary-bar">
              <span v-if="diffSummary.identical" class="diff-same-note">
                此快照与当前最新稿件内容完全一致
              </span>
              <span v-else class="diff-stat-note">
                相较此快照：
                <strong class="stat-add">+{{ diffSummary.added }} 行</strong>
                ·
                <strong class="stat-del">-{{ diffSummary.removed }} 行</strong>
              </span>
            </div>
            <DiffDegradedBanner v-if="selectedRecord && viewMode === 'diff' && diffDegraded" />

            <div v-if="loadingRecord" class="empty-tip">正在读取快照内容…</div>
            <div v-else-if="selectedRecordError" class="empty-tip error-tip">
              <p>{{ selectedRecordError }}</p>
              <button
                v-if="selectedSnapId"
                type="button"
                class="secondary-btn retry-btn"
                :disabled="isBusy"
                @click="selectSnapshot(selectedSnapId, true)"
              >
                重新加载
              </button>
            </div>
            <div v-else-if="!selectedRecord" class="empty-tip">
              未读取到快照内容，请返回列表重新选择。
            </div>
            <div v-else-if="viewMode === 'diff'" class="diff-box">
              <div
                v-for="(line, idx) in diffLines"
                :key="idx"
                class="diff-line"
                :class="`diff-${line.type}`"
              >
                <span class="diff-sign">
                  {{ line.type === "add" ? "+" : line.type === "del" ? "-" : " " }}
                </span>
                <span class="diff-text">{{ line.text || " " }}</span>
              </div>
            </div>
            <div v-else class="raw-box">{{ displaySnapshotContent }}</div>
          </div>
        </Transition>
      </div>
  </AppWorkflowShell>
</template>

<style scoped>
.modal-head-title {
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  line-height: 1.3;
}

.secondary-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  font-size: 12px;
  white-space: nowrap;
  flex-shrink: 0;
}

.secondary-btn:active:not(:disabled) {
  background: var(--bg-hover);
}

.secondary-btn:disabled {
  opacity: 0.5;
}

.modal-body {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.modal-body.split {
  display: grid;
  grid-template-columns: 290px minmax(0, 1fr);
}

.modal-body.mobile-stack {
  display: flex;
  flex-direction: column;
}

.snap-list-pane {
  display: flex;
  flex-direction: column;
  min-height: 0;
  height: 100%;
  border-right: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
}

.filter-bar {
  display: flex;
  gap: 4px;
  padding: 8px 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-chrome);
  flex-shrink: 0;
}

.filter-tab {
  flex: 1;
  min-width: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 3px;
  padding: 5px 4px;
  border-radius: var(--radius-sm);
  font-size: 11px;
  color: var(--text-secondary);
  white-space: nowrap;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.filter-tab:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.filter-tab.active {
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.filter-count {
  font-style: normal;
  font-size: 10.5px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}

.filter-tab.active .filter-count {
  color: var(--accent);
}

.snap-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.snap-item {
  width: 100%;
  text-align: left;
  padding: 10px;
  border-radius: var(--radius-sm);
  border: 1px solid transparent;
  background: transparent;
  display: flex;
  flex-direction: column;
  gap: 3px;
  cursor: pointer;
}

.snap-item:active {
  background: var(--bg-hover);
}

.snap-item.active {
  background: var(--bg-canvas);
  border-color: var(--accent);
}

.snap-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-size: 12px;
}

.snap-top-right {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.snap-reason {
  font-weight: 600;
  color: var(--text-primary);
  font-size: 12px;
}

.snap-reason.manual {
  color: var(--accent);
}

.snap-reason.system {
  color: var(--status-warn);
}

.snap-words,
.snap-time {
  font-size: 11.5px;
  color: var(--text-muted);
}

.snap-del-btn {
  width: 24px;
  height: 24px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  opacity: 0.72;
  transition: background var(--transition-fast), color var(--transition-fast), opacity var(--transition-fast);
}

.snap-del-btn:active:not(:disabled) {
  background: rgba(220, 38, 38, 0.12);
  color: var(--status-danger);
  opacity: 1;
}

.snap-chevron {
  color: var(--text-muted);
}

.snap-excerpt {
  margin: 2px 0 0;
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.snap-preview {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}

.preview-bar {
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
  flex-shrink: 0;
}

.preview-actions {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

.seg {
  display: inline-flex;
  gap: 4px;
  background: var(--bg-subtle);
  padding: 3px;
  border-radius: var(--radius-sm);
  flex-shrink: 0;
}

.seg.full {
  width: 100%;
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
}

.seg-btn {
  padding: 5px 10px;
  font-size: 12px;
  border-radius: 4px;
  color: var(--text-secondary);
  white-space: nowrap;
  flex-shrink: 0;
}

.seg-btn.active {
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-weight: 500;
}

.danger-ghost-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  color: var(--status-danger);
  font-size: 12px;
  white-space: nowrap;
  flex-shrink: 0;
}

.danger-ghost-btn:active:not(:disabled) {
  background: rgba(220, 38, 38, 0.1);
}

.primary-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 12px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 12.5px;
  white-space: nowrap;
  flex-shrink: 0;
}

.primary-btn:active:not(:disabled) {
  background: var(--accent-hover);
}

.primary-btn.compact {
  padding: 5px 10px;
  font-size: 12px;
}

.primary-btn:disabled {
  opacity: 0.55;
}

.diff-summary-bar {
  padding: 7px 16px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  font-size: 12px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.diff-same-note {
  color: var(--text-muted);
}

.stat-add {
  color: var(--status-ok);
  font-weight: 600;
}

.stat-del {
  color: var(--status-danger);
  font-weight: 600;
}

.diff-box,
.raw-box {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 18px 24px;
  margin: 0;
  font-family: var(--editor-font-family);
  font-size: 14px;
  line-height: 1.8;
  color: var(--text-primary);
  white-space: pre-wrap;
  word-break: break-word;
}

.diff-line {
  display: flex;
  gap: 8px;
  padding: 1px 6px;
  border-radius: 3px;
}

.diff-sign {
  width: 14px;
  flex-shrink: 0;
  font-family: var(--font-mono);
  user-select: none;
}

.diff-text {
  flex: 1;
  min-width: 0;
  font-family: inherit;
}

.diff-add {
  background: rgba(22, 163, 74, 0.12);
  color: var(--text-primary);
}

.diff-del {
  background: rgba(220, 38, 38, 0.12);
  color: var(--text-secondary);
  text-decoration: line-through;
}

.empty-tip {
  padding: 28px 16px;
  font-size: 13px;
  color: var(--text-muted);
  text-align: center;
  line-height: 1.7;
}

.error-tip {
  color: var(--status-danger);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}

.error-tip p {
  margin: 0;
}

.retry-btn {
  color: var(--text-primary);
}

/* Mobile Slide-Over Detail Subpage */
.mobile-detail-layer {
  position: absolute;
  inset: 0;
  z-index: 6;
  display: flex;
  flex-direction: column;
  background: var(--bg-canvas);
  min-height: 0;
}

.detail-icon-btn {
  width: 34px;
  height: 34px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary);
  flex-shrink: 0;
}

.detail-icon-btn:active:not(:disabled) {
  background: var(--bg-hover);
}

.detail-icon-btn.danger {
  color: var(--status-danger);
}

.detail-reason {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detail-time {
  font-size: 11px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detail-head-actions {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.mobile-detail-bar {
  padding: 8px 12px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  flex-shrink: 0;
}

@media (hover: hover) and (pointer: fine) {
  .secondary-btn:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .filter-tab:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .snap-item:hover {
    background: var(--bg-hover);
  }

  .snap-del-btn:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.12);
    color: var(--status-danger);
    opacity: 1;
  }

  .danger-ghost-btn:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.1);
  }

  .primary-btn:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .detail-icon-btn:hover:not(:disabled) {
    background: var(--bg-hover);
  }
}

@media (max-width: 767px) {
  .modal-head-title {
    font-size: 16px;
    font-weight: 700;
  }

  .snap-list-pane {
    border-right: none;
    background: var(--bg-canvas);
  }

  .snap-item {
    background: var(--bg-card);
    border-color: var(--border-subtle);
    padding: 12px;
  }

  .filter-bar {
    padding: 8px 12px;
  }
}
</style>
