import type { ObjectDirective } from "vue";

export type BackdropCloseHandler = () => void;

export interface BackdropPointerEventLike {
  target: unknown;
  pointerType?: string;
  button?: number;
}

export interface BackdropCloseController {
  onPointerDown(event: BackdropPointerEventLike): void;
  onPointerUp(event: BackdropPointerEventLike): void;
  onPointerCancel(): void;
  onClick(event: Pick<BackdropPointerEventLike, "target">): boolean;
  setHandler(next: BackdropCloseHandler): void;
}

/**
 * Tracks pointer press and release targets on a modal/overlay backdrop so a drag
 * starting inside modal content (e.g. text selection) and ending outside on the mask
 * will not accidentally dismiss the dialog.
 */
export function createBackdropCloseController(
  backdrop: unknown,
  initialHandler: BackdropCloseHandler,
): BackdropCloseController {
  let handler = initialHandler;
  let pointerDownOnSelf = false;
  let pointerUpOnSelf = false;

  return {
    onPointerDown(event) {
      const isPrimaryPointer = event.pointerType !== "mouse" || (event.button ?? 0) === 0;
      pointerDownOnSelf = isPrimaryPointer && event.target === backdrop;
      pointerUpOnSelf = false;
    },
    onPointerUp(event) {
      pointerUpOnSelf = event.target === backdrop;
    },
    onPointerCancel() {
      pointerDownOnSelf = false;
      pointerUpOnSelf = false;
    },
    onClick(event) {
      const shouldClose = pointerDownOnSelf && pointerUpOnSelf && event.target === backdrop;
      pointerDownOnSelf = false;
      pointerUpOnSelf = false;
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
  onPointerCancel: () => void;
  onClick: (e: MouseEvent) => void;
}

const elementEntries = new WeakMap<HTMLElement, DirectiveBindingEntry>();

export const vBackdropClose: ObjectDirective<HTMLElement, BackdropCloseHandler> = {
  mounted(el, binding) {
    const controller = createBackdropCloseController(el, binding.value);
    const onPointerDown = (e: PointerEvent) => controller.onPointerDown(e);
    const onPointerUp = (e: PointerEvent) => controller.onPointerUp(e);
    const onPointerCancel = () => controller.onPointerCancel();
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
