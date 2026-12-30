<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
import NovelEditor from "@/components/NovelEditor.vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import { useAutoSaveController } from "@/composables/useAutoSaveController";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SnapshotModalRequest } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";
import { countNovelWords } from "@/utils/wordCount";

const props = withDefaults(
  defineProps<{
    chapterId: string;
    readonly?: boolean;
  }>(),
  {
    readonly: false,
  },
);

const ws = useWorkspaceStore();
const ui = useUiStore();
const launcher = useModalLauncherStore();

const loading = ref(false);
const loadError = ref<string | null>(null);
const remoteContent = ref("");
const remoteOutline = ref("");
const titleDraft = ref("");
const loadedBookId = ref<string | null>(null);
const loadedChapterId = ref<string | null>(null);
const editorDocKey = ref(0);
let loadSeq = 0;
let switchSeq = 0;
let isDeleted = false;
let loadedWasWritable = false;
let inFlightRenamePromise: Promise<boolean> | null = null;
let selfRestoredVersion = -1;
let unregisterFlusher: (() => void) | null = null;

const chapterMeta = computed(
  () => ws.currentBook?.chapters.find((c) => c.id === props.chapterId) ?? null,
);

const loadedChapterMeta = computed(() =>
  loadedChapterId.value
    ? ws.currentBook?.chapters.find((c) => c.id === loadedChapterId.value) ?? null
    : null,
);

const volumeTitle = computed(() => {
  const vid = chapterMeta.value?.volumeId;
  if (!vid) return "直属章节";
  return ws.currentBook?.volumes.find((v) => v.id === vid)?.title ?? "所属分卷";
});

const isActiveEditingChapter = computed(
  () => ui.mobileBookPage === "chapter" && ws.currentChapterId === props.chapterId,
);
const effectiveReadonly = computed(() => props.readonly || isActiveEditingChapter.value);

const displayContent = computed(() =>
  isActiveEditingChapter.value ? ws.chapterContent : remoteContent.value,
);

const displayOutline = computed(() =>
  isActiveEditingChapter.value ? ws.chapterOutline : remoteOutline.value,
);

const wordCount = computed(() => countNovelWords(displayContent.value));

const saver = useAutoSaveController({
  delayMs: () => ui.autoSaveDelayMs,
  canSave: () =>
    Boolean(
      isTauriRuntime() &&
        loadedWasWritable &&
        !isDeleted &&
        loadedBookId.value &&
        loadedChapterId.value &&
        ws.currentBook?.id === loadedBookId.value,
    ),
  capture: () => ({
    bookId: loadedBookId.value!,
    chapterId: loadedChapterId.value!,
    content: remoteContent.value,
  }),
  persist: async (snap) => {
    const res = await api.saveChapter(snap.bookId, snap.chapterId, snap.content, 0);
    if (isDeleted) return;
    if (ws.currentBook && ws.currentBook.id === snap.bookId) {
      const target = ws.currentBook.chapters.find((c) => c.id === snap.chapterId);
      if (target) {
        target.wordCount = res.chapter.wordCount;
        target.updatedAt = res.chapter.updatedAt;
      }
      ws.todayNetWords = res.todayNetWords;
      if (ws.workspace) {
        const summary = ws.workspace.books.find((b) => b.id === snap.bookId);
        if (summary) {
          summary.totalWords = res.totalBookWords;
          summary.updatedAt = res.chapter.updatedAt;
        }
      }
    }
    ws.notifyMutation("typing");
  },
  onError: (err) => {
    ws.errorMessage = formatErrorMessage(err);
  },
});

watch(
  () => loadedChapterMeta.value?.title,
  (nextTitle) => {
    if (inFlightRenamePromise) return;
    if (loadedChapterId.value !== props.chapterId) return;
    titleDraft.value = nextTitle ?? "";
  },
  { immediate: true },
);

function hasPendingTitleDraft(): boolean {
  if (!loadedWasWritable || isDeleted || !loadedChapterId.value || !loadedChapterMeta.value) {
    return false;
  }
  const trimmed = titleDraft.value.trim();
  return Boolean(trimmed && trimmed !== loadedChapterMeta.value.title);
}

