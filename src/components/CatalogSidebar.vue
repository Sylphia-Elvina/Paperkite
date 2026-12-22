<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import {
  AlertTriangle,
  ArrowUpDown,
  ChevronDown,
  ChevronRight,
  FilePlus,
  FileText,
  FolderOpen,
  FolderPlus,
  Hash,
  ListOrdered,
  MoreHorizontal,
  MoreVertical,
  Sparkles,
} from "@lucide/vue";
import CatalogContextMenu, {
  type CatalogContextMenuState,
} from "@/components/catalog/CatalogContextMenu.vue";
import CatalogNumberingPopover from "@/components/catalog/CatalogNumberingPopover.vue";
import CatalogRenumberModal from "@/components/catalog/CatalogRenumberModal.vue";
import MoveToVolumeModal from "@/components/catalog/MoveToVolumeModal.vue";
import CreateItemModal, {
  type CreateModalKind,
  type CreateModalPayload,
} from "@/components/workspace/CreateItemModal.vue";
import { useCatalogDrag } from "@/composables/useCatalogDrag";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { ChapterMeta, VolumeMeta } from "@/types/models";
import type { BookNumberingOverride, RenumberChangeItem } from "@/utils/numbering";

const props = withDefaults(
  defineProps<{
    embedded?: boolean;
  }>(),
  {
    embedded: false,
  },
);

