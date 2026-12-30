<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  LayoutGrid,
  Moon,
  Palette,
  Pencil,
  SlidersHorizontal,
  Sparkles,
  Sun,
} from "@lucide/vue";
import AppDialogPortal from "@/components/common/AppDialogPortal.vue";
import AssistAppearanceSection from "@/components/workspace/AssistAppearanceSection.vue";
import PrivacyModePanel from "@/components/workspace/PrivacyModePanel.vue";
import QuickToolsConfigModal from "@/components/workspace/QuickToolsConfigModal.vue";
import { useAssistPanelModel } from "@/composables/useAssistPanelModel";
import { useSheetDragGesture } from "@/composables/useSheetDragGesture";
import { useUiStore, type BookRightTab } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { popDialog, pushDialog, restoreFocusSafely } from "@/utils/dialogStack";

const props = withDefaults(
  defineProps<{
    docKind?: "chapter" | "outline" | "note";
    docWordCount?: number;
    docContent?: string;
    canOpenSnapshots?: boolean;
    canFormatDoc?: boolean;
    canCopyDoc?: boolean;
  }>(),
  {
    docKind: "chapter",
    docWordCount: 0,
    docContent: "",
    canOpenSnapshots: true,
    canFormatDoc: true,
    canCopyDoc: true,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
  (e: "open-snapshots"): void;
  (e: "format-doc"): void;
  (e: "copy-doc"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const tabs: Array<{ id: BookRightTab; label: string; icon: typeof LayoutGrid }> = [
  { id: "general", label: "常用", icon: LayoutGrid },
  { id: "appearances", label: "出场", icon: Sparkles },
  { id: "appearance", label: "外观", icon: Palette },
];

const showToolsConfig = ref(false);

function openSnapshots() {
  emit("close");
  emit("open-snapshots");
}

function handleFormatDoc() {
  emit("format-doc");
  emit("close");
}

function previewEntity(entityId: string, name: string) {
  ui.openMobileEntityPreview({ entityId, term: name });
}

let skipFocusRestore = false;

function editEntity(entityId: string) {
  skipFocusRestore = true;
  ui.openMobileLeftDetail({ kind: "entity", id: entityId });
}

const {
  isChapterDoc,
  docWordLabel,
  docWordCount,
  mentionedEntities,
  todayMinutes,
  toolMetas,
  visibleTools,
} = useAssistPanelModel({
  docKind: () => props.docKind,
  docWordCount: () => props.docWordCount,
  docContent: () => props.docContent,
  canOpenSnapshots: () => props.canOpenSnapshots,
  canFormatDoc: () => props.canFormatDoc,
  canCopyDoc: () => props.canCopyDoc,
  fallbackCopyWhenNoChapter: true,
  onCopyDoc: () => emit("copy-doc"),
  onOpenSnapshots: () => openSnapshots(),
  onFormatDoc: () => handleFormatDoc(),
  onOpenPrivacy: () => {
    ui.mobileBottomSheetSubpage = "privacy";
  },
  onAfterCopy: () => emit("close"),
  extraTools: () => ({
    theme: {
      id: "theme",
      label: "昼夜切换",
      displayLabel: ui.isDark ? "切回白天" : "夜间模式",
      icon: Moon,
      displayIcon: ui.isDark ? Sun : Moon,
      onClick: () => ui.toggleTheme(),
    },
  }),
});

const isPrivacySubpage = computed(
  () => isChapterDoc.value && ui.mobileBottomSheetSubpage === "privacy",
);

// Directional tab transition state
const activeTabIndex = computed(() =>
  Math.max(
    0,
    tabs.findIndex((t) => t.id === ui.bookRightTab),
  ),
);
const tabTransitionName = ref<"pk-sheet-tab-left" | "pk-sheet-tab-right">("pk-sheet-tab-left");

function selectTab(nextTab: BookRightTab) {
  if (nextTab === ui.bookRightTab) return;
  const prevIdx = activeTabIndex.value;
  const nextIdx = tabs.findIndex((t) => t.id === nextTab);
  tabTransitionName.value = nextIdx >= prevIdx ? "pk-sheet-tab-left" : "pk-sheet-tab-right";
  ui.bookRightTab = nextTab;
}

watch(
  () => ui.bookRightTab,
  (nextTab, prevTab) => {
    if (!prevTab || nextTab === prevTab) return;
    const prevIdx = tabs.findIndex((t) => t.id === prevTab);
    const nextIdx = tabs.findIndex((t) => t.id === nextTab);
    if (prevIdx >= 0 && nextIdx >= 0) {
      tabTransitionName.value = nextIdx >= prevIdx ? "pk-sheet-tab-left" : "pk-sheet-tab-right";
    }
  },
);

// Unified resizable height + drag-below-minimum-to-dismiss gesture
const maskRef = ref<HTMLElement | null>(null);
let dialogId: number | null = null;
let previousFocus: HTMLElement | null = null;

const {
  isDragging: isDraggingSheet,
  panelStyle: sheetPanelStyle,
  reset: resetSheetDrag,
  onTouchStart: onResizeTouchStart,
  onTouchMove: onResizeTouchMove,
  onTouchEnd: onResizeTouchEnd,
  onTouchCancel: onResizeTouchCancel,
} = useSheetDragGesture({
  initialHeightVh: ui.mobileBottomSheetHeightVh,
  onHeightCommit: (snappedVh) => {
    ui.mobileBottomSheetHeightVh = snappedVh;
  },
  onClose: () => {
    if (isLeavingSheet()) return;
    emit("close");
  },
});

function isLeavingSheet(): boolean {
  return Boolean(maskRef.value?.classList.contains("pk-sheet-up-leave-active"));
}

function handleCloseOrBack() {
  if (isLeavingSheet()) return;
  if (isPrivacySubpage.value) {
    ui.mobileBottomSheetSubpage = "root";
    return;
  }
  emit("close");
}

onMounted(() => {
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  dialogId = pushDialog({
    getContainer: () => maskRef.value,
    canClose: () => true,
    onClose: handleCloseOrBack,
    isLeaving: isLeavingSheet,
  });
});

onBeforeUnmount(() => {
  resetSheetDrag();
  const container = maskRef.value;
  const activeInside =
    container && document.activeElement instanceof HTMLElement
      ? container.contains(document.activeElement)
      : false;
  if (dialogId !== null) {
    popDialog(dialogId);
    dialogId = null;
  }
  if (activeInside && !skipFocusRestore) {
    restoreFocusSafely(previousFocus, { skipEditable: ui.isMobileViewport });
  }
  previousFocus = null;
});
</script>

<template>
  <div
    ref="maskRef"
    role="dialog"
    aria-modal="true"
    aria-label="工具抽屉"
    tabindex="-1"
    class="pk-sheet-mask"
    :class="{ 'preview-clear': isPrivacySubpage }"
    v-backdrop-close="handleCloseOrBack"
  >
    <div
      class="pk-sheet-panel"
      :class="{ dragging: isDraggingSheet, 'preview-elevated': isPrivacySubpage }"
      :style="sheetPanelStyle"
    >
      <!-- Persistent drag handle strip for height resizing & pull-down dismiss -->
      <div
        class="pk-sheet-handle-bar"
        @touchstart="onResizeTouchStart"
        @touchmove="onResizeTouchMove"
        @touchend="onResizeTouchEnd"
        @touchcancel="onResizeTouchCancel"
      >
        <div class="pk-sheet-handle" />
      </div>

      <div class="sheet-view-stage">
        <Transition
          :name="isPrivacySubpage ? 'pk-subslide' : 'pk-subslide-back'"
          mode="out-in"
        >
          <!-- Subpage: Privacy Mode Settings (transparent backdrop for live preview) -->
          <div v-if="isPrivacySubpage" key="privacy" class="sheet-view-pane">
            <PrivacyModePanel @back="ui.mobileBottomSheetSubpage = 'root'" />
          </div>

          <!-- Root: 3-tab drawer with sliding indicator & directional tab transitions -->
          <div v-else key="root" class="sheet-view-pane">
            <div
              class="pk-sheet-head"
              @touchstart="onResizeTouchStart"
              @touchmove="onResizeTouchMove"
              @touchend="onResizeTouchEnd"
              @touchcancel="onResizeTouchCancel"
            >
              <div class="sheet-tabs" role="tablist">
                <div
                  class="sheet-tab-indicator"
                  aria-hidden="true"
                  :style="{ transform: `translate3d(${activeTabIndex * 100}%, 0, 0)` }"
                />
                <button
                  v-for="t in tabs"
                  :key="t.id"
                  class="sheet-tab"
                  :class="{ active: ui.bookRightTab === t.id }"
                  role="tab"
                  :aria-selected="ui.bookRightTab === t.id"
                  @click="selectTab(t.id)"
                >
                  <component :is="t.icon" :size="15" />
                  <span>{{ t.label }}</span>
                  <span
                    v-if="t.id === 'appearances' && mentionedEntities.length > 0"
                    class="tab-cnt"
                  >
                    {{ mentionedEntities.length }}
                  </span>
                </button>
              </div>
            </div>

            <div class="sheet-body-stage">
              <Transition :name="tabTransitionName">
                <!-- Tab 1: General (Stats + Tools) -->
                <div v-if="ui.bookRightTab === 'general'" key="general" class="pk-sheet-body">
                  <div class="stats-2x2">
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{
                          ws.todayNetWords >= 0
                            ? ws.todayNetWords.toLocaleString()
                            : ws.todayNetWords
                        }}
                        <span>字</span>
                      </div>
                      <div class="ms-lbl">今日字数</div>
                    </div>
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{ docWordCount.toLocaleString() }}
                        <span>字</span>
                      </div>
                      <div class="ms-lbl">{{ docWordLabel }}</div>
                    </div>
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{ todayMinutes }}
                        <span>分钟</span>
                      </div>
                      <div class="ms-lbl">今日时长</div>
                    </div>
                    <div class="mini-stat">
                      <div class="ms-val">
                        {{ ws.todaySpeed }}
                        <span>字/分</span>
                      </div>
                      <div class="ms-lbl">今日速度</div>
                    </div>
                  </div>

                  <div class="tools-head">
                    <span>常用功能</span>
                    <button class="reset-link" @click="showToolsConfig = true">
                      <SlidersHorizontal :size="12" />
                      <span>自定义</span>
                    </button>
                  </div>

                  <div v-if="visibleTools.length === 0" class="muted-note">
                    已隐藏全部常用功能，点击右上角「自定义」重新开启。
                  </div>
                  <div v-else class="tools-grid">
                    <button
                      v-for="tool in visibleTools"
                      :key="tool.id"
                      class="tool-tile"
                      :class="{ active: tool.active }"
                      :disabled="tool.disabled"
                      @click="tool.onClick()"
                    >
                      <component :is="tool.displayIcon ?? tool.icon" :size="18" />
                      <span>{{ tool.displayLabel ?? tool.label }}</span>
                    </button>
                  </div>
                </div>

                <!-- Tab 2: Current Document Appearances -->
                <div
                  v-else-if="ui.bookRightTab === 'appearances'"
                  key="appearances"
                  class="pk-sheet-body"
                >
                  <div v-if="docKind === 'chapter' && !ws.currentChapter" class="muted-note">
                    当前未打开章节正文。
                  </div>
                  <div
                    v-else-if="mentionedEntities.length === 0"
                    class="muted-note"
                  >
                    当前文档中暂未命中已开启高亮的设定词。可在左抽屉「设定」中添加角色与别名。
                  </div>
                  <div v-else class="mention-list">
                    <div
                      v-for="item in mentionedEntities"
                      :key="item.card.id"
                      class="mention-row"
                      @click="previewEntity(item.card.id, item.card.name)"
                    >
                      <div class="m-info">
                        <div class="m-top">
                          <span class="m-name">{{ item.card.name }}</span>
                          <span class="m-cnt">{{ item.count }} 次</span>
                        </div>
                        <div v-if="item.card.summaryFields[0]" class="m-sub">
                          {{ item.card.summaryFields[0].label }}：{{
                            item.card.summaryFields[0].value
                          }}
                        </div>
                      </div>
                      <button
                        class="m-edit-btn"
                        title="在左抽屉中编辑设定"
                        @click.stop="editEntity(item.card.id)"
                      >
                        <Pencil :size="15" />
                      </button>
                    </div>
                  </div>
                </div>

                <!-- Tab 3: Appearance & Typography -->
                <div v-else key="appearance" class="pk-sheet-body">
                  <AssistAppearanceSection :doc-kind="docKind" />
                </div>
              </Transition>
            </div>
          </div>
        </Transition>
      </div>
    </div>

    <AppDialogPortal>
      <QuickToolsConfigModal
        v-if="showToolsConfig"
        :tools="toolMetas"
        @close="showToolsConfig = false"
      />
    </AppDialogPortal>
  </div>
