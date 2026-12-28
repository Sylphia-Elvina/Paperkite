<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { AlertTriangle, Check, GitMerge, Trash2, X } from "@lucide/vue";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import AppModalShell from "@/components/common/AppModalShell.vue";
import DiffDegradedBanner from "@/components/common/DiffDegradedBanner.vue";
import type { ConflictItem } from "@/types/models";
import { formatShortDateTime } from "@/utils/dateFormat";
import { computeSideBySideBlocksResult } from "@/utils/diff";

const props = defineProps<{
  focusChapterId?: string | null;
}>();

const emit = defineEmits<{
  (e: "close"): void;
}>();

const sync = useSyncStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const launcher = useModalLauncherStore();

const selectedId = ref<string | null>(null);
const viewMode = ref<"split" | "editor">("split");
const choices = ref<Record<number, "left" | "right" | "both">>({});
const mergedDraft = ref("");
const manualEdited = ref(false);
const resolving = ref(false);
const syncBusy = computed(() => sync.syncing);
const actionLocked = computed(() => resolving.value || syncBusy.value);

const selectedConflict = computed<ConflictItem | null>(
  () => sync.conflicts.find((c) => c.id === selectedId.value) ?? sync.conflicts[0] ?? null,
);

const diffResult = computed(() => {
  if (!selectedConflict.value) return { blocks: [], degraded: false };
  return computeSideBySideBlocksResult(
    selectedConflict.value.currentContent,
    selectedConflict.value.conflictContent,
  );
});

const blocks = computed(() => diffResult.value.blocks);
const diffDegraded = computed(() => diffResult.value.degraded);

const KIND_LABELS: Record<string, string> = {
  chapter: "正文",
  outline: "大纲",
  entity: "设定",
  note: "笔记",
  other: "文件",
};

function rebuildMergedFromChoices() {
  const out: string[] = [];
  for (const b of blocks.value) {
    if (b.kind === "same") {
      out.push(...b.leftLines);
    } else {
      const pick = choices.value[b.id] ?? "left";
      if (pick === "left") {
        out.push(...b.leftLines);
      } else if (pick === "right") {
        out.push(...b.rightLines);
      } else {
        out.push(...b.leftLines, ...b.rightLines);
      }
    }
  }
  mergedDraft.value = out.join("\n");
  manualEdited.value = false;
}

watch(
  () => selectedConflict.value?.id ?? null,
  (nextId) => {
    choices.value = {};
    if (nextId && selectedConflict.value) {
      selectedId.value = nextId;
      rebuildMergedFromChoices();
    } else {
      mergedDraft.value = "";
      manualEdited.value = false;
    }
  },
  { immediate: true },
);

async function confirmOverwriteManualEdit(): Promise<boolean> {
  if (!manualEdited.value) return true;
  return dialog.confirm({
    title: "覆盖手动编辑内容",
    message: "你已在「最终合并结果编辑」中手动修改内容，继续按段采用或全选将覆盖手改内容，是否继续？",
    confirmText: "继续覆盖",
    danger: true,
  });
}

async function selectConflictItem(conflictId: string) {
  if (resolving.value || conflictId === selectedConflict.value?.id) return;
  if (manualEdited.value) {
    const ok = await dialog.confirm({
      title: "切换冲突项",
      message: "你已在「最终合并结果编辑」中手动修改了当前冲突内容，切换冲突项将丢失未提交的手改内容，是否继续？",
      confirmText: "放弃并切换",
      danger: true,
    });
    if (!ok) return;
  }
  selectedId.value = conflictId;
}

async function pickBlock(blockId: number, pick: "left" | "right" | "both") {
  if (resolving.value) return;
  if (!(await confirmOverwriteManualEdit())) return;
  choices.value = { ...choices.value, [blockId]: pick };
  rebuildMergedFromChoices();
}

async function adoptAll(side: "left" | "right") {
  if (resolving.value) return;
  if (!(await confirmOverwriteManualEdit())) return;
  const next: Record<number, "left" | "right" | "both"> = {};
  for (const b of blocks.value) {
    if (b.kind === "diff") {
      next[b.id] = side;
    }
  }
  choices.value = next;
  rebuildMergedFromChoices();
}

