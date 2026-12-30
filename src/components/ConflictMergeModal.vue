<script setup lang="ts">
import { toRef } from "vue";
import { AlertTriangle, Check, GitMerge, Trash2 } from "@lucide/vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import AppWorkflowShell from "@/components/common/AppWorkflowShell.vue";
import UnifiedLineDiffViewer from "@/components/common/UnifiedLineDiffViewer.vue";
import { useConflictMergeModal } from "@/composables/useConflictMergeModal";

const props = defineProps<{
  focusChapterId?: string | null;
}>();

const emit = defineEmits<{
  (e: "close"): void;
}>();

const {
  sync,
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
} = useConflictMergeModal({
  focusChapterId: toRef(props, "focusChapterId"),
  onClose: () => emit("close"),
});
</script>

<template>
  <AppWorkflowShell
    :title="`同步冲突处理 (${sync.conflicts.length})`"
    aria-label="同步冲突处理"
    size="wide"
    height="tall"
    :z-index-offset="10"
    :close-disabled="closeDisabled"
    @close="handleRequestClose"
  >
    <template #icon>
      <GitMerge :size="16" class="warn-icon" />
    </template>

    <div v-if="loading && sync.conflicts.length === 0" class="state-wrap">
      <AppStateNotice
        variant="loading"
        title="正在读取冲突内容…"
        message="正在核对本地主文件与云端冲突副本，请稍候"
      />
    </div>

    <div v-else-if="loadError && sync.conflicts.length === 0" class="state-wrap">
      <AppStateNotice variant="error" title="读取冲突列表失败" :message="loadError">
        <template #action>
          <button type="button" class="secondary-btn" @click="void loadConflictList()">
            重新加载
          </button>
        </template>
      </AppStateNotice>
    </div>

    <div v-else-if="sync.conflicts.length === 0" class="empty-all">
      <p>当前没有任何未解决的同步冲突，云同步已恢复可用。</p>
      <button
        type="button"
        class="secondary-btn"
        :disabled="closeDisabled"
        @click="handleRequestClose"
      >
        关闭
      </button>
    </div>

    <div v-else class="modal-body">
      <aside class="conflict-list">
        <button
          v-for="item in sync.conflicts"
          :key="item.id"
          type="button"
          class="conflict-item"
          :class="{ active: selectedConflict?.id === item.id }"
          :disabled="actionLocked"
          @click="selectConflictItem(item.id)"
        >
          <div class="c-top">
            <span class="c-kind">{{ getItemKindLabel(item) }}</span>
            <span class="c-time">{{ formatTime(item.createdAt) }}</span>
          </div>
          <div class="c-title">
            {{ getItemDisplayTitle(item) }}
          </div>
          <div class="c-meta-row">
            <span v-if="item.bookTitle" class="c-book">{{ item.bookTitle }}</span>
            <span v-if="hasItemAbnormalState(item)" class="c-abnormal-tag">异常</span>
          </div>
        </button>
      </aside>

      <section v-if="selectedConflict" class="merge-workspace">
        <div class="workspace-toolbar">
          <div class="mode-tabs" role="tablist" aria-label="对比视图模式">
            <button
              type="button"
              role="tab"
              class="mode-tab"
              :aria-selected="viewMode === 'diff'"
              :class="{ active: viewMode === 'diff' }"
              :disabled="actionLocked"
              @click="viewMode = 'diff'"
            >
              差异对比
            </button>
            <button
              type="button"
              role="tab"
              class="mode-tab"
              :aria-selected="viewMode === 'fulltext'"
              :class="{ active: viewMode === 'fulltext' }"
              :disabled="actionLocked"
              @click="viewMode = 'fulltext'"
            >
              查看全文
            </button>
          </div>

          <div class="toolbar-summary">
            <span class="side-stat local">
              本地：{{
                selectedConflict.targetMissing
                  ? "缺失"
                  : selectedConflict.localError
                    ? "异常"
                    : `${selectedConflict.currentWordCount} 字`
              }}
            </span>
            <span class="side-sep">·</span>
            <span class="side-stat remote">
              云端：{{ selectedConflict.remoteError ? "异常" : `${selectedConflict.conflictWordCount} 字` }}
            </span>
          </div>
        </div>

        <div v-if="syncBusy" class="sync-busy-banner">
          <AlertTriangle :size="15" />
          <span>当前正在执行同步任务，请等待完成后再进行冲突裁决。</span>
        </div>

        <div v-if="abnormalNoticeText" class="abnormal-banner">
          <AlertTriangle :size="15" class="abnormal-icon" />
          <span>{{ abnormalNoticeText }}</span>
        </div>

        <!-- D1: Unified single-column red/green folded line diff -->
        <div v-if="viewMode === 'diff'" class="diff-container">
          <UnifiedLineDiffViewer
            :lines="diffResult.lines"
            :degraded="diffResult.degraded"
            :fold-unchanged="true"
            :reset-key="selectedConflict.id"
            legend-del-label="本地独有"
            legend-add-label="云端独有"
            empty-text="（本地与云端内容一致，无行级差异）"
          />
        </div>

        <!-- F1: Fulltext view (Desktop side-by-side / Mobile segmented switcher) -->
        <div v-else class="fulltext-container">
          <div class="mobile-side-switch" role="tablist" aria-label="移动端全文版本切换">
            <button
              type="button"
              role="tab"
              class="side-switch-btn"
              :aria-selected="mobileFulltextSide === 'local'"
              :class="{ active: mobileFulltextSide === 'local' }"
              :disabled="actionLocked"
              @click="mobileFulltextSide = 'local'"
            >
              本地版本
            </button>
            <button
              type="button"
              role="tab"
              class="side-switch-btn"
              :aria-selected="mobileFulltextSide === 'remote'"
              :class="{ active: mobileFulltextSide === 'remote' }"
              :disabled="actionLocked"
              @click="mobileFulltextSide = 'remote'"
            >
              云端版本
            </button>
          </div>

          <div class="fulltext-columns">
            <article
              class="fulltext-pane"
              :class="{ 'mobile-hidden': mobileFulltextSide !== 'local' }"
            >
              <header class="pane-header">
                <span class="pane-badge local">本地版本</span>
                <span class="pane-meta">
                  {{
                    selectedConflict.targetMissing
                      ? "文件缺失"
                      : selectedConflict.localError
                        ? "文件异常"
                        : `${selectedConflict.currentWordCount} 字`
                  }}
                </span>
              </header>
              <div class="pane-scroll">
                <div v-if="selectedConflict.targetMissing" class="fulltext-empty">
                  （本地主文件已缺失）
                </div>
                <div
                  v-else-if="selectedConflict.localError && localFulltextLines.length === 0"
                  class="fulltext-empty"
                >
                  （本地文件读取异常）
                </div>
                <div v-else-if="localFulltextLines.length === 0" class="fulltext-empty">
                  （内容为空）
                </div>
                <div v-else class="fulltext-body">
                  <p v-for="(line, idx) in localFulltextLines" :key="idx" class="fulltext-line">
                    {{ line || "\u00a0" }}
                  </p>
                </div>
              </div>
            </article>

            <article
              class="fulltext-pane"
              :class="{ 'mobile-hidden': mobileFulltextSide !== 'remote' }"
            >
              <header class="pane-header">
                <span class="pane-badge remote">云端版本</span>
                <span class="pane-meta">
                  {{
                    selectedConflict.remoteError
                      ? "副本异常"
                      : `${selectedConflict.conflictWordCount} 字`
                  }}
                </span>
              </header>
              <div class="pane-scroll">
                <div
                  v-if="selectedConflict.remoteError && remoteFulltextLines.length === 0"
                  class="fulltext-empty"
                >
                  （云端副本读取异常）
                </div>
                <div v-else-if="remoteFulltextLines.length === 0" class="fulltext-empty">
                  （内容为空）
                </div>
                <div v-else class="fulltext-body">
                  <p v-for="(line, idx) in remoteFulltextLines" :key="idx" class="fulltext-line">
                    {{ line || "\u00a0" }}
                  </p>
                </div>
              </div>
            </article>
          </div>
        </div>
      </section>
    </div>

    <template #footer>
      <div v-if="selectedConflict" class="footer-bar">
        <span class="footer-hint">
          {{
            supportsSnapshotBackup
              ? "选择任一版本后，另一版本会自动存入历史快照，随时可回溯。"
              : "选择任一版本后将直接采用并解除冲突冻结。"
          }}
        </span>

        <div class="footer-actions">
          <button
            v-if="showAbnormalCleanup"
            type="button"
            class="danger-outline-btn"
            :disabled="actionLocked"
            @click="void handleAbnormalCleanup()"
          >
            <Trash2 :size="14" />
            <span>清理异常冲突副本</span>
          </button>

          <button
            type="button"
            class="choice-btn local-btn"
            :disabled="actionLocked || !canAdoptLocal"
            @click="void handleChoose('local')"
          >
            <Check :size="14" />
            <span>{{ resolving ? "正在处理…" : "采用本地版本" }}</span>
          </button>

          <button
            type="button"
            class="choice-btn remote-btn"
            :disabled="actionLocked || !canAdoptRemote"
            @click="void handleChoose('remote')"
          >
            <Check :size="14" />
            <span>{{ resolving ? "正在处理…" : "采用云端版本" }}</span>
          </button>
        </div>
      </div>
    </template>
  </AppWorkflowShell>
