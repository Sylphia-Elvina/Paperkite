<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { History, Trash2, Upload } from "@lucide/vue";
import NovelEditor from "@/components/NovelEditor.vue";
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

const AUTO_SAVE_DELAY_MS = 2000;

const props = defineProps<{
  noteId: string;
}>();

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

const existingNoteTags = computed(() =>
  computeOrderedTags(ws.bookNotes, ws.currentBook?.noteTagOrder ?? []).map((t) => t.name),
);

const saver = useAutoSaveController({
  delayMs: AUTO_SAVE_DELAY_MS,
  canSave: () =>
    Boolean(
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

watch(
  () => launcher.noteRestoredVersion,
  () => {
    if (!activeNoteId.value) return;
    const isTargeted = launcher.lastRestoredNoteId === activeNoteId.value;
    const isBroadcast = launcher.lastRestoredNoteId === "*";
    if (!isTargeted && !isBroadcast) return;
    if (isBroadcast && (saver.saveState.value !== "saved" || saver.hasPending())) {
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
  saver.reset("saved");
  if (resetEditorHistory) {
    editorDocKey.value += 1;
  }
  emitState();
}

async function saveNow(options?: { suppressEmitSaved?: boolean }): Promise<boolean> {
  if (!ws.currentBook || isDeleted) return true;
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
    if (!isDeleted && saver.hasPending()) {
      const ok = await saveNow({ suppressEmitSaved: true });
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
  () => {
    const id = activeNoteId.value;
    if (!id) return null;
    const note = ws.bookNotes.find((n) => n.id === id);
    return note ? `${note.updatedAt}|${note.tags.join("\n")}|${note.title}` : null;
  },
  (sig) => {
    if (!sig || !activeNoteId.value) return;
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
  if (isDeleted) return;
  saver.markDirty();
  emitState();
}

function handleContentInput(next: string) {
  if (isDeleted) return;
  content.value = next;
  scheduleSave();
}

function handleHistoryChange(state: { canUndo: boolean; canRedo: boolean }) {
  canUndo.value = state.canUndo;
  canRedo.value = state.canRedo;
  emitState();
}

function handleTagsUpdate(next: string[]) {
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
  if (saver.hasPending() || !activeNoteId.value) {
    const ok = await saveNow();
    if (!ok) return null;
  }
  const targetId = activeNoteId.value;
  if (!targetId) {
    ws.showToast("请先输入笔记标题或内容保存后再查看历史快照");
    return null;
  }
  return {
    targetKind: "note",
    bookId: ws.currentBook.id,
    targetId,
    title: title.value.trim() || "无标题笔记",
    currentContent: content.value,
    onRestored: (restored) => applyRestoredContent(restored),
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
    items.push({ type: "divider" });
    items.push({
      id: "note-delete",
      label: "删除笔记",
      icon: Trash2,
      danger: true,
      action: () => handleDelete(),
    });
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

onMounted(() => {
  unregisterFlusher = ws.registerPendingSaveFlusher(
    () => saveNow({ suppressEmitSaved: true }),
    {
      getDocKey: () => (activeNoteId.value ? `note:${activeNoteId.value}` : "note:new"),
      isDirty: () => saver.hasPending(),
      onSuspend: () => {
        saver.cancel();
      },
      onAbandon: () => {
        isDeleted = true;
        saver.reset("saved");
      },
      waitForInFlight: () => saver.waitForInFlight(),
      onResume: () => {
        if (!isDeleted) saver.resume();
      },
    },
  );
});

onBeforeUnmount(() => {
  unregisterFlusher?.();
  unregisterFlusher = null;
  if (!isDeleted && saver.hasPending()) {
    void ws.trackPendingBackgroundSave(saveNow({ suppressEmitSaved: true }));
  } else {
    saver.cancel();
  }
});
</script>

<template>
  <div class="note-stage">
    <div class="note-inner">
      <div class="note-head">
        <input
          v-model="title"
          class="note-title-input"
          type="text"
          placeholder="输入笔记标题……"
          @input="scheduleSave"
        />
      </div>

      <div class="tag-section">
        <ChipListEditor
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
        placeholder="记录当前作品的灵感、废弃片段与资料摘录……"
        :format-rule="ui.typography.docFormatting.note"
        @update:model-value="handleContentInput"
        @history-change="handleHistoryChange"
      />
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