const emit = defineEmits<{
  (e: "openConflict", chapterId: string): void;
  (e: "chapterSelected"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

const listRef = ref<HTMLElement | null>(null);
const renameInputRef = ref<HTMLInputElement | null>(null);

// Standalone modal creation state
const createModalState = ref<{ kind: CreateModalKind; defaultVolumeId?: string | null } | null>(null);

const renamingTarget = ref<{ kind: "volume" | "chapter"; id: string } | null>(null);
const renameValue = ref("");
let submittingRename = false;

// Popover, menu & dialog states
const contextMenu = ref<CatalogContextMenuState | null>(null);
const showNumberingPopover = ref(false);
const showReorganizeMenu = ref(false);
const renumberPreviewItems = ref<RenumberChangeItem[] | null>(null);
const applyingRenumber = ref(false);

const isBookOverrideActive = computed(() => ws.currentBookNumberingOverride.enabled);

const {
  dragSession,
  startPointerTrack,
  isDropState,
  consumeSuppressedClick,
  cleanupDrag,
} = useCatalogDrag({
  listRef,
  isDisabled: () => Boolean(renamingTarget.value) || Boolean(createModalState.value),
  onDragActivated: () => {
    closeContextMenu();
    showNumberingPopover.value = false;
    showReorganizeMenu.value = false;
  },
  getCurrentBook: () => ws.currentBook,
  getOrderedVolumes: () => ws.orderedVolumes,
  getRootChapters: () => ws.rootChapters,
  getChaptersInVolume: (vid) => ws.chaptersInVolume(vid),
  applyReorder: (volumes, chapters) => ws.applyCatalogReorder(volumes, chapters),
});

function volumeWordCount(volumeId: string): number {
  return ws.chaptersInVolume(volumeId).reduce((sum, ch) => {
    if (ch.id === ws.currentChapterId) return sum + ws.currentChapterWords;
    return sum + ch.wordCount;
  }, 0);
}

function chapterDisplayWords(ch: ChapterMeta): number {
  return ch.id === ws.currentChapterId ? ws.currentChapterWords : ch.wordCount;
}

function toggleNumberingPopover() {
  closeContextMenu();
  showReorganizeMenu.value = false;
  showNumberingPopover.value = !showNumberingPopover.value;
}

function toggleReorganizeMenu() {
  closeContextMenu();
  showNumberingPopover.value = false;
  showReorganizeMenu.value = !showReorganizeMenu.value;
}

function openMobileCatalogMenu(event: MouseEvent) {
  closeContextMenu();
  showNumberingPopover.value = false;
  showReorganizeMenu.value = false;
  const btn = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(
    btn,
    [
      {
        id: "cat-new-volume",
        label: "新建分卷",
        icon: FolderPlus,
        action: () => openCreateVolumeModal(),
      },
      { type: "divider" },
      {
        id: "cat-sort-ordinal",
        label: "按标题序号一键归位",
        icon: ListOrdered,
        action: () => handleSortByOrdinal(),
      },
      {
        id: "cat-renumber",
        label: "按当前顺序一键重编号",
        icon: Sparkles,
        action: () => handleOpenRenumberPreview(),
      },
      { type: "divider" },
      {
        id: "cat-numbering",
        label: isBookOverrideActive.value ? "本书自动编号（已独立设置）" : "本书自动编号设置",
        icon: Hash,
        action: () => toggleNumberingPopover(),
      },
    ],
    { align: "right", menuWidth: 214 },
  );
}

async function handleSortByOrdinal() {
  showReorganizeMenu.value = false;
  await ws.sortCatalogByOrdinal();
}

function handleOpenRenumberPreview() {
  showReorganizeMenu.value = false;
  const plan = ws.previewCatalogRenumber();
  if (plan.length === 0) {
    ws.showToast("当前卷章编号均已与顺序一致，无需重编号");
    return;
  }
  renumberPreviewItems.value = plan;
}

async function handleConfirmRenumber() {
  if (!renumberPreviewItems.value || applyingRenumber.value) return;
  applyingRenumber.value = true;
  try {
    await ws.applyCatalogRenumber(renumberPreviewItems.value);
    renumberPreviewItems.value = null;
  } finally {
    applyingRenumber.value = false;
  }
}

async function handleSaveNumberingOverride(next: BookNumberingOverride) {
  await ws.saveBookNumberingOverride(next);
  showNumberingPopover.value = false;
}

function openCreateVolumeModal() {
  closeContextMenu();
  showNumberingPopover.value = false;
  showReorganizeMenu.value = false;
  createModalState.value = { kind: "volume" };
}

function openCreateChapterModal(volumeId?: string | null) {
  closeContextMenu();
  showNumberingPopover.value = false;
  showReorganizeMenu.value = false;
  createModalState.value = { kind: "chapter", defaultVolumeId: volumeId };
}

async function handleCreateModalSubmit(payload: CreateModalPayload) {
  createModalState.value = null;
  if (payload.kind === "volume") {
    await ws.createVolume(payload.title);
  } else if (payload.kind === "chapter") {
    if (payload.volumeId) {
      const vol = ws.currentBook?.volumes.find((v) => v.id === payload.volumeId);
      if (vol?.collapsed) {
        void ws.toggleVolumeCollapse(vol.id);
      }
    }
    const ch = await ws.createChapter(payload.volumeId, payload.title);
    if (ui.isMobileViewport && !ui.mobileLeftDrawerOpen && ch) {
      ui.openMobileChapterPage();
    }
    emit("chapterSelected");
  }
}

async function startRename(kind: "volume" | "chapter", id: string, currentTitle: string) {
  closeContextMenu();
  renamingTarget.value = { kind, id };
  renameValue.value = currentTitle;
  submittingRename = false;
  await nextTick();
  const el = renameInputRef.value;
  if (el) {
    el.focus();
    el.select();
  }
}

function cancelRename() {
  renamingTarget.value = null;
}

async function confirmRename() {
  if (submittingRename || !renamingTarget.value) return;
  submittingRename = true;
  const title = renameValue.value.trim();
  const target = renamingTarget.value;
  renamingTarget.value = null;
  try {
    if (!title) return;
    if (target.kind === "volume") {
      await ws.renameVolume(target.id, title);
    } else {
      await ws.renameChapter(target.id, title);
    }
  } finally {
    submittingRename = false;
  }
}

async function handleSelectChapter(ch: ChapterMeta) {
  if (consumeSuppressedClick()) return;
  closeContextMenu();
  if (ui.isMobileViewport) {
    if (ui.mobileLeftDrawerOpen) {
      await ws.selectChapter(ch.id);
      emit("chapterSelected");
    } else {
      await ws.openMobileChapter(ch.id);
      emit("chapterSelected");
    }
    return;
  }
  await ws.openChapterTab(ch.id);
  emit("chapterSelected");
}

function handleToggleVolume(vol: VolumeMeta) {
  if (consumeSuppressedClick()) return;
  closeContextMenu();
  void ws.toggleVolumeCollapse(vol.id);
}

async function handleDeleteVolume(vol: VolumeMeta) {
  closeContextMenu();
  const chs = ws.chaptersInVolume(vol.id);
  if (chs.length === 0) {
    const ok = await dialog.confirm({
      title: "删除分卷",
      message: `确定删除空分卷「${vol.title}」吗？`,
      confirmText: "删除分卷",
      danger: true,
    });
    if (!ok) return;
    await ws.deleteVolume(vol.id, false);
    return;
  }
  const choice = await dialog.choose({
    title: "删除分卷",
    message: `分卷「${vol.title}」下共有 ${chs.length} 个章节，请选择处理方式：`,
    cancelId: "cancel",
    actions: [
      { id: "drop_all", label: "连同章节一起移入回收站", variant: "danger" },
      { id: "keep_chapters", label: "仅删除分卷（保留章节为无卷直属）", variant: "outline" },
      { id: "cancel", label: "取消", variant: "ghost" },
    ],
  });
  if (choice === "drop_all") {
    await ws.deleteVolume(vol.id, true);
  } else if (choice === "keep_chapters") {
    await ws.deleteVolume(vol.id, false);
  }
}

async function handleDeleteChapter(ch: ChapterMeta) {
  closeContextMenu();
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将章节「${ch.title}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteChapter(ch.id);
}

function handleRowContextMenu(event: MouseEvent, kind: "volume" | "chapter", id: string) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  openContextMenu(event, kind, id);
}

function openContextMenu(event: MouseEvent, kind: "volume" | "chapter", id: string) {
  event.preventDefault();
  event.stopPropagation();
  showNumberingPopover.value = false;
  showReorganizeMenu.value = false;
  const menuWidth = 168;
  const menuHeight = ui.isMobileViewport ? 220 : kind === "volume" ? 132 : 124;
  const x = Math.min(event.clientX, window.innerWidth - menuWidth - 8);
  const y = Math.min(event.clientY, window.innerHeight - menuHeight - 8);
  contextMenu.value = { kind, id, x: Math.max(8, x), y: Math.max(8, y) };
}

async function moveVolumeStep(vol: VolumeMeta, delta: -1 | 1) {
  closeContextMenu();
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
  closeContextMenu();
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

const moveTargetChapter = ref<ChapterMeta | null>(null);

function openMoveToVolumeModal(ch: ChapterMeta) {
  closeContextMenu();
  moveTargetChapter.value = ch;
}

async function handleSelectTargetVolume(targetVolumeId: string | null) {
  const ch = moveTargetChapter.value;
  moveTargetChapter.value = null;
  if (!ch) return;
  await moveChapterToVolume(ch, targetVolumeId);
}

async function moveChapterToVolume(ch: ChapterMeta, targetVolumeId: string | null) {
  closeContextMenu();
  if (ch.volumeId === targetVolumeId) return;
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
}

function closeContextMenu() {
  contextMenu.value = null;
}

const contextVolume = computed<VolumeMeta | null>(() => {
  if (contextMenu.value?.kind !== "volume" || !ws.currentBook) return null;
  return ws.currentBook.volumes.find((v) => v.id === contextMenu.value?.id) ?? null;
});

const contextChapter = computed<ChapterMeta | null>(() => {
  if (contextMenu.value?.kind !== "chapter" || !ws.currentBook) return null;
  return ws.currentBook.chapters.find((c) => c.id === contextMenu.value?.id) ?? null;
});

function onGlobalClick() {
  closeContextMenu();
  showNumberingPopover.value = false;
  showReorganizeMenu.value = false;
}

onMounted(() => {
  window.addEventListener("click", onGlobalClick);
});

onBeforeUnmount(() => {
  window.removeEventListener("click", onGlobalClick);
  cleanupDrag();
});
</script>

<template>
  <div class="catalog-root" :class="{ 'is-embedded': props.embedded }">
    <!-- Top 40px Header: transforms in-place into Root Drop Zone while dragging a volume chapter -->
    <div
      v-if="
        dragSession?.active &&
        dragSession.kind === 'chapter' &&
        dragSession.sourceVolumeId !== null
      "
      class="sidebar-head head-root-drop"
      :class="{ 'drop-inside': isDropState('root-zone', '__root__', 'inside') }"
      data-drop-kind="root-zone"
      data-drop-id="__root__"
    >
      <span>拖至此处移出分卷（无卷直属）</span>
    </div>

    <div v-else class="sidebar-head">
      <span class="sidebar-title" :title="props.embedded ? '章节目录' : ws.currentBook?.title">
        {{ props.embedded ? "章节目录" : (ws.currentBook?.title ?? "作品目录") }}
      </span>
      <div class="head-actions">
        <template v-if="ui.isMobileViewport">
          <button class="mobile-new-btn" title="新建章节" @click="openCreateChapterModal()">
            <FilePlus :size="14" />
            <span>新建章节</span>
          </button>
          <button
            class="tiny-btn mobile-more-btn"
            :class="{ active: showNumberingPopover || isBookOverrideActive }"
            title="目录更多操作"
            @click.stop="openMobileCatalogMenu($event)"
          >
            <MoreHorizontal :size="16" />
          </button>
        </template>
        <template v-else>
          <button class="tiny-btn" title="新建章节" @click="openCreateChapterModal()">
            <FilePlus :size="14" />
          </button>
          <button class="tiny-btn" title="新建分卷" @click="openCreateVolumeModal()">
            <FolderPlus :size="14" />
          </button>
          <button
            class="tiny-btn"
            :class="{ active: showReorganizeMenu }"
            title="目录一键重排与重编号"
            @click.stop="toggleReorganizeMenu"
          >
            <ArrowUpDown :size="14" />
          </button>
          <button
            class="tiny-btn"
            :class="{ active: showNumberingPopover || isBookOverrideActive }"
            title="本书自动编号设置（默认跟随全局）"
            @click.stop="toggleNumberingPopover"
          >
            <Hash :size="14" />
          </button>
        </template>
      </div>
    </div>

    <!-- One-Click Reorganize Popover Menu -->
    <div v-if="showReorganizeMenu" class="reorg-popover" @click.stop>
      <button class="reorg-item" @click="handleSortByOrdinal">
        <ListOrdered :size="14" class="reorg-icon" />
        <div class="reorg-text">
          <strong>按标题序号一键归位</strong>
          <span>按章/卷号排回正序，中间无序号章保持原位</span>
        </div>
      </button>
      <button class="reorg-item" @click="handleOpenRenumberPreview">
        <Sparkles :size="14" class="reorg-icon" />
        <div class="reorg-text">
          <strong>按当前顺序一键重编号</strong>
          <span>重刷旧序号前缀并保留副标题（跳过楔子/番外）</span>
        </div>
      </button>
    </div>

    <!-- Per-book Auto-Numbering Override Popover -->
    <CatalogNumberingPopover
      v-if="showNumberingPopover"
      :override="ws.currentBookNumberingOverride"
      :global-config="ui.numbering"
      @save="handleSaveNumberingOverride"
      @close="showNumberingPopover = false"
    />

    <div ref="listRef" class="catalog-list">
      <!-- Root (unassigned) chapters -->
      <div v-for="ch in ws.rootChapters" :key="ch.id" class="chapter-wrap">
        <div
          class="catalog-item"
          :class="{
            active: ws.activeTab?.kind === 'chapter' && ws.activeTab.id === ch.id,
            dragging:
              dragSession?.active && dragSession.kind === 'chapter' && dragSession.id === ch.id,
            'drop-before': isDropState('chapter', ch.id, 'before'),
            'drop-after': isDropState('chapter', ch.id, 'after'),
          }"
          data-drop-kind="chapter"
          :data-drop-id="ch.id"
          @pointerdown="startPointerTrack($event, 'chapter', ch.id, ch.title, null)"
          @click="handleSelectChapter(ch)"
          @contextmenu="handleRowContextMenu($event, 'chapter', ch.id)"
        >
          <FileText :size="14" class="item-icon" />
          <input
            v-if="renamingTarget?.kind === 'chapter' && renamingTarget.id === ch.id"
            ref="renameInputRef"
            v-model="renameValue"
            class="inline-input"
            @click.stop
            @pointerdown.stop
            @keyup.enter="confirmRename"
            @keyup.esc="cancelRename"
            @blur="confirmRename"
          />
          <span v-else class="item-title" :title="ch.title">{{ ch.title }}</span>
          <button
            v-if="ch.hasConflict"
            class="conflict-chip"
            title="存在同步冲突，点击打开左右对比合并"
            @click.stop="emit('openConflict', ch.id)"
          >
            <AlertTriangle :size="11" />
            <span>冲突</span>
          </button>
          <span class="item-words">{{ chapterDisplayWords(ch) }}字</span>
          <button
            v-if="ui.isMobileViewport"
            class="row-more-btn"
            title="章节操作"
            @click.stop="openContextMenu($event, 'chapter', ch.id)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>
      </div>

      <!-- Volumes and their chapters -->
      <div v-for="vol in ws.orderedVolumes" :key="vol.id" class="volume-group">
        <div
          class="volume-row"
          :class="{
            dragging:
              dragSession?.active && dragSession.kind === 'volume' && dragSession.id === vol.id,
            'drop-before': isDropState('volume', vol.id, 'before'),
            'drop-after': isDropState('volume', vol.id, 'after'),
            'drop-inside': isDropState('volume', vol.id, 'inside'),
          }"
          data-drop-kind="volume"
          :data-drop-id="vol.id"
          @pointerdown="startPointerTrack($event, 'volume', vol.id, vol.title, null)"
          @click="handleToggleVolume(vol)"
          @contextmenu="handleRowContextMenu($event, 'volume', vol.id)"
        >
          <ChevronRight v-if="vol.collapsed" :size="13" class="item-icon" />
          <ChevronDown v-else :size="13" class="item-icon" />
          <FolderOpen :size="14" class="item-icon" />
          <input
            v-if="renamingTarget?.kind === 'volume' && renamingTarget.id === vol.id"
            ref="renameInputRef"
            v-model="renameValue"
            class="inline-input"
            @click.stop
            @pointerdown.stop
            @keyup.enter="confirmRename"
            @keyup.esc="cancelRename"
            @blur="confirmRename"
          />
          <span v-else class="item-title" :title="vol.title">{{ vol.title }}</span>
          <span class="item-words">{{ volumeWordCount(vol.id) }}字</span>
          <button
            v-if="ui.isMobileViewport"
            class="row-more-btn"
            title="分卷操作"
            @click.stop="openContextMenu($event, 'volume', vol.id)"
          >
            <MoreVertical :size="14" />
          </button>
        </div>

        <template v-if="!vol.collapsed">
          <div v-for="ch in ws.chaptersInVolume(vol.id)" :key="ch.id" class="chapter-wrap">
            <div
              class="catalog-item indented"
              :class="{
                active: ws.activeTab?.kind === 'chapter' && ws.activeTab.id === ch.id,
                dragging:
                  dragSession?.active && dragSession.kind === 'chapter' && dragSession.id === ch.id,
                'drop-before': isDropState('chapter', ch.id, 'before'),
                'drop-after': isDropState('chapter', ch.id, 'after'),
              }"
              data-drop-kind="chapter"
              :data-drop-id="ch.id"
              @pointerdown="startPointerTrack($event, 'chapter', ch.id, ch.title, vol.id)"
              @click="handleSelectChapter(ch)"
              @contextmenu="handleRowContextMenu($event, 'chapter', ch.id)"
            >
              <FileText :size="13" class="item-icon" />
              <input
                v-if="renamingTarget?.kind === 'chapter' && renamingTarget.id === ch.id"
                ref="renameInputRef"
                v-model="renameValue"
                class="inline-input"
                @click.stop
                @pointerdown.stop
                @keyup.enter="confirmRename"
                @keyup.esc="cancelRename"
                @blur="confirmRename"
              />
              <span v-else class="item-title" :title="ch.title">{{ ch.title }}</span>
              <button
                v-if="ch.hasConflict"
                class="conflict-chip"
                title="存在同步冲突，点击打开左右对比合并"
                @click.stop="emit('openConflict', ch.id)"
              >
                <AlertTriangle :size="11" />
                <span>冲突</span>
              </button>
              <span class="item-words">{{ chapterDisplayWords(ch) }}字</span>
              <button
                v-if="ui.isMobileViewport"
                class="row-more-btn"
                title="章节操作"
                @click.stop="openContextMenu($event, 'chapter', ch.id)"
              >
                <MoreVertical :size="14" />
              </button>
            </div>
          </div>
        </template>
      </div>
    </div>

    <!-- Context Menu -->
    <CatalogContextMenu
      v-if="contextMenu"
      :menu="contextMenu"
      :volume="contextVolume"
      :chapter="contextChapter"
      :ordered-volumes="ws.orderedVolumes"
      :is-mobile="ui.isMobileViewport"
      @create-in-volume="(vid) => openCreateChapterModal(vid)"
      @rename="startRename"
      @move-volume="moveVolumeStep"
      @move-chapter="moveChapterStep"
      @open-move-to-volume="openMoveToVolumeModal"
      @delete-volume="handleDeleteVolume"
      @delete-chapter="handleDeleteChapter"
    />

    <MoveToVolumeModal
      v-if="moveTargetChapter"
      :chapter-title="moveTargetChapter.title"
      :current-volume-id="moveTargetChapter.volumeId"
      :volumes="ws.orderedVolumes"
      @close="moveTargetChapter = null"
      @select="handleSelectTargetVolume"
    />

    <!-- Standalone Create Volume / Chapter Modal -->
    <CreateItemModal
      v-if="createModalState"
      :kind="createModalState.kind"
      :default-volume-id="createModalState.defaultVolumeId"
      @close="createModalState = null"
      @submit="handleCreateModalSubmit"
    />

    <!-- Floating Drag Ghost Pill -->
    <Teleport to="body">
      <div
        v-if="dragSession?.active"
        class="drag-ghost"
        :style="{ left: `${dragSession.x + 12}px`, top: `${dragSession.y + 10}px` }"
      >
        <FolderOpen v-if="dragSession.kind === 'volume'" :size="13" />
        <FileText v-else :size="13" />
        <span>{{ dragSession.title }}</span>
      </div>
    </Teleport>

    <!-- Renumber Preview Confirmation Modal -->
    <CatalogRenumberModal
      v-if="renumberPreviewItems"
      :items="renumberPreviewItems"
      :applying="applyingRenumber"
      @confirm="handleConfirmRenumber"
      @close="renumberPreviewItems = null"
    />
  </div>