</template>

<style scoped>
.warn-icon {
  color: var(--status-warn);
  flex-shrink: 0;
}

.state-wrap,
.empty-all {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  padding: 36px 20px;
  color: var(--text-secondary);
  font-size: 13.5px;
  text-align: center;
}

.modal-body {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 248px 1fr;
}

.conflict-list {
  border-right: 1px solid var(--border-subtle);
  overflow-y: auto;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  background: var(--bg-sidebar);
}

.conflict-item {
  text-align: left;
  padding: 10px 11px;
  border-radius: var(--radius-sm);
  border: 1px solid transparent;
  background: transparent;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 4px;
  transition: background var(--transition-fast), border-color var(--transition-fast);
}

.conflict-item.active {
  background: var(--bg-elevated);
  border-color: var(--border-strong);
}

.conflict-item:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.c-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-size: 11px;
}

.c-kind {
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--bg-active);
  color: var(--text-secondary);
  font-weight: 500;
}

.c-time {
  color: var(--text-muted);
}

.c-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.c-meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  min-height: 16px;
}

.c-book {
  font-size: 11.5px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.c-abnormal-tag {
  flex-shrink: 0;
  padding: 0 5px;
  border-radius: 4px;
  font-size: 10.5px;
  font-weight: 600;
  color: var(--status-danger);
  background: rgba(220, 38, 38, 0.1);
}

.merge-workspace {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}

.workspace-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
  flex-wrap: wrap;
}

