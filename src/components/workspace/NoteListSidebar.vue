<script setup lang="ts">
import { computed } from "vue";
import {
  AlignLeft,
  BookOpen,
  Check,
  CheckSquare,
  GripVertical,
  History,
  MoreHorizontal,
  MoreVertical,
  Plus,
  Search,
  Square,
  Tag,
  Trash2,
  Upload,
} from "@lucide/vue";
import AppDialogPortal from "@/components/common/AppDialogPortal.vue";
import SingleLineTagRow from "@/components/common/SingleLineTagRow.vue";
import BatchTagModal from "@/components/workspace/BatchTagModal.vue";
import CreateItemModal from "@/components/workspace/CreateItemModal.vue";
import ListBatchActionBar from "@/components/workspace/ListBatchActionBar.vue";
import TagManagerModal from "@/components/workspace/TagManagerModal.vue";
import { useBatchFormatting } from "@/composables/useBatchFormatting";
import { useTaggedListSidebar } from "@/composables/useTaggedListSidebar";
import type { ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { NoteItem } from "@/types/models";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const launcher = useModalLauncherStore();
const { formatBookNotes } = useBatchFormatting();

function handleBatchFormatNotes() {
  void formatBookNotes();
}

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

function getNoteDisplayName(note: NoteItem): string {
  return note.title || "无标题笔记";
}

function openImportNotes() {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "import-notes",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
  });
}

function openExportAllNotes() {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-notes",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    noteIds: null,
    scopeLabel: "全部笔记",
  });
}

function exportSingleNote(note: NoteItem) {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-notes",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    noteIds: [note.id],
    scopeLabel: `笔记：${getNoteDisplayName(note)}`,
  });
}

function openNoteSnapshots(note: NoteItem) {
  if (!ws.currentBook) return;
  void launcher.openNoteSnapshots(ws.currentBook.id, note.id, getNoteDisplayName(note));
}

