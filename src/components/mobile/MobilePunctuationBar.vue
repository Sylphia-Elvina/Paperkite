<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ArrowUpRight, Plus, RotateCcw, Settings2, SlidersHorizontal, X } from "@lucide/vue";
import { computeKeyboardOffsetPx, useAndroidImeState } from "@/composables/useAndroidImeState";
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
const showCustomize = ref(false);
const customInput = ref("");
const punctScrollRef = ref<HTMLElement | null>(null);

interface PunctTapSession {
  pointerId: number;
  sym: string;
  startX: number;
  startY: number;
  startScrollLeft: number;
  moved: boolean;
}

const PUNCT_DRAG_THRESHOLD_PX = 8;
const PUNCT_SCROLL_THRESHOLD_PX = 2;
let activePunctTap: PunctTapSession | null = null;

function onPunctPointerDown(event: PointerEvent, sym: string) {
  if (event.button !== 0) return;
  activePunctTap = {
    pointerId: event.pointerId,
    sym,
    startX: event.clientX,
    startY: event.clientY,
    startScrollLeft: punctScrollRef.value?.scrollLeft ?? 0,
    moved: false,
  };
}

function onPunctPointerMove(event: PointerEvent) {
  if (!activePunctTap || event.pointerId !== activePunctTap.pointerId) return;
  if (activePunctTap.moved) return;
  const dist = Math.hypot(
    event.clientX - activePunctTap.startX,
    event.clientY - activePunctTap.startY,
  );
  const scrollDelta = Math.abs(
    (punctScrollRef.value?.scrollLeft ?? activePunctTap.startScrollLeft) -
      activePunctTap.startScrollLeft,
  );
  if (dist >= PUNCT_DRAG_THRESHOLD_PX || scrollDelta >= PUNCT_SCROLL_THRESHOLD_PX) {
    activePunctTap.moved = true;
  }
}

function onPunctPointerUp(event: PointerEvent) {
  if (!activePunctTap || event.pointerId !== activePunctTap.pointerId) return;
  const session = activePunctTap;
  activePunctTap = null;
  const dist = Math.hypot(event.clientX - session.startX, event.clientY - session.startY);
  const scrollDelta = Math.abs(
    (punctScrollRef.value?.scrollLeft ?? session.startScrollLeft) - session.startScrollLeft,
  );
  if (
    session.moved ||
    dist >= PUNCT_DRAG_THRESHOLD_PX ||
    scrollDelta >= PUNCT_SCROLL_THRESHOLD_PX
  ) {
    return;
  }
  handleInsert(session.sym);
}

function cancelPunctTap() {
  activePunctTap = null;
}

interface ChipDragSession {
  index: number;
  label: string;
  pointerId: number;
  startX: number;
  startY: number;
  x: number;
  y: number;
  active: boolean;
}

const dragChip = ref<ChipDragSession | null>(null);
const chipDrop = ref<{ index: number; position: "before" | "after" } | null>(null);
let chipLongPressTimer: number | null = null;

function clearChipLongPress() {
  if (chipLongPressTimer !== null) {
    window.clearTimeout(chipLongPressTimer);
    chipLongPressTimer = null;
  }
}

function onChipTouchMove(event: TouchEvent) {
  if (dragChip.value?.active) {
    event.preventDefault();
  }
}