async function commitTitleDraft(options?: { allowWhenReadonly?: boolean }): Promise<boolean> {
  if (inFlightRenamePromise) {
    return await inFlightRenamePromise;
  }
  const targetMeta = loadedChapterMeta.value;
  const targetChapterId = loadedChapterId.value;
  if (
    (!options?.allowWhenReadonly && effectiveReadonly.value) ||
    !loadedWasWritable ||
    isDeleted ||
    !targetChapterId ||
    !targetMeta
  ) {
    return true;
  }
  const trimmed = titleDraft.value.trim();
  if (!trimmed || trimmed === targetMeta.title) {
    titleDraft.value = targetMeta.title;
    return true;
  }
  let renameTask: Promise<boolean> | null = null;
  renameTask = (async () => {
    try {
      await ws.renameChapter(targetChapterId, trimmed);
      return true;
    } catch (err) {
      ws.setError(err);
      return false;
    } finally {
      if (inFlightRenamePromise === renameTask) {
        inFlightRenamePromise = null;
      }
    }
  })();
  inFlightRenamePromise = renameTask;
  return await renameTask;
}

function handleTitleKeydown(event: KeyboardEvent) {
  if (event.key !== "Enter" || event.isComposing) return;
  event.preventDefault();
  void commitTitleDraft();
}

function handleContentInput(next: string) {
  if (!loadedWasWritable || isDeleted || loading.value || loadError.value) return;
  if (!loadedBookId.value || !loadedChapterId.value) return;
  remoteContent.value = next;
  saver.markDirty();
}

async function flushSave(options?: { allowWhenReadonly?: boolean }): Promise<boolean> {
  ws.flushEditorInputBuffers();
  if ((!options?.allowWhenReadonly && effectiveReadonly.value) || !loadedWasWritable || isDeleted) {
    return true;
  }
  const titleOk = await commitTitleDraft(options);
  if (!titleOk) return false;
  if (!loadedBookId.value || !loadedChapterId.value) return true;
  return saver.flush();
}

async function loadChapter() {
  if (!ws.currentBook) return;
  const bookId = ws.currentBook.id;
  const chapterId = props.chapterId;
  const targetMeta = ws.currentBook.chapters.find((c) => c.id === chapterId) ?? null;
  if (isActiveEditingChapter.value) {
    isDeleted = false;
    loadedWasWritable = false;
    loadError.value = null;
    loading.value = false;
    loadedBookId.value = bookId;
    loadedChapterId.value = chapterId;
    titleDraft.value = targetMeta?.title ?? "";
    remoteContent.value = ws.chapterContent;
    remoteOutline.value = ws.chapterOutline;
    saver.reset("saved");
    return;
  }
  const seq = ++loadSeq;
  loading.value = true;
  loadError.value = null;
  loadedWasWritable = false;
  loadedBookId.value = null;
  loadedChapterId.value = null;
  try {
    const [chDoc, outlineDoc] = await Promise.all([
      api.readChapter(bookId, chapterId),
      api.readOutline(bookId, { chapter: { chapterId } }).catch(() => ({ content: "" })),
    ]);
    if (seq !== loadSeq) return;
    isDeleted = false;
    loadedWasWritable = !effectiveReadonly.value;
    loadedBookId.value = bookId;
    loadedChapterId.value = chapterId;
    titleDraft.value =
      ws.currentBook?.chapters.find((c) => c.id === chapterId)?.title ?? targetMeta?.title ?? "";
    remoteContent.value = chDoc.content;
    remoteOutline.value = outlineDoc.content;
    saver.reset("saved");
    editorDocKey.value += 1;
  } catch (err) {
    if (seq !== loadSeq) return;
    const msg = formatErrorMessage(err);
    loadError.value = msg;
    ws.errorMessage = msg;
  } finally {
    if (seq === loadSeq) {
      loading.value = false;
    }
  }
}

