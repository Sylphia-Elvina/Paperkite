import { ref, type Ref } from "vue";
import type { BookMeta, ChapterMeta, VolumeMeta } from "@/types/models";

export interface DragSession {
  kind: "volume" | "chapter";
  id: string;
  title: string;
  sourceVolumeId: string | null;
  pointerId: number;
  startX: number;
  startY: number;
  x: number;
  y: number;
  active: boolean;
  fromHandle: boolean;
}

export interface DropIndicator {
  targetKind: "volume" | "chapter" | "root-zone";
  targetId: string;
  position: "before" | "after" | "inside";
}

export interface UseCatalogDragOptions {
  listRef: Ref<HTMLElement | null>;
  isDisabled: () => boolean;
  /** When true, touch row body drag is ignored (only handle or desktop mouse drags). */
  disableTouchBodyDrag?: () => boolean;
  onDragActivated: () => void;
  getCurrentBook: () => BookMeta | null;
  getOrderedVolumes: () => VolumeMeta[];
  getRootChapters: () => ChapterMeta[];
  getChaptersInVolume: (volumeId: string) => ChapterMeta[];
  applyReorder: (
    volumes: Array<{ id: string; order: number }>,
    chapters: Array<{ id: string; volumeId: string | null; order: number }>,
  ) => Promise<void>;
}

/**
 * Pointer-based drag & drop engine for catalog volumes and chapters.
 * Supports mouse drag (>=6px or 180ms hold), touch long-press (380ms, cancelling on scroll),
 * edge auto-scrolling, and Escape cancellation.
 */