async function handleResolve() {
  const conflict = selectedConflict.value;
  if (!conflict || actionLocked.value || conflict.targetMissing || conflict.readError) return;
  // Snapshot merged content before any async flush so selection/UI mutations cannot cross-write.
  const resolvedText = mergedDraft.value;
  resolving.value = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      ws.setError("当前存在未保存成功的修改，请先重试保存后再合并冲突");
      return;
    }
    await sync.resolveConflict(conflict.id, resolvedText);

    if (
      conflict.kind === "chapter" &&
      conflict.bookId &&
      conflict.chapterId &&
      ws.currentBook?.id === conflict.bookId &&
      ws.currentChapterId === conflict.chapterId
    ) {
      ws.applyRestoredChapterContent(resolvedText);
      await ws.refreshCurrentBookTree();
    } else if (conflict.kind === "outline") {
      const outlineMatch = /^books\/[^/]+\/outlines\/([^/.]+)\.md$/.exec(conflict.targetPath);
      const chapMatch = /^books\/[^/]+\/outlines\/chap_([^/.]+)\.md$/.exec(conflict.targetPath);
      if (
        chapMatch &&
        conflict.bookId &&
        ws.currentBook?.id === conflict.bookId &&
        ws.currentChapterId === chapMatch[1]
      ) {
        ws.syncChapterOutlineFromTab(chapMatch[1], resolvedText, {
          bookId: conflict.bookId,
          force: true,
        });
      }
      if (outlineMatch) {
        launcher.notifyOutlineRestored(outlineMatch[1]);
      } else {
        launcher.notifyAllOutlinesUpdated();
      }
    } else if (conflict.kind === "note") {
      if (conflict.bookId && ws.currentBook?.id === conflict.bookId) {
        await ws.refreshBookNotes();
      }
      const noteMatch = /^books\/[^/]+\/notes\/([^/.]+)\.json$/.exec(conflict.targetPath);
      if (noteMatch) {
        launcher.notifyNoteRestored(noteMatch[1]);
      } else {
        launcher.notifyAllNotesUpdated();
      }
    } else if (conflict.kind === "entity") {
      if (conflict.bookId && ws.currentBook?.id === conflict.bookId) {
        await ws.refreshEntities();
      }
      const entityMatch = /^books\/[^/]+\/entities\/([^/.]+)\.json$/.exec(conflict.targetPath);
      if (entityMatch) {
        launcher.notifyEntityRestored(entityMatch[1]);
      } else {
        launcher.notifyEntityRestored("*");
      }
    }

    ws.showToast("冲突已合并并清理副本（原主文件已自动快照备份）");
    if (sync.conflicts.length === 0) {
      emit("close");
    }
  } catch (err) {
    ws.setError(err);
  } finally {
    resolving.value = false;
  }
}

async function handleDiscard() {
  const conflict = selectedConflict.value;
  if (!conflict || actionLocked.value) return;
  const ok = await dialog.confirm({
    title: "丢弃冲突副本",
    message: conflict.targetMissing
      ? `原文件（${conflict.targetPath}）或所属作品已不存在。确认直接删除此冲突副本吗？此操作不可撤销。`
      : `确认放弃冲突副本「${conflict.conflictFileName}」并保留当前主文件吗？此操作不可撤销。`,
    confirmText: "丢弃副本",
    danger: true,
  });
  if (!ok) return;
  resolving.value = true;
  try {
    await sync.discardConflict(conflict.id);
    ws.showToast("已丢弃冲突副本");
    if (sync.conflicts.length === 0) {
      emit("close");
    }
  } catch (err) {
    ws.setError(err);
  } finally {
    resolving.value = false;
  }
}

function formatTime(iso: string): string {
  return formatShortDateTime(iso);
}

defineExpose({
  isResolving: () => resolving.value,
});

onMounted(async () => {
  sync.pauseAutoSync();
  await sync.refreshStatusAndConflicts();
  if (props.focusChapterId) {
    const target = sync.conflicts.find((c) => c.chapterId === props.focusChapterId);
    if (target) {
      selectedId.value = target.id;
    }
  }
});

onUnmounted(() => {
  sync.resumeAutoSync();
});
</script>

