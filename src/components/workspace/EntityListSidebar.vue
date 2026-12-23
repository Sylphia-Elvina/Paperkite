<script setup lang="ts">
import { computed } from "vue";
import {
  BookOpen,
  Check,
  CheckSquare,
  GripVertical,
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
import BatchTagModal from "@/components/workspace/BatchTagModal.vue";
import CreateItemModal from "@/components/workspace/CreateItemModal.vue";
import ListBatchActionBar from "@/components/workspace/ListBatchActionBar.vue";
import TagManagerModal from "@/components/workspace/TagManagerModal.vue";
import { useTaggedListSidebar } from "@/composables/useTaggedListSidebar";
import type { ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard } from "@/types/models";
import { resolveEntityIcon } from "@/utils/entityIcons";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const launcher = useModalLauncherStore();

// "__all__" = all entities, "__untagged__" = no tags, otherwise tag name
const activeTagGroup = computed<string>({
  get: () => ui.getBookSidebarState(ws.currentBook?.id).entityTagGroup,
  set: (val) => {
    if (!ws.currentBook) return;
    ui.setEntityTagGroup(ws.currentBook.id, val);
  },
});

const filterText = computed<string>({
  get: () => ui.getBookSidebarState(ws.currentBook?.id).entityFilterText,
  set: (val) => {
    if (!ws.currentBook) return;
    ui.setEntityFilterText(ws.currentBook.id, val);
  },
});

function openEntity(id: string) {
  if (ui.isMobileViewport) {
    if (ui.mobileLeftDrawerOpen) {
      ui.openMobileLeftDetail({ kind: "entity", id });
    } else {
      ui.openMobileDetailPage({ kind: "entity", id });
    }
  } else {
    void ws.openEntityTab(id);
  }
}

function openImportEntities() {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "import-entities",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
  });
}

function openExportAllEntities() {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-entities",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    entityIds: null,
    scopeLabel: "全部设定",
  });
}

function exportSingleEntity(card: EntityCard) {
  if (!ws.currentBook) return;
  launcher.openTransfer({
    mode: "export-entities",
    bookId: ws.currentBook.id,
    bookTitle: ws.currentBook.title,
    entityIds: [card.id],
    scopeLabel: `设定：${card.name}`,
  });
}

