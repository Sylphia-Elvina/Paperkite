<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { History, Trash2, Upload } from "@lucide/vue";
import NovelEditor from "@/components/NovelEditor.vue";
import ChipListEditor from "@/components/common/ChipListEditor.vue";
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

watch(
  () => launcher.noteRestoredVersion,
  () => {
    if (
      activeNoteId.value &&
      (launcher.lastRestoredNoteId === "*" || launcher.lastRestoredNoteId === activeNoteId.value)
    ) {
      const fresh = ws.bookNotes.find((n) => n.id === activeNoteId.value);
      if (fresh) {
        applyRestoredContent(fresh.content);
      }
    }
  },
);

const editorRef = ref<InstanceType<typeof NovelEditor> | null>(null);
const title = ref("");
const tags = ref<string[]>([]);
const content = ref("");
const dirty = ref(false);
const saving = ref(false);
const canUndo = ref(false);
const canRedo = ref(false);
let saveTimer: number | null = null;
const loadedId = ref<string | null>(null);
let isDeleted = false;

const activeNoteId = computed<string | null>(() => {
  if (props.noteId !== "new") return props.noteId;
  if (loadedId.value && loadedId.value !== "new") return loadedId.value;
  return null;
});

const existingNoteTags = computed(() =>
  computeOrderedTags(ws.bookNotes, ws.currentBook?.noteTagOrder ?? []).map((t) => t.name),
);

function emitState() {
  emit("state-change", {
    title: title.value.trim() || "无标题笔记",
    content: content.value,
    wordCount: countNovelWords(content.value),
    saveState: saving.value ? "saving" : dirty.value ? "dirty" : "saved",
    canUndo: canUndo.value,
    canRedo: canRedo.value,
  });
}

function hydrate() {
  isDeleted = false;
  if (props.noteId === "new") {
    title.value = "";
    tags.value = [];
    content.value = "";
    dirty.value = false;
    canUndo.value = false;
    canRedo.value = false;
    loadedId.value = "new";
    emitState();
    return;
  }
  const note = ws.bookNotes.find((n) => n.id === props.noteId);
  if (!note) return;
  if (loadedId.value === note.id && (dirty.value || saveTimer !== null)) return;
  title.value = note.title;
  tags.value = [...note.tags];
  content.value = note.content;
  dirty.value = false;
  canUndo.value = false;
  canRedo.value = false;
  loadedId.value = note.id;
  emitState();
}

watch(
  () => {
    const note = ws.bookNotes.find((n) => n.id === props.noteId);
    return [props.noteId, note?.updatedAt ?? "", note?.tags.join("\n") ?? ""] as const;
  },
  () => hydrate(),
  { immediate: true },
);

async function saveNow(options?: { suppressEmitSaved?: boolean }) {
  if (!ws.currentBook || isDeleted) return;
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  if (!title.value.trim() && !content.value.trim()) return;
  saving.value = true;
  emitState();
  try {
    const saved = await ws.saveNote({
      id: activeNoteId.value,
      scope: "book",
      bookId: ws.currentBook.id,
      title: title.value.trim() || "无标题笔记",
      tags: [...tags.value],
      content: content.value,
    });
    loadedId.value = saved.id;
    dirty.value = false;
    saving.value = false;
    emitState();
    if (!options?.suppressEmitSaved) {
      emit("saved", saved.id);
    }
  } catch (err) {
    saving.value = false;
    dirty.value = true;
    emitState();
    ws.errorMessage = formatErrorMessage(err);
  }
}

function scheduleSave() {
  dirty.value = true;
  emitState();
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void saveNow();
  }, AUTO_SAVE_DELAY_MS);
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

async function applyRestoredContent(nextContent: string) {
  content.value = nextContent;
  dirty.value = false;
  if (ws.currentBook) {
    await ws.refreshBookNotes();
  }
  emitState();
}

async function buildSnapshotRequest(): Promise<SnapshotModalRequest | null> {
  if (!ws.currentBook) return null;
  if (dirty.value || saveTimer !== null || !activeNoteId.value) {
    await saveNow();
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
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  isDeleted = true;
  try {
    await ws.deleteNote(targetId);
    emit("deleted");
  } catch (err) {
    isDeleted = false;
    ws.errorMessage = formatErrorMessage(err);
  }
}

onBeforeUnmount(() => {
  if (!isDeleted && saveTimer !== null) {
    void saveNow({ suppressEmitSaved: true });
  } else if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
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
