import { createRenderer, defineComponent, h } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  usePointerDragStateMachine,
  type UsePointerDragStateMachineOptions,
} from "./usePointerDragStateMachine";

type EventListenerFn = (event: unknown) => void;

function createEventHost() {
  const listeners = new Map<string, Set<EventListenerFn>>();
  return {
    addEventListener(type: string, cb: EventListenerFn) {
      let set = listeners.get(type);
      if (!set) {
        set = new Set();
        listeners.set(type, set);
      }
      set.add(cb);
    },
    removeEventListener(type: string, cb: EventListenerFn) {
      listeners.get(type)?.delete(cb);
    },
    emit(type: string, event: unknown) {
      for (const cb of [...(listeners.get(type) ?? [])]) {
        cb(event);
      }
    },
    listenerCount(type: string) {
      return listeners.get(type)?.size ?? 0;
    },
    getListeners(type: string) {
      return [...(listeners.get(type) ?? [])];
    },
  };
}

function mountMachine<TMeta = { id: string }>(
  options: UsePointerDragStateMachineOptions<TMeta>,
) {
  let machine!: ReturnType<typeof usePointerDragStateMachine<TMeta>>;
  const renderer = createRenderer<Record<string, unknown>, Record<string, unknown>>({
    createElement: () => ({}),
    createText: () => ({}),
    createComment: () => ({}),
    setText: () => {},
    setElementText: () => {},
    insert: () => {},
    remove: () => {},
    parentNode: () => null,
    nextSibling: () => null,
    patchProp: () => {},
  });
  const Comp = defineComponent({
    setup() {
      machine = usePointerDragStateMachine<TMeta>(options);
      return () => h("div");
    },
  });
  const app = renderer.createApp(Comp);
  app.mount({});
  return { machine, unmount: () => app.unmount() };
}

function makePointerEvent(overrides: Partial<PointerEvent> = {}): PointerEvent {
  return {
    isPrimary: true,
    pointerId: 1,
    pointerType: "mouse",
    button: 0,
    clientX: 100,
    clientY: 100,
    preventDefault: vi.fn(),
    target: null,
    ...overrides,
  } as unknown as PointerEvent;
}

describe("usePointerDragStateMachine", () => {
  let fakeWin: ReturnType<typeof createEventHost> & {
    setTimeout: typeof setTimeout;
    clearTimeout: typeof clearTimeout;
    requestAnimationFrame: (cb: () => void) => number;
    cancelAnimationFrame: (id: number) => void;
  };
  let fakeDoc: ReturnType<typeof createEventHost> & {
    hidden: boolean;
    body: { style: { userSelect: string; cursor: string } };
  };

  beforeEach(() => {
    const winHost = createEventHost();
    fakeWin = Object.assign(winHost, {
      setTimeout: globalThis.setTimeout.bind(globalThis),
      clearTimeout: globalThis.clearTimeout.bind(globalThis),
      requestAnimationFrame: () => 1,
      cancelAnimationFrame: () => {},
    });
    const docHost = createEventHost();
    fakeDoc = Object.assign(docHost, {
      hidden: false,
      body: { style: { userSelect: "", cursor: "" } },
    });
    vi.stubGlobal("window", fakeWin);
    vi.stubGlobal("document", fakeDoc);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("rejects non-primary pointer events", () => {
    const { machine, unmount } = mountMachine({});
    try {
      expect(machine.start(makePointerEvent({ isPrimary: false }), { id: "a" })).toBe(false);
      expect(machine.phase.value).toBe("idle");
      expect(machine.session.value).toBeNull();
    } finally {
      unmount();
    }
  });

  it("cancels active drag on window blur and document visibilitychange when hidden", () => {
    const onCancel = vi.fn();
    const { machine, unmount } = mountMachine({ onCancel });
    try {
      expect(
        machine.start(makePointerEvent(), { id: "item-1" }, { fromHandle: true }),
      ).toBe(true);
      expect(machine.phase.value).toBe("dragging");

      fakeWin.emit("blur", {});
      expect(machine.phase.value).toBe("idle");
      expect(machine.session.value).toBeNull();
      expect(onCancel).toHaveBeenCalledTimes(1);
      expect(fakeDoc.body.style.userSelect).toBe("");
      expect(fakeDoc.body.style.cursor).toBe("");

      // visibilitychange with hidden=false must not cancel.
      expect(
        machine.start(makePointerEvent({ pointerId: 2 }), { id: "item-2" }, { fromHandle: true }),
      ).toBe(true);
      fakeDoc.hidden = false;
      fakeDoc.emit("visibilitychange", {});
      expect(machine.phase.value).toBe("dragging");

      // visibilitychange with hidden=true forces cancel.
      fakeDoc.hidden = true;
      fakeDoc.emit("visibilitychange", {});
      expect(machine.phase.value).toBe("idle");
      expect(onCancel).toHaveBeenCalledTimes(2);
    } finally {
      unmount();
    }
  });

  it("stops event propagation when Escape cancels an active drag", () => {
    const onCancel = vi.fn();
    const { machine, unmount } = mountMachine({ onCancel });
    try {
      machine.start(makePointerEvent(), { id: "item-1" }, { fromHandle: true });
      const keyEvent = {
        key: "Escape",
        preventDefault: vi.fn(),
        stopPropagation: vi.fn(),
        stopImmediatePropagation: vi.fn(),
      };
      fakeWin.emit("keydown", keyEvent);
      expect(keyEvent.preventDefault).toHaveBeenCalledTimes(1);
      expect(keyEvent.stopPropagation).toHaveBeenCalledTimes(1);
      expect(keyEvent.stopImmediatePropagation).toHaveBeenCalledTimes(1);
      expect(onCancel).toHaveBeenCalledTimes(1);
      expect(machine.phase.value).toBe("idle");
    } finally {
      unmount();
    }
  });

  it("cleans up internal state and listeners even when onCancel or onEnd throws", async () => {
    let shouldThrowCancel = true;
    const { machine, unmount } = mountMachine({
      onCancel: () => {
        if (shouldThrowCancel) {
          throw new Error("cancel callback boom");
        }
      },
      onEnd: () => {
        throw new Error("end callback boom");
      },
    });
    try {
      machine.start(makePointerEvent(), { id: "item-1" }, { fromHandle: true });
      expect(() => machine.cancel()).toThrow("cancel callback boom");
      expect(machine.phase.value).toBe("idle");
      expect(machine.session.value).toBeNull();
      expect(fakeDoc.body.style.userSelect).toBe("");
      expect(fakeWin.listenerCount("pointermove")).toBe(0);
      expect(fakeWin.listenerCount("blur")).toBe(0);
      expect(fakeDoc.listenerCount("visibilitychange")).toBe(0);

      shouldThrowCancel = false;
      machine.start(makePointerEvent({ pointerId: 3 }), { id: "item-2" }, { fromHandle: true });
      const pointerUpHandler = fakeWin.getListeners("pointerup")[0] as (
        e: PointerEvent,
      ) => Promise<void>;
      await expect(pointerUpHandler(makePointerEvent({ pointerId: 3 }))).rejects.toThrow(
        "end callback boom",
      );
      expect(machine.phase.value).toBe("idle");
      expect(machine.session.value).toBeNull();
      expect(fakeDoc.body.style.userSelect).toBe("");
      expect(fakeDoc.body.style.cursor).toBe("");
      expect(fakeWin.listenerCount("pointermove")).toBe(0);
    } finally {
      shouldThrowCancel = false;
      unmount();
    }
  });
});
