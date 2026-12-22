<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from "vue";
import {
  ArrowDown,
  ArrowUp,
  BookOpen,
  Check,
  ChevronDown,
  ChevronRight,
  Eraser,
  FileText,
  FolderInput,
  FolderOpen,
  MoreVertical,
  Pencil,
  Plus,
  Trash2,
  X,
} from "@lucide/vue";
import { api } from "@/api/tauri";
import MoveToVolumeModal from "@/components/catalog/MoveToVolumeModal.vue";
import CreateItemModal, {
  type CreateModalKind,
  type CreateModalPayload,
} from "@/components/workspace/CreateItemModal.vue";
import { useCatalogDrag } from "@/composables/useCatalogDrag";
import { useListDragReorder } from "@/composables/useListDragReorder";
import { type ContextMenuEntry, useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { type OutlineGroupTab, useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookOutlineMeta, ChapterMeta, OutlineScope, VolumeMeta } from "@/types/models";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

const treeRef = ref<HTMLElement | null>(null);
const createModalKind = ref<CreateModalKind | null>(null);
const renamingOutlineId = ref<string | null>(null);
const renameDraft = ref("");
const renameInputRef = ref<HTMLInputElement[] | null>(null);
const moveTargetChapter = ref<ChapterMeta | null>(null);

const activeGroup = computed<OutlineGroupTab>({
  get: () => ui.getBookSidebarState(ws.currentBook?.id).outlineGroup,
  set: (tab) => {
    if (ws.currentBook) {
      ui.setOutlineGroup(ws.currentBook.id, tab);
    }
  },
});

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

function isVolumeCollapsed(volumeId: string): boolean {
  return ui.isOutlineVolumeCollapsed(ws.currentBook?.id, volumeId);
}

function toggleVolumeCollapse(volumeId: string) {
  if (!ws.currentBook) return;
  ui.toggleOutlineVolumeCollapse(ws.currentBook.id, volumeId);
}

// Drag-to-reorder for Book Outlines (independent list order)
const bookOutlineDrag = useListDragReorder({
  listRef: treeRef,
  getOrderedIds: () => ws.orderedBookOutlines.map((o) => o.id),
  isDisabled: () => renamingOutlineId.value !== null || activeGroup.value !== "book",
  onReorder: async (nextIds) => {
    await ws.reorderBookOutlines(nextIds);
  },
});

// Drag-to-reorder for Volume Outlines & Chapter Outlines (linked to catalog volumes & chapters)
const catalogDrag = useCatalogDrag({
  listRef: treeRef,
  isDisabled: () => activeGroup.value === "book",
  onDragActivated: () => {
    ctxMenu.close();
  },
  getCurrentBook: () => ws.currentBook,
  getOrderedVolumes: () => ws.orderedVolumes,
  getRootChapters: () => ws.rootChapters,
  getChaptersInVolume: (vid) => ws.chaptersInVolume(vid),
  applyReorder: async (volumes, chapters) => {
    const movedIntoVol = catalogDrag.dropIndicator.value;
    await ws.applyCatalogReorder(volumes, chapters);
    if (ws.currentBook && movedIntoVol?.targetKind === "volume") {
      ui.expandOutlineVolume(ws.currentBook.id, movedIntoVol.targetId);
    }
  },
});

onBeforeUnmount(() => {
  bookOutlineDrag.cleanupDrag();
  catalogDrag.cleanupDrag();
});

function isActiveOutline(scopeKey: string): boolean {
  if (ui.isMobileViewport) {
    const active = ui.mobileLeftDrawerOpen ? ui.mobileLeftDetail : ui.mobileBookDetail;
    return active?.kind === "outline" && active.scopeKey === scopeKey;
  }
  return ws.activeTab?.kind === "outline" && ws.activeTab.scopeKey === scopeKey;
}

function openOutline(scope: OutlineScope, scopeKey: string, title: string) {
  if (bookOutlineDrag.consumeSuppressedClick() || catalogDrag.consumeSuppressedClick()) {
    return;
  }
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
      if (ws.currentBook && ch.volumeId) {
        ui.expandOutlineVolume(ws.currentBook.id, ch.volumeId);
      }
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

async function handleClearScopedOutline(scope: OutlineScope, label: string) {
  if (!ws.currentBook) return;
  const ok = await dialog.confirm({
    title: "清空大纲内容",
    message: `确定清空「${label}」的正文内容吗？此操作不会删除对应的分卷或章节。`,
    confirmText: "确认清空",
    danger: true,
  });
  if (!ok) return;
  await api.saveOutline(ws.currentBook.id, scope, "");
  if ("chapter" in scope) {
    ws.syncChapterOutlineFromTab(scope.chapter.chapterId, "");
  }
  ws.showToast("已清空大纲内容");
}

async function moveBookOutlineStep(item: BookOutlineMeta, delta: -1 | 1) {
  const ids = ws.orderedBookOutlines.map((o) => o.id);
  const idx = ids.indexOf(item.id);
  const target = idx + delta;
  if (idx === -1 || target < 0 || target >= ids.length) return;
  [ids[idx], ids[target]] = [ids[target], ids[idx]];
  await ws.reorderBookOutlines(ids);
}

async function moveVolumeStep(vol: VolumeMeta, delta: -1 | 1) {
  const list = [...ws.orderedVolumes];
  const idx = list.findIndex((v) => v.id === vol.id);
  const target = idx + delta;
  if (idx === -1 || target < 0 || target >= list.length) return;
  [list[idx], list[target]] = [list[target], list[idx]];
  const allChapters = (ws.currentBook?.chapters ?? []).map((c) => ({
    id: c.id,
    volumeId: c.volumeId,
    order: c.order,
  }));
  await ws.applyCatalogReorder(
    list.map((v, order) => ({ id: v.id, order })),
    allChapters,
  );
}

async function moveChapterStep(ch: ChapterMeta, delta: -1 | 1) {
  const siblings = [
    ...(ch.volumeId === null ? ws.rootChapters : ws.chaptersInVolume(ch.volumeId)),
  ];
  const idx = siblings.findIndex((c) => c.id === ch.id);
  const target = idx + delta;
  if (idx === -1 || target < 0 || target >= siblings.length) return;
  [siblings[idx], siblings[target]] = [siblings[target], siblings[idx]];
  await ws.applyCatalogReorder(
    ws.orderedVolumes.map((v, order) => ({ id: v.id, order })),
    siblings.map((c, order) => ({ id: c.id, volumeId: ch.volumeId, order })),
  );
}

async function handleSelectTargetVolume(targetVolumeId: string | null) {
  const ch = moveTargetChapter.value;
  moveTargetChapter.value = null;
  if (!ch || ch.volumeId === targetVolumeId) return;
  const targetSiblings = [
    ...(targetVolumeId === null ? ws.rootChapters : ws.chaptersInVolume(targetVolumeId)),
    ch,
  ];
  const updates = targetSiblings.map((c, order) => ({
    id: c.id,
    volumeId: targetVolumeId,
    order,
  }));
  const sourceSiblings = (
    ch.volumeId === null ? ws.rootChapters : ws.chaptersInVolume(ch.volumeId)
  ).filter((c) => c.id !== ch.id);
  sourceSiblings.forEach((c, order) => {
    updates.push({ id: c.id, volumeId: ch.volumeId, order });
  });
  await ws.applyCatalogReorder(
    ws.orderedVolumes.map((v, order) => ({ id: v.id, order })),
    updates,
  );
  if (ws.currentBook && targetVolumeId) {
    ui.expandOutlineVolume(ws.currentBook.id, targetVolumeId);
  }
}

function buildBookOutlineMenuItems(item: BookOutlineMeta, isMobileMenu: boolean): ContextMenuEntry[] {
  const idx = ws.orderedBookOutlines.findIndex((o) => o.id === item.id);
  const items: ContextMenuEntry[] = [];
  if (!isMobileMenu) {
    items.push({
      id: "bo-open",
      label: "打开总纲",
      icon: BookOpen,
      action: () =>
        openOutline(
          { book: { outlineId: item.id } },
          `book:${item.id}`,
          `总纲 · ${item.title}`,
        ),
    });
  }
  items.push({
    id: "bo-rename",
    label: "重命名总纲",
    icon: Pencil,
    action: () => startRenameOutline(item),
  });
  if (isMobileMenu && ws.orderedBookOutlines.length > 1) {
    items.push({ type: "divider" });
    items.push({
      id: "bo-up",
      label: "上移",
      icon: ArrowUp,
      disabled: idx <= 0,
      action: () => moveBookOutlineStep(item, -1),
    });
    items.push({
      id: "bo-down",
      label: "下移",
      icon: ArrowDown,
      disabled: idx === -1 || idx >= ws.orderedBookOutlines.length - 1,
      action: () => moveBookOutlineStep(item, 1),
    });
  }
  items.push({ type: "divider" });
  items.push({
    id: "bo-delete",
    label: "删除总纲",
    icon: Trash2,
    danger: true,
    action: () => handleDeleteOutline(item),
  });
  return items;
}

function buildVolumeOutlineMenuItems(vol: VolumeMeta, isMobileMenu: boolean): ContextMenuEntry[] {
  const idx = ws.orderedVolumes.findIndex((v) => v.id === vol.id);
  const items: ContextMenuEntry[] = [];
  if (!isMobileMenu) {
    items.push({
      id: "vo-open",
      label: "打开卷纲",
      icon: FolderOpen,
      action: () =>
        openOutline({ volume: { volumeId: vol.id } }, `vol:${vol.id}`, `卷纲 · ${vol.title}`),
    });
  }
  if (isMobileMenu && ws.orderedVolumes.length > 1) {
    items.push({
      id: "vo-up",
      label: "上移分卷",
      icon: ArrowUp,
      disabled: idx <= 0,
      action: () => moveVolumeStep(vol, -1),
    });
    items.push({
      id: "vo-down",
      label: "下移分卷",
      icon: ArrowDown,
      disabled: idx === -1 || idx >= ws.orderedVolumes.length - 1,
      action: () => moveVolumeStep(vol, 1),
    });
  }
  if (items.length > 0) {
    items.push({ type: "divider" });
  }
  items.push({
    id: "vo-clear",
    label: "清空卷纲内容",
    icon: Eraser,
    danger: true,
    action: () => handleClearScopedOutline({ volume: { volumeId: vol.id } }, `卷纲 · ${vol.title}`),
  });
  return items;
}

function buildChapterOutlineMenuItems(ch: ChapterMeta, isMobileMenu: boolean): ContextMenuEntry[] {
  const siblings = ch.volumeId === null ? ws.rootChapters : ws.chaptersInVolume(ch.volumeId);
  const idx = siblings.findIndex((c) => c.id === ch.id);
  const items: ContextMenuEntry[] = [];
  if (!isMobileMenu) {
    items.push({
      id: "co-open",
      label: "打开章纲",
      icon: FileText,
      action: () =>
        openOutline({ chapter: { chapterId: ch.id } }, `chap:${ch.id}`, `章纲 · ${ch.title}`),
    });
  }
  if (ws.orderedVolumes.length > 0 || ch.volumeId !== null) {
    items.push({
      id: "co-move-vol",
      label: "移至分卷",
      icon: FolderInput,
      action: () => {
        moveTargetChapter.value = ch;
      },
    });
  }
  if (isMobileMenu && siblings.length > 1) {
    if (items.length > 0) items.push({ type: "divider" });
    items.push({
      id: "co-up",
      label: "上移一章",
      icon: ArrowUp,
      disabled: idx <= 0,
      action: () => moveChapterStep(ch, -1),
    });
    items.push({
      id: "co-down",
      label: "下移一章",
      icon: ArrowDown,
      disabled: idx === -1 || idx >= siblings.length - 1,
      action: () => moveChapterStep(ch, 1),
    });
  }
  if (items.length > 0) {
    items.push({ type: "divider" });
  }
  items.push({
    id: "co-clear",
    label: "清空章纲内容",
    icon: Eraser,
    danger: true,
    action: () => handleClearScopedOutline({ chapter: { chapterId: ch.id } }, `章纲 · ${ch.title}`),
  });
  return items;
}

function handleBookOutlineContextMenu(event: MouseEvent, item: BookOutlineMeta) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, buildBookOutlineMenuItems(item, false));
}

