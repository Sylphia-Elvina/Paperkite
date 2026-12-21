<script setup lang="ts">
import { computed, ref } from "vue";
import { formatErrorMessage } from "@/utils/error";
import { BookOpen, Pin, Plus, Search, SlidersHorizontal, Trash2 } from "@lucide/vue";
import CreateItemModal, { type CreateModalPayload } from "@/components/workspace/CreateItemModal.vue";
import TagManagerModal from "@/components/workspace/TagManagerModal.vue";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { NoteItem } from "@/types/models";
import { computeOrderedTags } from "@/utils/tags";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

// "__all__" = all notes, "__untagged__" = no tags, otherwise tag name
const activeTagGroup = ref<string>("__all__");
const filterText = ref("");
const showTagManager = ref(false);
const showCreateModal = ref(false);

function openNote(id: string) {
  if (ui.isMobileViewport) {
    if (ui.mobileLeftDrawerOpen) {
      ui.openMobileLeftDetail({ kind: "note", id });
    } else {
      ui.openMobileDetailPage({ kind: "note", id });
    }
  } else {
    void ws.openNoteTab(id);
  }
}

const orderedTags = computed(() =>
  computeOrderedTags(ws.bookNotes, ws.currentBook?.noteTagOrder ?? []),
);

const untaggedCount = computed(
  () => ws.bookNotes.filter((n) => n.tags.length === 0).length,
);

const filteredNotes = computed(() => {
  const q = filterText.value.trim().toLowerCase();
  return [...ws.bookNotes]
    .filter((n) => {
      if (activeTagGroup.value === "__untagged__") {
        if (n.tags.length > 0) return false;
      } else if (activeTagGroup.value !== "__all__") {
        if (!n.tags.includes(activeTagGroup.value)) return false;
      }
      if (!q) return true;
      return (
        n.title.toLowerCase().includes(q) ||
        n.content.toLowerCase().includes(q) ||
        n.tags.some((t) => t.toLowerCase().includes(q))
      );
    })
    .sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      return new Date(b.updatedAt).getTime() - new Date(a.updatedAt).getTime();
    });
});

function handleTagDeleted(tag: string) {
  if (activeTagGroup.value === tag) {
    activeTagGroup.value = "__all__";
  }
}

async function handleCreateSubmit(payload: CreateModalPayload) {
  showCreateModal.value = false;
  if (payload.kind !== "note" || !ws.currentBook) return;
  try {
    const saved = await ws.saveNote({
      id: null,
      scope: "book",
      bookId: ws.currentBook.id,
      title: payload.title,
      tags: payload.tags,
      pinned: false,
      content: "",
    });
    openNote(saved.id);
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleTogglePin(note: NoteItem) {
  if (!ws.currentBook) return;
  await ws.saveNote({
    id: note.id,
    scope: "book",
    bookId: ws.currentBook.id,
    title: note.title,
    tags: note.tags,
    pinned: !note.pinned,
    content: note.content,
  });
}

async function handleDeleteNote(note: NoteItem) {
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将笔记「${note.title || "无标题笔记"}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteNote(note.id);
}

function handleNoteContextMenu(event: MouseEvent, note: NoteItem) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, [
    {
      id: "note-open",
      label: "打开笔记",
      icon: BookOpen,
      action: () => openNote(note.id),
    },
    {
      id: "note-pin",
      label: note.pinned ? "取消置顶" : "置顶笔记",
      icon: Pin,
      action: () => handleTogglePin(note),
    },
    { type: "divider" },
    {
      id: "note-delete",
      label: "移入回收站",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteNote(note),
    },
  ]);
}
</script>

