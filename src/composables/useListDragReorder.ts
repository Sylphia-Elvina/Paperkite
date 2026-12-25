import { computed, ref, type Ref } from "vue";
import {
  usePointerDragStateMachine,
  type PointerDragSession,
} from "@/composables/usePointerDragStateMachine";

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

interface ListDragMeta<T extends string> {
  id: T;
  label: string;
}

function toListDragSession<T extends string>(
  session: PointerDragSession<ListDragMeta<T>>,
): ListDragSession<T> {
  return {
    id: session.meta.id,
    label: session.meta.label,
    pointerId: session.pointerId,
    startX: session.startX,
    startY: session.startY,
    x: session.x,
    y: session.y,
    active: session.active,
    fromHandle: session.fromHandle,
  };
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
  const dropIndicator = ref<ListDropIndicator<T> | null>(null) as Ref<ListDropIndicator<T> | null>;

  function updateDropTarget(
    session: PointerDragSession<ListDragMeta<T>>,
    clientX: number,
    clientY: number,
  ) {
    if (!session.active) return;

    const el = document.elementFromPoint(clientX, clientY) as HTMLElement | null;
    const dropEl = el?.closest("[data-drag-item-id]") as HTMLElement | null;
    if (!dropEl) {
      dropIndicator.value = null;
      return;
    }

    const targetId = dropEl.dataset.dragItemId as T | undefined;
    if (!targetId || targetId === session.meta.id) {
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

  const gesture = usePointerDragStateMachine<ListDragMeta<T>>({
    mouseMoveActivatePx: 5,
    handleMoveActivatePx: 3,
    touchCancelMovePx: 8,
    mouseLongPressMs: 160,
    touchLongPressMs: 340,
    enableEscapeCancel: true,
    enableVibrate: true,
    vibrateMs: 12,
    suppressClickMode: "timeout",
    suppressClickTimeoutMs: 50,
    scrollContainer: () => options.listRef.value,
    autoScrollEdgePx: 32,
    ignoreTargetSelector: "input, button, select, textarea, a, label",
    disableTouchBodyDrag: options.disableTouchBodyDrag,
    isDisabled: () => Boolean(options.isDisabled?.()) || options.getOrderedIds().length <= 1,
    preventDefaultOnHandle: true,
    activateImmediatelyOnHandle: true,
    applyBodyDraggingStyle: true,
    onActivate(session) {
      updateDropTarget(session, session.x, session.y);
    },
    onMove(session, event) {
      updateDropTarget(session, event.clientX, event.clientY);
    },
    async onEnd(session, { wasActive }) {
      const indicator = dropIndicator.value;
      dropIndicator.value = null;
      if (wasActive && indicator) {
        const nextIds = computeReorderedList(
          options.getOrderedIds(),
          session.meta.id,
          indicator.targetId,
          indicator.position,
        );
        if (nextIds) {
          await options.onReorder(nextIds);
        }
      }
    },
    onCancel() {
      dropIndicator.value = null;
    },
  });

  const dragSession = computed<ListDragSession<T> | null>(() => {
    const s = gesture.session.value;
    return s ? toListDragSession(s) : null;
  });

  function startPointerTrack(
    event: PointerEvent,
    id: T,
    label: string,
    trackOptions?: { fromHandle?: boolean },
  ) {
    gesture.start(event, { id, label }, { fromHandle: trackOptions?.fromHandle });
  }

  function cleanupDrag() {
    gesture.cancel();
  }

  function isDragging(id: T): boolean {
    return Boolean(dragSession.value?.active && dragSession.value.id === id);
  }

  function isDropState(id: T, pos: "before" | "after"): boolean {
    const ind = dropIndicator.value;
    return Boolean(ind && ind.targetId === id && ind.position === pos);
  }

  return {
    dragSession,
    dropIndicator,
    startPointerTrack,
    isDragging,
    isDropState,
    consumeSuppressedClick: gesture.consumeSuppressedClick,
    cleanupDrag,
  };
}
