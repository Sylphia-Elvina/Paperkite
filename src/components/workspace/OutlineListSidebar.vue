<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { BookOpen, Check, FileText, FolderOpen, Pencil, Plus, Trash2, X } from "@lucide/vue";
import CreateItemModal, {
  type CreateModalKind,
  type CreateModalPayload,
} from "@/components/workspace/CreateItemModal.vue";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookOutlineMeta, OutlineScope } from "@/types/models";

type OutlineGroupTab = "book" | "volume" | "chapter";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

const activeGroup = ref<OutlineGroupTab>("book");
const createModalKind = ref<CreateModalKind | null>(null);
const renamingOutlineId = ref<string | null>(null);
const renameDraft = ref("");
const renameInputRef = ref<HTMLInputElement[] | null>(null);

const chapterTotalCount = computed(() => ws.currentBook?.chapters.length ?? 0);

const createButtonTitle = computed(() => {
  if (activeGroup.value === "book") return "新建总纲";
  if (activeGroup.value === "volume") return "新建分卷并打开卷纲";
  return "新建章节并打开章纲";
});

const createSubtitleHint = computed(() => {
  if (createModalKind.value === "volume") return "创建新分卷后，将立即打开对应卷纲编辑。";
  if (createModalKind.value === "chapter") return "创建新章节后，将立即打开对应章纲编辑。";
  return undefined;
});

function isActiveOutline(scopeKey: string): boolean {
  if (ui.isMobileViewport) {
    const active = ui.mobileLeftDrawerOpen ? ui.mobileLeftDetail : ui.mobileBookDetail;
    return active?.kind === "outline" && active.scopeKey === scopeKey;
  }
  return ws.activeTab?.kind === "outline" && ws.activeTab.scopeKey === scopeKey;
}

function openOutline(scope: OutlineScope, scopeKey: string, title: string) {
  if (ui.isMobileViewport) {
    if (ui.mobileLeftDrawerOpen) {
      ui.openMobileLeftDetail({ kind: "outline", scope, scopeKey, title });
    } else {
      ui.openMobileDetailPage({ kind: "outline", scope, scopeKey, title });
    }
  } else {
    void ws.openOutlineTab(scope, title);
  }
}

function openCreateModal() {
  if (activeGroup.value === "book") {
    createModalKind.value = "book-outline";
  } else if (activeGroup.value === "volume") {
    createModalKind.value = "volume";
  } else {
    createModalKind.value = "chapter";
  }
}

async function handleCreateSubmit(payload: CreateModalPayload) {
  createModalKind.value = null;
  if (payload.kind === "book-outline") {
    const created = await ws.createBookOutline(payload.title);
    if (created) {
      openOutline(
        { book: { outlineId: created.id } },
        `book:${created.id}`,
        `总纲 · ${created.title}`,
      );
    }
  } else if (payload.kind === "volume") {
    const vol = await ws.createVolume(payload.title);
    if (vol) {
      openOutline(
        { volume: { volumeId: vol.id } },
        `vol:${vol.id}`,
        `卷纲 · ${vol.title}`,
      );
    }
  } else if (payload.kind === "chapter") {
    const ch = await ws.createChapter(payload.volumeId, payload.title, { openTab: false });
    if (ch) {
      openOutline(
        { chapter: { chapterId: ch.id } },
        `chap:${ch.id}`,
        `章纲 · ${ch.title}`,
      );
    }
  }
}

async function startRenameOutline(item: BookOutlineMeta) {
  renamingOutlineId.value = item.id;
  renameDraft.value = item.title;
  await nextTick();
  const el = renameInputRef.value?.[0];
  if (el) {
    el.focus();
    el.select();
  }
}

async function submitRenameOutline(item: BookOutlineMeta) {
  const next = renameDraft.value.trim();
  renamingOutlineId.value = null;
  if (!next || next === item.title) return;
  await ws.renameBookOutline(item.id, next);
}

function cancelRenameOutline() {
  renamingOutlineId.value = null;
  renameDraft.value = "";
}

