import type { MountingOptions } from "@vue/test-utils";
import { createPinia, setActivePinia, type Pinia } from "pinia";
import { vBackdropClose } from "@/directives/backdropClose";
import { closeAllPopovers, getActiveDialogCount } from "@/utils/dialogStack";

export { getActiveDialogCount };

export function createTestPinia(): Pinia {
  const pinia = createPinia();
  setActivePinia(pinia);
  return pinia;
}

type GlobalMountOptions = NonNullable<MountingOptions<Record<string, unknown>>["global"]>;

export function createComponentGlobal(
  pinia: Pinia,
  extra?: Partial<GlobalMountOptions>,
): GlobalMountOptions {
  return {
    ...extra,
    plugins: [pinia, ...(extra?.plugins ?? [])],
    directives: {
      "backdrop-close": vBackdropClose,
      ...(extra?.directives ?? {}),
    },
  };
}

export interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T | PromiseLike<T>) => void;
  reject: (reason?: unknown) => void;
}

export function createDeferred<T = void>(): Deferred<T> {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

export function dispatchWindowKeydown(
  key: string,
  init: KeyboardEventInit = {},
): KeyboardEvent {
  const event = new KeyboardEvent("keydown", {
    key,
    cancelable: true,
    bubbles: true,
    ...init,
  });
  window.dispatchEvent(event);
  return event;
}

export function createImeEnterEvent(mode: "isComposing" | "keyCode229"): KeyboardEvent {
  const event = new KeyboardEvent("keydown", {
    key: "Enter",
    bubbles: true,
    cancelable: true,
    isComposing: mode === "isComposing",
  });
  if (mode === "isComposing" && !event.isComposing) {
    Object.defineProperty(event, "isComposing", { value: true, configurable: true });
  }
  if (mode === "keyCode229") {
    Object.defineProperty(event, "keyCode", { value: 229, configurable: true });
  }
  return event;
}

export interface TouchPointInput {
  clientX: number;
  clientY: number;
  identifier?: number;
  target?: EventTarget | null;
}

export function createTouchEvent(
  type: "touchstart" | "touchmove" | "touchend" | "touchcancel",
  touches: TouchPointInput[],
  options: { changedTouches?: TouchPointInput[]; cancelable?: boolean } = {},
): TouchEvent {
  const event = new Event(type, {
    bubbles: true,
    cancelable: options.cancelable ?? true,
  });
  const toTouchList = (points: TouchPointInput[]) => {
    const mapped = points.map((pt, idx) => ({
      identifier: pt.identifier ?? idx,
      target: pt.target ?? null,
      clientX: pt.clientX,
      clientY: pt.clientY,
      pageX: pt.clientX,
      pageY: pt.clientY,
      screenX: pt.clientX,
      screenY: pt.clientY,
    }));
    return Object.assign(mapped, {
      item(index: number) {
        return mapped[index] ?? null;
      },
    });
  };
  const touchList = toTouchList(touches);
  const changedList = toTouchList(options.changedTouches ?? touches);
  Object.defineProperty(event, "touches", { value: touchList, configurable: true });
  Object.defineProperty(event, "targetTouches", { value: touchList, configurable: true });
  Object.defineProperty(event, "changedTouches", { value: changedList, configurable: true });
  return event as unknown as TouchEvent;
}

export interface PointerEventParams {
  pointerType?: string;
  button?: number;
  pointerId?: number;
  clientX?: number;
  clientY?: number;
  isPrimary?: boolean;
  bubbles?: boolean;
  cancelable?: boolean;
}

export function createPointerEvent(
  type: "pointerdown" | "pointermove" | "pointerup" | "pointercancel",
  params: PointerEventParams = {},
): PointerEvent {
  const init: PointerEventInit = {
    bubbles: params.bubbles ?? true,
    cancelable: params.cancelable ?? true,
    pointerType: params.pointerType ?? "mouse",
    button: params.button ?? 0,
    pointerId: params.pointerId ?? 1,
    clientX: params.clientX ?? 0,
    clientY: params.clientY ?? 0,
    isPrimary: params.isPrimary ?? true,
  };
  const event =
    typeof PointerEvent !== "undefined"
      ? new PointerEvent(type, init)
      : (new MouseEvent(type, init) as unknown as PointerEvent);
  const props: Array<[keyof PointerEventParams, unknown]> = [
    ["pointerType", init.pointerType],
    ["button", init.button],
    ["pointerId", init.pointerId],
    ["clientX", init.clientX],
    ["clientY", init.clientY],
    ["isPrimary", init.isPrimary],
  ];
  for (const [key, val] of props) {
    if ((event as unknown as Record<string, unknown>)[key] !== val) {
      Object.defineProperty(event, key, { value: val, configurable: true });
    }
  }
  return event;
}

/**
 * Cleans up open popovers and document.body DOM nodes.
 * Call after asserting `getActiveDialogCount() === 0` (following wrapper unmount)
 * so dialogStack leaks are surfaced rather than masked.
 */
export function resetDialogEnvironment(): void {
  closeAllPopovers();
  document.body.innerHTML = "";
}
