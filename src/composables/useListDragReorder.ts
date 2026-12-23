import { onBeforeUnmount, ref, type Ref } from "vue";

export interface ListDragSession<T extends string = string> {
  id: T;
  label: string;
  pointerId: number;
  startX: number;
  startY: number;
  x: number;
  y: number;
  active: boolean;
  fromHandle: boolean;
}

export interface ListDropIndicator<T extends string = string> {
  targetId: T;
  position: "before" | "after";
}

export interface UseListDragReorderOptions<T extends string = string> {
  listRef: Ref<HTMLElement | null>;
  getOrderedIds: () => T[];
  onReorder: (nextIds: T[]) => void | Promise<void>;
  isDisabled?: () => boolean;
  /** When true, touch row body drag is ignored (only handle or desktop mouse drags). */
  disableTouchBodyDrag?: () => boolean;
}

/**
 * Pure helper to compute the reordered ID list after dropping `draggedId`
 * before or after `targetId`. Returns null if the resulting order is unchanged.
 */
export function computeReorderedList<T extends string>(
  orderedIds: readonly T[],
  draggedId: T,
  targetId: T,
  position: "before" | "after",
): T[] | null {
  if (draggedId === targetId) return null;
  const fromIdx = orderedIds.indexOf(draggedId);
  if (fromIdx === -1) return null;

  const next = [...orderedIds];
  const [moved] = next.splice(fromIdx, 1);
  let toIdx = next.indexOf(targetId);
  if (toIdx === -1) return null;
  if (position === "after") toIdx += 1;
  next.splice(toIdx, 0, moved);

  const unchanged = next.every((item, idx) => item === orderedIds[idx]);
  return unchanged ? null : next;
}

/**
 * Reusable pointer-based drag-to-reorder composable for flat vertical lists.
 * Supports mouse drag, touch drag via grip handle (immediate, non-scrolling),
 * touch long-press on row body, edge auto-scrolling, and Escape cancellation.
 */
