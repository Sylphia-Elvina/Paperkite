<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { History, Trash2, Upload } from "@lucide/vue";
import NovelEditor from "@/components/NovelEditor.vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import ChipListEditor from "@/components/common/ChipListEditor.vue";
import { useAutoSaveController } from "@/composables/useAutoSaveController";
import { countNovelWords } from "@/utils/wordCount";
import type { NovelFormatOptions } from "@/editor/novelFormatting";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SnapshotModalRequest } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";
import { computeOrderedTags } from "@/utils/tags";

const props = withDefaults(
  defineProps<{
    noteId: string;
    readonly?: boolean;
  }>(),
  {
    readonly: false,
  },
);

const emit = defineEmits<{
  (e: "saved", id: string): void;
  (e: "deleted"): void;
  (e: "open-snapshots", request: SnapshotModalRequest): void;
  (
    e: "state-change",
    state: {
      title: string;
      content: string;
      wordCount: number;
      saveState: "saved" | "dirty" | "saving";
      canUndo: boolean;
      canRedo: boolean;
    },
  ): void;
}>();

const ws = useWorkspaceStore();
const ui = useUiStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

const editorRef = ref<InstanceType<typeof NovelEditor> | null>(null);
const title = ref("");
const tags = ref<string[]>([]);
const content = ref("");
const canUndo = ref(false);
const canRedo = ref(false);
const loadedId = ref<string | null>(null);
const editorDocKey = ref(0);
let isDeleted = false;
let switchSeq = 0;
let suppressEmitSavedDepth = 0;
let unregisterFlusher: (() => void) | null = null;

const activeNoteId = computed<string | null>(() => {
  if (loadedId.value && loadedId.value !== "new") return loadedId.value;
  return null;
});

const notFound = computed(() => props.noteId !== "new" && loadedId.value === null);

const existingNoteTags = computed(() =>
  computeOrderedTags(ws.bookNotes, ws.currentBook?.noteTagOrder ?? []).map((t) => t.name),
);

let loadedWasWritable = false;

const saver = useAutoSaveController({
  delayMs: () => ui.autoSaveDelayMs,
  canSave: () =>
    Boolean(
      loadedWasWritable &&
        !notFound.value &&
        ws.currentBook &&
        !isDeleted &&
        (activeNoteId.value !== null || title.value.trim() || content.value.trim()),
    ),
  capture: () => ({
    bookId: ws.currentBook!.id,
    noteId: activeNoteId.value,
    title: title.value.trim() || "无标题笔记",
    tags: [...tags.value],
    content: content.value,
  }),
  persist: async (snap) => {
    const saved = await ws.saveNote({
      id: snap.noteId,
      scope: "book",
      bookId: snap.bookId,
      title: snap.title,
      tags: snap.tags,
      content: snap.content,
    });
    if (isDeleted) return;
    loadedId.value = saved.id;
    if (suppressEmitSavedDepth === 0) {
      emit("saved", saved.id);
    }
  },
  onStateChange: () => emitState(),
  onError: (err) => {
    emitState();
    ws.errorMessage = formatErrorMessage(err);
  },
});

let selfRestoredVersion = -1;

watch(
  () => launcher.noteRestoredVersion,
  () => {
    if (launcher.noteRestoredVersion === selfRestoredVersion) return;
    if (!activeNoteId.value) return;
    const isTargeted = launcher.lastRestoredNoteId === activeNoteId.value;
    const isBroadcast = launcher.lastRestoredNoteId === "*";
    if (!isTargeted && !isBroadcast) return;
    ws.flushEditorInputBuffers();
    if (isBroadcast && !props.readonly && (saver.saveState.value !== "saved" || saver.hasPending())) {
      return;
    }
    const fresh = ws.bookNotes.find((n) => n.id === activeNoteId.value);
    if (fresh) {
      title.value = fresh.title;
      tags.value = [...fresh.tags];
      void applyRestoredContent(fresh.content, false);
    }
  },
);

function emitState() {
  emit("state-change", {
    title: title.value.trim() || "无标题笔记",
    content: content.value,
    wordCount: countNovelWords(content.value),
    saveState: saver.saveState.value,
    canUndo: canUndo.value,
    canRedo: canRedo.value,
  });
}

