<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { Camera, History, RotateCcw, X } from "@lucide/vue";
import { api } from "@/api/tauri";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SnapshotRecord } from "@/types/models";
import { computeLineDiff } from "@/utils/diff";

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ws = useWorkspaceStore();
const dialog = useDialogStore();

const selectedSnapId = ref<string | null>(null);
const selectedRecord = ref<SnapshotRecord | null>(null);
const viewMode = ref<"diff" | "raw">("diff");

const REASON_LABELS: Record<string, string> = {
  auto: "自动快照",
  manual: "手动留档",
  before_restore: "恢复前备份",
  before_replace: "替换前备份",
};

const diffLines = computed(() => {
  if (!selectedRecord.value) return [];
  return computeLineDiff(selectedRecord.value.content, ws.chapterContent);
});

async function selectSnapshot(id: string) {
  if (!ws.currentBook || !ws.currentChapterId) return;
  selectedSnapId.value = id;
  selectedRecord.value = await api.readSnapshot(ws.currentBook.id, ws.currentChapterId, id);
}

async function handleManualSnapshot() {
  await ws.createManualSnapshot();
  if (ws.snapshots.length > 0) {
    await selectSnapshot(ws.snapshots[0].id);
  }
}

async function handleRestore() {
  if (!selectedRecord.value) return;
  const ok = await dialog.confirm({
    title: "恢复历史快照",
    message: "确定恢复到此历史快照吗？当前正在编辑的稿件会自动先存一份「恢复前备份」快照。",
    confirmText: "确认恢复",
  });
  if (!ok) return;
  await ws.restoreSnapshot(selectedRecord.value.id);
  emit("close");
}

function formatTime(iso: string): string {
  const d = new Date(iso);
  return d.toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

onMounted(async () => {
  if (ws.snapshots.length > 0) {
    await selectSnapshot(ws.snapshots[0].id);
  }
});
</script>

<template>
  <div class="modal-mask" v-backdrop-close="() => emit('close')">
    <div class="modal-card wide">
      <div class="modal-head">
        <div class="head-title">
          <History :size="16" />
          <span>章节历史快照 · {{ ws.currentChapter?.title ?? "" }}</span>
        </div>
        <div class="head-actions">
          <button class="secondary-btn" @click="handleManualSnapshot">
            <Camera :size="13" />
            <span>立即留档</span>
          </button>
          <button class="close-btn" title="关闭" @click="emit('close')">
            <X :size="16" />
          </button>
        </div>
      </div>

      <div class="modal-body split">
        <div class="snap-list">
          <button
            v-for="snap in ws.snapshots"
            :key="snap.id"
            class="snap-item"
            :class="{ active: selectedSnapId === snap.id }"
            @click="selectSnapshot(snap.id)"
          >
            <div class="snap-top">
              <span class="snap-reason">{{ REASON_LABELS[snap.reason] ?? snap.reason }}</span>
              <span class="snap-words">{{ snap.wordCount }} 字</span>
            </div>
            <div class="snap-time">{{ formatTime(snap.createdAt) }}</div>
            <p class="snap-excerpt">{{ snap.excerpt || "（空内容）" }}</p>
          </button>

          <div v-if="ws.snapshots.length === 0" class="empty-tip">
            本章暂无历史快照。编辑每满 5 分钟或净变动满 300 字时将自动留档，也可点击右上角手动留档。
          </div>
        </div>

        <div class="snap-preview">
          <template v-if="selectedRecord">
            <div class="preview-bar">
              <div class="seg">
                <button
                  class="seg-btn"
                  :class="{ active: viewMode === 'diff' }"
                  @click="viewMode = 'diff'"
                >
                  与当前稿件差异对比
                </button>
                <button
                  class="seg-btn"
                  :class="{ active: viewMode === 'raw' }"
                  @click="viewMode = 'raw'"
                >
                  快照全文预览
                </button>
              </div>
              <button class="primary-btn" @click="handleRestore">
                <RotateCcw :size="13" />
                <span>恢复此版本</span>
              </button>
            </div>

            <div v-if="viewMode === 'diff'" class="diff-box">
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

            <pre v-else class="raw-box">{{ selectedRecord.content }}</pre>
          </template>
          <div v-else class="empty-tip">选择左侧快照以查看差异对比与恢复。</div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.modal-mask {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.42);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 100;
  padding: 20px;
}

.modal-card {
  width: min(920px, 100%);
  height: min(620px, 88vh);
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
  padding: 0 16px;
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

.head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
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
}

.secondary-btn:hover {
  background: var(--bg-hover);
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

.modal-body.split {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 260px 1fr;
}

.snap-list {
  border-right: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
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
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.snap-item:hover {
  background: var(--bg-hover);
}

.snap-item.active {
  background: var(--bg-canvas);
  border-color: var(--accent);
}

.snap-top {
  display: flex;
  justify-content: space-between;
  font-size: 12px;
}

.snap-reason {
  font-weight: 600;
  color: var(--accent);
}

.snap-words,
.snap-time {
  font-size: 11.5px;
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
  min-height: 0;
}

.preview-bar {
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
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

.primary-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 12px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 12.5px;
}

.diff-box,
.raw-box {
  flex: 1;
  overflow-y: auto;
  padding: 14px 16px;
  margin: 0;
  font-size: 13px;
  line-height: 1.75;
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

@media (max-width: 767px) {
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

  .modal-body.split {
    grid-template-columns: 1fr;
  }

  .snap-list {
    max-height: 180px;
    border-right: none;
    border-bottom: 1px solid var(--border-subtle);
  }
}
</style>