<template>
  <AppModalShell
    class="modal-mask"
    aria-label="合并冲突"
    :close-disabled="resolving"
    @close="emit('close')"
  >
    <div class="modal-card">
      <div class="modal-head">
        <div class="head-title">
          <GitMerge :size="16" class="warn-icon" />
          <span>冲突副本对比与合并 ({{ sync.conflicts.length }})</span>
        </div>
        <button class="close-btn" title="关闭" :disabled="resolving" @click="emit('close')">
          <X :size="16" />
        </button>
      </div>

      <div v-if="sync.conflicts.length === 0" class="empty-all">
        <p>当前没有任何未解决的同步冲突，所有稿件均已保持一致。</p>
        <button class="secondary-btn" @click="emit('close')">关闭</button>
      </div>

      <div v-else class="modal-body">
        <aside class="conflict-list">
          <button
            v-for="item in sync.conflicts"
            :key="item.id"
            class="conflict-item"
            :class="{ active: selectedConflict?.id === item.id }"
            :disabled="resolving"
            @click="void selectConflictItem(item.id)"
          >
            <div class="c-top">
              <span class="c-kind">{{ KIND_LABELS[item.kind] ?? "文件" }}</span>
              <span class="c-time">{{ formatTime(item.createdAt) }}</span>
            </div>
            <div class="c-title">
              {{ item.chapterTitle || item.targetPath }}
            </div>
            <div class="c-sub">
              {{ item.bookTitle ? `《${item.bookTitle}》 · ` : "" }}
              主 {{ item.currentWordCount }} 字 / 副本 {{ item.conflictWordCount }} 字
            </div>
          </button>
        </aside>

        <section v-if="selectedConflict" class="merge-stage">
          <div class="stage-toolbar">
            <div class="seg">
              <button
                class="seg-btn"
                :class="{ active: viewMode === 'split' }"
                :disabled="resolving"
                @click="viewMode = 'split'"
              >
                左右差异对比（按段采用）
              </button>
              <button
                class="seg-btn"
                :class="{ active: viewMode === 'editor' }"
                :disabled="resolving"
                @click="viewMode = 'editor'"
              >
                最终合并结果编辑{{ manualEdited ? " *" : "" }}
              </button>
            </div>

            <div class="quick-adopt">
              <button class="secondary-btn" :disabled="resolving" @click="adoptAll('left')">
                全选左侧（当前）
              </button>
              <button class="secondary-btn" :disabled="resolving" @click="adoptAll('right')">
                全选右侧（副本）
              </button>
            </div>
          </div>

          <div v-if="syncBusy" class="conflict-sync-banner">
            <AlertTriangle :size="14" />
            <span>后台同步正在进行中，为避免读写冲突已暂禁合并操作，请等待同步完成。</span>
          </div>

          <div
            v-if="selectedConflict.readError || selectedConflict.targetMissing"
            class="conflict-alert-banner"
          >
            <AlertTriangle :size="14" />
            <span>
              {{
                selectedConflict.readError
                  ? `${selectedConflict.readError}，已禁止直接合并写入，建议确认后丢弃此冲突副本。`
                  : "对应的主文件或所属作品已被删除，无法合并写回原位置，请直接丢弃此冲突副本。"
              }}
            </span>
          </div>

          <DiffDegradedBanner v-if="viewMode === 'split' && diffDegraded" />

          <div v-if="viewMode === 'split'" class="diff-scroll">
            <div class="split-header">
              <div class="col-head left">
                当前主版本（{{ selectedConflict.currentWordCount }} 字）
              </div>
              <div class="col-head right">
                冲突副本：{{ selectedConflict.conflictFileName }}（{{
                  selectedConflict.conflictWordCount
                }}
                字）
              </div>
            </div>

            <div v-for="b in blocks" :key="b.id" class="diff-block" :class="b.kind">
              <div v-if="b.kind === 'diff'" class="block-bar">
                <span class="block-tag">
                  <AlertTriangle :size="12" />
                  <span>存在差异</span>
                </span>
                <div class="block-actions">
                  <button
                    class="pick-btn"
                    :class="{ active: (choices[b.id] ?? 'left') === 'left' }"
                    :disabled="resolving"
                    @click="pickBlock(b.id, 'left')"
                  >
                    采用左侧
                  </button>
                  <button
                    class="pick-btn"
                    :class="{ active: choices[b.id] === 'right' }"
                    :disabled="resolving"
                    @click="pickBlock(b.id, 'right')"
                  >
                    采用右侧
                  </button>
                  <button
                    class="pick-btn"
                    :class="{ active: choices[b.id] === 'both' }"
                    :disabled="resolving"
                    @click="pickBlock(b.id, 'both')"
                  >
                    两侧保留
                  </button>
                </div>
              </div>

              <div class="split-row">
                <div
                  class="col-pane left-pane"
                  :class="{
                    picked:
                      b.kind === 'diff' &&
                      ((choices[b.id] ?? 'left') === 'left' || choices[b.id] === 'both'),
                  }"
                >
                  <div v-for="(line, i) in b.leftLines" :key="i" class="code-line">
                    {{ line || " " }}
                  </div>
                  <div v-if="b.leftLines.length === 0" class="empty-line">（此侧无新增段落）</div>
                </div>
                <div
                  class="col-pane right-pane"
                  :class="{
                    picked:
                      b.kind === 'diff' &&
                      (choices[b.id] === 'right' || choices[b.id] === 'both'),
                  }"
                >
                  <div v-for="(line, i) in b.rightLines" :key="i" class="code-line">
                    {{ line || " " }}
                  </div>
                  <div v-if="b.rightLines.length === 0" class="empty-line">（此侧无新增段落）</div>
                </div>
              </div>
            </div>
          </div>

          <div v-else class="final-editor-wrap">
            <div class="editor-tip">
              这里展示按上方选择拼装出的最终结果，您也可以直接自由增删改写；确认后将原子写入主文件并移除冲突副本。
            </div>
            <textarea
              v-model="mergedDraft"
              class="final-textarea"
              :disabled="resolving"
              @input="manualEdited = true"
            />
          </div>

          <div class="stage-foot">
            <span class="foot-note">
              确认前会自动为当前主版本留存一份本地快照，确保永不丢稿。
            </span>
            <div class="foot-actions">
              <button
                class="danger-ghost-btn"
                :disabled="actionLocked"
                @click="handleDiscard"
              >
                <Trash2 :size="13" />
                <span>丢弃冲突副本</span>
              </button>
              <button
                class="primary-btn"
                :disabled="actionLocked || selectedConflict.targetMissing || Boolean(selectedConflict.readError)"
                @click="handleResolve"
              >
                <Check :size="14" />
                <span>
                  {{
                    resolving
                      ? "写入中…"
                      : syncBusy
                        ? "等待后台同步完成…"
                        : "确认合并并解决此冲突"
                  }}
                </span>
              </button>
            </div>
          </div>
        </section>
      </div>
    </div>
  </AppModalShell>