function hydrateForId(targetId: string, resetEditorHistory: boolean) {
  isDeleted = false;
  if (targetId === "new") {
    title.value = "";
    tags.value = [];
    content.value = "";
    canUndo.value = false;
    canRedo.value = false;
    loadedId.value = "new";
    loadedWasWritable = !props.readonly;
    saver.reset("saved");
    if (resetEditorHistory) {
      editorDocKey.value += 1;
    }
    emitState();
    return;
  }
  const note = ws.bookNotes.find((n) => n.id === targetId);
  if (!note) {
    title.value = "";
    tags.value = [];
    content.value = "";
    canUndo.value = false;
    canRedo.value = false;
    loadedId.value = null;
    loadedWasWritable = false;
    saver.reset("saved");
    if (resetEditorHistory) {
      editorDocKey.value += 1;
    }
    emitState();
    return;
  }
  title.value = note.title;
  tags.value = [...note.tags];
  content.value = note.content;
  canUndo.value = false;
  canRedo.value = false;
  loadedId.value = note.id;
  loadedWasWritable = !props.readonly;
  saver.reset("saved");
  if (resetEditorHistory) {
    editorDocKey.value += 1;
  }
  emitState();
}

async function saveNow(options?: {
  suppressEmitSaved?: boolean;
  allowWhenReadonly?: boolean;
}): Promise<boolean> {
  if (
    (!options?.allowWhenReadonly && props.readonly) ||
    !loadedWasWritable ||
    notFound.value ||
    !ws.currentBook ||
    isDeleted
  ) {
    return true;
  }
  if (!activeNoteId.value && !title.value.trim() && !content.value.trim()) {
    saver.reset("saved");
    return true;
  }
  if (options?.suppressEmitSaved) suppressEmitSavedDepth += 1;
  try {
    return await saver.flush();
  } finally {
    if (options?.suppressEmitSaved) suppressEmitSavedDepth -= 1;
  }
}

watch(
  () => props.noteId,
  async (newId, oldId) => {
    if (oldId === undefined) {
      hydrateForId(newId, false);
      return;
    }
    if (newId === loadedId.value) {
      return;
    }
    const seq = ++switchSeq;
    if (loadedWasWritable && !isDeleted) {
      ws.flushEditorInputBuffers();
    }
    if (loadedWasWritable && !isDeleted && saver.hasPending()) {
      const ok = await saveNow({ suppressEmitSaved: true, allowWhenReadonly: true });
      if (seq !== switchSeq) return;
      if (newId === loadedId.value) return;
      if (!ok) return;
    } else {
      saver.cancel();
    }
    hydrateForId(newId, true);
  },
  { immediate: true },
);

watch(
  () =>
    notFound.value && props.noteId !== "new"
      ? (ws.bookNotes.find((n) => n.id === props.noteId) ?? null)
      : null,
  (recovered) => {
    if (recovered && notFound.value) {
      hydrateForId(props.noteId, true);
    }
  },
);

watch(
  () => {
    const id = activeNoteId.value;
    if (!id) return null;
    const note = ws.bookNotes.find((n) => n.id === id);
    return note ? `${note.updatedAt}|${note.tags.join("\n")}|${note.title}` : null;
  },
  (sig) => {
    if (!sig || !activeNoteId.value) return;
    if (!props.readonly) {
      ws.flushEditorInputBuffers();
    }
    if (saver.saveState.value !== "saved" || saver.hasPending()) return;
    const note = ws.bookNotes.find((n) => n.id === activeNoteId.value);
    if (!note) return;
    if (
      title.value !== note.title ||
      content.value !== note.content ||
      tags.value.join("\n") !== note.tags.join("\n")
    ) {
      title.value = note.title;
      tags.value = [...note.tags];
      content.value = note.content;
      emitState();
    }
  },
);

function scheduleSave() {
  if (!loadedWasWritable || notFound.value || isDeleted) return;
  saver.markDirty();
  emitState();
}

function handleContentInput(next: string) {
  if (!loadedWasWritable || notFound.value || isDeleted) return;
  content.value = next;
  scheduleSave();
}

function handleHistoryChange(state: { canUndo: boolean; canRedo: boolean }) {
  canUndo.value = state.canUndo;
  canRedo.value = state.canRedo;
  emitState();
}

function handleTagsUpdate(next: string[]) {
  if (props.readonly || notFound.value || isDeleted) return;
  tags.value = next;
  scheduleSave();
}

async function applyRestoredContent(nextContent: string, refreshList = true) {
  saver.reset("saved");
  content.value = nextContent;
  if (refreshList && ws.currentBook) {
    await ws.refreshBookNotes();
  }
  emitState();
}

