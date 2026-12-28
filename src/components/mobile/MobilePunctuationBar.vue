<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ArrowUpRight, Plus, RotateCcw, Settings2, SlidersHorizontal, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { computeKeyboardOffsetPx, useAndroidImeState } from "@/composables/useAndroidImeState";
import { usePointerDragStateMachine } from "@/composables/usePointerDragStateMachine";
import { punctuationCursorOffset, useUiStore } from "@/stores/ui";
import type { EntityCard } from "@/types/models";
import { reorderChipList } from "@/utils/chipReorder";
import { resolveEntityIcon } from "@/utils/entityIcons";

const props = defineProps<{
  cursorEntityCard: EntityCard | null;
  cursorTerm?: string;
}>();

const emit = defineEmits<{
  (e: "insert", snippet: string, cursorOffsetFromEnd: number): void;
  (e: "open-bottom-sheet"): void;
  (e: "open-entity-preview", entityId: string, term: string): void;
}>();

const ui = useUiStore();
const nativeImeOpen = useAndroidImeState();

const keyboardOffset = ref(0);
const isKeyboardOpen = computed(() => nativeImeOpen.value || keyboardOffset.value > 0);
const showCustomize = computed({
  get: () => ui.mobilePunctuationCustomizeOpen,
  set: (val: boolean) => {
    ui.mobilePunctuationCustomizeOpen = val;
  },
});
const customInput = ref("");
const punctScrollRef = ref<HTMLElement | null>(null);

const punctTapGesture = usePointerDragStateMachine<{ sym: string }>({
  mouseMoveActivatePx: Number.POSITIVE_INFINITY,
  handleMoveActivatePx: Number.POSITIVE_INFINITY,
  touchCancelMovePx: 12,
  mouseLongPressMs: 0,
  touchLongPressMs: 0,
  scrollCancelPx: 8,
  scrollContainer: () => punctScrollRef.value,
  enableEscapeCancel: false,
  enableVibrate: false,
  suppressClickMode: "none",
  applyBodyDraggingStyle: false,
  onTap: (session) => {
    handleInsert(session.meta.sym);
  },
});

function onPunctPointerDown(event: PointerEvent, sym: string) {
  punctTapGesture.start(event, { sym });
}

interface ChipDragMeta {
  index: number;
  label: string;
}

const chipDrop = ref<{ index: number; position: "before" | "after" } | null>(null);

function updateChipDropTarget(clientX: number, clientY: number) {
  const session = chipDragGesture.session.value;
  if (!session || !session.active) return;
  const el = document.elementFromPoint(clientX, clientY) as HTMLElement | null;
  const chipEl = el?.closest("[data-chip-index]") as HTMLElement | null;
  if (!chipEl) {
    chipDrop.value = null;
    return;
  }
  const targetIdx = Number(chipEl.dataset.chipIndex);
  if (!Number.isInteger(targetIdx) || targetIdx === session.meta.index) {
    chipDrop.value = null;
    return;
  }
  const rect = chipEl.getBoundingClientRect();
  const relX = (clientX - rect.left) / Math.max(1, rect.width);
  chipDrop.value = {
    index: targetIdx,
    position: relX < 0.5 ? "before" : "after",
  };
}

const chipDragGesture = usePointerDragStateMachine<ChipDragMeta>({
  ignoreTargetSelector: ".pm-chip-del",
  mouseMoveActivatePx: 5,
  touchCancelMovePx: 8,
  mouseLongPressMs: 180,
  touchLongPressMs: 260,
  enableEscapeCancel: true,
  enableVibrate: true,
  vibrateMs: 10,
  suppressClickMode: "none",
  applyBodyDraggingStyle: { userSelect: "none" },
  isDisabled: () => ui.mobilePunctuations.length <= 1,
  onActivate: (session) => {
    updateChipDropTarget(session.x, session.y);
  },
  onMove: (session) => {
    updateChipDropTarget(session.x, session.y);
  },
  onEnd: (session, { wasActive }) => {
    const target = chipDrop.value;
    chipDrop.value = null;
    if (wasActive && target) {
      const reordered = reorderChipList(
        ui.mobilePunctuations,
        session.meta.index,
        target.index,
        target.position,
      );
      if (reordered) {
        ui.mobilePunctuations = reordered;
      }
    }
  },
  onCancel: () => {
    chipDrop.value = null;
  },
});