</template>

<style scoped>
.modal-mask {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.45);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 110;
  padding: 18px;
}

.modal-card {
  width: min(1080px, 100%);
  height: min(720px, 90vh);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.modal-head {
  height: 50px;
  padding: 0 18px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.head-title {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-weight: 600;
  font-size: 14px;
}

.warn-icon {
  color: var(--status-danger);
}

.close-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.close-btn:hover {
  background: var(--bg-hover);
}

.empty-all {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  color: var(--text-secondary);
}

.modal-body {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 250px 1fr;
}

.conflict-list {
  border-right: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  overflow-y: auto;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.conflict-item {
  width: 100%;
  text-align: left;
  padding: 10px;
  border-radius: var(--radius-sm);
  border: 1px solid transparent;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.conflict-item:hover {
  background: var(--bg-hover);
}

.conflict-item.active {
  background: var(--bg-canvas);
  border-color: var(--status-danger);
}

.c-top {
  display: flex;
  justify-content: space-between;
  font-size: 11px;
}

.c-kind {
  color: var(--status-danger);
  font-weight: 600;
}

.c-time,
.c-sub {
  font-size: 11.5px;
  color: var(--text-muted);
}

.c-title {
  font-size: 13px;
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.merge-stage {
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}

.stage-toolbar {
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.seg {
  display: flex;
  gap: 4px;
  background: var(--bg-subtle);
  padding: 3px;
  border-radius: var(--radius-sm);
}

.seg-btn {
  padding: 4px 10px;
  font-size: 12px;
  border-radius: 4px;
  color: var(--text-secondary);
}

.seg-btn.active {
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-weight: 500;
}

.quick-adopt {
  display: flex;
  gap: 6px;
}

.diff-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.split-header {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
}

.col-head {
  padding: 6px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-sidebar);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.diff-block {
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  overflow: hidden;
}

.diff-block.diff {
  border-color: rgba(217, 119, 6, 0.45);
}

.block-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 5px 10px;
  background: rgba(217, 119, 6, 0.1);
  border-bottom: 1px solid var(--border-subtle);
  font-size: 12px;
}

.block-tag {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--status-warn);
  font-weight: 500;
}

.block-actions {
  display: flex;
  gap: 4px;
}

.pick-btn {
  padding: 2px 8px;
  border-radius: 4px;
  font-size: 11.5px;
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  color: var(--text-secondary);
}

.pick-btn.active {
  border-color: var(--accent);
  background: var(--accent);
  color: #ffffff;
}

.split-row {
  display: grid;
  grid-template-columns: 1fr 1fr;
}

.col-pane {
  padding: 8px 12px;
  font-size: 13px;
  line-height: 1.75;
  white-space: pre-wrap;
  word-break: break-word;
}

.left-pane {
  border-right: 1px solid var(--border-subtle);
}

.col-pane.picked {
  background: rgba(22, 163, 74, 0.08);
}

.code-line {
  min-height: 1.5em;
}

.empty-line {
  font-size: 12px;
  color: var(--text-muted);
  font-style: italic;
}

.final-editor-wrap {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 12px 14px;
  gap: 8px;
}

.editor-tip {
  font-size: 12px;
  color: var(--text-secondary);
}

.final-textarea {
  flex: 1;
  width: 100%;
  resize: none;
  padding: 12px 14px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 14px;
  line-height: 1.85;
}

.final-textarea:focus {
  outline: none;
  border-color: var(--accent);
}

.stage-foot {
  padding: 10px 14px;
  border-top: 1px solid var(--border-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.foot-note {
  font-size: 12px;
  color: var(--text-muted);
}

.foot-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.conflict-sync-banner {
  margin: 10px 14px 0;
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--status-warn);
  background: var(--bg-sidebar);
  color: var(--status-warn);
  font-size: 12.5px;
  display: flex;
  align-items: center;
  gap: 8px;
}

.conflict-alert-banner {
  margin: 10px 14px 0;
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--status-danger);
  background: var(--bg-sidebar);
  color: var(--status-danger);
  font-size: 12.5px;
  display: flex;
  align-items: center;
  gap: 8px;
}

.danger-ghost-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 11px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  color: var(--status-danger);
  font-size: 12px;
}

.danger-ghost-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--status-danger);
}

.danger-ghost-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.secondary-btn {
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  font-size: 12px;
}

.secondary-btn:hover {
  background: var(--bg-hover);
}

.primary-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 12.5px;
  font-weight: 500;
}

