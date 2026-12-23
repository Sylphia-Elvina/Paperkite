import { computed, getCurrentInstance, onBeforeUnmount, ref } from "vue";

export interface UseListSelectionOptions {
  /** Enable touch long-press to enter selection mode. Default: true. */
  longPressEnabled?: () => boolean;
  /** Delay in ms before touch long-press activates selection. Default: 380. */
  longPressDelayMs?: number;
  /** Pointer movement threshold in px that cancels long-press in favor of scroll. Default: 8. */
  moveCancelPx?: number;
}

export function useListSelection(options: UseListSelectionOptions = {}) {
  const active = ref(false);
  const selectedIds = ref<Set<string>>(new Set());
  const selectedCount = computed(() => selectedIds.value.size);

  const delayMs = options.longPressDelayMs ?? 380;
  const moveCancelPx = options.moveCancelPx ?? 8;

  let pressTimer: number | null = null;
  let pressPointerId: number | null = null;
  let pressStartX = 0;
  let pressStartY = 0;
  let suppressClickUntil = 0;

  function clearLongPressTimer() {
    if (pressTimer !== null) {
      window.clearTimeout(pressTimer);
      pressTimer = null;
    }
    pressPointerId = null;
  }

  function enter(initialId?: string) {
    active.value = true;
    const next = new Set(selectedIds.value);
    if (initialId) {
      next.add(initialId);
    }
    selectedIds.value = next;
  }

  function exit() {
    clearLongPressTimer();
    active.value = false;
    selectedIds.value = new Set();
  }

  function toggle(id: string) {
    const next = new Set(selectedIds.value);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    selectedIds.value = next;
  }

  function isSelected(id: string): boolean {
    return selectedIds.value.has(id);
  }

  function selectAll(ids: string[]) {
    selectedIds.value = new Set(ids);
  }

  function clear() {
    selectedIds.value = new Set();
  }

  function toggleAll(allIds: string[]) {
    if (allIds.length > 0 && allIds.every((id) => selectedIds.value.has(id))) {
      clear();
    } else {
      selectAll(allIds);
    }
  }

  function isAllSelected(allIds: string[]): boolean {
    return allIds.length > 0 && allIds.every((id) => selectedIds.value.has(id));
  }

  function isGroupFullySelected(groupIds: string[]): boolean {
    return groupIds.length > 0 && groupIds.every((id) => selectedIds.value.has(id));
  }

  function isGroupPartiallySelected(groupIds: string[]): boolean {
    if (groupIds.length === 0) return false;
    let count = 0;
    for (const id of groupIds) {
      if (selectedIds.value.has(id)) count += 1;
    }
    return count > 0 && count < groupIds.length;
  }

  function toggleGroup(groupIds: string[]) {
    if (groupIds.length === 0) return;
    const next = new Set(selectedIds.value);
    const allIn = groupIds.every((id) => next.has(id));
    for (const id of groupIds) {
      if (allIn) {
        next.delete(id);
      } else {
        next.add(id);
      }
    }
    selectedIds.value = next;
  }

  function pruneToValid(validIds: Iterable<string>) {
    if (!active.value && selectedIds.value.size === 0) return;
    const validSet = new Set(validIds);
    const next = new Set<string>();
    for (const id of selectedIds.value) {
      if (validSet.has(id)) next.add(id);
    }
    if (next.size !== selectedIds.value.size) {
      selectedIds.value = next;
    }
  }

  function onItemPointerDown(event: PointerEvent, id: string) {
    if (active.value) return;
    if (event.pointerType === "mouse") return;
    if (options.longPressEnabled && !options.longPressEnabled()) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, input, textarea, a")) return;

    clearLongPressTimer();
    pressPointerId = event.pointerId;
    pressStartX = event.clientX;
    pressStartY = event.clientY;
    pressTimer = window.setTimeout(() => {
      pressTimer = null;
      pressPointerId = null;
      suppressClickUntil = Date.now() + 450;
      if (typeof navigator !== "undefined" && typeof navigator.vibrate === "function") {
        try {
          navigator.vibrate(12);
        } catch {
          // Ignore unsupported vibrate errors
        }
      }
      enter(id);
    }, delayMs);
  }

  function onItemPointerMove(event: PointerEvent) {
    if (pressTimer === null || pressPointerId !== event.pointerId) return;
    const dx = Math.abs(event.clientX - pressStartX);
    const dy = Math.abs(event.clientY - pressStartY);
    if (dx > moveCancelPx || dy > moveCancelPx) {
      clearLongPressTimer();
    }
  }

  function onItemPointerEnd(event: PointerEvent) {
    if (pressPointerId === event.pointerId) {
      clearLongPressTimer();
    }
  }

  function shouldSuppressClick(): boolean {
    return Date.now() < suppressClickUntil;
  }

  if (getCurrentInstance()) {
    onBeforeUnmount(() => {
      clearLongPressTimer();
    });
  }

  return {
    active,
    selectedIds,
    selectedCount,
    enter,
    exit,
    toggle,
    isSelected,
    selectAll,
    clear,
    toggleAll,
    isAllSelected,
    isGroupFullySelected,
    isGroupPartiallySelected,
    toggleGroup,
    pruneToValid,
    onItemPointerDown,
    onItemPointerMove,
    onItemPointerEnd,
    shouldSuppressClick,
  };
}
