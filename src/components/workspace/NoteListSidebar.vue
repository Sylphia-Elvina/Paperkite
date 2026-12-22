<script setup lang="ts">
import { computed, ref } from "vue";
import {
  ArrowDown,
  ArrowUp,
  BookOpen,
  GripVertical,
  MoreVertical,
  Plus,
  Search,
  Tag,
  Trash2,
} from "@lucide/vue";
import CreateItemModal, { type CreateModalPayload } from "@/components/workspace/CreateItemModal.vue";
import TagManagerModal from "@/components/workspace/TagManagerModal.vue";
import { useListDragReorder } from "@/composables/useListDragReorder";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { NoteItem } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";
import { moveIdInSubset, reorderSubsetInGlobalList } from "@/utils/listReorder";
import { computeOrderedTags } from "@/utils/tags";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

// "__all__" = all notes, "__untagged__" = no tags, otherwise tag name
const activeTagGroup = computed<string>({
  get: () => ui.getBookSidebarState(ws.currentBook?.id).noteTagGroup,
  set: (val) => {
    if (!ws.currentBook) return;
    ui.setNoteTagGroup(ws.currentBook.id, val);
  },
});

const filterText = computed<string>({
  get: () => ui.getBookSidebarState(ws.currentBook?.id).noteFilterText,
  set: (val) => {
    if (!ws.currentBook) return;
    ui.setNoteFilterText(ws.currentBook.id, val);
  },
});

const showTagManager = ref(false);
const showCreateModal = ref(false);
const listRef = ref<HTMLElement | null>(null);

const isSearchFiltering = computed(() => filterText.value.trim().length > 0);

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
  // Preserve ws.bookNotes global order directly without secondary sorting
  return ws.bookNotes.filter((n) => {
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
  });
});

function resolveSubsetMoveIndices(prevIds: string[], nextIds: string[]): [number, number] | null {
  let first = -1;
  let last = -1;
  for (let i = 0; i < prevIds.length; i += 1) {
    if (prevIds[i] !== nextIds[i]) {
      if (first === -1) first = i;
      last = i;
    }
  }
  if (first === -1 || first === last) return null;
  if (prevIds[first] === nextIds[last]) return [first, last];
  if (prevIds[last] === nextIds[first]) return [last, first];
  return null;
}

const {
  dragSession,
  startPointerTrack,
  isDragging,
  isDropState,
  consumeSuppressedClick,
} = useListDragReorder<string>({
  listRef,
  getOrderedIds: () => filteredNotes.value.map((n) => n.id),
  isDisabled: () => isSearchFiltering.value || filteredNotes.value.length <= 1,
  onReorder: async (nextVisibleIds) => {
    const allIds = ws.bookNotes.map((n) => n.id);
    const visibleIds = filteredNotes.value.map((n) => n.id);
    const move = resolveSubsetMoveIndices(visibleIds, nextVisibleIds);
    if (!move) return;
    const nextAll = reorderSubsetInGlobalList(allIds, visibleIds, move[0], move[1]);
    try {
      await ws.reorderNotes(nextAll);
    } catch (err) {
      ws.errorMessage = formatErrorMessage(err);
    }
  },
});

function handleRowClick(id: string) {
  if (consumeSuppressedClick()) return;
  openNote(id);
}

function handleTagDeleted(tag: string) {
  if (activeTagGroup.value === tag) {
    activeTagGroup.value = "__all__";
  }
}