<template>
  <div class="side-panel">
    <div class="panel-head">
      <span class="panel-title">本书笔记</span>
      <div class="head-actions">
        <button class="tiny-btn" title="标签管理（排序与删除）" @click="showTagManager = true">
          <SlidersHorizontal :size="14" />
        </button>
        <button class="tiny-btn" title="新建本书笔记" @click="showCreateModal = true">
          <Plus :size="15" />
        </button>
      </div>
    </div>

    <div class="search-wrap">
      <Search :size="13" class="s-icon" />
      <input v-model="filterText" class="s-input" type="text" placeholder="搜索笔记标题、正文或标签" />
    </div>

    <!-- Wrapping Tag Group Bar (vertical expansion, no horizontal scrolling, no # prefix) -->
    <div class="tag-pills">
      <button
        class="tag-pill"
        :class="{ active: activeTagGroup === '__all__' }"
        @click="activeTagGroup = '__all__'"
      >
        <span>全部</span>
        <span class="pill-cnt">{{ ws.bookNotes.length }}</span>
      </button>
      <button
        class="tag-pill"
        :class="{ active: activeTagGroup === '__untagged__' }"
        @click="activeTagGroup = '__untagged__'"
      >
        <span>无标签</span>
        <span class="pill-cnt">{{ untaggedCount }}</span>
      </button>
      <button
        v-for="tag in orderedTags"
        :key="tag.name"
        class="tag-pill"
        :class="{ active: activeTagGroup === tag.name }"
        @click="activeTagGroup = activeTagGroup === tag.name ? '__all__' : tag.name"
      >
        <span>{{ tag.name }}</span>
        <span class="pill-cnt">{{ tag.count }}</span>
      </button>
    </div>

    <div class="note-list">
      <div v-if="filteredNotes.length === 0" class="muted-empty">
        暂无匹配笔记，点击右上角「+」记录灵感片段。
      </div>
      <button
        v-for="note in filteredNotes"
        :key="note.id"
        class="note-row"
        :class="{ active: ws.activeTab?.kind === 'note' && ws.activeTab.id === note.id }"
        @click="openNote(note.id)"
        @contextmenu="handleNoteContextMenu($event, note)"
      >
        <div class="note-top">
          <Pin v-if="note.pinned" :size="11" class="pin-icon" />
          <span class="note-title">{{ note.title || "无标题笔记" }}</span>
        </div>
        <div class="note-excerpt">{{ note.content.slice(0, 48) || "空白内容" }}</div>
        <div v-if="note.tags.length > 0" class="note-tags-line">
          {{ note.tags.join("、") }}
        </div>
      </button>
    </div>

    <CreateItemModal
      v-if="showCreateModal"
      kind="note"
      @close="showCreateModal = false"
      @submit="handleCreateSubmit"
    />

    <TagManagerModal
      v-if="showTagManager"
      kind="note"
      @close="showTagManager = false"
      @tag-deleted="handleTagDeleted"
    />
  </div>
</template>

<style scoped>
.side-panel {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
}

.panel-head {
  height: 40px;
  padding: 0 10px 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.panel-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.tiny-btn {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.tiny-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.search-wrap {
  margin: 8px 10px 6px;
  padding: 5px 8px;
  display: flex;
  align-items: center;
  gap: 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
}

.s-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.s-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  font-size: 12.5px;
}

.s-input:focus {
  outline: none;
}

.tag-pills {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  padding: 2px 10px 8px;
  flex-shrink: 0;
}

.tag-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.tag-pill:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tag-pill.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.pill-cnt {
  font-size: 10.5px;
  opacity: 0.72;
}

.note-list {
  flex: 1;
  overflow-y: auto;
  padding: 4px 8px 12px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.muted-empty {
  padding: 18px 8px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
}

.note-row {
  text-align: left;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.note-row:hover {
  background: var(--bg-hover);
}

.note-row.active {
  background: var(--bg-active);
}

.note-top {
  display: flex;
  align-items: center;
  gap: 5px;
}

.pin-icon {
  color: var(--accent);
  flex-shrink: 0;
}

.note-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note-excerpt {
  font-size: 11.5px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note-tags-line {
  font-size: 11px;
  color: var(--accent);
  opacity: 0.85;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