async function buildSnapshotRequest(): Promise<SnapshotModalRequest | null> {
  if (!ws.currentBook) return null;
  if (props.readonly) {
    const ok = await ws.flushPendingSaves();
    if (!ok) return null;
  } else {
    ws.flushEditorInputBuffers();
    if (saver.hasPending() || !activeNoteId.value) {
      const ok = await saveNow();
      if (!ok) return null;
    }
  }
  const targetId = activeNoteId.value;
  if (!targetId) {
    ws.showToast("请先输入笔记标题或内容保存后再查看历史快照");
    return null;
  }
  const latestNote = props.readonly
    ? ws.bookNotes.find((n) => n.id === targetId) ?? null
    : null;
  if (latestNote) {
    title.value = latestNote.title;
    tags.value = [...latestNote.tags];
    content.value = latestNote.content;
  }
  return {
    targetKind: "note",
    bookId: ws.currentBook.id,
    targetId,
    title: (latestNote ? latestNote.title : title.value).trim() || "无标题笔记",
    currentContent: latestNote ? latestNote.content : content.value,
    onRestored: async (restored) => {
      await applyRestoredContent(restored);
      launcher.notifyNoteRestored(targetId);
      selfRestoredVersion = launcher.noteRestoredVersion;
      ws.notifyMutation();
    },
  };
}

async function triggerSnapshots(customHandler?: (req: SnapshotModalRequest) => void) {
  const req = await buildSnapshotRequest();
  if (!req) return;
  if (customHandler) {
    customHandler(req);
  } else {
    emit("open-snapshots", req);
  }
}

function openMoreMenu(
  event: MouseEvent,
  options?: {
    extraLeadingItems?: ContextMenuEntry[];
    onOpenSnapshots?: (req: SnapshotModalRequest) => void;
  },
) {
  const el = event.currentTarget as HTMLElement | null;
  const items: ContextMenuEntry[] = [];
  if (options?.extraLeadingItems?.length) {
    items.push(...options.extraLeadingItems, { type: "divider" });
  }
  if (activeNoteId.value) {
    items.push({
      id: "note-snapshots",
      label: "历史快照",
      icon: History,
      action: () => triggerSnapshots(options?.onOpenSnapshots),
    });
    items.push({
      id: "note-export",
      label: "导出笔记",
      icon: Upload,
      action: () => {
        if (!ws.currentBook || !activeNoteId.value) return;
        launcher.openTransfer({
          mode: "export-notes",
          bookId: ws.currentBook.id,
          bookTitle: ws.currentBook.title,
          noteIds: [activeNoteId.value],
          scopeLabel: `笔记：${title.value.trim() || "无标题笔记"}`,
        });
      },
    });
    if (!props.readonly) {
      items.push({ type: "divider" });
      items.push({
        id: "note-delete",
        label: "删除笔记",
        icon: Trash2,
        danger: true,
        action: () => handleDelete(),
      });
    }
  }
  if (items.length === 0) return;
  ctxMenu.toggleNearElement(el, items, { align: "right", menuWidth: 176 });
}

function undo() {
  return editorRef.value?.undo() ?? false;
}

function redo() {
  return editorRef.value?.redo() ?? false;
}

function insertSnippet(snippet: string, cursorOffsetFromEnd = 0) {
  editorRef.value?.insertSnippet(snippet, cursorOffsetFromEnd);
}

function formatContent(options: NovelFormatOptions) {
  return editorRef.value?.formatContent(options) ?? false;
}

function getCopyPayload() {
  return {
    title: title.value.trim() || "无标题笔记",
    content: content.value,
    wordCount: countNovelWords(content.value),
  };
}

defineExpose({
  openMoreMenu,
  undo,
  redo,
  insertSnippet,
  formatContent,
  getCopyPayload,
  getSnapshotRequest: buildSnapshotRequest,
  applyRestoredContent,
  flushSave: () => saveNow(),
  getContent: () => content.value,
});

async function handleDelete() {
  const targetId = activeNoteId.value;
  if (!targetId) return;
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将笔记「${title.value.trim() || "无标题笔记"}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  saver.cancel();
  try {
    await ws.deleteNote(targetId);
    isDeleted = true;
    saver.reset("saved");
    emit("deleted");
  } catch (err) {
    if (!isDeleted) saver.resume();
    ws.errorMessage = formatErrorMessage(err);
  }
}

function syncFlusherRegistration() {
  unregisterFlusher?.();
  unregisterFlusher = null;
  if (props.readonly) {
    if (!loadedWasWritable) {
      saver.reset("saved");
    }
    return;
  }
  unregisterFlusher = ws.registerAutoSaveController(saver, {
    getDocKey: () => (activeNoteId.value ? `note:${activeNoteId.value}` : "note:new"),
    flush: () => saveNow(),
    onAbandon: () => {
      isDeleted = true;
    },
    canResume: () => !isDeleted && !props.readonly && !notFound.value && loadedWasWritable,
  });
}

