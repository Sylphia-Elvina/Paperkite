<script setup lang="ts">
import { computed, ref } from "vue";
import { BookOpen, Plus, Search, SlidersHorizontal, Trash2 } from "@lucide/vue";
import TagManagerModal from "@/components/workspace/TagManagerModal.vue";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard } from "@/types/models";
import { resolveEntityIcon } from "@/utils/entityIcons";
import { computeOrderedTags } from "@/utils/tags";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

// "__all__" = all entities, "__untagged__" = no tags, otherwise tag name
const activeTagGroup = ref<string>("__all__");
const filterText = ref("");
const showTagManager = ref(false);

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

const orderedTags = computed(() =>
  computeOrderedTags(ws.entities, ws.currentBook?.entityTagOrder ?? []),
);

const untaggedCount = computed(
  () => ws.entities.filter((e) => e.tags.length === 0).length,
);

const filteredEntities = computed(() => {
  const q = filterText.value.trim().toLowerCase();
  return ws.entities.filter((e) => {
    if (activeTagGroup.value === "__untagged__") {
      if (e.tags.length > 0) return false;
    } else if (activeTagGroup.value !== "__all__") {
      if (!e.tags.includes(activeTagGroup.value)) return false;
    }
    if (!q) return true;
    return (
      e.name.toLowerCase().includes(q) ||
      e.aliases.some((a) => a.toLowerCase().includes(q)) ||
      e.tags.some((t) => t.toLowerCase().includes(q))
    );
  });
});

function handleTagDeleted(tag: string) {
  if (activeTagGroup.value === tag) {
    activeTagGroup.value = "__all__";
  }
}

async function handleDeleteEntity(card: EntityCard) {
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将设定「${card.name}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteEntity(card.id);
}

function handleEntityContextMenu(event: MouseEvent, card: EntityCard) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, [
    {
      id: "ent-open",
      label: "打开设定",
      icon: BookOpen,
      action: () => openEntity(card.id),
    },
    { type: "divider" },
    {
      id: "ent-delete",
      label: "移入回收站",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteEntity(card),
    },
  ]);
}
</script>

<template>
  <div class="side-panel">
    <div class="panel-head">
      <span class="panel-title">设定集</span>
      <div class="head-actions">
        <button class="tiny-btn" title="标签管理（排序与删除）" @click="showTagManager = true">
          <SlidersHorizontal :size="14" />
        </button>
        <button class="tiny-btn" title="新建设定" @click="openEntity('new')">
          <Plus :size="15" />
        </button>
      </div>
    </div>

    <div class="search-wrap">
      <Search :size="13" class="s-icon" />
      <input v-model="filterText" class="s-input" type="text" placeholder="筛选名称、别名或标签" />
    </div>

    <!-- Wrapping Tag Group Bar (vertical expansion, no horizontal scrolling, no # prefix) -->
    <div class="tag-pills">
      <button
        class="tag-pill"
        :class="{ active: activeTagGroup === '__all__' }"
        @click="activeTagGroup = '__all__'"
      >
        <span>全部</span>
        <span class="pill-cnt">{{ ws.entities.length }}</span>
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

    <div class="item-list">
      <div v-if="filteredEntities.length === 0" class="muted-empty">
        暂无匹配设定，点击右上角「+」创建。
      </div>
      <button
        v-for="card in filteredEntities"
        :key="card.id"
        class="list-row"
        :class="{ active: ws.activeTab?.kind === 'entity' && ws.activeTab.id === card.id }"
        @click="openEntity(card.id)"
        @contextmenu="handleEntityContextMenu($event, card)"
      >
        <div class="row-icon-box" :class="`tone-${card.colorToken || 'character'}`">
          <component :is="resolveEntityIcon(card.icon)" :size="14" />
        </div>
        <div class="row-content">
          <div class="row-name">{{ card.name }}</div>
          <div v-if="card.aliases.length > 0" class="row-sub">
            别名：{{ card.aliases.join("、") }}
          </div>
          <div v-else-if="card.tags.length > 0" class="row-sub">
            {{ card.tags.join("、") }}
          </div>
        </div>
      </button>
    </div>

    <TagManagerModal
      v-if="showTagManager"
      kind="entity"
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

.item-list {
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

.list-row {
  text-align: left;
  padding: 8px 9px;
  border-radius: var(--radius-sm);
  display: flex;
  align-items: center;
  gap: 9px;
}

.list-row:hover {
  background: var(--bg-hover);
}

.list-row.active {
  background: var(--bg-active);
}

.row-icon-box {
  width: 28px;
  height: 28px;
  border-radius: 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  background: var(--accent-soft);
  color: var(--accent);
}

.row-icon-box.tone-location {
  background: var(--entity-location-bg);
  color: #0284c7;
}

.row-icon-box.tone-faction {
  background: var(--entity-faction-bg);
  color: #059669;
}

.row-icon-box.tone-artifact {
  background: var(--entity-artifact-bg);
  color: #d97706;
}

.row-content {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.row-name {
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-sub {
  font-size: 11.5px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