async function handleDeleteOutline(item: BookOutlineMeta) {
  const ok = await dialog.confirm({
    title: "删除总纲",
    message: `确定删除总纲「${item.title}」吗？该总纲的内容将被永久移除。`,
    confirmText: "确认删除",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteBookOutline(item.id);
}

function handleBookOutlineContextMenu(event: MouseEvent, item: BookOutlineMeta) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, [
    {
      id: "bo-open",
      label: "打开总纲",
      icon: BookOpen,
      action: () =>
        openOutline(
          { book: { outlineId: item.id } },
          `book:${item.id}`,
          `总纲 · ${item.title}`,
        ),
    },
    {
      id: "bo-rename",
      label: "重命名总纲",
      icon: Pencil,
      action: () => startRenameOutline(item),
    },
    { type: "divider" },
    {
      id: "bo-delete",
      label: "删除总纲",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteOutline(item),
    },
  ]);
}
</script>

<template>
  <div class="side-panel">
    <div class="panel-head">
      <span class="panel-title">大纲</span>
      <button class="tiny-btn" :title="createButtonTitle" @click="openCreateModal">
        <Plus :size="15" />
      </button>
    </div>

    <!-- Wrapping 3-Group Tabs (vertical expansion, no horizontal scrolling) -->
    <div class="group-tabs">
      <button
        class="group-tab"
        :class="{ active: activeGroup === 'book' }"
        @click="activeGroup = 'book'"
      >
        <span>总纲</span>
        <span class="tab-cnt">{{ ws.orderedBookOutlines.length }}</span>
      </button>
      <button
        class="group-tab"
        :class="{ active: activeGroup === 'volume' }"
        @click="activeGroup = 'volume'"
      >
        <span>卷纲</span>
        <span class="tab-cnt">{{ ws.orderedVolumes.length }}</span>
      </button>
      <button
        class="group-tab"
        :class="{ active: activeGroup === 'chapter' }"
        @click="activeGroup = 'chapter'"
      >
        <span>章纲</span>
        <span class="tab-cnt">{{ chapterTotalCount }}</span>
      </button>
    </div>

    <div class="outline-tree">
      <!-- Book Outlines (Multi-Outline) -->
      <template v-if="activeGroup === 'book'">
        <div v-if="ws.orderedBookOutlines.length === 0" class="muted-empty">
          暂无总纲，点击右上角「+」新建作品总纲。
        </div>
        <div
          v-for="item in ws.orderedBookOutlines"
          :key="item.id"
          class="book-outline-row"
          :class="{ active: isActiveOutline(`book:${item.id}`) }"
          @contextmenu="handleBookOutlineContextMenu($event, item)"
        >
          <div v-if="renamingOutlineId === item.id" class="rename-box">
            <input
              ref="renameInputRef"
              v-model="renameDraft"
              type="text"
              class="rename-input"
              @keyup.enter="submitRenameOutline(item)"
              @keyup.esc="cancelRenameOutline"
            />
            <button class="mini-icon-btn" title="保存" @click="submitRenameOutline(item)">
              <Check :size="13" />
            </button>
            <button class="mini-icon-btn" title="取消" @click="cancelRenameOutline">
              <X :size="13" />
            </button>
          </div>
          <template v-else>
            <button
              class="tree-row flex-row"
              @click="
                openOutline(
                  { book: { outlineId: item.id } },
                  `book:${item.id}`,
                  `总纲 · ${item.title}`,
                )
              "
              @dblclick="startRenameOutline(item)"
            >
              <BookOpen :size="14" class="row-icon" />
              <span class="row-text">{{ item.title }}</span>
            </button>
            <div class="row-actions">
              <button
                class="mini-icon-btn"
                title="重命名总纲"
                @click.stop="startRenameOutline(item)"
              >
                <Pencil :size="12" />
              </button>
              <button
                class="mini-icon-btn danger"
                title="删除总纲"
                @click.stop="handleDeleteOutline(item)"
              >
                <Trash2 :size="12" />
              </button>
            </div>
          </template>
        </div>
      </template>

      <!-- Volume Outlines -->
      <template v-else-if="activeGroup === 'volume'">
        <div v-if="ws.orderedVolumes.length === 0" class="muted-empty">
          暂无分卷，点击右上角「+」新建分卷并编辑卷纲。
        </div>
        <button
          v-for="vol in ws.orderedVolumes"
          :key="vol.id"
          class="tree-row"
          :class="{ active: isActiveOutline(`vol:${vol.id}`) }"
          @click="openOutline({ volume: { volumeId: vol.id } }, `vol:${vol.id}`, `卷纲 · ${vol.title}`)"
        >
          <FolderOpen :size="14" class="row-icon" />
          <span class="row-text">{{ vol.title }}</span>
        </button>
      </template>

      <!-- Chapter Outlines -->
      <template v-else>
        <div v-if="chapterTotalCount === 0" class="muted-empty">
          暂无章节，点击右上角「+」新建章节并编辑章纲。
        </div>
        <button
          v-for="ch in ws.rootChapters"
          :key="ch.id"
          class="tree-row"
          :class="{ active: isActiveOutline(`chap:${ch.id}`) }"
          @click="openOutline({ chapter: { chapterId: ch.id } }, `chap:${ch.id}`, `章纲 · ${ch.title}`)"
        >
          <FileText :size="13" class="row-icon" />
          <span class="row-text">{{ ch.title }}</span>
        </button>

        <template v-for="vol in ws.orderedVolumes" :key="`chgrp-${vol.id}`">
          <div v-if="ws.chaptersInVolume(vol.id).length > 0" class="sub-vol-label">
            {{ vol.title }}
          </div>
          <button
            v-for="ch in ws.chaptersInVolume(vol.id)"
            :key="ch.id"
            class="tree-row indented"
            :class="{ active: isActiveOutline(`chap:${ch.id}`) }"
            @click="openOutline({ chapter: { chapterId: ch.id } }, `chap:${ch.id}`, `章纲 · ${ch.title}`)"
          >
            <FileText :size="13" class="row-icon" />
            <span class="row-text">{{ ch.title }}</span>
          </button>
        </template>
      </template>
    </div>

    <CreateItemModal
      v-if="createModalKind"
      :kind="createModalKind"
      :subtitle-hint="createSubtitleHint"
      @close="createModalKind = null"
      @submit="handleCreateSubmit"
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

