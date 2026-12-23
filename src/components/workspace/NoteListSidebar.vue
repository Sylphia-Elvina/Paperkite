<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  ArrowUpDown,
  BookOpen,
  Check,
  CheckSquare,
  Download,
  GripVertical,
  History,
  ListChecks,
  MoreHorizontal,
  MoreVertical,
  Plus,
  Search,
  Square,
  Tag,
  Trash2,
  Upload,
} from "@lucide/vue";
import SingleLineTagRow from "@/components/common/SingleLineTagRow.vue";
import BatchTagModal, { type BatchTagMode } from "@/components/workspace/BatchTagModal.vue";
import CreateItemModal, { type CreateModalPayload } from "@/components/workspace/CreateItemModal.vue";
import ListBatchActionBar, {
  type BatchActionItem,
} from "@/components/workspace/ListBatchActionBar.vue";
import TagManagerModal from "@/components/workspace/TagManagerModal.vue";
import { useListDragReorder } from "@/composables/useListDragReorder";
import { useListSelection } from "@/composables/useListSelection";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { NoteItem } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";
import { reorderSubsetInGlobalList } from "@/utils/listReorder";
import { computeOrderedTags } from "@/utils/tags";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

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
const showBatchTagModal = ref(false);
const sortMode = ref(false);
const menuTargetId = ref<string | null>(null);
const listRef = ref<HTMLElement | null>(null);

watch(
  () => ctxMenu.menu,
  (m) => {
    if (!m) menuTargetId.value = null;
  },
);

const isSearchFiltering = computed(() => filterText.value.trim().length > 0);