const dragChip = computed(() => {
  const s = chipDragGesture.session.value;
  if (!s) return null;
  return {
    index: s.meta.index,
    label: s.meta.label,
    x: s.x,
    y: s.y,
    active: s.active,
  };
});

function startChipPointerTrack(event: PointerEvent, index: number, label: string) {
  chipDragGesture.start(event, { index, label });
}

watch(showCustomize, (open) => {
  if (!open) {
    chipDragGesture.cancel();
  }
});

function updateViewportInset() {
  keyboardOffset.value = computeKeyboardOffsetPx({
    nativeImeOpen: nativeImeOpen.value,
    innerHeight: window.innerHeight,
    visualViewport: window.visualViewport,
  });
}

watch(nativeImeOpen, () => {
  updateViewportInset();
});

onMounted(() => {
  updateViewportInset();
  window.addEventListener("resize", updateViewportInset);
  window.visualViewport?.addEventListener("resize", updateViewportInset);
  window.visualViewport?.addEventListener("scroll", updateViewportInset);
});

onBeforeUnmount(() => {
  chipDragGesture.cancel();
  punctTapGesture.cancel();
  window.removeEventListener("resize", updateViewportInset);
  window.visualViewport?.removeEventListener("resize", updateViewportInset);
  window.visualViewport?.removeEventListener("scroll", updateViewportInset);
});

function handleInsert(snippet: string) {
  emit("insert", snippet, punctuationCursorOffset(snippet));
}

function openBottomSheet() {
  emit("open-bottom-sheet");
}

function handleOpenCapsule() {
  if (!props.cursorEntityCard) return;
  emit(
    "open-entity-preview",
    props.cursorEntityCard.id,
    props.cursorTerm || props.cursorEntityCard.name,
  );
}

function addCustomPunctuation() {
  const val = customInput.value.trim();
  if (!val || val.length > 6) return;
  if (!ui.mobilePunctuations.includes(val)) {
    ui.mobilePunctuations = [...ui.mobilePunctuations, val];
  }
  customInput.value = "";
}

function removePunctuation(idx: number) {
  if (ui.mobilePunctuations.length <= 1) return;
  const next = [...ui.mobilePunctuations];
  next.splice(idx, 1);
  ui.mobilePunctuations = next;
}
</script>