.group-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  padding: 8px 10px 6px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.group-tab {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 10px;
  border-radius: 999px;
  font-size: 12px;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.group-tab:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.group-tab.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.tab-cnt {
  font-size: 10.5px;
  opacity: 0.72;
}

.outline-tree {
  flex: 1;
  overflow-y: auto;
  padding: 8px 6px 16px;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.muted-empty {
  padding: 20px 10px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
  line-height: 1.5;
}

.sub-vol-label {
  font-size: 11px;
  font-weight: 600;
  color: var(--text-muted);
  padding: 8px 8px 3px;
}

.book-outline-row {
  display: flex;
  align-items: center;
  gap: 2px;
  border-radius: var(--radius-sm);
  transition: background var(--transition-fast);
}

.book-outline-row:hover {
  background: var(--bg-hover);
}

.book-outline-row.active {
  background: var(--bg-active);
}

.book-outline-row.active .tree-row {
  color: var(--accent);
  font-weight: 500;
}

.tree-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-secondary);
  text-align: left;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.tree-row.flex-row {
  flex: 1;
  min-width: 0;
}

.tree-row.flex-row:hover {
  background: transparent;
}

.tree-row.indented {
  padding-left: 18px;
}

.tree-row:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tree-row.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 500;
}

.row-icon {
  flex-shrink: 0;
  opacity: 0.72;
}

.row-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-actions {
  display: flex;
  align-items: center;
  gap: 1px;
  padding-right: 4px;
  opacity: 0;
  transition: opacity var(--transition-fast);
}

.book-outline-row:hover .row-actions,
.book-outline-row.active .row-actions {
  opacity: 1;
}

@media (max-width: 767px) {
  .row-actions {
    opacity: 1;
  }
}

.mini-icon-btn {
  width: 24px;
  height: 24px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.mini-icon-btn:hover {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.mini-icon-btn.danger:hover {
  color: var(--status-danger);
}

.rename-box {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 4px 6px;
}

.rename-input {
  flex: 1;
  min-width: 0;
  height: 26px;
  padding: 0 7px;
  border-radius: 4px;
  border: 1px solid var(--accent);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 12.5px;
}

.rename-input:focus {
  outline: none;
}
</style>
