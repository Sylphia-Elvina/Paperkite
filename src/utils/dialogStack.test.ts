import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  closeAllPopovers,
  closeTopPopover,
  getActiveDialogCount,
  isEditableFocusTarget,
  isTopDialog,
  popDialog,
  pushDialog,
  registerTopPopover,
  restoreFocusSafely,
  subscribeDialogStack,
  trapTabKey,
  tryCloseTopDialog,
} from "./dialogStack";

interface FakeElement {
  isConnected: boolean;
  hidden: boolean;
  disabled: boolean;
  tabIndex: number;
  attrs: Record<string, string>;
  contains: (node: unknown) => boolean;
  getAttribute: (name: string) => string | null;
  querySelectorAll: (selector: string) => FakeElement[];
  querySelector: (selector: string) => FakeElement | null;
  focus: ReturnType<typeof vi.fn>;
}

function createFakeEnvironment() {
  const listeners = new Map<string, Set<(event: unknown) => void>>();
  let activeElement: FakeElement | null = null;

  function makeElement(opts: {
    connected?: boolean;
    hidden?: boolean;
    disabled?: boolean;
    tabIndex?: number;
    attrs?: Record<string, string>;
    children?: FakeElement[];
  } = {}): FakeElement {
    const children = opts.children ?? [];
    const el: FakeElement = {
      isConnected: opts.connected ?? true,
      hidden: opts.hidden ?? false,
      disabled: opts.disabled ?? false,
      tabIndex: opts.tabIndex ?? 0,
      attrs: opts.attrs ?? {},
      contains(node: unknown) {
        if (node === el) return true;
        return children.some((child) => child.contains(node));
      },
      getAttribute(name: string) {
        return el.attrs[name] ?? null;
      },
      querySelectorAll() {
        return children.filter((c) => !c.disabled);
      },
      querySelector() {
        return children.find((c) => "autofocus" in c.attrs || "data-autofocus" in c.attrs) ?? null;
      },
      focus: vi.fn(() => {
        activeElement = el;
      }),
    };
    return el;
  }

  const fakeWindow = {
    addEventListener: vi.fn((type: string, fn: (event: unknown) => void) => {
      let set = listeners.get(type);
      if (!set) {
        set = new Set();
        listeners.set(type, set);
      }
      set.add(fn);
    }),
    removeEventListener: vi.fn((type: string, fn: (event: unknown) => void) => {
      listeners.get(type)?.delete(fn);
    }),
    getComputedStyle: () => ({ display: "block", visibility: "visible" }),
    dispatch(type: string, event: unknown) {
      for (const fn of listeners.get(type) ?? []) {
        fn(event);
      }
    },
    listenerCount(type: string) {
      return listeners.get(type)?.size ?? 0;
    },
  };

  const fakeDocument = {
    get activeElement() {
      return activeElement;
    },
    set activeElement(el: FakeElement | null) {
      activeElement = el;
    },
  };

  vi.stubGlobal("window", fakeWindow);
  vi.stubGlobal("document", fakeDocument);

  return { makeElement, fakeWindow, fakeDocument };
}

function makeKeyEvent(key: string, shiftKey = false) {
  let defaultPrevented = false;
  return {
    key,
    shiftKey,
    get defaultPrevented() {
      return defaultPrevented;
    },
    preventDefault: vi.fn(() => {
      defaultPrevented = true;
    }),
  };
}