function openBookOutlineMobileMenu(event: MouseEvent, item: BookOutlineMeta) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  ctxMenu.toggleNearElement(el, buildBookOutlineMenuItems(item, true), { align: "right" });
}

function handleVolumeOutlineContextMenu(event: MouseEvent, vol: VolumeMeta) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, buildVolumeOutlineMenuItems(vol, false));
}

function openVolumeOutlineMobileMenu(event: MouseEvent, vol: VolumeMeta) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  ctxMenu.toggleNearElement(el, buildVolumeOutlineMenuItems(vol, true), { align: "right" });
}

function handleChapterOutlineContextMenu(event: MouseEvent, ch: ChapterMeta) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, buildChapterOutlineMenuItems(ch, false));
}

function openChapterOutlineMobileMenu(event: MouseEvent, ch: ChapterMeta) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el) return;
  ctxMenu.toggleNearElement(el, buildChapterOutlineMenuItems(ch, true), { align: "right" });
}
</script>

<template>
  <div class="side-panel">
    <div class="panel-head" :class="{ mobile: ui.isMobileViewport }">
      <span class="panel-title">大纲</span>
      <button
        v-if="ui.isMobileViewport"
        class="mobile-head-btn primary"
        :title="createButtonTitle"
        @click="openCreateModal"
      >
        <Plus :size="14" />
        <span>新建</span>
      </button>
      <button v-else class="tiny-btn" :title="createButtonTitle" @click="openCreateModal">
        <Plus :size="15" />
      </button>
    </div>

    <!-- Wrapping 3-Group Tabs -->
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

    <div ref="treeRef" class="outline-tree">
      <!-- Book Outlines (Multi-Outline) -->
      <template v-if="activeGroup === 'book'">
        <div v-if="ws.orderedBookOutlines.length === 0" class="muted-empty">
          暂无总纲，点击右上角新建作品总纲。
        </div>
        <div
          v-for="item in ws.orderedBookOutlines"
          :key="item.id"
          :data-drag-item-id="item.id"
          role="button"
          tabindex="0"
          class="outline-row"
          :class="{
            active: isActiveOutline(`book:${item.id}`),
            dragging: bookOutlineDrag.isDragging(item.id),
            'drop-before': bookOutlineDrag.isDropState(item.id, 'before'),
            'drop-after': bookOutlineDrag.isDropState(item.id, 'after'),
          }"
          @pointerdown="bookOutlineDrag.startPointerTrack($event, item.id, item.title)"
          @click="
            renamingOutlineId !== item.id &&
              openOutline(
                { book: { outlineId: item.id } },
                `book:${item.id}`,
                `总纲 · ${item.title}`,
              )
          "
          @dblclick="renamingOutlineId !== item.id && startRenameOutline(item)"
          @contextmenu="handleBookOutlineContextMenu($event, item)"
        >
          <div v-if="renamingOutlineId === item.id" class="rename-box" @click.stop @pointerdown.stop>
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
            <BookOpen :size="14" class="row-icon" />
            <span class="row-text" :title="item.title">{{ item.title }}</span>
            <button
              v-if="ui.isMobileViewport"
              class="row-more-btn"
              title="总纲操作"
              @pointerdown.stop
              @click.stop="openBookOutlineMobileMenu($event, item)"
            >
              <MoreVertical :size="14" />
            </button>
          </template>
        </div>
      </template>

      <!-- Volume Outlines (linked to catalog volume order) -->
      <template v-else-if="activeGroup === 'volume'">
        <div v-if="ws.orderedVolumes.length === 0" class="muted-empty">
          暂无分卷，点击右上角新建分卷并编辑卷纲。
        </div>
        <div
          v-for="vol in ws.orderedVolumes"
          :key="vol.id"
          data-drop-kind="volume"
          :data-drop-id="vol.id"
          role="button"
          tabindex="0"
          class="outline-row"
          :class="{
            active: isActiveOutline(`vol:${vol.id}`),
            dragging: catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.id === vol.id,
            'drop-before': catalogDrag.isDropState('volume', vol.id, 'before'),
            'drop-after': catalogDrag.isDropState('volume', vol.id, 'after'),
          }"
          @pointerdown="catalogDrag.startPointerTrack($event, 'volume', vol.id, vol.title, null)"
          @click="
            openOutline({ volume: { volumeId: vol.id } }, `vol:${vol.id}`, `卷纲 · ${vol.title}`)
          "
          @contextmenu="handleVolumeOutlineContextMenu($event, vol)"
        >
          <FolderOpen :size="14" class="row-icon" />
          <span class="row-text" :title="vol.title">{{ vol.title }}</span>
          <button
            v-if="ui.isMobileViewport"
            class="row-more-btn"
            title="卷纲操作"
            @pointerdown.stop
            @click.stop="openVolumeOutlineMobileMenu($event, vol)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>
      </template>

      <!-- Chapter Outlines (linked to catalog chapter order & volume assignment, with collapsible volumes) -->
      <template v-else>
        <div v-if="chapterTotalCount === 0" class="muted-empty">
          暂无章节，点击右上角新建章节并编辑章纲。
        </div>

        <!-- Root drop target when dragging a chapter out of a volume -->
        <div
          v-if="catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.kind === 'chapter'"
          data-drop-kind="root-zone"
          data-drop-id="__root__"
          class="root-drop-zone"
          :class="{ 'drop-inside': catalogDrag.isDropState('root-zone', '__root__', 'inside') }"
        >
          拖至此处移出分卷（无卷直属）
        </div>

        <div
          v-for="ch in ws.rootChapters"
          :key="ch.id"
          data-drop-kind="chapter"
          :data-drop-id="ch.id"
          role="button"
          tabindex="0"
          class="outline-row"
          :class="{
            active: isActiveOutline(`chap:${ch.id}`),
            dragging: catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.id === ch.id,
            'drop-before': catalogDrag.isDropState('chapter', ch.id, 'before'),
            'drop-after': catalogDrag.isDropState('chapter', ch.id, 'after'),
          }"
          @pointerdown="catalogDrag.startPointerTrack($event, 'chapter', ch.id, ch.title, null)"
          @click="
            openOutline({ chapter: { chapterId: ch.id } }, `chap:${ch.id}`, `章纲 · ${ch.title}`)
          "
          @contextmenu="handleChapterOutlineContextMenu($event, ch)"
        >
          <FileText :size="14" class="row-icon" />
          <span class="row-text" :title="ch.title">{{ ch.title }}</span>
          <button
            v-if="ui.isMobileViewport"
            class="row-more-btn"
            title="章纲操作"
            @pointerdown.stop
            @click.stop="openChapterOutlineMobileMenu($event, ch)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>

        <template v-for="vol in ws.orderedVolumes" :key="`chgrp-${vol.id}`">
          <div
            v-if="
              ws.chaptersInVolume(vol.id).length > 0 ||
              (catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.kind === 'chapter')
            "
            data-drop-kind="volume"
            :data-drop-id="vol.id"
            role="button"
            tabindex="0"
            class="sub-vol-header"
            :class="{ 'drop-inside': catalogDrag.isDropState('volume', vol.id, 'inside') }"
            @click="toggleVolumeCollapse(vol.id)"
          >
            <ChevronRight v-if="isVolumeCollapsed(vol.id)" :size="14" class="vol-chevron" />
            <ChevronDown v-else :size="14" class="vol-chevron" />
            <span class="vol-title" :title="vol.title">{{ vol.title }}</span>
            <span class="vol-count">{{ ws.chaptersInVolume(vol.id).length }}</span>
          </div>

          <template v-if="!isVolumeCollapsed(vol.id)">
            <div
              v-for="ch in ws.chaptersInVolume(vol.id)"
              :key="ch.id"
              data-drop-kind="chapter"
              :data-drop-id="ch.id"
              role="button"
              tabindex="0"
              class="outline-row indented"
              :class="{
                active: isActiveOutline(`chap:${ch.id}`),
                dragging:
                  catalogDrag.dragSession.value?.active && catalogDrag.dragSession.value.id === ch.id,
                'drop-before': catalogDrag.isDropState('chapter', ch.id, 'before'),
                'drop-after': catalogDrag.isDropState('chapter', ch.id, 'after'),
              }"
              @pointerdown="
                catalogDrag.startPointerTrack($event, 'chapter', ch.id, ch.title, vol.id)
              "
              @click="
                openOutline(
                  { chapter: { chapterId: ch.id } },
                  `chap:${ch.id}`,
                  `章纲 · ${ch.title}`,
                )
              "
              @contextmenu="handleChapterOutlineContextMenu($event, ch)"
            >
              <FileText :size="14" class="row-icon" />
              <span class="row-text" :title="ch.title">{{ ch.title }}</span>
              <button
                v-if="ui.isMobileViewport"
                class="row-more-btn"
                title="章纲操作"
                @pointerdown.stop
                @click.stop="openChapterOutlineMobileMenu($event, ch)"
              >
                <MoreVertical :size="14" />
              </button>
            </div>
          </template>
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

    <MoveToVolumeModal
      v-if="moveTargetChapter"
      :chapter-title="moveTargetChapter.title"
      :current-volume-id="moveTargetChapter.volumeId"
      :volumes="ws.orderedVolumes"
      @close="moveTargetChapter = null"
      @select="handleSelectTargetVolume"
    />

    <!-- Floating Drag Ghost Pill -->
    <Teleport to="body">
      <div
        v-if="bookOutlineDrag.dragSession.value?.active"
        class="outline-drag-ghost"
        :style="{
          left: `${bookOutlineDrag.dragSession.value.x + 12}px`,
          top: `${bookOutlineDrag.dragSession.value.y + 10}px`,
        }"
      >
        <BookOpen :size="13" />
        <span>{{ bookOutlineDrag.dragSession.value.label }}</span>
      </div>
      <div
        v-else-if="catalogDrag.dragSession.value?.active"
        class="outline-drag-ghost"
        :style="{
          left: `${catalogDrag.dragSession.value.x + 12}px`,
          top: `${catalogDrag.dragSession.value.y + 10}px`,
        }"
      >
        <FolderOpen v-if="catalogDrag.dragSession.value.kind === 'volume'" :size="13" />
        <FileText v-else :size="13" />
        <span>{{ catalogDrag.dragSession.value.title }}</span>
      </div>
    </Teleport>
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
  padding: 8px 6px 18px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.muted-empty {
  padding: 20px 10px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
  line-height: 1.5;
}