</template>

<style scoped src="../../styles/mobileSheetShared.css"></style>
<style scoped>
.pk-sheet-mask.preview-clear {
  background: rgba(15, 23, 42, 0);
}

.pk-sheet-panel {
  min-height: 34vh;
  max-height: 80vh;
}

.pk-sheet-panel.preview-elevated {
  border-top-color: var(--border-strong);
  box-shadow: 0 -12px 34px rgba(15, 23, 42, 0.2);
}

.pk-sheet-handle-bar {
  padding: 10px 0 6px;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  touch-action: none;
  cursor: ns-resize;
}

.sheet-view-stage {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.sheet-view-pane {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.pk-sheet-head {
  padding: 4px 14px 10px;
  align-items: center;
}

.sheet-tabs {
  position: relative;
  width: 100%;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  padding: 3px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
}

.sheet-tab-indicator {
  position: absolute;
  top: 3px;
  bottom: 3px;
  left: 3px;
  width: calc((100% - 6px) / 3);
  border-radius: 7px;
  background: var(--bg-elevated);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
  transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
  pointer-events: none;
  will-change: transform;
}

.sheet-tab {
  position: relative;
  z-index: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 8px 6px;
  border-radius: 7px;
  font-size: 13px;
  color: var(--text-secondary);
  transition: color 180ms ease;
}

.sheet-tab.active {
  color: var(--accent);
  font-weight: 600;
}

.tab-cnt {
  font-size: 11px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
}

.sheet-body-stage {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.pk-sheet-body {
  height: 100%;
  overflow-y: auto;
  padding: 14px 16px 20px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.stats-2x2 {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.mini-stat {
  padding: 11px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  text-align: center;
}

.ms-val {
  font-size: 17px;
  font-weight: 700;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.ms-val span {
  font-size: 11px;
  font-weight: 400;
  color: var(--text-secondary);
  margin-left: 2px;
}

.ms-lbl {
  margin-top: 3px;
  font-size: 11.5px;
  color: var(--text-muted);
}

.tools-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.tools-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.tool-tile {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 12px 6px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
  font-size: 12px;
}

.tool-tile:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.tool-tile.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}

.tool-tile:disabled {
  opacity: 0.4;
}

.muted-note {
  font-size: 13px;
  color: var(--text-muted);
  line-height: 1.6;
  padding: 10px 4px;
  text-align: center;
}

.mention-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.mention-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  cursor: pointer;
}

.m-info {
  flex: 1;
  min-width: 0;
}

.m-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.m-name {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.m-cnt {
  font-size: 12px;
  color: var(--accent);
}

.m-sub {
  margin-top: 3px;
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.m-edit-btn {
  width: 34px;
  height: 34px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.reset-link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--accent);
}

@media (prefers-reduced-motion: reduce) {
  .sheet-tab-indicator {
    transition-duration: 1ms !important;
  }
}
</style>
