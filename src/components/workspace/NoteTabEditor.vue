<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { formatErrorMessage } from "@/utils/error";
import { Pin, Trash2 } from "@lucide/vue";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import { computeOrderedTags, joinDunhaoList, parseDunhaoList } from "@/utils/tags";

const props = defineProps<{
  noteId: string;
}>();

const emit = defineEmits<{
  (e: "saved", id: string): void;
  (e: "deleted"): void;
}>();

const ws = useWorkspaceStore();
const dialog = useDialogStore();

const title = ref("");
const tagsText = ref("");
const pinned = ref(false);
const content = ref("");
const saveState = ref<"saved" | "saving" | "dirty">("saved");
let saveTimer: number | null = null;
let loadedId: string | null = null;

const existingNoteTags = computed(() =>
  computeOrderedTags(ws.bookNotes, ws.currentBook?.noteTagOrder ?? []).map((t) => t.name),
);

const currentTagSet = computed(() => new Set(parseDunhaoList(tagsText.value)));

function hydrate() {
  if (props.noteId === "new") {
    title.value = "";
    tagsText.value = "";
    pinned.value = false;
    content.value = "";
    saveState.value = "saved";
    loadedId = "new";
    return;
  }
  const note = ws.bookNotes.find((n) => n.id === props.noteId);
  if (!note) return;
  if (loadedId === note.id && saveState.value !== "saved") return;
  title.value = note.title;
  tagsText.value = joinDunhaoList(note.tags);
  pinned.value = note.pinned;
  content.value = note.content;
  saveState.value = "saved";
  loadedId = note.id;
}

watch(
  () => {
    const note = ws.bookNotes.find((n) => n.id === props.noteId);
    return [props.noteId, note?.updatedAt ?? "", note?.tags.join("、") ?? ""] as const;
  },
  () => hydrate(),
  { immediate: true },
);

async function saveNow() {
  if (!ws.currentBook) return;
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  if (!title.value.trim() && !content.value.trim()) return;
  saveState.value = "saving";
  try {
    const tags = parseDunhaoList(tagsText.value);
    const saved = await ws.saveNote({
      id: props.noteId === "new" ? null : props.noteId,
      scope: "book",
      bookId: ws.currentBook.id,
      title: title.value.trim() || "无标题笔记",
      tags,
      pinned: pinned.value,
      content: content.value,
    });
    loadedId = saved.id;
    saveState.value = "saved";
    emit("saved", saved.id);
  } catch (err) {
    saveState.value = "dirty";
    ws.errorMessage = formatErrorMessage(err);
  }
}

function scheduleSave() {
  saveState.value = "dirty";
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void saveNow();
  }, 1000);
}

function toggleTagChip(tag: string) {
  const list = parseDunhaoList(tagsText.value);
  const idx = list.indexOf(tag);
  if (idx >= 0) {
    list.splice(idx, 1);
  } else {
    list.push(tag);
  }
  tagsText.value = joinDunhaoList(list);
  scheduleSave();
}

function togglePin() {
  pinned.value = !pinned.value;
  void saveNow();
}

async function handleDelete() {
  if (props.noteId === "new") return;
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将笔记「${title.value || "无标题笔记"}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteNote(props.noteId);
  emit("deleted");
}

onBeforeUnmount(() => {
  if (saveTimer !== null) {
    void saveNow();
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
        <div class="head-actions">
          <span class="save-chip">
            {{ saveState === "saving" ? "保存中…" : saveState === "dirty" ? "待保存" : "已保存" }}
          </span>
          <button
            class="icon-action"
            :class="{ active: pinned }"
            title="置顶笔记"
            @click="togglePin"
          >
            <Pin :size="14" />
          </button>
          <button
            v-if="noteId !== 'new'"
            class="icon-action danger"
            title="移入回收站"
            @click="handleDelete"
          >
            <Trash2 :size="14" />
          </button>
        </div>
      </div>

      <div class="tag-section">
        <div class="tag-bar">
          <input
            v-model="tagsText"
            class="tag-input"
            type="text"
            placeholder="输入标签，多个用中文顿号「、」分隔"
            @input="scheduleSave"
          />
        </div>
        <div v-if="existingNoteTags.length > 0" class="quick-tags">
          <span class="qt-lbl">已有标签：</span>
          <button
            v-for="tag in existingNoteTags"
            :key="tag"
            type="button"
            class="qt-chip"
            :class="{ active: currentTagSet.has(tag) }"
            @click="toggleTagChip(tag)"
          >
            {{ tag }}
          </button>
        </div>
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

.head-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

.save-chip {
  font-size: 12px;
  color: var(--text-muted);
  margin-right: 4px;
}

.icon-action {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.icon-action:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.icon-action.active {
  background: var(--accent-soft);
  color: var(--accent);
}

.icon-action.danger:hover {
  color: var(--status-danger);
}

.tag-section {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.tag-bar {
  display: flex;
}

.tag-input {
  width: 100%;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  font-size: 12.5px;
  color: var(--text-primary);
}

.tag-input:focus {
  outline: none;
  border-color: var(--accent);
  background: var(--bg-canvas);
}

.quick-tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
}

.qt-lbl {
  font-size: 11.5px;
  color: var(--text-muted);
}

.qt-chip {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border: 1px solid transparent;
}

.qt-chip:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.qt-chip.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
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