.mode-tabs {
  display: inline-flex;
  background: var(--bg-subtle);
  padding: 3px;
  border-radius: var(--radius-sm);
  gap: 3px;
}

.mode-tab {
  padding: 5px 12px;
  border: none;
  background: transparent;
  color: var(--text-secondary);
  font-size: 12.5px;
  border-radius: calc(var(--radius-sm) - 2px);
  cursor: pointer;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.mode-tab.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
}

.mode-tab:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.toolbar-summary {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-secondary);
}

.side-sep {
  color: var(--text-muted);
}

.sync-busy-banner,
.abnormal-banner {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin: 10px 14px 0;
  padding: 9px 12px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  line-height: 1.5;
}

.sync-busy-banner {
  background: var(--bg-subtle);
  border: 1px solid var(--border-strong);
  color: var(--text-primary);
}

.abnormal-banner {
  background: rgba(220, 38, 38, 0.1);
  border: 1px solid var(--status-danger);
  color: var(--status-danger);
}

.abnormal-icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.diff-container,
.fulltext-container {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.mobile-side-switch {
  display: none;
}

.fulltext-columns {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 1fr 1fr;
}

.fulltext-pane {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--bg-canvas);
}

.fulltext-pane + .fulltext-pane {
  border-left: 1px solid var(--border-subtle);
}