async function handleDeleteNote(note: NoteItem) {
  const ok = await dialog.confirm({
    title: "删除笔记",
    message: `确定将笔记「${getNoteDisplayName(note)}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteNote(note.id);
}

function buildRowMenuItems(note: NoteItem, mobile: boolean): ContextMenuEntry[] {
  const items: ContextMenuEntry[] = [];
  if (!mobile) {
    items.push({
      id: "note-open",
      label: "打开笔记",
      icon: BookOpen,
      action: () => openNote(note.id),
    });
  }
  items.push(
    {
      id: "note-snapshots",
      label: "历史快照",
      icon: History,
      action: () => openNoteSnapshots(note),
    },
    {
      id: "note-export-single",
      label: "导出笔记",
      icon: Upload,
      action: () => exportSingleNote(note),
    },
    { type: "divider" },
    {
      id: "note-delete",
      label: "删除笔记",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteNote(note),
    },
  );
  return items;
}

const {
  showTagManager,
  showCreateModal,
  showBatchTagModal,
  sortMode,
  menuTargetId,
  listRef,
  selection,
  orderedTags,
  allTagNames,
  untaggedCount,
  filteredItems: filteredNotes,
  visibleIds: visibleNoteIds,
  dragSession,
  startPointerTrack,
  isDragging,
  isDropState,
  enterSelectionMode,
  enterSortMode,
  exitActiveMode,
  openDesktopMoreMenu,
  handleRowPointerDown,
  handleRowClick,
  handleTagDeleted,
  handleCreateSubmit,
  handleItemContextMenu: handleNoteContextMenu,
  handleOpenMobileMenu,
  batchActions,
  handleBatchTagConfirm,
} = useTaggedListSidebar<NoteItem>({
  idPrefix: "note",
  itemLabel: "笔记",
  getItems: () => ws.bookNotes,
  getSavedTagOrder: () => ws.currentBook?.noteTagOrder ?? [],
  activeTagGroup,
  filterText,
  getDisplayName: getNoteDisplayName,
  matchesQuery: (note, q) =>
    note.title.toLowerCase().includes(q) ||
    note.content.toLowerCase().includes(q) ||
    note.tags.some((t) => t.toLowerCase().includes(q)),
  onOpen: openNote,
  onReorder: (nextAll) => ws.reorderNotes(nextAll),
  onImport: openImportNotes,
  onExportAll: openExportAllNotes,
  extraMoreItems: () => [
    { type: "divider" },
    {
      id: "note-batch-format",
      label: "一键排版",
      icon: AlignLeft,
      disabled: ws.bookNotes.length === 0,
      action: () => handleBatchFormatNotes(),
    },
  ],
  onExportBatch: (ids) => {
    if (!ws.currentBook) return;
    launcher.openTransfer({
      mode: "export-notes",
      bookId: ws.currentBook.id,
      bookTitle: ws.currentBook.title,
      noteIds: ids,
      scopeLabel: `已选 ${ids.length} 条笔记`,
    });
  },
  onBatchUpdateTags: (ids, mode, tags) => ws.batchUpdateNoteTags(ids, mode, tags),
  onBatchDelete: (ids) => ws.batchDeleteNotes(ids),
  buildRowMenuItems,
  onCreate: async (payload) => {
    if (payload.kind !== "note" || !ws.currentBook) return null;
    const saved = await ws.saveNote({
      id: null,
      scope: "book",
      bookId: ws.currentBook.id,
      title: payload.title,
      tags: payload.tags,
      content: "",
    });
    return saved.id;
  },
});

defineExpose({
  enterSelectionMode,
  enterSortMode,
  exitActiveMode,
  openImportNotes,
  openExportAllNotes,
  handleBatchFormatNotes,
});
</script>

<template>
  <div class="side-panel">
    <div v-if="sortMode" class="panel-head head-mode-bar" :class="{ mobile: ui.isMobileViewport }">
      <span class="mode-label">按住右侧抓手拖动排序</span>
      <button class="mode-done-btn" @click="sortMode = false">
        <Check :size="14" />
        <span>完成</span>
      </button>
    </div>

    <div v-else class="panel-head" :class="{ mobile: ui.isMobileViewport }">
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
          <button
            type="button"
            class="tiny-btn"
            title="笔记更多操作"
            aria-label="笔记更多操作"
            @click.stop="openDesktopMoreMenu($event)"
          >
            <MoreHorizontal :size="15" />
          </button>
        </template>
      </div>
    </div>

    <div class="search-wrap">
      <Search :size="13" class="s-icon" />
      <input v-model="filterText" class="s-input" type="text" placeholder="搜索笔记标题、正文或标签" />
    </div>

    <!-- Wrapping Tag Group Bar -->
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
      :ref="(el) => { listRef = el as HTMLElement | null; }"
      class="item-list"
      :class="{ 'drag-active': dragSession?.active }"
    >
      <div v-if="filteredNotes.length === 0" class="muted-empty">
        {{ ui.isMobileViewport ? "暂无匹配笔记，点击右上角「新建」创建。" : "暂无匹配笔记，点击右上角「+」创建。" }}
      </div>
      <div
        v-for="note in filteredNotes"
        :key="note.id"
        role="button"
        tabindex="0"
        class="list-row"
        :class="{
          active: !selection.active.value && ws.activeTab?.kind === 'note' && ws.activeTab.id === note.id,
          selected: selection.active.value && selection.isSelected(note.id),
          'is-menu-target': menuTargetId === note.id,
          dragging: isDragging(note.id),
          'drop-before': isDropState(note.id, 'before'),
          'drop-after': isDropState(note.id, 'after'),
        }"
        :data-drag-item-id="note.id"
        @pointerdown="handleRowPointerDown($event, note)"
        @pointermove="selection.onItemPointerMove($event)"
        @pointerup="selection.onItemPointerEnd($event)"
        @pointercancel="selection.onItemPointerEnd($event)"
        @click="handleRowClick(note.id)"
        @keydown.enter.self="handleRowClick(note.id)"
        @keydown.space.self.prevent="handleRowClick(note.id)"
        @contextmenu="handleNoteContextMenu($event, note)"
      >
        <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(note.id) }">
          <CheckSquare v-if="selection.isSelected(note.id)" :size="16" />
          <Square v-else :size="16" />
        </span>
        <div class="row-content">
          <div class="row-name">{{ getNoteDisplayName(note) }}</div>
          <SingleLineTagRow
            v-if="note.tags.length > 0"
            :tags="note.tags"
            :mobile-popover="ui.isMobileViewport"
          />
        </div>
        <button
          v-if="sortMode"
          type="button"
          class="drag-handle-btn"
          title="按住拖动排序"
          @click.stop
          @pointerdown.stop="startPointerTrack($event, note.id, getNoteDisplayName(note), { fromHandle: true })"
        >
          <GripVertical :size="15" />
        </button>
        <button
          v-else-if="ui.isMobileViewport && !selection.active.value"
          type="button"
          class="row-more-btn"
          title="更多操作"
          aria-label="更多操作"
          @pointerdown.stop
          @click.stop="handleOpenMobileMenu($event, note)"
        >
          <MoreVertical :size="14" />
        </button>
      </div>
    </div>

    <ListBatchActionBar
      v-if="selection.active.value"
      :selected-count="selection.selectedCount.value"
      :all-selected="selection.isAllSelected(visibleNoteIds)"
      :total-count="visibleNoteIds.length"
      :actions="batchActions"
      @toggle-all="selection.toggleAll(visibleNoteIds)"
      @exit="selection.exit()"
    />

    <Teleport to="body">
      <div
        v-if="dragSession?.active"
        class="pk-drag-ghost"
        :style="{ left: `${dragSession.x + 12}px`, top: `${dragSession.y + 10}px` }"
      >
        <GripVertical :size="13" />
        <span>{{ dragSession.label }}</span>
      </div>
    </Teleport>

    <AppDialogPortal>
      <CreateItemModal
        v-if="showCreateModal"
        kind="note"
        @close="showCreateModal = false"
        @submit="handleCreateSubmit"
      />
    </AppDialogPortal>

    <AppDialogPortal>
      <TagManagerModal
        v-if="showTagManager"
        kind="note"
        @close="showTagManager = false"
        @tag-deleted="handleTagDeleted"
      />
    </AppDialogPortal>

    <AppDialogPortal>
      <BatchTagModal
        v-if="showBatchTagModal"
        :selected-count="selection.selectedCount.value"
        :existing-tags="allTagNames"
        item-label="笔记"
        @confirm="handleBatchTagConfirm"
        @close="showBatchTagModal = false"
      />
    </AppDialogPortal>
  </div>
</template>

<style scoped src="../../styles/sidebarList.css"></style>

<style scoped>
.list-row {
  padding: 8px 10px;
  gap: 8px;
}
</style>
