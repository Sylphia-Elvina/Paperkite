<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { api } from "@/api/tauri";
import { countNovelWords } from "@/utils/wordCount";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SnapshotModalRequest } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";

const props = defineProps<{
  chapterId: string;
}>();

const ws = useWorkspaceStore();

const loading = ref(false);
const remoteContent = ref("");
const remoteOutline = ref("");
let loadSeq = 0;

const chapterMeta = computed(
  () => ws.currentBook?.chapters.find((c) => c.id === props.chapterId) ?? null,
);

const volumeTitle = computed(() => {
  const vid = chapterMeta.value?.volumeId;
  if (!vid) return "直属章节";
  return ws.currentBook?.volumes.find((v) => v.id === vid)?.title ?? "所属分卷";
});

const isActiveEditingChapter = computed(() => ws.currentChapterId === props.chapterId);

const displayContent = computed(() =>
  isActiveEditingChapter.value ? ws.chapterContent : remoteContent.value,
);

const displayOutline = computed(() =>
  isActiveEditingChapter.value ? ws.chapterOutline : remoteOutline.value,
);

const wordCount = computed(() => countNovelWords(displayContent.value));

async function loadChapter() {
  if (!ws.currentBook) return;
  if (isActiveEditingChapter.value) {
    remoteContent.value = ws.chapterContent;
    remoteOutline.value = ws.chapterOutline;
    loading.value = false;
    return;
  }
  const bookId = ws.currentBook.id;
  const chapterId = props.chapterId;
  const seq = ++loadSeq;
  loading.value = true;
  try {
    const [chDoc, outlineDoc] = await Promise.all([
      api.readChapter(bookId, chapterId),
      api.readOutline(bookId, { chapter: { chapterId } }).catch(() => ({ content: "" })),
    ]);
    if (seq !== loadSeq) return;
    remoteContent.value = chDoc.content;
    remoteOutline.value = outlineDoc.content;
  } catch (err) {
    if (seq !== loadSeq) return;
    ws.errorMessage = formatErrorMessage(err);
  } finally {
    if (seq === loadSeq) {
      loading.value = false;
    }
  }
}

watch(
  () => [ws.currentBook?.id, props.chapterId, isActiveEditingChapter.value] as const,
  () => void loadChapter(),
  { immediate: true },
);

async function getSnapshotRequest(): Promise<SnapshotModalRequest | null> {
  if (!ws.currentBook || !chapterMeta.value) return null;
  if (isActiveEditingChapter.value) {
    await ws.flushPendingSaves();
  }
  return {
    targetKind: "chapter",
    bookId: ws.currentBook.id,
    targetId: props.chapterId,
    title: chapterMeta.value.title,
    currentContent: displayContent.value,
    onRestored: async (restored) => {
      if (isActiveEditingChapter.value) {
        ws.applyRestoredChapterContent(restored);
      } else {
        remoteContent.value = restored;
      }
      await ws.refreshCurrentBookTree();
      ws.notifyMutation();
    },
  };
}

defineExpose({
  getSnapshotRequest,
  reload: loadChapter,
});
</script>

<template>
  <div class="drawer-chapter-preview">
    <div v-if="!chapterMeta" class="empty-tip">章节不存在或已被删除。</div>
    <template v-else>
      <div class="dcp-meta-bar">
        <span class="dcp-vol">{{ volumeTitle }}</span>
        <span class="dcp-dot">·</span>
        <span>{{ wordCount.toLocaleString() }} 字</span>
        <span v-if="isActiveEditingChapter" class="dcp-badge">当前编辑</span>
      </div>

      <h3 class="dcp-title">{{ chapterMeta.title }}</h3>

      <div v-if="displayOutline.trim()" class="dcp-outline-box">
        <div class="dcp-outline-lbl">章纲</div>
        <div class="dcp-outline-text">{{ displayOutline }}</div>
      </div>

      <div v-if="loading" class="empty-tip">正在读取章节正文…</div>
      <div v-else-if="!displayContent.trim()" class="empty-tip">本章暂无正文内容。</div>
      <div v-else class="dcp-body">{{ displayContent }}</div>
    </template>
  </div>
</template>

<style scoped>
.drawer-chapter-preview {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 14px 16px 32px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.dcp-meta-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-muted);
}

.dcp-vol {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dcp-dot {
  opacity: 0.6;
}

.dcp-badge {
  margin-left: auto;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 11px;
  font-weight: 500;
  flex-shrink: 0;
}

.dcp-title {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
  line-height: 1.4;
  word-break: break-word;
}

.dcp-outline-box {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.dcp-outline-lbl {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.dcp-outline-text {
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--text-secondary);
  white-space: pre-wrap;
  word-break: break-word;
}

.dcp-body {
  font-family: var(--editor-font-family);
  font-size: 14.5px;
  line-height: 1.85;
  color: var(--text-primary);
  white-space: pre-wrap;
  word-break: break-word;
}

.empty-tip {
  padding: 24px 8px;
  font-size: 13px;
  color: var(--text-muted);
  text-align: center;
}
</style>