export function useCatalogDrag(options: UseCatalogDragOptions) {
  const dragSession = ref<DragSession | null>(null);
  const dropIndicator = ref<DropIndicator | null>(null);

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
    kind: "volume" | "chapter",
    id: string,
    title: string,
    sourceVolumeId: string | null,
    trackOptions?: { fromHandle?: boolean },
  ) {
    if (event.button !== 0) return;
    if (options.isDisabled()) return;
    const fromHandle = Boolean(trackOptions?.fromHandle);
    const isTouch = event.pointerType === "touch";

    if (!fromHandle) {
      if (isTouch && options.disableTouchBodyDrag?.()) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, button")) return;
    } else {
      event.preventDefault();
    }

    cleanupDragTimers();
    dragSession.value = {
      kind,
      id,
      title,
      sourceVolumeId,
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
        isTouch ? 380 : 180,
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
    options.onDragActivated();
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
        // On touch screens, moving before long-press means scrolling the list, not dragging.
        if (dist >= 8) {
          cancelDrag();
        }
        return;
      }
      if (dist >= (session.fromHandle ? 3 : 6)) {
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
    const dropEl = el?.closest("[data-drop-kind]") as HTMLElement | null;
    if (!dropEl) {
      dropIndicator.value = null;
      return;
    }

    const targetKind = dropEl.dataset.dropKind as "volume" | "chapter" | "root-zone";
    const targetId = dropEl.dataset.dropId ?? "";
    const rect = dropEl.getBoundingClientRect();
    const relY = (clientY - rect.top) / Math.max(1, rect.height);

    if (session.kind === "volume") {
      if (targetKind !== "volume" || targetId === session.id) {
        dropIndicator.value = null;
        return;
      }
      dropIndicator.value = {
        targetKind: "volume",
        targetId,
        position: relY < 0.5 ? "before" : "after",
      };
      return;
    }

    // Dragging a chapter
    if (targetKind === "root-zone") {
      dropIndicator.value = {
        targetKind: "root-zone",
        targetId: "__root__",
        position: "inside",
      };
      return;
    }

    if (targetKind === "volume") {
      dropIndicator.value = {
        targetKind: "volume",
        targetId,
        position: "inside",
      };
      return;
    }

    if (targetKind === "chapter") {
      if (targetId === session.id) {
        dropIndicator.value = null;
        return;
      }
      dropIndicator.value = {
        targetKind: "chapter",
        targetId,
        position: relY < 0.5 ? "before" : "after",
      };
    }
  }

  function resolveScrollContainer(startEl: HTMLElement | null): HTMLElement | null {
    let el = startEl;
    while (el) {
      const style = window.getComputedStyle(el);
      const overflowY = style.overflowY;
      if ((overflowY === "auto" || overflowY === "scroll") && el.scrollHeight > el.clientHeight + 2) {
        return el;
      }
      el = el.parentElement;
    }
    return startEl;
  }

  function startAutoScrollLoop() {
    if (autoScrollRaf !== null) return;
    const step = () => {
      const session = dragSession.value;
      const scroller = resolveScrollContainer(options.listRef.value);
      if (!session || !session.active || !scroller) {
        autoScrollRaf = null;
        return;
      }
      const rect = scroller.getBoundingClientRect();
      const edge = 36;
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
      await commitDrop(session, indicator);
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

  async function commitDrop(session: DragSession, indicator: DropIndicator) {
    const book = options.getCurrentBook();
    if (!book) return;

    if (session.kind === "volume" && indicator.targetKind === "volume") {
      const vols = [...options.getOrderedVolumes()];
      const fromIdx = vols.findIndex((v) => v.id === session.id);
      if (fromIdx === -1) return;
      const [moved] = vols.splice(fromIdx, 1);
      let toIdx = vols.findIndex((v) => v.id === indicator.targetId);
      if (toIdx === -1) return;
      if (indicator.position === "after") toIdx += 1;
      vols.splice(toIdx, 0, moved);

      await options.applyReorder(
        vols.map((v, order) => ({ id: v.id, order })),
        [],
      );
      return;
    }

    if (session.kind === "chapter") {
      const allChapters = book.chapters;
      const dragged = allChapters.find((c) => c.id === session.id);
      if (!dragged) return;

      let targetVolumeId: string | null = dragged.volumeId;
      let targetSiblings: ChapterMeta[] = [];

      if (indicator.targetKind === "root-zone") {
        targetVolumeId = null;
        targetSiblings = options.getRootChapters().filter((c) => c.id !== dragged.id);
        targetSiblings.push(dragged);
      } else if (indicator.targetKind === "volume") {
        targetVolumeId = indicator.targetId;
        targetSiblings = options
          .getChaptersInVolume(targetVolumeId)
          .filter((c) => c.id !== dragged.id);
        targetSiblings.push(dragged);
      } else if (indicator.targetKind === "chapter") {
        const anchor = allChapters.find((c) => c.id === indicator.targetId);
        if (!anchor) return;
        targetVolumeId = anchor.volumeId;
        const baseList =
          targetVolumeId === null
            ? options.getRootChapters()
            : options.getChaptersInVolume(targetVolumeId);
        targetSiblings = baseList.filter((c) => c.id !== dragged.id);
        let insertIdx = targetSiblings.findIndex((c) => c.id === anchor.id);
        if (insertIdx === -1) insertIdx = targetSiblings.length;
        else if (indicator.position === "after") insertIdx += 1;
        targetSiblings.splice(insertIdx, 0, dragged);
      }

      const chapterUpdates: Array<{ id: string; volumeId: string | null; order: number }> =
        targetSiblings.map((c, order) => ({
          id: c.id,
          volumeId: targetVolumeId,
          order,
        }));

      // Re-index source volume siblings if chapter moved across volumes
      if (dragged.volumeId !== targetVolumeId) {
        const sourceSiblings = (
          dragged.volumeId === null
            ? options.getRootChapters()
            : options.getChaptersInVolume(dragged.volumeId)
        ).filter((c) => c.id !== dragged.id);
        for (let i = 0; i < sourceSiblings.length; i++) {
          chapterUpdates.push({
            id: sourceSiblings[i].id,
            volumeId: dragged.volumeId,
            order: i,
          });
        }
      }

      await options.applyReorder(
        options.getOrderedVolumes().map((v, order) => ({ id: v.id, order })),
        chapterUpdates,
      );
    }
  }

  function isDropState(
    kind: "volume" | "chapter" | "root-zone",
    id: string,
    pos: "before" | "after" | "inside",
  ) {
    const ind = dropIndicator.value;
    return Boolean(ind && ind.targetKind === kind && ind.targetId === id && ind.position === pos);
  }

  return {
    dragSession,
    dropIndicator,
    startPointerTrack,
    isDropState,
    consumeSuppressedClick,
    cleanupDrag,
  };
}