export function useListDragReorder<T extends string = string>(
  options: UseListDragReorderOptions<T>,
) {
  const dragSession = ref<ListDragSession<T> | null>(null) as Ref<ListDragSession<T> | null>;
  const dropIndicator = ref<ListDropIndicator<T> | null>(null) as Ref<ListDropIndicator<T> | null>;

  let longPressTimer: number | null = null;
  let autoScrollRaf: number | null = null;
  let suppressNextClick = false;

  function consumeSuppressedClick(): boolean {
    if (!suppressNextClick) return false;
    suppressNextClick = false;
    return true;
  }

  function startPointerTrack(
    event: PointerEvent,
    id: T,
    label: string,
    trackOptions?: { fromHandle?: boolean },
  ) {
    if (event.button !== 0) return;
    if (options.isDisabled?.()) return;
    if (options.getOrderedIds().length <= 1) return;

    const fromHandle = Boolean(trackOptions?.fromHandle);
    const isTouch = event.pointerType === "touch";
    if (!fromHandle) {
      if (isTouch && options.disableTouchBodyDrag?.()) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, button, select, textarea, a, label")) return;
    } else {
      // Prevent default text selection / scroll when grabbing the dedicated handle
      event.preventDefault();
    }

    cleanupDragTimers();
    dragSession.value = {
      id,
      label,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      x: event.clientX,
      y: event.clientY,
      active: false,
      fromHandle,
    };

    if (fromHandle) {
      activateDrag();
    } else {
      longPressTimer = window.setTimeout(
        () => {
          if (dragSession.value && !dragSession.value.active) {
            activateDrag();
          }
        },
        isTouch ? 340 : 160,
      );
    }

    window.addEventListener("pointermove", onWindowPointerMove);
    window.addEventListener("pointerup", onWindowPointerUp);
    window.addEventListener("pointercancel", cancelDrag);
    window.addEventListener("touchmove", onWindowTouchMove, { passive: false });
    window.addEventListener("keydown", onDragKeydown);
  }

  function onWindowTouchMove(event: TouchEvent) {
    if (dragSession.value?.active) {
      event.preventDefault();
    }
  }

  function activateDrag() {
    if (!dragSession.value) return;
    dragSession.value.active = true;
    suppressNextClick = true;
    document.body.style.userSelect = "none";
    document.body.style.cursor = "grabbing";
    try {
      navigator.vibrate?.(12);
    } catch {
      // Ignore if vibration API is unavailable
    }
    updateDropTarget(dragSession.value.x, dragSession.value.y);
    startAutoScrollLoop();
  }

  function onWindowPointerMove(event: PointerEvent) {
    const session = dragSession.value;
    if (!session || event.pointerId !== session.pointerId) return;
    session.x = event.clientX;
    session.y = event.clientY;

    if (!session.active) {
      const dist = Math.hypot(event.clientX - session.startX, event.clientY - session.startY);
      if (event.pointerType === "touch" && !session.fromHandle) {
        if (dist >= 8) {
          cancelDrag();
        }
        return;
      }
      const threshold = session.fromHandle ? 3 : 5;
      if (dist >= threshold) {
        if (longPressTimer !== null) {
          window.clearTimeout(longPressTimer);
          longPressTimer = null;
        }
        activateDrag();
      }
      return;
    }

    updateDropTarget(event.clientX, event.clientY);
  }

  function updateDropTarget(clientX: number, clientY: number) {
    const session = dragSession.value;
    if (!session || !session.active) return;

    const el = document.elementFromPoint(clientX, clientY) as HTMLElement | null;
    const dropEl = el?.closest("[data-drag-item-id]") as HTMLElement | null;
    if (!dropEl) {
      dropIndicator.value = null;
      return;
    }

    const targetId = dropEl.dataset.dragItemId as T | undefined;
    if (!targetId || targetId === session.id) {
      dropIndicator.value = null;
      return;
    }

    const rect = dropEl.getBoundingClientRect();
    const relY = (clientY - rect.top) / Math.max(1, rect.height);
    dropIndicator.value = {
      targetId,
      position: relY < 0.5 ? "before" : "after",
    };
  }

  function startAutoScrollLoop() {
    if (autoScrollRaf !== null) return;
    const step = () => {
      const session = dragSession.value;
      const scroller = options.listRef.value;
      if (!session || !session.active || !scroller) {
        autoScrollRaf = null;
        return;
      }
      const rect = scroller.getBoundingClientRect();
      const edge = 32;
      if (session.y < rect.top + edge) {
        scroller.scrollTop -= Math.max(3, Math.round(((rect.top + edge - session.y) / edge) * 10));
      } else if (session.y > rect.bottom - edge) {
        scroller.scrollTop += Math.max(
          3,
          Math.round(((session.y - (rect.bottom - edge)) / edge) * 10),
        );
      }
      autoScrollRaf = window.requestAnimationFrame(step);
    };
    autoScrollRaf = window.requestAnimationFrame(step);
  }

  async function onWindowPointerUp(event: PointerEvent) {
    const session = dragSession.value;
    if (!session || event.pointerId !== session.pointerId) return;
    const wasActive = session.active;
    const indicator = dropIndicator.value;
    cleanupDrag();

    if (wasActive && indicator) {
      const nextIds = computeReorderedList(
        options.getOrderedIds(),
        session.id,
        indicator.targetId,
        indicator.position,
      );
      if (nextIds) {
        await options.onReorder(nextIds);
      }
    }
    if (wasActive) {
      window.setTimeout(() => {
        suppressNextClick = false;
      }, 50);
    }
  }

  function onDragKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      cancelDrag();
    }
  }

  function cancelDrag() {
    cleanupDrag();
    suppressNextClick = false;
  }

  function cleanupDragTimers() {
    if (longPressTimer !== null) {
      window.clearTimeout(longPressTimer);
      longPressTimer = null;
    }
    if (autoScrollRaf !== null) {
      window.cancelAnimationFrame(autoScrollRaf);
      autoScrollRaf = null;
    }
  }

  function cleanupDrag() {
    cleanupDragTimers();
    dragSession.value = null;
    dropIndicator.value = null;
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
    window.removeEventListener("pointermove", onWindowPointerMove);
    window.removeEventListener("pointerup", onWindowPointerUp);
    window.removeEventListener("pointercancel", cancelDrag);
    window.removeEventListener("touchmove", onWindowTouchMove);
    window.removeEventListener("keydown", onDragKeydown);
  }

  function isDragging(id: T): boolean {
    return Boolean(dragSession.value?.active && dragSession.value.id === id);
  }

  function isDropState(id: T, pos: "before" | "after"): boolean {
    const ind = dropIndicator.value;
    return Boolean(ind && ind.targetId === id && ind.position === pos);
  }

  onBeforeUnmount(() => {
    cleanupDrag();
  });

  return {
    dragSession,
    dropIndicator,
    startPointerTrack,
    isDragging,
    isDropState,
    consumeSuppressedClick,
    cleanupDrag,
  };
}
