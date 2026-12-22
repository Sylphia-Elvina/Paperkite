<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { Trash2 } from "@lucide/vue";
import ChipListEditor from "@/components/common/ChipListEditor.vue";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatErrorMessage } from "@/utils/error";
import { computeOrderedTags } from "@/utils/tags";

const AUTO_SAVE_DELAY_MS = 2000;

const props = defineProps<{
  noteId: string;
}>();

const emit = defineEmits<{
  (e: "saved", id: string): void;
  (e: "deleted"): void;
}>();

const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

const title = ref("");
const tags = ref<string[]>([]);
const content = ref("");
const dirty = ref(false);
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

function hydrate() {
  isDeleted = false;
  if (props.noteId === "new") {
    title.value = "";
    tags.value = [];
    content.value = "";
    dirty.value = false;
    loadedId.value = "new";
    return;
  }
  const note = ws.bookNotes.find((n) => n.id === props.noteId);
  if (!note) return;
  if (loadedId.value === note.id && (dirty.value || saveTimer !== null)) return;
  title.value = note.title;
  tags.value = [...note.tags];
  content.value = note.content;
  dirty.value = false;
  loadedId.value = note.id;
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
    if (!options?.suppressEmitSaved) {
      emit("saved", saved.id);
    }
  } catch (err) {
    dirty.value = true;
    ws.errorMessage = formatErrorMessage(err);
  }
}

function scheduleSave() {
  dirty.value = true;
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void saveNow();
  }, AUTO_SAVE_DELAY_MS);
}

function handleTagsUpdate(next: string[]) {
  tags.value = next;
  scheduleSave();
}

function openMoreMenu(event: MouseEvent) {
  if (!activeNoteId.value) return;
  const el = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(
    el,
    [
      {
        id: "note-delete",
        label: "删除笔记",
        icon: Trash2,
        danger: true,
        action: () => handleDelete(),
      },
    ],
    { align: "right", menuWidth: 168 },
  );
}

defineExpose({
  openMoreMenu,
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

      <textarea
        v-model="content"
        class="note-textarea"
        placeholder="记录当前作品的灵感、废弃片段与资料摘录……"
        @input="scheduleSave"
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
