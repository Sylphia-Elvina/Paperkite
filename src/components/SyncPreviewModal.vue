<script setup lang="ts">
import { onMounted, onUnmounted } from "vue";
import {
  AlertCircle,
  AlertTriangle,
  Archive,
  ArrowLeft,
  Check,
  ChevronRight,
  CloudDownload,
  FileText,
  Image,
  Info,
  RefreshCw,
  X,
} from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import DiffDegradedBanner from "@/components/common/DiffDegradedBanner.vue";
import {
  actionLabel,
  formatSyncBytes as formatBytes,
  useSyncPreviewModal,
} from "@/composables/useSyncPreviewModal";
import { useSyncStore } from "@/stores/sync";

const emit = defineEmits<{
  (e: "openConflicts"): void;
}>();

const sync = useSyncStore();

const {
  summary,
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
  isBusy,
} = useSyncPreviewModal({
  onOpenConflicts: () => emit("openConflicts"),
});

defineExpose({
  isBusy,
  handleBackPress,
});

onMounted(() => {
  sync.pauseAutoSync();
});

onUnmounted(() => {
  sync.resumeAutoSync();
});
</script>

<template>
  <AppModalShell
    class="preview-mask"
    aria-label="云端同步变更预览"
    :close-disabled="actionBusy"
    @close="handleHeaderClose"
  >
    <div class="preview-card">
      <!-- Header -->
      <div class="preview-head">
        <div class="head-left">
          <button
            v-if="isDetailView"
            type="button"
            class="icon-back-btn"
            :disabled="actionBusy"
            title="返回变更列表"
            @click="backToList"
          >
            <ArrowLeft :size="16" />
          </button>
          <CloudDownload v-else :size="17" class="head-icon" />

          <div class="head-titles">
            <template v-if="isDetailView && selectedItem">
              <div class="head-main-title">
                <span class="action-badge" :class="`action-${selectedItem.action}`">
                  {{ actionLabel(selectedItem.action) }}
                </span>
                <span class="title-ellipsis">{{ selectedItem.title }}</span>
              </div>
              <div v-if="selectedItem.bookTitle" class="head-sub">
                {{ selectedItem.bookTitle }} · {{ selectedItem.subtitle ?? selectedItem.relPath }}
              </div>
            </template>
            <template v-else>
              <div class="head-main-title">云端变更预览确认</div>
              <div v-if="summary" class="head-sub">
                共 {{ summary.items.length }} 项云端变更待写入本地（清单版本 rev {{ summary.remoteRev }}）
              </div>
            </template>
          </div>
        </div>

        <button
          type="button"
          class="close-btn"
          title="取消同步"
          :disabled="actionBusy"
          @click="handleHeaderClose"
        >
          <X :size="16" />
        </button>
      </div>

      <!-- List View -->
      <template v-if="!isDetailView && summary">
        <div class="summary-strip">
          <div class="summary-pills">
            <span v-if="summary.addCount > 0" class="stat-pill action-add">
              新增 {{ summary.addCount }}
            </span>
            <span v-if="summary.modifyCount > 0" class="stat-pill action-modify">
              修改 {{ summary.modifyCount }}
            </span>
            <span v-if="summary.deleteCount > 0" class="stat-pill action-delete">
              删除 {{ summary.deleteCount }}
            </span>
            <span v-if="summary.mergeCount > 0" class="stat-pill action-merge">
              合并 {{ summary.mergeCount }}
            </span>
            <span v-if="summary.conflictCount > 0" class="stat-pill action-conflict">
              冲突 {{ summary.conflictCount }}
            </span>
          </div>
          <div v-if="summary.localUploadCount > 0 || summary.localDeleteRemoteCount > 0" class="local-note">
            同时将推送本机 {{ summary.localUploadCount + summary.localDeleteRemoteCount }} 项本地改动
          </div>
        </div>

        <div v-if="summary.lightweightMode && summary.degradedReason" class="degraded-banner">
          <AlertTriangle :size="14" class="banner-icon" />
          <span>{{ summary.degradedReason }}</span>
        </div>

        <div class="change-list">
          <button
            v-for="item in summary.items"
            :key="item.relPath"
            type="button"
            class="change-row"
            :disabled="actionBusy"
            @click="openItemDetail(item)"
          >
            <span class="action-badge" :class="`action-${item.action}`">
              {{ actionLabel(item.action) }}
            </span>

            <div class="row-main">
              <div class="row-title-line">
                <Image v-if="item.isBinary" :size="13" class="row-kind-icon" />
                <FileText v-else :size="13" class="row-kind-icon" />
                <span class="row-title">{{ item.title }}</span>
              </div>
              <div class="row-meta">
                <span v-if="item.bookTitle">{{ item.bookTitle }}</span>
                <span v-if="item.bookTitle && item.subtitle" class="meta-dot">·</span>
                <span v-if="item.subtitle">{{ item.subtitle }}</span>
              </div>
            </div>

            <div class="row-stat">
              <template v-if="item.addedLines !== null || item.deletedLines !== null">
                <span v-if="(item.addedLines ?? 0) > 0" class="stat-add">+{{ item.addedLines }}</span>
                <span v-if="(item.deletedLines ?? 0) > 0" class="stat-del">-{{ item.deletedLines }}</span>
                <span
                  v-if="(item.addedLines ?? 0) === 0 && (item.deletedLines ?? 0) === 0"
                  class="stat-neutral"
                >
                  格式调整
                </span>
              </template>
              <span v-else-if="item.summaryText" class="stat-summary">
                {{ item.summaryText }}
              </span>
              <span v-else class="stat-summary">
                {{ formatBytes(item.remoteSizeBytes || item.localSizeBytes) }}
              </span>
            </div>

            <ChevronRight :size="15" class="row-arrow" />
          </button>
        </div>
      </template>

      <!-- Detail Diff Sub-View -->
      <template v-else-if="isDetailView">
        <div class="detail-toolbar">
          <button
            type="button"
            class="back-list-btn"
            :disabled="actionBusy"
            @click="backToList"
          >
            <ArrowLeft :size="13" />
            <span>返回变更列表</span>
          </button>

          <div v-if="detail && !detail.isBinary" class="detail-toggle">
            <button
              type="button"
              class="toggle-chip"
              :class="{ active: onlyChangedLines }"
              @click="onlyChangedLines = true"
            >
              仅看变动行
            </button>
            <button
              type="button"
              class="toggle-chip"
              :class="{ active: !onlyChangedLines }"
              @click="onlyChangedLines = false"
            >
              查看全文
            </button>
          </div>
        </div>

        <div v-if="detailLoading" class="detail-state">
          <RefreshCw :size="16" class="spin" />
          <span>正在加载云端内容差异…</span>
        </div>

        <div v-else-if="detailError" class="detail-state error">
          <AlertCircle :size="16" />
          <span>{{ detailError }}</span>
          <button type="button" class="secondary-btn" @click="retryLoadDetail">重新加载</button>
        </div>

        <template v-else-if="detail">
          <div v-if="detail.note" class="detail-note">
            <Info :size="14" class="note-icon" />
            <span>{{ detail.note }}</span>
          </div>

          <DiffDegradedBanner v-if="!detail.isBinary && diffResult.degraded" />

          <div v-if="detail.isBinary" class="detail-state">
            <Image :size="24" class="binary-icon" />
            <span>{{ detail.note ?? "二进制图片文件不支持文本差异预览" }}</span>
          </div>

          <div v-else class="diff-viewer">
            <div
              v-for="(row, idx) in displayDiffRows"
              :key="idx"
              class="diff-row"
              :class="row.kind === 'fold' ? 'diff-fold' : `diff-${row.type}`"
            >
              <template v-if="row.kind === 'fold'">
                <span class="diff-sign">⋯</span>
                <span class="diff-text">已折叠 {{ row.foldedCount }} 行未变动内容</span>
              </template>
              <template v-else>
                <span class="diff-sign">
                  {{ row.type === "add" ? "+" : row.type === "del" ? "-" : " " }}
                </span>
                <span class="diff-text">{{ row.text || " " }}</span>
              </template>
            </div>
          </div>
        </template>
      </template>

      <!-- Error Banner -->
      <div v-if="actionError" class="action-error">
        <AlertCircle :size="14" />
        <span>{{ actionError }}</span>
      </div>

      <!-- Footer -->
      <div class="preview-foot">
        <button
          type="button"
          class="secondary-btn"
          :disabled="actionBusy"
          @click="handleCancel"
        >
          取消
        </button>

        <div class="foot-right">
          <button
            type="button"
            class="secondary-btn"
            :disabled="actionBusy || !summary"
            @click="handleExportZip"
          >
            <Archive :size="13" />
            <span>另存云端变更 (.zip)</span>
          </button>
          <button
            type="button"
            class="primary-btn"
            :disabled="actionBusy || !summary"
            @click="handleApply"
          >
            <Check :size="14" />
            <span>{{ actionBusy ? "处理中…" : "确认应用" }}</span>
          </button>
        </div>
      </div>
    </div>
  </AppModalShell>