<template>
  <div
    class="punct-bar-wrap"
    :style="keyboardOffset > 0 ? { marginBottom: `${keyboardOffset}px` } : undefined"
  >
    <!-- Non-intrusive floating entity capsule above punctuation bar -->
    <Transition name="pk-pop-up">
      <button
        v-if="cursorEntityCard && !ui.pureMode && !ui.isPrivacyActive"
        class="entity-capsule pk-entity-tone"
        :class="`tone-${cursorEntityCard.colorToken || 'character'}`"
        type="button"
        @pointerdown.prevent
        @click="handleOpenCapsule"
      >
        <component :is="resolveEntityIcon(cursorEntityCard.icon)" :size="13" class="cap-icon" />
        <span class="cap-name">{{ cursorEntityCard.name }}</span>
        <ArrowUpRight :size="13" class="cap-arrow" />
      </button>
    </Transition>

    <div class="punct-bar" :class="{ 'keyboard-open': isKeyboardOpen }">
      <div
        ref="punctScrollRef"
        class="punct-scroll"
        role="toolbar"
        aria-label="快捷标点栏"
        @scroll="punctTapGesture.cancel()"
      >
        <button
          v-for="(sym, idx) in ui.mobilePunctuations"
          :key="`${sym}-${idx}`"
          type="button"
          class="punct-btn"
          tabindex="-1"
          @mousedown.prevent
          @pointerdown.prevent="onPunctPointerDown($event, sym)"
        >
          {{ sym }}
        </button>

        <button
          type="button"
          class="punct-btn punct-config-btn"
          tabindex="-1"
          title="自定义常用标点"
          @click="showCustomize = true"
        >
          <Settings2 :size="15" />
        </button>
      </div>

      <div class="bar-divider" />

      <!-- Fixed Right Button: Open Bottom Half-Screen Drawer -->
      <button
        type="button"
        class="drawer-trigger-btn"
        title="打开工具、出场设定与外观抽屉"
        @click="openBottomSheet"
      >
        <SlidersHorizontal :size="17" />
      </button>
    </div>

    <!-- Custom Punctuation Editor Dialog -->
    <Teleport to="body">
      <Transition name="pk-modal">
        <AppModalShell
          v-if="showCustomize"
          class="punct-modal-mask"
          aria-label="自定义快捷标点"
          @close="showCustomize = false"
        >
          <div class="punct-modal-card">
            <div class="pm-head">
              <h4>自定义快捷标点</h4>
              <button class="pm-close" title="关闭" @click="showCustomize = false">
                <X :size="16" />
              </button>
            </div>

            <div class="pm-body">
              <div class="pm-hint">
                长按拖动可调整顺序；输入成对符号时，插入后光标会自动停留在中间。
              </div>

              <div class="pm-chips">
                <span
                  v-for="(sym, idx) in ui.mobilePunctuations"
                  :key="`${sym}-${idx}`"
                  class="pm-chip"
                  :class="{
                    dragging: dragChip?.active && dragChip.index === idx,
                    'drop-before': chipDrop?.index === idx && chipDrop.position === 'before',
                    'drop-after': chipDrop?.index === idx && chipDrop.position === 'after',
                  }"
                  :data-chip-index="idx"
                  @pointerdown="startChipPointerTrack($event, idx, sym)"
                  @contextmenu.prevent
                >
                  <span>{{ sym }}</span>
                  <button
                    class="pm-chip-del"
                    :disabled="ui.mobilePunctuations.length <= 1"
                    title="移除"
                    @pointerdown.stop
                    @click.stop="removePunctuation(idx)"
                  >
                    <X :size="12" />
                  </button>
                </span>
              </div>

              <div class="pm-add-row">
                <input
                  v-model="customInput"
                  type="text"
                  maxlength="6"
                  placeholder="输入要添加的标点符号"
                  @keyup.enter="addCustomPunctuation"
                />
                <button
                  class="pm-add-btn"
                  :disabled="!customInput.trim()"
                  @click="addCustomPunctuation"
                >
                  <Plus :size="14" />
                  <span>添加</span>
                </button>
              </div>
            </div>

            <div class="pm-foot">
              <button class="pm-reset-btn" @click="ui.resetMobilePunctuations()">
                <RotateCcw :size="13" />
                <span>恢复默认</span>
              </button>
              <button class="pm-done-btn" @click="showCustomize = false">完成</button>
            </div>
          </div>
        </AppModalShell>
      </Transition>
    </Teleport>

    <Teleport to="body">
      <div
        v-if="dragChip?.active"
        class="punct-drag-ghost"
        :style="{ left: `${dragChip.x + 10}px`, top: `${dragChip.y - 18}px` }"
      >
        {{ dragChip.label }}
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.punct-bar-wrap {
  position: relative;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  flex-shrink: 0;
  z-index: 25;
  background: var(--bg-chrome);
}

.entity-capsule.pk-entity-tone {
  position: absolute;
  left: 12px;
  bottom: calc(100% + 8px);
  z-index: 28;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 12px;
  border-radius: 999px;
  background: var(--bg-elevated);
  border: 1px solid var(--pk-tone-line);
  box-shadow: var(--shadow-popover);
  font-size: 12.5px;
  color: var(--text-primary);
  max-width: calc(100vw - 24px);
}

.entity-capsule:active {
  transform: scale(0.97);
}