watch(
  () => [ws.currentBook?.id, props.chapterId, isActiveEditingChapter.value, props.readonly] as const,
  async (next, prev) => {
    const seq = ++switchSeq;
    const onlyReadonlyPropChanged =
      Boolean(prev) &&
      next[0] === prev![0] &&
      next[1] === prev![1] &&
      next[2] === prev![2] &&
      next[3] !== prev![3];

    if (onlyReadonlyPropChanged) {
      if (effectiveReadonly.value) {
        if (loadedWasWritable && !isDeleted) {
          ws.flushEditorInputBuffers();
          if (saver.hasPending() || hasPendingTitleDraft()) {
            const ok = await flushSave({ allowWhenReadonly: true });
            if (seq !== switchSeq || !ok) return;
          }
        }
        if (seq !== switchSeq || !effectiveReadonly.value) return;
        loadedWasWritable = false;
        saver.reset("saved");
        syncFlusherRegistration();
      } else if (
        !loading.value &&
        !loadError.value &&
        loadedBookId.value === ws.currentBook?.id &&
        loadedChapterId.value === props.chapterId
      ) {
        loadedWasWritable = true;
        syncFlusherRegistration();
      }
      return;
    }

    if (loadedWasWritable && !isDeleted) {
      ws.flushEditorInputBuffers();
      if (saver.hasPending() || hasPendingTitleDraft()) {
        const ok = await flushSave({ allowWhenReadonly: true });
        if (seq !== switchSeq || !ok) return;
      }
    }
    if (seq !== switchSeq) return;
    await loadChapter();
    if (seq === switchSeq) {
      syncFlusherRegistration();
    }
  },
  { immediate: true },
);

watch(
  () => launcher.chapterRestoredVersion,
  async () => {
    if (launcher.chapterRestoredVersion === selfRestoredVersion) return;
    if (effectiveReadonly.value) return;
    const bookId = loadedBookId.value;
    const chapterId = loadedChapterId.value;
    if (!bookId || !chapterId) return;
    const isTargeted = launcher.lastRestoredChapterId === chapterId;
    const isBroadcast = launcher.lastRestoredChapterId === "*";
    if (!isTargeted && !isBroadcast) return;
    ws.flushEditorInputBuffers();
    if (isBroadcast && (saver.saveState.value !== "saved" || saver.hasPending())) {
      return;
    }
    const editVerBefore = saver.editVersion.value;
    const seq = ++loadSeq;
    try {
      const [chDoc, outlineDoc] = await Promise.all([
        api.readChapter(bookId, chapterId),
        api.readOutline(bookId, { chapter: { chapterId } }).catch(() => ({ content: "" })),
      ]);
      if (seq !== loadSeq) return;
      ws.flushEditorInputBuffers();
      if (
        isBroadcast &&
        (saver.editVersion.value !== editVerBefore ||
          saver.saveState.value !== "saved" ||
          saver.hasPending())
      ) {
        return;
      }
      saver.reset("saved");
      remoteContent.value = chDoc.content;
      remoteOutline.value = outlineDoc.content;
    } catch (err) {
      if (seq === loadSeq) {
        ws.setError(err);
      }
    }
  },
);

function syncFlusherRegistration() {
  unregisterFlusher?.();
  unregisterFlusher = null;
  if (effectiveReadonly.value) {
    if (!loadedWasWritable) {
      saver.reset("saved");
    }
    return;
  }
  unregisterFlusher = ws.registerAutoSaveController(saver, {
    getDocKey: () => (loadedChapterId.value ? `chapter:${loadedChapterId.value}` : null),
    flush: () => flushSave(),
    onAbandon: () => {
      isDeleted = true;
    },
    canResume: () => !isDeleted && !effectiveReadonly.value && loadedWasWritable,
  });
}

onMounted(() => {
  syncFlusherRegistration();
});

onBeforeUnmount(() => {
  if (loadedWasWritable && !isDeleted) {
    ws.flushEditorInputBuffers();
  }
  unregisterFlusher?.();
  unregisterFlusher = null;
  if (loadedWasWritable && !isDeleted && (saver.hasPending() || hasPendingTitleDraft())) {
    void ws.trackPendingBackgroundSave(flushSave({ allowWhenReadonly: true }));
  } else {
    saver.cancel();
  }
});