.primary-btn:hover:not(:disabled) {
  background: var(--accent-hover);
}

.primary-btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

@media (max-width: 780px) {
  .modal-mask {
    padding: 0;
  }

  .modal-card {
    width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
    padding-bottom: env(safe-area-inset-bottom);
  }

  .modal-head {
    height: auto;
    min-height: calc(50px + env(safe-area-inset-top));
    padding: env(safe-area-inset-top) 14px 0;
  }

  .modal-body {
    grid-template-columns: 1fr;
  }

  .conflict-list {
    max-height: 132px;
    border-right: none;
    border-bottom: 1px solid var(--border-subtle);
  }

  .stage-toolbar {
    flex-wrap: wrap;
    gap: 8px;
  }

  .split-row {
    grid-template-columns: 1fr;
  }

  .left-pane {
    border-right: none;
    border-bottom: 1px dashed var(--border-subtle);
  }

  .left-pane::before {
    content: "当前主文件";
    display: block;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    margin-bottom: 4px;
  }

  .right-pane::before {
    content: "冲突副本";
    display: block;
    font-size: 11px;
    font-weight: 600;
    color: var(--status-warn);
    margin-bottom: 4px;
  }

  .block-bar {
    flex-wrap: wrap;
    gap: 6px;
  }

  .stage-foot {
    flex-wrap: wrap;
  }
}
</style>