.root-drop-zone {
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px dashed var(--border-strong);
  font-size: 11.5px;
  color: var(--text-muted);
  text-align: center;
  margin-bottom: 2px;
}

.root-drop-zone.drop-inside {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
}

.sub-vol-header {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 34px;
  padding: 6px 10px;
  margin-top: 4px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.sub-vol-header:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.sub-vol-header.drop-inside {
  background: var(--accent-soft);
  color: var(--accent);
  outline: 1px solid var(--accent);
}

.vol-chevron {
  flex-shrink: 0;
  color: var(--text-muted);
}

.vol-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.vol-count {
  font-size: 11px;
  font-weight: 500;
  color: var(--text-muted);
  flex-shrink: 0;
}

.outline-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 40px;
  padding: 9px 11px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
  transition: background var(--transition-fast), color var(--transition-fast), opacity 120ms ease;
}

.outline-row.indented {
  padding-left: 22px;
}

.outline-row:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.outline-row.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 500;
}

.outline-row.dragging {
  opacity: 0.42;
}

.outline-row.drop-before::before,
.outline-row.drop-after::after {
  content: "";
  position: absolute;
  left: 8px;
  right: 8px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
  pointer-events: none;
}

.outline-row.drop-before::before {
  top: -2px;
}

.outline-row.drop-after::after {
  bottom: -2px;
}

.row-icon {
  flex-shrink: 0;
  opacity: 0.72;
}

.row-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-more-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.row-more-btn:active,
.row-more-btn:hover {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.mini-icon-btn {
  width: 26px;
  height: 26px;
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

.rename-box {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 4px;
}

.rename-input {
  flex: 1;
  min-width: 0;
  height: 28px;
  padding: 0 7px;
  border-radius: 4px;
  border: 1px solid var(--accent);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13px;
}

.rename-input:focus {
  outline: none;
}

@media (max-width: 767px) {
  .outline-tree {
    padding: 8px 8px 20px;
    gap: 5px;
  }

  .sub-vol-header {
    min-height: 40px;
    padding: 8px 12px;
    font-size: 13px;
  }

  .outline-row {
    min-height: 48px;
    padding: 10px 8px 10px 14px;
    font-size: 14px;
  }

  .outline-row.indented {
    padding-left: 26px;
  }
}
</style>

<style>
.outline-drag-ghost {
  position: fixed;
  z-index: 400;
  pointer-events: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 240px;
  padding: 6px 11px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--accent);
  box-shadow: var(--shadow-popover);
  color: var(--text-primary);
  font-size: 12.5px;
  font-weight: 500;
}

.outline-drag-ghost span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
