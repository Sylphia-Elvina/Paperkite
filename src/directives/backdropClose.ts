import type { ObjectDirective } from "vue";
import { computePointerDelta, isPrimaryPointerEvent } from "@/utils/pointerGesture";

export type BackdropCloseHandler = () => void;

export interface BackdropPointerEventLike {
  target: unknown;
  pointerType?: string;
  button?: number;
  pointerId?: number;
  clientX?: number;
  clientY?: number;
}

export interface BackdropCloseController {
  onPointerDown(event: BackdropPointerEventLike): void;
  onPointerUp(event: BackdropPointerEventLike): void;
  onPointerCancel(event?: Pick<BackdropPointerEventLike, "pointerId">): void;
  onClick(event: Pick<BackdropPointerEventLike, "target">): boolean;
  setHandler(next: BackdropCloseHandler): void;
}

const TOUCH_TAP_MAX_MOVE_PX = 14;
const SYNTHETIC_CLICK_GUARD_MS = 350;

/**
 * Tracks pointer press and release targets on a modal/overlay backdrop so a drag
 * starting inside modal content (e.g. text selection) and ending outside on the mask
 * will not accidentally dismiss the dialog. On touch pointers, taps directly on the
 * backdrop close immediately on `pointerup` within tolerance and suppress the trailing
 * synthetic `click` event.
 */
export function createBackdropCloseController(
  backdrop: unknown,
  initialHandler: BackdropCloseHandler,
): BackdropCloseController {
  let handler = initialHandler;
  let pointerDownOnSelf = false;
  let pointerUpOnSelf = false;
  let activePointerId: number | null = null;
  let startX: number | null = null;
  let startY: number | null = null;
  let justClosedAt = 0;

  function resetPointerState() {
    pointerDownOnSelf = false;
    pointerUpOnSelf = false;
    activePointerId = null;
    startX = null;
    startY = null;
  }

  return {
    onPointerDown(event) {
      if (isPrimaryPointerEvent(event) && event.target === backdrop) {
        pointerDownOnSelf = true;
        pointerUpOnSelf = false;
        activePointerId = event.pointerId ?? null;
        startX = typeof event.clientX === "number" ? event.clientX : null;
        startY = typeof event.clientY === "number" ? event.clientY : null;
      } else {
        resetPointerState();
      }
    },
    onPointerUp(event) {
      if (
        event.pointerId !== undefined &&
        activePointerId !== null &&
        event.pointerId !== activePointerId
      ) {
        return;
      }

      const upOnSelf = event.target === backdrop;
      pointerUpOnSelf = upOnSelf;

      if (event.pointerType === "touch") {
        const withinTapTolerance =
          startX === null ||
          startY === null ||
          typeof event.clientX !== "number" ||
          typeof event.clientY !== "number"
            ? true
            : computePointerDelta(startX, startY, event.clientX, event.clientY).distance <=
              TOUCH_TAP_MAX_MOVE_PX;

        const shouldClose = pointerDownOnSelf && upOnSelf && withinTapTolerance;
        resetPointerState();
        if (shouldClose) {
          justClosedAt = Date.now();
          handler();
        }
      }
    },
    onPointerCancel(event) {
      if (
        event?.pointerId !== undefined &&
        activePointerId !== null &&
        event.pointerId !== activePointerId
      ) {
        return;
      }
      resetPointerState();
    },
    onClick(event) {
      if (justClosedAt > 0 && Date.now() - justClosedAt < SYNTHETIC_CLICK_GUARD_MS) {
        resetPointerState();
        return false;
      }
      const shouldClose = pointerDownOnSelf && pointerUpOnSelf && event.target === backdrop;
      resetPointerState();
      if (shouldClose) {
        handler();
        return true;
      }
      return false;
    },
    setHandler(next) {
      handler = next;
    },
  };
}

interface DirectiveBindingEntry {
  controller: BackdropCloseController;
  onPointerDown: (e: PointerEvent) => void;
  onPointerUp: (e: PointerEvent) => void;
  onPointerCancel: (e: PointerEvent) => void;
  onClick: (e: MouseEvent) => void;
}

const elementEntries = new WeakMap<HTMLElement, DirectiveBindingEntry>();

export const vBackdropClose: ObjectDirective<HTMLElement, BackdropCloseHandler> = {
  mounted(el, binding) {
    const controller = createBackdropCloseController(el, binding.value);
    const onPointerDown = (e: PointerEvent) => controller.onPointerDown(e);
    const onPointerUp = (e: PointerEvent) => controller.onPointerUp(e);
    const onPointerCancel = (e: PointerEvent) => controller.onPointerCancel(e);
    const onClick = (e: MouseEvent) => {
      controller.onClick(e);
    };

    el.addEventListener("pointerdown", onPointerDown);
    el.addEventListener("pointerup", onPointerUp);
    el.addEventListener("pointercancel", onPointerCancel);
    el.addEventListener("click", onClick);

    elementEntries.set(el, {
      controller,
      onPointerDown,
      onPointerUp,
      onPointerCancel,
      onClick,
    });
  },
  updated(el, binding) {
    elementEntries.get(el)?.controller.setHandler(binding.value);
  },
  unmounted(el) {
    const entry = elementEntries.get(el);
    if (!entry) return;
    el.removeEventListener("pointerdown", entry.onPointerDown);
    el.removeEventListener("pointerup", entry.onPointerUp);
    el.removeEventListener("pointercancel", entry.onPointerCancel);
    el.removeEventListener("click", entry.onClick);
    elementEntries.delete(el);
  },
};