function updateChipDropTarget(clientX: number, clientY: number) {
  const session = dragChip.value;
  if (!session || !session.active) return;
  const el = document.elementFromPoint(clientX, clientY) as HTMLElement | null;
  const chipEl = el?.closest("[data-chip-index]") as HTMLElement | null;
  if (!chipEl) {
    chipDrop.value = null;
    return;
  }
  const targetIdx = Number(chipEl.dataset.chipIndex);
  if (!Number.isInteger(targetIdx) || targetIdx === session.index) {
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

function activateChipDrag() {
  if (!dragChip.value) return;
  dragChip.value.active = true;
  document.body.style.userSelect = "none";
  try {
    navigator.vibrate?.(10);
  } catch {
    // Ignore if unavailable
  }
  updateChipDropTarget(dragChip.value.x, dragChip.value.y);
}

function onChipPointerMove(event: PointerEvent) {
  const session = dragChip.value;
  if (!session || event.pointerId !== session.pointerId) return;
  session.x = event.clientX;
  session.y = event.clientY;

  if (!session.active) {
    const dist = Math.hypot(event.clientX - session.startX, event.clientY - session.startY);
    if (event.pointerType === "touch") {
      if (dist >= 8) {
        cleanupChipDrag();
      }
      return;
    }
    if (dist >= 5) {
      clearChipLongPress();
      activateChipDrag();
    }
    return;
  }

  updateChipDropTarget(event.clientX, event.clientY);
}

function onChipPointerUp(event: PointerEvent) {
  const session = dragChip.value;
  if (!session || event.pointerId !== session.pointerId) return;
  const wasActive = session.active;
  const target = chipDrop.value;
  cleanupChipDrag();

  if (wasActive && target) {
    const reordered = reorderChipList(
      ui.mobilePunctuations,
      session.index,
      target.index,
      target.position,
    );
    if (reordered) {
      ui.mobilePunctuations = reordered;
    }
  }
}

function cleanupChipDrag() {
  clearChipLongPress();
  dragChip.value = null;
  chipDrop.value = null;
  document.body.style.userSelect = "";
  window.removeEventListener("pointermove", onChipPointerMove);
  window.removeEventListener("pointerup", onChipPointerUp);
  window.removeEventListener("pointercancel", cleanupChipDrag);
  window.removeEventListener("touchmove", onChipTouchMove);
}

function startChipPointerTrack(event: PointerEvent, index: number, label: string) {
  if (event.button !== 0) return;
  if (ui.mobilePunctuations.length <= 1) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest(".pm-chip-del")) return;

  cleanupChipDrag();
  dragChip.value = {
    index,
    label,
    pointerId: event.pointerId,
    startX: event.clientX,
    startY: event.clientY,
    x: event.clientX,
    y: event.clientY,
    active: false,
  };

  const delay = event.pointerType === "touch" ? 260 : 180;
  chipLongPressTimer = window.setTimeout(() => {
    if (dragChip.value && !dragChip.value.active) {
      activateChipDrag();
    }
  }, delay);

  window.addEventListener("pointermove", onChipPointerMove);
  window.addEventListener("pointerup", onChipPointerUp);
  window.addEventListener("pointercancel", cleanupChipDrag);
  window.addEventListener("touchmove", onChipTouchMove, { passive: false });
}

watch(showCustomize, (open) => {
  if (!open) {
    cleanupChipDrag();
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
  cleanupChipDrag();
  cancelPunctTap();
  window.removeEventListener("resize", updateViewportInset);
  window.visualViewport?.removeEventListener("resize", updateViewportInset);
  window.visualViewport?.removeEventListener("scroll", updateViewportInset);
});

function handleInsert(snippet: string) {
  emit("insert", snippet, punctuationCursorOffset(snippet));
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
        class="entity-capsule"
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
        @scroll="cancelPunctTap"
      >
        <button
          v-for="(sym, idx) in ui.mobilePunctuations"
          :key="`${sym}-${idx}`"
          type="button"
          class="punct-btn"
          @pointerdown.prevent="onPunctPointerDown($event, sym)"
          @pointermove="onPunctPointerMove"
          @pointerup="onPunctPointerUp"
          @pointercancel="cancelPunctTap"
        >
          {{ sym }}
        </button>

        <button
          type="button"
          class="punct-btn punct-config-btn"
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
        @click="emit('open-bottom-sheet')"
      >
        <SlidersHorizontal :size="17" />
      </button>
    </div>

    <!-- Custom Punctuation Editor Dialog -->
    <Transition name="pk-modal">
      <div v-if="showCustomize" class="punct-modal-mask" v-backdrop-close="() => (showCustomize = false)">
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
      </div>
    </Transition>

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

.entity-capsule {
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
  border: 1px solid var(--border-strong);
  box-shadow: var(--shadow-popover);
  font-size: 12.5px;
  color: var(--text-primary);
  max-width: calc(100vw - 24px);
}

.entity-capsule:active {
  transform: scale(0.97);
}

.cap-icon {
  color: var(--accent);
  flex-shrink: 0;
}

.cap-name {
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cap-arrow {
  color: var(--accent);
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
