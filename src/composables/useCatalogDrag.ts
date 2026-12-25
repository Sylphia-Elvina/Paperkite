import { computed, ref, type Ref } from "vue";
import {
  usePointerDragStateMachine,
  type PointerDragSession,
} from "@/composables/usePointerDragStateMachine";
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

interface CatalogDragMeta {
  kind: "volume" | "chapter";
  id: string;
  title: string;
  sourceVolumeId: string | null;
}

function toDragSession(session: PointerDragSession<CatalogDragMeta>): DragSession {
  return {
    kind: session.meta.kind,
    id: session.meta.id,
    title: session.meta.title,
    sourceVolumeId: session.meta.sourceVolumeId,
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
 * Pointer-based drag & drop engine for catalog volumes and chapters.
 * Supports mouse drag (>=6px or 180ms hold), touch long-press (380ms, cancelling on scroll),
 * edge auto-scrolling, and Escape cancellation.
 */
export function useCatalogDrag(options: UseCatalogDragOptions) {
  const dropIndicator = ref<DropIndicator | null>(null);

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

  function updateDropTarget(
    session: PointerDragSession<CatalogDragMeta>,
    clientX: number,
    clientY: number,
  ) {
    if (!session.active) return;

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

    if (session.meta.kind === "volume") {
      if (targetKind !== "volume" || targetId === session.meta.id) {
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
      if (targetId === session.meta.id) {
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

  const gesture = usePointerDragStateMachine<CatalogDragMeta>({
    mouseMoveActivatePx: 6,
    handleMoveActivatePx: 3,
    touchCancelMovePx: 8,
    mouseLongPressMs: 180,
    touchLongPressMs: 380,
    enableEscapeCancel: true,
    enableVibrate: true,
    vibrateMs: 12,
    suppressClickMode: "timeout",
    suppressClickTimeoutMs: 50,
    scrollContainer: () => resolveScrollContainer(options.listRef.value),
    autoScrollEdgePx: 36,
    ignoreTargetSelector: "input, button",
    disableTouchBodyDrag: options.disableTouchBodyDrag,
    isDisabled: options.isDisabled,
    preventDefaultOnHandle: true,
    activateImmediatelyOnHandle: true,
    applyBodyDraggingStyle: true,
    onActivate(session) {
      options.onDragActivated();
      updateDropTarget(session, session.x, session.y);
    },
    onMove(session, event) {
      updateDropTarget(session, event.clientX, event.clientY);
    },
    async onEnd(session, { wasActive }) {
      const indicator = dropIndicator.value;
      dropIndicator.value = null;
      if (wasActive && indicator) {
        await commitDrop(toDragSession(session), indicator);
      }
    },
    onCancel() {
      dropIndicator.value = null;
    },
  });

  const dragSession = computed<DragSession | null>(() => {
    const s = gesture.session.value;
    return s ? toDragSession(s) : null;
  });

  function startPointerTrack(
    event: PointerEvent,
    kind: "volume" | "chapter",
    id: string,
    title: string,
    sourceVolumeId: string | null,
    trackOptions?: { fromHandle?: boolean },
  ) {
    gesture.start(
      event,
      { kind, id, title, sourceVolumeId },
      { fromHandle: trackOptions?.fromHandle },
    );
  }

  function cleanupDrag() {
    gesture.cancel();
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
    consumeSuppressedClick: gesture.consumeSuppressedClick,
    cleanupDrag,
  };
}