async function getSnapshotRequest(): Promise<SnapshotModalRequest | null> {
  if (!ws.currentBook || !chapterMeta.value) return null;
  if (effectiveReadonly.value) {
    const ok = await ws.flushPendingSaves();
    if (!ok) return null;
  } else {
    const ok = await flushSave();
    if (!ok) return null;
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
        saver.reset("saved");
        remoteContent.value = restored;
      }
      launcher.notifyChapterRestored(props.chapterId);
      selfRestoredVersion = launcher.chapterRestoredVersion;
      await ws.refreshCurrentBookTree();
      ws.notifyMutation();
    },
  };
}

defineExpose({
  getSnapshotRequest,
  flushSave,
  reload: loadChapter,
});
</script>

<template>
  <div class="drawer-chapter-preview">
    <AppStateNotice
      v-if="!chapterMeta"
      variant="warn"
      title="章节不存在或已被删除"
      message="该章节可能已在其他设备或回收站中删除。"
      bordered
    />
    <template v-else>
      <div class="dcp-meta-bar">
        <span class="dcp-vol">{{ volumeTitle }}</span>
        <span class="dcp-dot">·</span>
        <span>{{ wordCount.toLocaleString() }} 字</span>
        <span v-if="effectiveReadonly" class="dcp-badge">当前编辑</span>
        <span v-else class="dcp-save-state">
          {{
            saver.saveState.value === "saving"
              ? "存盘中…"
              : saver.saveState.value === "dirty"
                ? "编辑中"
                : "已保存"
          }}
        </span>
      </div>

      <h3 v-if="effectiveReadonly" class="dcp-title">{{ chapterMeta.title }}</h3>
      <input
        v-else
        v-model="titleDraft"
        type="text"
        class="dcp-title-input"
        placeholder="输入章节标题"
        @blur="void commitTitleDraft()"
        @keydown="handleTitleKeydown"
      />

      <div v-if="displayOutline.trim()" class="dcp-outline-box">
        <div class="dcp-outline-lbl">章纲</div>
        <div class="dcp-outline-text">{{ displayOutline }}</div>
      </div>

      <AppStateNotice v-if="loading" variant="loading" message="正在读取章节正文…" />
      <AppStateNotice
        v-else-if="loadError"
        variant="error"
        title="章节读取失败"
        :message="loadError"
        bordered
      >
        <template #action>
          <button type="button" class="dcp-retry-btn" @click="void loadChapter()">重新加载</button>
        </template>
      </AppStateNotice>
      <template v-else-if="effectiveReadonly">
        <div v-if="!displayContent.trim()" class="empty-tip">本章暂无正文内容。</div>
        <div v-else class="dcp-body">{{ displayContent }}</div>
      </template>
      <NovelEditor
        v-else
        :model-value="remoteContent"
        :doc-key="`${loadedBookId ?? ''}:${loadedChapterId ?? ''}:drawer:${editorDocKey}`"
        variant="outline"
        placeholder="在这里顺手修改章节正文……"
        :pure-mode="ui.pureMode"
        :format-rule="ui.typography.docFormatting.chapter"
        :entity-matcher="ws.entityMatcher"
        @update:model-value="handleContentInput"
      />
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
  flex-shrink: 0;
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

.dcp-save-state {
  margin-left: auto;
  font-size: 11px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.dcp-title {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
  line-height: 1.4;
  word-break: break-word;
  flex-shrink: 0;
}

.dcp-title-input {
  width: 100%;
  min-width: 0;
  border: none;
  border-bottom: 1px solid var(--border-subtle);
  padding: 0 0 6px;
  background: transparent;
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
  line-height: 1.4;
  flex-shrink: 0;
}

.dcp-title-input:focus {
  outline: none;
  border-bottom-color: var(--accent);
}

.dcp-outline-box {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 4px;
  flex-shrink: 0;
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

.dcp-retry-btn {
  padding: 5px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-size: 12px;
  font-weight: 500;
}

.empty-tip {
  padding: 24px 8px;
  font-size: 13px;
  color: var(--text-muted);
  text-align: center;
}
</style>