async function handleDeleteEntity(card: EntityCard) {
  const ok = await dialog.confirm({
    title: "删除设定",
    message: `确定将设定「${card.name}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteEntity(card.id);
}

function buildRowMenuItems(card: EntityCard, mobile: boolean): ContextMenuEntry[] {
  const items: ContextMenuEntry[] = [];
  if (!mobile) {
    items.push({
      id: "ent-open",
      label: "打开设定",
      icon: BookOpen,
      action: () => openEntity(card.id),
    });
  }
  items.push(
    {
      id: "ent-export-single",
      label: "导出设定",
      icon: Upload,
      action: () => exportSingleEntity(card),
    },
    { type: "divider" },
    {
      id: "ent-delete",
      label: "删除设定",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteEntity(card),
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
  filteredItems: filteredEntities,
  visibleIds: visibleEntityIds,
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
  handleItemContextMenu: handleEntityContextMenu,
  handleOpenMobileMenu,
  batchActions,
  handleBatchTagConfirm,
} = useTaggedListSidebar<EntityCard>({
  idPrefix: "ent",
  itemLabel: "设定",
  getItems: () => ws.entities,
  getSavedTagOrder: () => ws.currentBook?.entityTagOrder ?? [],
  activeTagGroup,
  filterText,
  getDisplayName: (card) => card.name,
  matchesQuery: (card, q) =>
    card.name.toLowerCase().includes(q) ||
    card.aliases.some((a) => a.toLowerCase().includes(q)) ||
    card.tags.some((t) => t.toLowerCase().includes(q)),
  onOpen: openEntity,
  onReorder: (nextAll) => ws.reorderEntities(nextAll),
  onImport: openImportEntities,
  onExportAll: openExportAllEntities,
  onExportBatch: (ids) => {
    if (!ws.currentBook) return;
    launcher.openTransfer({
      mode: "export-entities",
      bookId: ws.currentBook.id,
      bookTitle: ws.currentBook.title,
      entityIds: ids,
      scopeLabel: `已选 ${ids.length} 条设定`,
    });
  },
  onBatchUpdateTags: (ids, mode, tags) => ws.batchUpdateEntityTags(ids, mode, tags),
  onBatchDelete: (ids) => ws.batchDeleteEntities(ids),
  buildRowMenuItems,
  onCreate: async (payload) => {
    if (payload.kind !== "entity" || !ws.currentBook) return null;
    const saved = await ws.saveEntity(
      {
        id: null,
        name: payload.title,
        icon: "sparkles",
        aliases: [],
        highlightEnabled: true,
        colorToken: "character",
        summaryFields: [],
        detailMarkdown: "",
        tags: payload.tags,
      },
      { silent: true },
    );
    return saved?.id ?? null;
  },
  onAfterCreate: (id) => {
    ui.markEntityOpenForEdit(id);
  },
});

defineExpose({
  enterSelectionMode,
  enterSortMode,
  exitActiveMode,
  openImportEntities,
  openExportAllEntities,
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
      <span class="panel-title">设定集</span>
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
            title="新建设定"
            aria-label="新建设定"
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
            title="新建设定"
            aria-label="新建设定"
            @click="showCreateModal = true"
          >
            <Plus :size="15" />
          </button>
          <button
            type="button"
            class="tiny-btn"
            title="设定更多操作"
            aria-label="设定更多操作"
            @click.stop="openDesktopMoreMenu($event)"
          >
            <MoreHorizontal :size="15" />
          </button>
        </template>
      </div>
    </div>

    <div class="search-wrap">
      <Search :size="13" class="s-icon" />
      <input v-model="filterText" class="s-input" type="text" placeholder="筛选名称、别名或标签" />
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
        <span class="pill-cnt">{{ ws.entities.length }}</span>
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
      <div v-if="filteredEntities.length === 0" class="muted-empty">
        {{ ui.isMobileViewport ? "暂无匹配设定，点击右上角「新建」创建。" : "暂无匹配设定，点击右上角「+」创建。" }}
      </div>
      <div
        v-for="card in filteredEntities"
        :key="card.id"
        role="button"
        tabindex="0"
        class="list-row"
        :class="{
          active: !selection.active.value && ws.activeTab?.kind === 'entity' && ws.activeTab.id === card.id,
          selected: selection.active.value && selection.isSelected(card.id),
          'is-menu-target': menuTargetId === card.id,
          dragging: isDragging(card.id),
          'drop-before': isDropState(card.id, 'before'),
          'drop-after': isDropState(card.id, 'after'),
        }"
        :data-drag-item-id="card.id"
        @pointerdown="handleRowPointerDown($event, card)"
        @pointermove="selection.onItemPointerMove($event)"
        @pointerup="selection.onItemPointerEnd($event)"
        @pointercancel="selection.onItemPointerEnd($event)"
        @click="handleRowClick(card.id)"
        @keydown.enter.self="handleRowClick(card.id)"
        @keydown.space.self.prevent="handleRowClick(card.id)"
        @contextmenu="handleEntityContextMenu($event, card)"
      >
        <span v-if="selection.active.value" class="select-check" :class="{ checked: selection.isSelected(card.id) }">
          <CheckSquare v-if="selection.isSelected(card.id)" :size="16" />
          <Square v-else :size="16" />
        </span>
        <div class="row-icon-box" :class="`tone-${card.colorToken || 'character'}`">
          <component :is="resolveEntityIcon(card.icon)" :size="14" />
        </div>
        <div class="row-content">
          <div class="row-name">{{ card.name }}</div>
          <SingleLineTagRow
            v-if="card.tags.length > 0"
            :tags="card.tags"
            :mobile-popover="ui.isMobileViewport"
          />
        </div>
        <button
          v-if="sortMode"
          type="button"
          class="drag-handle-btn"
          title="按住拖动排序"
          @click.stop
          @pointerdown.stop="startPointerTrack($event, card.id, card.name, { fromHandle: true })"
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
          @click.stop="handleOpenMobileMenu($event, card)"
        >
          <MoreVertical :size="14" />
        </button>
      </div>
    </div>

    <ListBatchActionBar
      v-if="selection.active.value"
      :selected-count="selection.selectedCount.value"
      :all-selected="selection.isAllSelected(visibleEntityIds)"
      :total-count="visibleEntityIds.length"
      :actions="batchActions"
      @toggle-all="selection.toggleAll(visibleEntityIds)"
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

    <CreateItemModal
      v-if="showCreateModal"
      kind="entity"
      @close="showCreateModal = false"
      @submit="handleCreateSubmit"
    />

    <TagManagerModal
      v-if="showTagManager"
      kind="entity"
      @close="showTagManager = false"
      @tag-deleted="handleTagDeleted"
    />

    <BatchTagModal
      v-if="showBatchTagModal"
      :selected-count="selection.selectedCount.value"
      :existing-tags="allTagNames"
      item-label="设定"
      @confirm="handleBatchTagConfirm"
      @close="showBatchTagModal = false"
    />
  </div>
</template>

<style scoped src="../../styles/sidebarList.css"></style>

<style scoped>
.row-icon-box {
  width: 28px;
  height: 28px;
  border-radius: 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.row-icon-box.tone-character {
  background: var(--hl-character-bg, rgba(37, 99, 235, 0.12));
  color: var(--hl-character-fg, #2563eb);
}

.row-icon-box.tone-place {
  background: var(--hl-place-bg, rgba(5, 150, 105, 0.12));
  color: var(--hl-place-fg, #059669);
}

.row-icon-box.tone-item {
  background: var(--hl-item-bg, rgba(217, 119, 6, 0.12));
  color: var(--hl-item-fg, #d97706);
}

.row-icon-box.tone-faction {
  background: var(--hl-faction-bg, rgba(124, 58, 237, 0.12));
  color: var(--hl-faction-fg, #7c3aed);
}
</style>