.cap-icon {
  color: var(--pk-tone-fg);
  flex-shrink: 0;
}

.cap-name {
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cap-arrow {
  color: var(--pk-tone-fg);
  flex-shrink: 0;
}

.punct-bar {
  display: flex;
  align-items: center;
  height: calc(44px + env(safe-area-inset-bottom));
  padding-bottom: env(safe-area-inset-bottom);
  background: var(--bg-chrome);
  border-top: 1px solid var(--border-subtle);
  user-select: none;
}

.punct-bar.keyboard-open {
  height: 44px;
  padding-bottom: 0;
}

.punct-scroll {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 0 6px;
  overflow-x: auto;
  scrollbar-width: none;
  -webkit-overflow-scrolling: touch;
  touch-action: pan-x;
}

.punct-scroll::-webkit-scrollbar {
  display: none;
}

.punct-btn {
  min-width: 38px;
  height: 34px;
  padding: 0 9px;
  border-radius: 7px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 15px;
  color: var(--text-primary);
  background: transparent;
}

.punct-btn:active {
  background: var(--bg-hover);
}

.punct-config-btn {
  color: var(--text-muted);
}

.bar-divider {
  width: 1px;
  height: 22px;
  background: var(--border-subtle);
  flex-shrink: 0;
}

.drawer-trigger-btn {
  width: 48px;
  height: 40px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary);
}

.drawer-trigger-btn:active {
  background: var(--bg-hover);
  color: var(--accent);
}

/* Customize modal */
.punct-modal-mask {
  position: fixed;
  inset: 0;
  z-index: 105;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 18px;
  background: rgba(15, 23, 42, 0.42);
}

.punct-modal-card {
  width: min(380px, 100%);
  border-radius: var(--radius-lg);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.pm-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 14px;
  border-bottom: 1px solid var(--border-subtle);
}

.pm-head h4 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
}

.pm-close {
  width: 30px;
  height: 30px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.pm-body {
  padding: 14px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.pm-hint {
  font-size: 12px;
  color: var(--text-secondary);
  line-height: 1.5;
}

.pm-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.pm-chip {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 8px 5px 11px;
  border-radius: 999px;
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  font-size: 14px;
  color: var(--text-primary);
  cursor: grab;
  user-select: none;
  -webkit-touch-callout: none;
  transition: opacity var(--transition-fast), border-color var(--transition-fast);
}

.pm-chip.dragging {
  opacity: 0.35;
  border-color: var(--accent);
}

.pm-chip.drop-before::before,
.pm-chip.drop-after::after {
  content: "";
  position: absolute;
  top: 4px;
  bottom: 4px;
  width: 2px;
  border-radius: 2px;
  background: var(--accent);
  pointer-events: none;
}

.pm-chip.drop-before::before {
  left: -5px;
}

.pm-chip.drop-after::after {
  right: -5px;
}

.pm-chip-del {
  width: 18px;
  height: 18px;
  border-radius: 50%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.pm-chip-del:disabled {
  opacity: 0.3;
}

.pm-add-row {
  display: flex;
  gap: 8px;
}

.pm-add-row input {
  flex: 1;
  min-width: 0;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 13.5px;
}

.pm-add-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0 12px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 13px;
  font-weight: 500;
}

.pm-add-btn:disabled {
  opacity: 0.45;
}

.pm-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 14px;
  border-top: 1px solid var(--border-subtle);
}

.pm-reset-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12.5px;
  color: var(--text-secondary);
  padding: 6px 8px;
}

.pm-done-btn {
  padding: 7px 18px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 13px;
  font-weight: 500;
}
</style>

<style>
.punct-drag-ghost {
  position: fixed;
  z-index: 240;
  pointer-events: none;
  padding: 5px 12px;
  border-radius: 999px;
  background: var(--bg-elevated);
  border: 1px solid var(--accent);
  color: var(--text-primary);
  font-size: 14px;
  font-weight: 600;
  box-shadow: var(--shadow-popover);
  opacity: 0.94;
}
</style>
