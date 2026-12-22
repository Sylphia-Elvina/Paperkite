<script setup lang="ts">
import { computed, ref } from "vue";
import { ArrowLeft, MoreHorizontal } from "@lucide/vue";
import BookSearchSidebar from "@/components/workspace/BookSearchSidebar.vue";
import EntityAppearancesView from "@/components/workspace/EntityAppearancesView.vue";
import EntityTabEditor from "@/components/workspace/EntityTabEditor.vue";
import NoteTabEditor from "@/components/workspace/NoteTabEditor.vue";
import OutlineTabEditor from "@/components/workspace/OutlineTabEditor.vue";
import type { EntityCursorPayload } from "@/editor/entityHighlight";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import MobileBookHubView from "@/views/mobile/MobileBookHubView.vue";
import MobileChapterEditorView from "@/views/mobile/MobileChapterEditorView.vue";

const emit = defineEmits<{
  (e: "open-snapshots"): void;
  (e: "open-transfer"): void;
  (e: "open-trash"): void;
  (e: "open-conflict", chapterId: string): void;
  (e: "trigger-sync"): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const hubRef = ref<InstanceType<typeof MobileBookHubView> | null>(null);
const entityEditorRef = ref<InstanceType<typeof EntityTabEditor> | null>(null);
const outlineEditorRef = ref<InstanceType<typeof OutlineTabEditor> | null>(null);
const noteEditorRef = ref<InstanceType<typeof NoteTabEditor> | null>(null);

const canShowDetailMoreMenu = computed(() => {
  const detail = ui.mobileBookDetail;
  if (!detail) return false;
  if (detail.kind === "outline") return true;
  if (detail.kind === "entity" || detail.kind === "note") {
    return detail.id !== "new";
  }
  return false;
});

function openDetailMoreMenu(event: MouseEvent) {
  const detail = ui.mobileBookDetail;
  if (!detail) return;
  if (detail.kind === "entity") {
    entityEditorRef.value?.openMoreMenu(event);
  } else if (detail.kind === "outline") {
    outlineEditorRef.value?.openMoreMenu(event);
  } else if (detail.kind === "note") {
    noteEditorRef.value?.openMoreMenu(event);
  }
}

const pageTransitionName = computed(() => {
  if (ui.mobileBookPageDirection === "forward") return "pk-page-forward";
  if (ui.mobileBookPageDirection === "back") return "pk-page-back";
  return "";
});

const detailTitle = computed(() => {
  const detail = ui.mobileBookDetail;
  if (!detail) return "";
  if (detail.kind === "entity") {
    if (detail.id === "new") return "新建设定";
    return ws.entityById.get(detail.id)?.name || "设定详情";
  }
  if (detail.kind === "entity-appearances") {
    return `出场章节 · ${detail.name}`;
  }
  if (detail.kind === "outline") return detail.title;
  if (detail.id === "new") return "新建笔记";
  return ws.bookNotes.find((n) => n.id === detail.id)?.title || "笔记详情";
});

function handleDetailSaved(kind: "entity" | "note", id: string) {
  ui.mobileBookDetail = { kind, id };
}

function handleDetailDeleted() {
  ui.backToMobileBookHub();
}

function handleOpenEntityAppearances(payload: { id: string; name: string }) {
  ui.openMobileDetailPage({ kind: "entity-appearances", id: payload.id, name: payload.name });
}

async function handleOpenChapterFromAppearances(chapterId: string) {
  const current = ui.mobileBookDetail;
  await ws.openMobileChapter(chapterId, current);
}

function handleBackPress(): boolean {
  if (ui.mobileBookPage === "chapter") {
    if (ui.mobileEntityPreview) {
      ui.closeMobileEntityPreview();
      return true;
    }
    if (ui.mobileBottomSheetOpen) {
      if (ui.mobileBottomSheetSubpage !== "root") {
        ui.mobileBottomSheetSubpage = "root";
        return true;
      }
      ui.closeMobileBottomSheet();
      return true;
    }
    if (ui.mobileLeftDetail) {
      ui.backFromMobileLeftDetail();
      return true;
    }
    if (ui.mobileLeftDrawerOpen) {
      ui.closeMobileLeftDrawer();
      return true;
    }
    void ws.exitMobileChapterToHub();
    return true;
  }

  if (ui.mobileBookPage === "detail") {
    ui.backFromMobileDetail();
    return true;
  }

  if (ui.mobileBookPage === "search") {
    ui.backToMobileBookHub();
    return true;
  }

  if (hubRef.value?.handleCloseInternalOverlay()) {
    return true;
  }

  void ws.goToLobby();
  return true;
}

defineExpose({
  handleBackPress,
});
</script>

<template>
  <div class="mobile-book-workspace">
    <Transition :name="pageTransitionName">
      <!-- Level 2: Standalone Book Info & Navigation Hub -->
      <MobileBookHubView
        v-if="ui.mobileBookPage === 'hub'"
        ref="hubRef"
        key="hub"
        @open-transfer="emit('open-transfer')"
        @open-trash="emit('open-trash')"
        @open-conflict="(chId) => emit('open-conflict', chId)"
        @trigger-sync="emit('trigger-sync')"
      />

      <!-- Level 3A: Full-Screen Chapter Writing Stage -->
      <MobileChapterEditorView
        v-else-if="ui.mobileBookPage === 'chapter'"
        key="chapter"
        @open-snapshots="emit('open-snapshots')"
        @open-transfer="emit('open-transfer')"
        @open-trash="emit('open-trash')"
        @open-conflict="(chId) => emit('open-conflict', chId)"
        @trigger-sync="emit('trigger-sync')"
        @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
      />

      <!-- Level 3B: Full-Screen Entity / Appearances / Outline / Note Editor -->
      <div v-else-if="ui.mobileBookPage === 'detail' && ui.mobileBookDetail" key="detail" class="mobile-subpage">
        <header class="subpage-topbar">
          <button class="sub-back-btn" title="返回" @click="ui.backFromMobileDetail()">
            <ArrowLeft :size="20" />
          </button>
          <span class="sub-title">{{ detailTitle }}</span>
          <button
            v-if="canShowDetailMoreMenu"
            type="button"
            class="sub-more-btn"
            title="更多操作"
            @click.stop="openDetailMoreMenu"
          >
            <MoreHorizontal :size="19" />
          </button>
        </header>
        <div class="subpage-body">
          <EntityTabEditor
            v-if="ui.mobileBookDetail.kind === 'entity'"
            ref="entityEditorRef"
            :entity-id="ui.mobileBookDetail.id"
            @saved="(id) => handleDetailSaved('entity', id)"
            @deleted="handleDetailDeleted"
            @open-appearances="handleOpenEntityAppearances"
          />
          <EntityAppearancesView
            v-else-if="ui.mobileBookDetail.kind === 'entity-appearances'"
            :entity-id="ui.mobileBookDetail.id"
            :entity-name="ui.mobileBookDetail.name"
            :show-header="false"
            @open-chapter="handleOpenChapterFromAppearances"
          />
          <OutlineTabEditor
            v-else-if="ui.mobileBookDetail.kind === 'outline'"
            ref="outlineEditorRef"
            :scope-key="ui.mobileBookDetail.scopeKey"
            :scope="ui.mobileBookDetail.scope"
            :title="ui.mobileBookDetail.title"
          />
          <NoteTabEditor
            v-else
            ref="noteEditorRef"
            :note-id="ui.mobileBookDetail.id"
            @saved="(id) => handleDetailSaved('note', id)"
            @deleted="handleDetailDeleted"
          />
        </div>
      </div>

      <!-- Level 3C: Full-Screen Book Search & Replace Page -->
      <div v-else key="search" class="mobile-subpage">
        <header class="subpage-topbar">
          <button class="sub-back-btn" title="返回" @click="ui.backToMobileBookHub()">
            <ArrowLeft :size="20" />
          </button>
          <span class="sub-title">书内查找</span>
        </header>
        <div class="subpage-body">
          <BookSearchSidebar />
        </div>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.mobile-book-workspace {
  position: relative;
  display: flex;
  flex-direction: column;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  background: var(--bg-canvas);
}

.mobile-subpage {
  display: flex;
  flex-direction: column;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
  background: var(--bg-canvas);
  overflow: hidden;
}

.subpage-topbar {
  height: 48px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 12px 0 6px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  user-select: none;
}

.sub-back-btn,
.sub-more-btn {
  width: 38px;
  height: 38px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary);
  flex-shrink: 0;
  transition: background 140ms ease, transform 120ms ease;
}

.sub-back-btn:active,
.sub-more-btn:active {
  background: var(--bg-hover);
  transform: scale(0.94);
}

.sub-title {
  flex: 1;
  min-width: 0;
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.subpage-body {
  flex: 1;
  width: 100%;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
</style>