watch(
  () => props.readonly,
  async (nextReadonly) => {
    const seq = ++switchSeq;
    if (nextReadonly) {
      if (loadedWasWritable && !isDeleted) {
        ws.flushEditorInputBuffers();
        if (saver.hasPending()) {
          const ok = await saveNow({ suppressEmitSaved: true, allowWhenReadonly: true });
          if (seq !== switchSeq || !ok) return;
        }
      }
      if (seq !== switchSeq || !props.readonly) return;
      loadedWasWritable = false;
      saver.reset("saved");
      syncFlusherRegistration();
    } else {
      if (!notFound.value && loadedId.value !== null) {
        loadedWasWritable = true;
      }
      syncFlusherRegistration();
    }
  },
);

onMounted(() => {
  syncFlusherRegistration();
});

onBeforeUnmount(() => {
  if (loadedWasWritable && !isDeleted) {
    ws.flushEditorInputBuffers();
  }
  unregisterFlusher?.();
  unregisterFlusher = null;
  if (loadedWasWritable && !isDeleted && saver.hasPending()) {
    void ws.trackPendingBackgroundSave(
      saveNow({ suppressEmitSaved: true, allowWhenReadonly: true }),
    );
  } else {
    saver.cancel();
  }
});
</script>

<template>
  <div class="note-stage">
    <div class="note-inner">
      <AppStateNotice
        v-if="notFound"
        variant="warn"
        title="笔记不存在或已被删除"
        message="该笔记可能已在其他设备或回收站中删除，无法继续编辑。"
        bordered
      />
      <template v-else>
        <div class="note-head">
          <template v-if="readonly">
            <h2 class="note-title-readonly">{{ title.trim() || "无标题笔记" }}</h2>
            <span class="readonly-badge">当前编辑</span>
          </template>
          <input
            v-else
            v-model="title"
            class="note-title-input"
            type="text"
            placeholder="输入笔记标题……"
            @input="scheduleSave"
          />
        </div>

        <div v-if="!readonly || tags.length > 0" class="tag-section">
          <div v-if="readonly" class="readonly-tags">
            <span v-for="tag in tags" :key="tag" class="readonly-tag-chip">{{ tag }}</span>
          </div>
          <ChipListEditor
            v-else
            :model-value="tags"
            variant="tag"
            empty-placeholder="添加标签"
            editor-placeholder="每行输入一个标签"
            popover-title="编辑标签"
            :suggestions="existingNoteTags"
            @update:model-value="handleTagsUpdate"
          />
        </div>

        <NovelEditor
          ref="editorRef"
          :model-value="content"
          :doc-key="`${ws.currentBook?.id ?? ''}:${editorDocKey}`"
          variant="note"
          :readonly="readonly"
          :placeholder="readonly ? '暂无笔记内容' : '记录当前作品的灵感、废弃片段与资料摘录……'"
          :format-rule="ui.typography.docFormatting.note"
          @update:model-value="handleContentInput"
          @history-change="handleHistoryChange"
        />
      </template>
    </div>
  </div>
</template>

<style scoped>
.note-stage {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 24px 32px 32px;
  overflow: hidden;
}

.note-inner {
  flex: 1;
  min-height: 0;
  width: 100%;
  max-width: var(--editor-max-width);
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.note-head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border-subtle);
}

.note-title-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  font-size: 20px;
  font-weight: 700;
  color: var(--text-primary);
}

.note-title-input:focus {
  outline: none;
}

.note-title-readonly {
  flex: 1;
  min-width: 0;
  margin: 0;
  font-size: 20px;
  font-weight: 700;
  color: var(--text-primary);
  word-break: break-word;
}

.readonly-badge {
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 11px;
  font-weight: 500;
  flex-shrink: 0;
}

.readonly-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.readonly-tag-chip {
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
  font-size: 12px;
}

.tag-section {
  display: flex;
  align-items: center;
}

.note-textarea {
  flex: 1;
  min-height: 0;
  width: 100%;
  border: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 15px;
  line-height: 1.85;
  resize: none;
  padding: 6px 0 60px;
}

.note-textarea:focus {
  outline: none;
}

@media (max-width: 767px) {
  .note-stage {
    padding: 14px 16px 24px;
  }

  .note-inner {
    max-width: 100%;
  }

  .note-title-input {
    font-size: 18px;
  }
}
</style>