async function moveNote(id: string, delta: -1 | 1) {
  const allIds = ws.bookNotes.map((n) => n.id);
  const visibleIds = filteredNotes.value.map((n) => n.id);
  const nextAll = moveIdInSubset(allIds, visibleIds, id, delta);
  if (!nextAll) return;
  try {
    await ws.reorderNotes(nextAll);
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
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
      content: "",
    });
    openNote(saved.id);
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleDeleteNote(note: NoteItem) {
  const ok = await dialog.confirm({
    title: "删除笔记",
    message: `确定将笔记「${note.title || "无标题笔记"}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteNote(note.id);
}

function buildRowMenuItems(note: NoteItem, idx: number, mobile: boolean): ContextMenuEntry[] {
  const items: ContextMenuEntry[] = [];
  if (mobile) {
    if (!isSearchFiltering.value) {
      items.push(
        {
          id: "note-move-up",
          label: "上移",
          icon: ArrowUp,
          disabled: idx <= 0,
          action: () => moveNote(note.id, -1),
        },
        {
          id: "note-move-down",
          label: "下移",
          icon: ArrowDown,
          disabled: idx >= filteredNotes.value.length - 1,
          action: () => moveNote(note.id, 1),
        },
        { type: "divider" },
      );
    }
  } else {
    items.push(
      {
        id: "note-open",
        label: "打开笔记",
        icon: BookOpen,
        action: () => openNote(note.id),
      },
      { type: "divider" },
    );
  }
  items.push({
    id: "note-delete",
    label: "删除笔记",
    icon: Trash2,
    danger: true,
    action: () => handleDeleteNote(note),
  });
  return items;
}

function handleNoteContextMenu(event: MouseEvent, note: NoteItem, idx: number) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, buildRowMenuItems(note, idx, false));
}

function handleOpenMobileMenu(event: MouseEvent, note: NoteItem, idx: number) {
  ctxMenu.toggleNearElement(
    event.currentTarget as HTMLElement,
    buildRowMenuItems(note, idx, true),
  );
}
</script>

<template>
  <div class="side-panel">
    <div class="panel-head" :class="{ mobile: ui.isMobileViewport }">
      <span class="panel-title">本书笔记</span>
      <div class="head-actions">
        <template v-if="ui.isMobileViewport">
          <button
            type="button"
            class="mobile-head-btn"
            title="标签"
            aria-label="标签"
            @click="showTagManager = true"
          >
            <Tag :size="14" />
            <span>标签</span>
          </button>
          <button
            type="button"
            class="mobile-head-btn primary"
            title="新建本书笔记"
            aria-label="新建本书笔记"
            @click="showCreateModal = true"
          >
            <Plus :size="14" />
            <span>新建</span>
          </button>
        </template>
        <template v-else>
          <button
            type="button"
            class="tiny-btn"
            title="标签"
            aria-label="标签"
            @click="showTagManager = true"
          >
            <Tag :size="15" />
          </button>
          <button
            type="button"
            class="tiny-btn"
            title="新建本书笔记"
            aria-label="新建本书笔记"
            @click="showCreateModal = true"
          >
            <Plus :size="15" />
          </button>
        </template>
      </div>
    </div>

    <div class="search-wrap">
      <Search :size="13" class="s-icon" />
      <input v-model="filterText" class="s-input" type="text" placeholder="搜索笔记标题、正文或标签" />
    </div>

    <!-- Wrapping Tag Group Bar (vertical expansion, no horizontal scrolling, no # prefix) -->
    <div class="tag-pills">
      <button
        type="button"
        class="tag-pill"
        :class="{ active: activeTagGroup === '__all__' }"
        @click="activeTagGroup = '__all__'"
      >
        <span>全部</span>
        <span class="pill-cnt">{{ ws.bookNotes.length }}</span>
      </button>
      <button
        type="button"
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
        type="button"
        class="tag-pill"
        :class="{ active: activeTagGroup === tag.name }"
        @click="activeTagGroup = activeTagGroup === tag.name ? '__all__' : tag.name"
      >
        <span>{{ tag.name }}</span>
        <span class="pill-cnt">{{ tag.count }}</span>
      </button>
    </div>

    <div
      ref="listRef"
      class="note-list"
      :class="{ 'drag-active': dragSession?.active }"
    >
      <div v-if="filteredNotes.length === 0" class="muted-empty">
        {{ ui.isMobileViewport ? "暂无匹配笔记，点击右上角「新建」创建。" : "暂无匹配笔记，点击右上角「+」创建。" }}
      </div>
      <div
        v-for="(note, idx) in filteredNotes"
        :key="note.id"
        role="button"
        tabindex="0"
        class="note-row"
        :class="{
          active: ws.activeTab?.kind === 'note' && ws.activeTab.id === note.id,
          dragging: isDragging(note.id),
          'drop-before': isDropState(note.id, 'before'),
          'drop-after': isDropState(note.id, 'after'),
        }"
        :data-drag-item-id="note.id"
        @pointerdown="startPointerTrack($event, note.id, note.title || '无标题笔记')"
        @click="handleRowClick(note.id)"
        @keydown.enter.self="handleRowClick(note.id)"
        @keydown.space.self.prevent="handleRowClick(note.id)"
        @contextmenu="handleNoteContextMenu($event, note, idx)"
      >
        <div class="note-row-body">
          <div class="note-title">{{ note.title || "无标题笔记" }}</div>
          <div class="note-excerpt">{{ note.content.slice(0, 48) || "空白内容" }}</div>
          <div v-if="note.tags.length > 0" class="note-tags-line">
            {{ note.tags.join("、") }}
          </div>
        </div>
        <button
          v-if="ui.isMobileViewport"
          type="button"
          class="row-more-btn"
          title="更多操作"
          aria-label="更多操作"
          @pointerdown.stop
          @click.stop="handleOpenMobileMenu($event, note, idx)"
        >
          <MoreVertical :size="14" />
        </button>
      </div>
    </div>

    <Teleport to="body">
      <div
        v-if="dragSession?.active"
        class="sidebar-drag-ghost"
        :style="{ left: `${dragSession.x + 12}px`, top: `${dragSession.y + 10}px` }"
      >
        <GripVertical :size="13" />
        <span>{{ dragSession.label }}</span>
      </div>
    </Teleport>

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

.panel-head.mobile {
  height: 46px;
}

.panel-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 4px;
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

.mobile-head-btn {
  min-height: 32px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  transition: background var(--transition-fast);
}

.mobile-head-btn:active {
  background: var(--bg-hover);
}

.mobile-head-btn.primary {
  background: var(--accent-soft);
  border-color: transparent;
  color: var(--accent);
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

.note-list.drag-active {
  touch-action: none;
}

.muted-empty {
  padding: 18px 8px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
}

.note-row {
  position: relative;
  text-align: left;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  display: flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
  user-select: none;
  -webkit-touch-callout: none;
  transition: background-color 120ms ease;
}

.note-row:hover {
  background: var(--bg-hover);
}

.note-row.active {
  background: var(--bg-active);
}

.note-row.dragging {
  opacity: 0.42;
  touch-action: none;
}

.note-row.drop-before::before,
.note-row.drop-after::after {
  content: "";
  position: absolute;
  left: 6px;
  right: 6px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
  pointer-events: none;
  z-index: 5;
}

.note-row.drop-before::before {
  top: -3px;
}

.note-row.drop-after::after {
  bottom: -3px;
}

.note-row-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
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

.row-more-btn {
  width: 28px;
  height: 28px;
  border-radius: 6px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.row-more-btn:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.sidebar-drag-ghost {
  position: fixed;
  z-index: 300;
  pointer-events: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 220px;
  padding: 6px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--accent);
  box-shadow: var(--shadow-popover);
  color: var(--text-primary);
  font-size: 12.5px;
  font-weight: 500;
  opacity: 0.94;
}

.sidebar-drag-ghost span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