.pane-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 8px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  flex-shrink: 0;
}

.pane-badge {
  font-size: 12px;
  font-weight: 600;
  padding: 2px 8px;
  border-radius: 999px;
}

.pane-badge.local {
  background: rgba(220, 38, 38, 0.1);
  color: var(--status-danger);
}

.pane-badge.remote {
  background: var(--accent-soft);
  color: var(--accent);
}

.pane-meta {
  font-size: 11.5px;
  color: var(--text-muted);
}

.pane-scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.fulltext-empty {
  padding: 28px 18px;
  text-align: center;
  color: var(--text-muted);
  font-size: 13px;
}

.fulltext-body {
  padding: 16px 20px 24px;
  font-family: var(--font-sans);
  font-size: 14px;
  line-height: 1.85;
  color: var(--text-primary);
}

.fulltext-line {
  margin: 0 0 0.45em;
  white-space: pre-wrap;
  word-break: break-word;
}

.fulltext-line:last-child {
  margin-bottom: 0;
}

.footer-bar {
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.footer-hint {
  font-size: 12px;
  color: var(--text-muted);
  line-height: 1.4;
}

.footer-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  margin-left: auto;
}

.choice-btn,
.secondary-btn,
.danger-outline-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 8px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition: background var(--transition-fast), border-color var(--transition-fast), opacity var(--transition-fast);
}

.local-btn {
  border: 1px solid var(--border-strong);
  background: var(--bg-elevated);
  color: var(--text-primary);
}

.remote-btn {
  border: 1px solid var(--accent);
  background: var(--accent);
  color: #ffffff;
}

.secondary-btn {
  border: 1px solid var(--border-strong);
  background: var(--bg-elevated);
  color: var(--text-primary);
}

.danger-outline-btn {
  border: 1px solid var(--status-danger);
  background: transparent;
  color: var(--status-danger);
}

.choice-btn:disabled,
.secondary-btn:disabled,
.danger-outline-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

@media (hover: hover) and (pointer: fine) {
  .conflict-item:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .local-btn:hover:not(:disabled),
  .secondary-btn:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .remote-btn:hover:not(:disabled) {
    opacity: 0.92;
  }
  .danger-outline-btn:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.1);
  }
}

@media (max-width: 767px) {
  .modal-body {
    grid-template-columns: 1fr;
    grid-template-rows: auto 1fr;
  }

  .conflict-list {
    border-right: none;
    border-bottom: 1px solid var(--border-subtle);
    max-height: 124px;
    padding: 8px 10px;
  }

  .mobile-side-switch {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-elevated);
    flex-shrink: 0;
  }

  .side-switch-btn {
    padding: 7px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }

  .side-switch-btn.active {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  .side-switch-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .fulltext-columns {
    grid-template-columns: 1fr;
  }

  .fulltext-pane + .fulltext-pane {
    border-left: none;
  }

  .fulltext-pane.mobile-hidden {
    display: none;
  }

  .footer-bar {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .footer-actions {
    width: 100%;
    margin-left: 0;
    display: grid;
    grid-template-columns: 1fr 1fr;
  }

  .danger-outline-btn {
    grid-column: 1 / -1;
  }
}
</style>