</template>

<style scoped>
.preview-mask {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.45);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 108;
  padding: 20px;
}

.preview-card {
  width: min(760px, 100%);
  height: min(680px, 90vh);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.preview-head {
  min-height: 54px;
  padding: 10px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-chrome);
  flex-shrink: 0;
}

.head-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  flex: 1;
}

.head-icon {
  color: var(--accent);
  flex-shrink: 0;
}

.icon-back-btn,
.close-btn {
  width: 30px;
  height: 30px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.icon-back-btn:hover:not(:disabled),
.close-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.head-titles {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.head-main-title {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
  min-width: 0;
}

.title-ellipsis {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.head-sub {
  font-size: 12px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.summary-strip {
  padding: 10px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  flex-shrink: 0;
}

.summary-pills {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

.stat-pill,
.action-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 2px 7px;
  border-radius: 999px;
  font-size: 11.5px;
  font-weight: 600;
  line-height: 1.4;
  flex-shrink: 0;
}

.action-add {
  background: rgba(22, 163, 74, 0.12);
  color: var(--status-ok);
}

.action-modify {
  background: var(--accent-soft);
  color: var(--accent);
}

.action-delete,
.action-conflict {
  background: rgba(220, 38, 38, 0.12);
  color: var(--status-danger);
}

.action-merge {
  background: rgba(217, 119, 6, 0.12);
  color: var(--status-warn);
}

.local-note {
  font-size: 12px;
  color: var(--text-secondary);
}

.degraded-banner {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 16px;
  background: rgba(217, 119, 6, 0.1);
  border-bottom: 1px solid var(--border-subtle);
  color: var(--status-warn);
  font-size: 12px;
  line-height: 1.5;
  flex-shrink: 0;
}

.banner-icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.change-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 8px 10px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.change-row {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  border: 1px solid transparent;
  text-align: left;
  transition: background var(--transition-fast), border-color var(--transition-fast);
}

.change-row:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--border-subtle);
}

.row-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.row-title-line {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.row-kind-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.row-title {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-meta {
  font-size: 11.5px;
  color: var(--text-muted);
  display: flex;
  align-items: center;
  gap: 5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.meta-dot {
  opacity: 0.7;
}

.row-stat {
  display: flex;
  align-items: center;
  gap: 6px;
  font-family: var(--font-mono);
  font-size: 12px;
  flex-shrink: 0;
}

.stat-add {
  color: var(--status-ok);
  font-weight: 600;
}

.stat-del {
  color: var(--status-danger);
  font-weight: 600;
}

.stat-neutral,
.stat-summary {
  font-family: var(--font-sans);
  font-size: 11.5px;
  color: var(--text-secondary);
}

.row-arrow {
  color: var(--text-muted);
  flex-shrink: 0;
}

.detail-toolbar {
  padding: 8px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  flex-shrink: 0;
}

.back-list-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
  font-size: 12px;
  color: var(--text-primary);
}

.back-list-btn:hover:not(:disabled) {
  background: var(--bg-hover);
}

.detail-toggle {
  display: inline-flex;
  padding: 2px;
  border-radius: var(--radius-sm);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
}

.toggle-chip {
  padding: 3px 9px;
  border-radius: 4px;
  font-size: 12px;
  color: var(--text-secondary);
}

.toggle-chip.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 500;
  box-shadow: var(--shadow-card);
}

.detail-note {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 16px;
  background: var(--accent-soft);
  border-bottom: 1px solid var(--border-subtle);
  color: var(--text-primary);
  font-size: 12px;
  line-height: 1.5;
  flex-shrink: 0;
}

.note-icon {
  color: var(--accent);
  flex-shrink: 0;
  margin-top: 2px;
}

.detail-state {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 24px;
  color: var(--text-secondary);
  font-size: 13px;
  text-align: center;
}

.detail-state.error {
  color: var(--status-danger);
}

.binary-icon {
  color: var(--text-muted);
}

.diff-viewer {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 8px 0;
  font-family: var(--font-mono);
  font-size: 12.5px;
  line-height: 1.6;
}

.diff-row {
  display: flex;
  align-items: flex-start;
  padding: 1px 14px;
  white-space: pre-wrap;
  word-break: break-word;
}

.diff-sign {
  width: 18px;
  flex-shrink: 0;
  user-select: none;
  color: var(--text-muted);
}

.diff-text {
  flex: 1;
  min-width: 0;
}

.diff-add {
  background: rgba(22, 163, 74, 0.12);
}

.diff-add .diff-sign {
  color: var(--status-ok);
  font-weight: 700;
}

.diff-del {
  background: rgba(220, 38, 38, 0.12);
}

.diff-del .diff-sign {
  color: var(--status-danger);
  font-weight: 700;
}

.diff-fold {
  background: var(--bg-subtle);
  color: var(--text-muted);
  font-family: var(--font-sans);
  font-size: 11.5px;
  padding: 4px 14px;
  margin: 4px 0;
}

.action-error {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 8px 16px;
  background: rgba(220, 38, 38, 0.1);
  border-top: 1px solid rgba(220, 38, 38, 0.2);
  color: var(--status-danger);
  font-size: 12.5px;
  flex-shrink: 0;
}

.preview-foot {
  padding: 12px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-chrome);
  flex-shrink: 0;
}

.foot-right {
  display: flex;
  align-items: center;
  gap: 8px;
}

.secondary-btn,
.primary-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: 34px;
  padding: 0 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
  transition: background var(--transition-fast), opacity var(--transition-fast);
}

.secondary-btn {
  border: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
  color: var(--text-primary);
}

.secondary-btn:hover:not(:disabled) {
  background: var(--bg-hover);
}

.primary-btn {
  background: var(--accent);
  color: #ffffff;
}

.primary-btn:hover:not(:disabled) {
  background: var(--accent-hover);
}

.secondary-btn:disabled,
.primary-btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 640px) {
  .preview-mask {
    padding: 0;
  }

  .preview-card {
    width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
  }

  .preview-head {
    padding-top: calc(10px + env(safe-area-inset-top, 0px));
  }

  .preview-foot {
    flex-wrap: wrap;
    padding: 10px 12px calc(10px + env(safe-area-inset-bottom, 0px));
  }

  .foot-right {
    flex: 1;
    justify-content: flex-end;
  }

  .secondary-btn,
  .primary-btn {
    padding: 0 11px;
    font-size: 12.5px;
  }
}
</style>