</template>

<style scoped>
.catalog-root {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  min-width: 0;
}

.catalog-root.is-embedded {
  height: auto;
  min-height: auto;
}

.catalog-root.is-embedded .sidebar-head {
  padding: 0 14px;
  height: 44px;
  background: var(--bg-canvas);
}

.catalog-root.is-embedded .catalog-list {
  flex: none;
  overflow: visible;
  padding: 8px 10px 18px;
}

.catalog-root.is-embedded .volume-row,
.catalog-root.is-embedded .catalog-item {
  height: 40px;
  font-size: 14px;
  padding: 0 10px;
  border-radius: var(--radius-md);
}

.catalog-root.is-embedded .catalog-item.indented {
  padding-left: 26px;
}

.catalog-root.is-embedded .catalog-item:active,
.catalog-root.is-embedded .volume-row:active {
  background: var(--bg-hover);
  transform: scale(0.99);
}

.sidebar-head {
  height: 40px;
  padding: 0 10px 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.sidebar-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.head-actions {
  display: flex;
  gap: 2px;
  flex-shrink: 0;
}

.tiny-btn {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.tiny-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tiny-btn.active {
  background: var(--accent-soft);
  color: var(--accent);
}

.mobile-new-btn {
  height: 28px;
  padding: 0 9px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--accent);
  background: var(--accent-soft);
}

.mobile-more-btn {
  width: 28px;
  height: 28px;
}

/* Inline Create / Rename */
.inline-create {
  padding: 6px 10px;
}

.inline-create.indented {
  padding-left: 24px;
}

.inline-input {
  width: 100%;
  height: 24px;
  padding: 0 7px;
  border-radius: 4px;
  border: 1px solid var(--accent);
  background: var(--bg-canvas);
  font-size: 12.5px;
  color: var(--text-primary);
  line-height: 22px;
}

.head-root-drop {
  justify-content: center;
  border: 1.5px dashed var(--border-strong);
  border-radius: var(--radius-sm);
  margin: 4px 6px;
  height: 32px;
  padding: 0 8px;
  font-size: 11.5px;
  color: var(--text-secondary);
  background: var(--bg-canvas);
  transition: border-color var(--transition-fast), background var(--transition-fast),
    color var(--transition-fast);
}

.head-root-drop.drop-inside {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.reorg-popover {
  position: absolute;
  top: 42px;
  left: 8px;
  right: 8px;
  z-index: 40;
  padding: 6px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.reorg-item {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 9px;
  border-radius: var(--radius-sm);
  text-align: left;
  transition: background var(--transition-fast);
}

.reorg-item:hover {
  background: var(--bg-hover);
}

.reorg-icon {
  color: var(--accent);
  margin-top: 2px;
  flex-shrink: 0;
}

.reorg-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.reorg-text strong {
  font-size: 12.5px;
  color: var(--text-primary);
}

.reorg-text span {
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.4;
}

.catalog-list {
  flex: 1;
  overflow-y: auto;
  padding: 8px 6px 16px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.volume-group {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-top: 4px;
}

/* Strictly fixed height: hover ONLY darkens background, zero layout shift */
.volume-row,
.catalog-item {
  position: relative;
  height: 32px;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
  -webkit-touch-callout: none;
  transition: background-color 120ms ease;
}

.volume-row {
  color: var(--text-primary);
  font-weight: 500;
}

.volume-row:hover,
.catalog-item:hover {
  background-color: var(--bg-hover);
}

.catalog-item.indented {
  padding-left: 22px;
}

.catalog-item.active {
  background-color: var(--bg-active);
  color: var(--accent);
  font-weight: 500;
}

.volume-row.dragging,
.catalog-item.dragging {
  opacity: 0.42;
}

/* Clean drag insertion cues (using pseudo-elements so row height NEVER shifts) */
.volume-row.drop-before::before,
.catalog-item.drop-before::before,
.volume-row.drop-after::after,
.catalog-item.drop-after::after {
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

.volume-row.drop-before::before,
.catalog-item.drop-before::before {
  top: -1px;
}

.volume-row.drop-after::after,
.catalog-item.drop-after::after {
  bottom: -1px;
}

.volume-row.drop-inside {
  background-color: var(--accent-soft);
  box-shadow: inset 0 0 0 1.5px var(--accent);
}

.item-icon {
  flex-shrink: 0;
  opacity: 0.75;
}

.item-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.item-words {
  font-size: 11px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.conflict-chip {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  height: 18px;
  padding: 0 5px;
  border-radius: 999px;
  background: rgba(220, 38, 38, 0.14);
  color: var(--status-danger);
  font-size: 10.5px;
  font-weight: 600;
  flex-shrink: 0;
}

.conflict-chip:hover {
  background: var(--status-danger);
  color: #ffffff;
}

.row-more-btn {
  width: 26px;
  height: 26px;
  border-radius: 5px;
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
</style>

<style>
.drag-ghost {
  position: fixed;
  z-index: 220;
  pointer-events: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 200px;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--accent);
  color: var(--text-primary);
  font-size: 12.5px;
  font-weight: 500;
  box-shadow: var(--shadow-popover);
  opacity: 0.94;
}

.drag-ghost span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