describe("dialogStack", () => {
  const pushedIds: number[] = [];

  beforeEach(() => {
    pushedIds.length = 0;
  });

  afterEach(() => {
    while (pushedIds.length > 0) {
      const id = pushedIds.pop();
      if (id !== undefined) popDialog(id);
    }
    vi.unstubAllGlobals();
  });

  it("tracks stack order and attaches/detaches keydown listener", () => {
    const { fakeWindow } = createFakeEnvironment();

    expect(getActiveDialogCount()).toBe(0);
    const id1 = pushDialog({ getContainer: () => null, canClose: () => true, onClose: vi.fn() });
    pushedIds.push(id1);
    expect(getActiveDialogCount()).toBe(1);
    expect(isTopDialog(id1)).toBe(true);
    expect(fakeWindow.listenerCount("keydown")).toBe(1);

    const id2 = pushDialog({ getContainer: () => null, canClose: () => true, onClose: vi.fn() });
    pushedIds.push(id2);
    expect(getActiveDialogCount()).toBe(2);
    expect(isTopDialog(id1)).toBe(false);
    expect(isTopDialog(id2)).toBe(true);
    expect(fakeWindow.listenerCount("keydown")).toBe(1);

    popDialog(id2);
    expect(getActiveDialogCount()).toBe(1);
    expect(isTopDialog(id1)).toBe(true);
    expect(fakeWindow.listenerCount("keydown")).toBe(1);

    popDialog(id1);
    expect(getActiveDialogCount()).toBe(0);
    expect(fakeWindow.listenerCount("keydown")).toBe(0);
  });

  it("dispatches Escape only to the top-most dialog", () => {
    const { fakeWindow } = createFakeEnvironment();
    const bottomClose = vi.fn();
    const topClose = vi.fn();

    pushedIds.push(pushDialog({ getContainer: () => null, canClose: () => true, onClose: bottomClose }));
    pushedIds.push(pushDialog({ getContainer: () => null, canClose: () => true, onClose: topClose }));

    const ev = makeKeyEvent("Escape");
    fakeWindow.dispatch("keydown", ev);

    expect(ev.preventDefault).toHaveBeenCalledTimes(1);
    expect(topClose).toHaveBeenCalledTimes(1);
    expect(bottomClose).not.toHaveBeenCalled();
  });

  it("blocks Escape close when top dialog canClose() returns false", () => {
    const { fakeWindow } = createFakeEnvironment();
    const bottomClose = vi.fn();
    const topClose = vi.fn();

    pushedIds.push(pushDialog({ getContainer: () => null, canClose: () => true, onClose: bottomClose }));
    pushedIds.push(pushDialog({ getContainer: () => null, canClose: () => false, onClose: topClose }));

    const ev = makeKeyEvent("Escape");
    fakeWindow.dispatch("keydown", ev);

    expect(ev.preventDefault).toHaveBeenCalledTimes(1);
    expect(topClose).not.toHaveBeenCalled();
    expect(bottomClose).not.toHaveBeenCalled();
  });

  it("traps Tab and Shift+Tab cyclically inside the dialog container", () => {
    const { makeElement, fakeDocument } = createFakeEnvironment();
    const first = makeElement();
    const middle = makeElement();
    const last = makeElement();
    const container = makeElement({ tabIndex: -1, children: [first, middle, last] });

    // Tab on last -> wraps to first
    fakeDocument.activeElement = last;
    const evForward = makeKeyEvent("Tab", false);
    trapTabKey(evForward as unknown as KeyboardEvent, container as unknown as HTMLElement);
    expect(evForward.preventDefault).toHaveBeenCalledTimes(1);
    expect(first.focus).toHaveBeenCalledTimes(1);

    // Shift+Tab on first -> wraps to last
    fakeDocument.activeElement = first;
    const evBackward = makeKeyEvent("Tab", true);
    trapTabKey(evBackward as unknown as KeyboardEvent, container as unknown as HTMLElement);
    expect(evBackward.preventDefault).toHaveBeenCalledTimes(1);
    expect(last.focus).toHaveBeenCalledTimes(1);

    // Shift+Tab on container -> moves to last
    fakeDocument.activeElement = container;
    const evFromContainer = makeKeyEvent("Tab", true);
    trapTabKey(evFromContainer as unknown as KeyboardEvent, container as unknown as HTMLElement);
    expect(evFromContainer.preventDefault).toHaveBeenCalledTimes(1);
    expect(last.focus).toHaveBeenCalledTimes(2);

    // Tab from outside -> moves to first
    const outside = makeElement();
    fakeDocument.activeElement = outside;
    const evFromOutside = makeKeyEvent("Tab", false);
    trapTabKey(evFromOutside as unknown as KeyboardEvent, container as unknown as HTMLElement);
    expect(evFromOutside.preventDefault).toHaveBeenCalledTimes(1);
    expect(first.focus).toHaveBeenCalledTimes(2);
  });

  it("focuses container when no focusable children exist during Tab trap", () => {
    const { makeElement, fakeDocument } = createFakeEnvironment();
    const container = makeElement({ tabIndex: -1, children: [] });
    fakeDocument.activeElement = container;

    const ev = makeKeyEvent("Tab", false);
    trapTabKey(ev as unknown as KeyboardEvent, container as unknown as HTMLElement);
    expect(ev.preventDefault).toHaveBeenCalledTimes(1);
    expect(container.focus).toHaveBeenCalledTimes(1);
  });

  it("restoreFocusSafely restores only connected, enabled elements", () => {
    const { makeElement } = createFakeEnvironment();

    const valid = makeElement({ connected: true, disabled: false });
    restoreFocusSafely(valid as unknown as HTMLElement);
    expect(valid.focus).toHaveBeenCalledWith({ preventScroll: true });

    const disconnected = makeElement({ connected: false, disabled: false });
    restoreFocusSafely(disconnected as unknown as HTMLElement);
    expect(disconnected.focus).not.toHaveBeenCalled();

    const disabled = makeElement({ connected: true, disabled: true });
    restoreFocusSafely(disabled as unknown as HTMLElement);
    expect(disabled.focus).not.toHaveBeenCalled();

    expect(() => restoreFocusSafely(null)).not.toThrow();
  });

  it("tryCloseTopDialog closes only the top-most closable dialog and consumes blocked top dialogs", () => {
    createFakeEnvironment();
    expect(tryCloseTopDialog()).toBe(false);

    const bottomClose = vi.fn();
    const topClose = vi.fn();
    const id1 = pushDialog({ getContainer: () => null, canClose: () => true, onClose: bottomClose });
    const id2 = pushDialog({ getContainer: () => null, canClose: () => false, onClose: topClose });
    pushedIds.push(id1, id2);

    // Blocked top consumes back press without leaking to bottom
    expect(tryCloseTopDialog()).toBe(true);
    expect(topClose).not.toHaveBeenCalled();
    expect(bottomClose).not.toHaveBeenCalled();

    popDialog(id2);
    expect(tryCloseTopDialog()).toBe(true);
    expect(bottomClose).toHaveBeenCalledTimes(1);
  });

  it("subscribeDialogStack notifies subscribers on push and pop until unsubscribed", () => {
    createFakeEnvironment();
    const counts: number[] = [];
    const unsubscribe = subscribeDialogStack((count) => counts.push(count));

    const id1 = pushDialog({ getContainer: () => null, canClose: () => true, onClose: vi.fn() });
    const id2 = pushDialog({ getContainer: () => null, canClose: () => true, onClose: vi.fn() });
    pushedIds.push(id1, id2);
    popDialog(id2);
    unsubscribe();
    popDialog(id1);

    expect(counts).toEqual([0, 1, 2, 1]);
  });

  it("skips restoring focus to editable targets when skipEditable is enabled", () => {
    const { makeElement } = createFakeEnvironment();
    const input = Object.assign(makeElement({ connected: true, disabled: false }), {
      tagName: "INPUT",
      isContentEditable: false,
      closest: () => null,
    });
    const editorContent = Object.assign(makeElement({ connected: true, disabled: false }), {
      tagName: "DIV",
      isContentEditable: true,
      closest: (sel: string) => (sel.includes(".cm-content") ? {} : null),
    });
    const button = Object.assign(makeElement({ connected: true, disabled: false }), {
      tagName: "BUTTON",
      isContentEditable: false,
      closest: () => null,
    });

    expect(isEditableFocusTarget(input as unknown as HTMLElement)).toBe(true);
    expect(isEditableFocusTarget(editorContent as unknown as HTMLElement)).toBe(true);
    expect(isEditableFocusTarget(button as unknown as HTMLElement)).toBe(false);

    restoreFocusSafely(input as unknown as HTMLElement, { skipEditable: true });
    restoreFocusSafely(editorContent as unknown as HTMLElement, { skipEditable: true });
    restoreFocusSafely(button as unknown as HTMLElement, { skipEditable: true });

    expect(input.focus).not.toHaveBeenCalled();
    expect(editorContent.focus).not.toHaveBeenCalled();
    expect(button.focus).toHaveBeenCalledTimes(1);
  });

  it("closes registered top popovers before underlying dialogs on Escape and tryCloseTopDialog", () => {
    const { fakeWindow } = createFakeEnvironment();
    const dialogClose = vi.fn();
    const popoverCloseA = vi.fn();
    const popoverCloseB = vi.fn();

    const id = pushDialog({ getContainer: () => null, canClose: () => true, onClose: dialogClose });
    pushedIds.push(id);

    const unregA = registerTopPopover(() => {
      popoverCloseA();
      unregA();
    });
    const unregB = registerTopPopover(() => {
      popoverCloseB();
      unregB();
    });
    expect(getActiveDialogCount()).toBe(3);

    // Escape closes top-most popover B first
    const ev = makeKeyEvent("Escape");
    fakeWindow.dispatch("keydown", ev);
    expect(ev.preventDefault).toHaveBeenCalledTimes(1);
    expect(popoverCloseB).toHaveBeenCalledTimes(1);
    expect(popoverCloseA).not.toHaveBeenCalled();
    expect(dialogClose).not.toHaveBeenCalled();

    // tryCloseTopDialog closes remaining popover A before dialog
    expect(tryCloseTopDialog()).toBe(true);
    expect(popoverCloseA).toHaveBeenCalledTimes(1);
    expect(dialogClose).not.toHaveBeenCalled();

    // Next tryCloseTopDialog reaches the underlying dialog
    expect(tryCloseTopDialog()).toBe(true);
    expect(dialogClose).toHaveBeenCalledTimes(1);
    expect(closeTopPopover()).toBe(false);

    // closeAllPopovers closes any open popovers
    const p1 = vi.fn();
    const p2 = vi.fn();
    const u1 = registerTopPopover(() => {
      p1();
      u1();
    });
    const u2 = registerTopPopover(() => {
      p2();
      u2();
    });
    closeAllPopovers();
    expect(p1).toHaveBeenCalledTimes(1);
    expect(p2).toHaveBeenCalledTimes(1);
  });

  it("skips leaving dialogs when resolving active top dialog and count", () => {
    createFakeEnvironment();
    const bottomClose = vi.fn();
    const topClose = vi.fn();
    let topLeaving = true;

    const id1 = pushDialog({ getContainer: () => null, canClose: () => true, onClose: bottomClose });
    const id2 = pushDialog({
      getContainer: () => null,
      canClose: () => true,
      onClose: topClose,
      isLeaving: () => topLeaving,
    });
    pushedIds.push(id1, id2);

    expect(getActiveDialogCount()).toBe(1);
    expect(tryCloseTopDialog()).toBe(true);
    expect(topClose).not.toHaveBeenCalled();
    expect(bottomClose).toHaveBeenCalledTimes(1);

    topLeaving = false;
    expect(getActiveDialogCount()).toBe(2);
    expect(tryCloseTopDialog()).toBe(true);
    expect(topClose).toHaveBeenCalledTimes(1);
  });
});