const selection = useListSelection({
  longPressEnabled: () => ui.isMobileViewport && !sortMode.value,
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

const orderedTags = computed(() =>
  computeOrderedTags(ws.bookNotes, ws.currentBook?.noteTagOrder ?? []),
);

const allTagNames = computed(() => orderedTags.value.map((t) => t.name));

const untaggedCount = computed(
  () => ws.bookNotes.filter((n) => n.tags.length === 0).length,
);

const filteredNotes = computed(() => {
  const q = filterText.value.trim().toLowerCase();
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

const visibleNoteIds = computed(() => filteredNotes.value.map((n) => n.id));

watch(visibleNoteIds, (ids) => {
  selection.pruneToValid(ids);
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
  isDisabled: () =>
    selection.active.value || isSearchFiltering.value || filteredNotes.value.length <= 1,
  disableTouchBodyDrag: () => true,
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

function enterSelectionMode() {
  sortMode.value = false;
  selection.enter();
}

function enterSortMode() {
  if (isSearchFiltering.value) {
    ws.showToast("请先清空筛选关键词再调整顺序");
    return;
  }
  selection.exit();
  sortMode.value = true;
}

function exitActiveMode(): boolean {
  if (showBatchTagModal.value) {
    showBatchTagModal.value = false;
    return true;
  }
  if (selection.active.value) {
    selection.exit();
    return true;
  }
  if (sortMode.value) {
    sortMode.value = false;
    return true;
  }
  return false;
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
    scopeLabel: `笔记：${note.title || "无标题笔记"}`,
  });
}

function openNoteSnapshots(note: NoteItem) {
  if (!ws.currentBook) return;
  void launcher.openNoteSnapshots(ws.currentBook.id, note.id, note.title || "无标题笔记");
}

function openDesktopMoreMenu(event: MouseEvent) {
  const btn = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(
    btn,
    [
      {
        id: "note-import",
        label: "导入笔记",
        icon: Download,
        action: () => openImportNotes(),
      },
      {
        id: "note-export-all",
        label: "导出笔记",
        icon: Upload,
        disabled: ws.bookNotes.length === 0,
        action: () => openExportAllNotes(),
      },
      { type: "divider" },
      {
        id: "note-batch-select",
        label: "批量选择",
        icon: ListChecks,
        disabled: filteredNotes.value.length === 0,
        action: () => enterSelectionMode(),
      },
      {
        id: "note-sort-mode",
        label: "调整顺序",
        icon: ArrowUpDown,
        disabled: isSearchFiltering.value || filteredNotes.value.length <= 1,
        action: () => enterSortMode(),
      },
    ],
    { align: "right", menuWidth: 176 },
  );
}

function handleRowPointerDown(event: PointerEvent, note: NoteItem) {
  if (selection.active.value) return;
  if (ui.isMobileViewport && !sortMode.value) {
    selection.onItemPointerDown(event, note.id);
    return;
  }
  if (!sortMode.value) {
    startPointerTrack(event, note.id, note.title || "无标题笔记");
  }
}

function handleRowClick(id: string) {
  if (consumeSuppressedClick() || selection.shouldSuppressClick()) return;
  if (sortMode.value) return;
  if (selection.active.value) {
    selection.toggle(id);
    return;
  }
  openNote(id);
}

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

function handleNoteContextMenu(event: MouseEvent, note: NoteItem) {
  if (ui.isMobileViewport || selection.active.value || sortMode.value) {
    event.preventDefault();
    return;
  }
  menuTargetId.value = note.id;
  ctxMenu.open(event, buildRowMenuItems(note, false));
}

function handleOpenMobileMenu(event: MouseEvent, note: NoteItem) {
  menuTargetId.value = note.id;
  ctxMenu.toggleNearElement(
    event.currentTarget as HTMLElement,
    buildRowMenuItems(note, true),
    { align: "right" },
  );
  if (!ctxMenu.menu) {
    menuTargetId.value = null;
  }
}

// ---------- Batch Actions ----------
const batchActions = computed<BatchActionItem[]>(() => [
  {
    id: "note-batch-tag",
    label: "改标签",
    icon: Tag,
    onClick: () => {
      showBatchTagModal.value = true;
    },
  },
  {
    id: "note-batch-export",
    label: "导出",
    icon: Upload,
    onClick: () => {
      if (!ws.currentBook || selection.selectedCount.value === 0) return;
      const ids = Array.from(selection.selectedIds.value);
      launcher.openTransfer({
        mode: "export-notes",
        bookId: ws.currentBook.id,
        bookTitle: ws.currentBook.title,
        noteIds: ids,
        scopeLabel: `已选 ${ids.length} 条笔记`,
      });
    },
  },
  {
    id: "note-batch-delete",
    label: "删除",
    icon: Trash2,
    danger: true,
    onClick: () => handleBatchDeleteNotes(),
  },
]);

async function handleBatchTagConfirm(payload: { mode: BatchTagMode; tags: string[] }) {
  showBatchTagModal.value = false;
  const ids = Array.from(selection.selectedIds.value);
  if (ids.length === 0) return;
  await ws.batchUpdateNoteTags(ids, payload.mode, payload.tags);
  selection.exit();
}

async function handleBatchDeleteNotes() {
  const ids = Array.from(selection.selectedIds.value);
  if (ids.length === 0) return;
  const ok = await dialog.confirm({
    title: "批量删除笔记",
    message: `确定将已选的 ${ids.length} 条笔记移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.batchDeleteNotes(ids);
  selection.exit();
}

defineExpose({
  enterSelectionMode,
  enterSortMode,
  exitActiveMode,
  openImportNotes,
  openExportAllNotes,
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
      ref="listRef"
      class="note-list"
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
        class="note-row"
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
        <div class="note-row-body">
          <div class="note-title">{{ note.title || "无标题笔记" }}</div>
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
          @pointerdown.stop="startPointerTrack($event, note.id, note.title || '无标题笔记', { fromHandle: true })"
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

    <BatchTagModal
      v-if="showBatchTagModal"
      :selected-count="selection.selectedCount.value"
      :existing-tags="allTagNames"
      item-label="笔记"
      @confirm="handleBatchTagConfirm"
      @close="showBatchTagModal = false"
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

.panel-head.head-mode-bar {
  background: var(--accent-soft);
}

.mode-label {
  font-size: 12px;
  font-weight: 500;
  color: var(--accent);
}

.mode-done-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 26px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #fff;
  font-size: 12px;
  font-weight: 500;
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

.note-row.selected {
  background: var(--accent-soft);
}

.note-row.is-menu-target {
  background: var(--bg-hover) !important;
  transition: none !important;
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
  top: -1px;
}

.note-row.drop-after::after {
  bottom: -1px;
}

.select-check {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.select-check.checked {
  color: var(--accent);
}

.note-row-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.note-title {
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-more-btn,
.drag-handle-btn {
  width: 26px;
  height: 26px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.drag-handle-btn {
  cursor: grab;
  touch-action: none;
  color: var(--text-secondary);
}

.drag-handle-btn:active {
  cursor: grabbing;
  color: var(--accent);
}
</style>
