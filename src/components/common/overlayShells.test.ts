import { createCommentVNode, createRenderer, defineComponent, h, nextTick, ref } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import AppWorkflowShell from "@/components/common/AppWorkflowShell.vue";
import { getActiveDialogCount, tryCloseTopDialog } from "@/utils/dialogStack";

interface MiniNode {
  kind: "el" | "text" | "comment";
  tag?: string;
  text?: string;
  props: Record<string, unknown>;
  children: MiniNode[];
  parent: MiniNode | null;
  classList: {
    contains: (cls: string) => boolean;
  };
  contains: (target: unknown) => boolean;
  focus: ReturnType<typeof vi.fn>;
  querySelector: () => null;
  querySelectorAll: () => MiniNode[];
  getAttribute: (name: string) => string | null;
  isConnected: boolean;
  hidden: boolean;
  tabIndex: number;
}

function makeMiniNode(kind: MiniNode["kind"], tag?: string, text?: string): MiniNode {
  const node: MiniNode = {
    kind,
    tag,
    text,
    props: {},
    children: [],
    parent: null,
    isConnected: true,
    hidden: false,
    tabIndex: 0,
    classList: {
      contains(cls: string) {
        const raw = String(node.props.class ?? "");
        return raw.split(/\s+/).includes(cls);
      },
    },
    contains(target: unknown) {
      if (target === node) return true;
      return node.children.some((c) => c.contains(target));
    },
    focus: vi.fn(),
    querySelector: () => null,
    querySelectorAll: () => [],
    getAttribute(name: string) {
      const val = node.props[name];
      return val === undefined || val === null ? null : String(val);
    },
  };
  return node;
}

function findByClass(root: MiniNode, className: string): MiniNode | null {
  if (root.classList.contains(className)) return root;
  for (const child of root.children) {
    const found = findByClass(child, className);
    if (found) return found;
  }
  return null;
}

function createHeadlessMountHelper() {
  const listeners = new Map<string, Set<(event: unknown) => void>>();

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
  };

  vi.stubGlobal("window", fakeWindow);
  vi.stubGlobal("document", { activeElement: null });
  vi.stubGlobal("HTMLElement", Object);

  const renderer = createRenderer<MiniNode, MiniNode>({
    createElement: (type) => makeMiniNode("el", type),
    createText: (text) => makeMiniNode("text", undefined, text),
    createComment: (text) => makeMiniNode("comment", undefined, text),
    setText: (node, text) => {
      node.text = text;
    },
    setElementText: (node, text) => {
      node.children = [makeMiniNode("text", undefined, text)];
    },
    insert: (child, parent, anchor) => {
      child.parent = parent;
      const idx = anchor ? parent.children.indexOf(anchor) : -1;
      if (idx >= 0) {
        parent.children.splice(idx, 0, child);
      } else {
        parent.children.push(child);
      }
    },
    remove: (child) => {
      if (!child.parent) return;
      const idx = child.parent.children.indexOf(child);
      if (idx >= 0) child.parent.children.splice(idx, 1);
      child.parent = null;
    },
    parentNode: (node) => node.parent,
    nextSibling: (node) => {
      if (!node.parent) return null;
      const idx = node.parent.children.indexOf(node);
      return idx >= 0 ? (node.parent.children[idx + 1] ?? null) : null;
    },
    patchProp: (el, key, _prev, next) => {
      if (next === null || next === undefined) {
        delete el.props[key];
      } else {
        el.props[key] = next;
      }
    },
  });

  function mount(rootComponent: Parameters<typeof renderer.createApp>[0]) {
    const container = makeMiniNode("el", "div");
    const app = renderer.createApp(rootComponent);
    app.directive("backdrop-close", {});
    app.mount(container);
    return {
      container,
      unmount: () => app.unmount(),
    };
  }

  return { fakeWindow, mount };
}

function makeEscapeEvent() {
  let prevented = false;
  return {
    key: "Escape",
    shiftKey: false,
    get defaultPrevented() {
      return prevented;
    },
    preventDefault: vi.fn(() => {
      prevented = true;
    }),
  };
}

describe("AppDialogFrame & AppWorkflowShell runtime integration", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("AppDialogFrame omits footer for comment-only/empty slots and renders when footer has content", async () => {
    const { mount } = createHeadlessMountHelper();
    const showAction = ref(false);

    const Host = defineComponent({
      setup() {
        return () =>
          h(
            AppDialogFrame,
            { title: "测试弹窗" },
            {
              default: () => h("p", "正文"),
              footer: () => (showAction.value ? h("button", "确定") : createCommentVNode("v-if")),
            },
          );
      },
    });

    const mounted = mount(Host);
    await nextTick();
    expect(findByClass(mounted.container, "pk-dialog-foot")).toBeNull();

    showAction.value = true;
    await nextTick();
    expect(findByClass(mounted.container, "pk-dialog-foot")).not.toBeNull();

    mounted.unmount();
    expect(getActiveDialogCount()).toBe(0);
  });

  it("nested AppDialogFrame isolates Escape and tryCloseTopDialog to top-most dialog and honors closeDisabled", async () => {
    const { fakeWindow, mount } = createHeadlessMountHelper();
    const bottomClosed = vi.fn();
    const topClosed = vi.fn();
    const topOpen = ref(true);
    const topLocked = ref(true);

    const Host = defineComponent({
      setup() {
        return () =>
          h("div", [
            h(
              AppDialogFrame,
              { title: "底层弹窗", onClose: bottomClosed },
              { default: () => h("span", "bottom") },
            ),
            topOpen.value
              ? h(
                  AppDialogFrame,
                  {
                    title: "顶层确认弹窗",
                    closeDisabled: topLocked.value,
                    onClose: () => {
                      topClosed();
                      topOpen.value = false;
                    },
                  },
                  { default: () => h("span", "top") },
                )
              : null,
          ]);
      },
    });

    const mounted = mount(Host);
    await nextTick();
    expect(getActiveDialogCount()).toBe(2);

    // Locked top dialog blocks Escape and Android back without leaking to bottom
    const ev1 = makeEscapeEvent();
    fakeWindow.dispatch("keydown", ev1);
    expect(ev1.preventDefault).toHaveBeenCalledTimes(1);
    expect(topClosed).not.toHaveBeenCalled();
    expect(bottomClosed).not.toHaveBeenCalled();
    expect(tryCloseTopDialog()).toBe(true);
    expect(topClosed).not.toHaveBeenCalled();

    // Unlock top -> closes only top, leaves bottom intact
    topLocked.value = false;
    await nextTick();
    fakeWindow.dispatch("keydown", makeEscapeEvent());
    await nextTick();
    expect(topClosed).toHaveBeenCalledTimes(1);
    expect(bottomClosed).not.toHaveBeenCalled();
    expect(getActiveDialogCount()).toBe(1);

    // Next back press closes bottom
    expect(tryCloseTopDialog()).toBe(true);
    expect(bottomClosed).toHaveBeenCalledTimes(1);

    mounted.unmount();
    expect(getActiveDialogCount()).toBe(0);
  });

  it("AppWorkflowShell routes Escape & tryCloseTopDialog to back when customBack is true and locks when closeDisabled", async () => {
    const { fakeWindow, mount } = createHeadlessMountHelper();
    const onClose = vi.fn();
    const onBack = vi.fn();
    const customBack = ref(true);
    const closeDisabled = ref(false);

    const Host = defineComponent({
      setup() {
        return () =>
          h(
            AppWorkflowShell,
            {
              title: "历史快照",
              customBack: customBack.value,
              closeDisabled: closeDisabled.value,
              onClose,
              onBack,
            },
            { default: () => h("div", "body") },
          );
      },
    });

    const mounted = mount(Host);
    await nextTick();

    // Detail subpage active -> Escape triggers back, NOT close
    fakeWindow.dispatch("keydown", makeEscapeEvent());
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();

    // Android back also triggers back
    expect(tryCloseTopDialog()).toBe(true);
    expect(onBack).toHaveBeenCalledTimes(2);
    expect(onClose).not.toHaveBeenCalled();

    // Busy lock blocks back & close
    closeDisabled.value = true;
    await nextTick();
    expect(tryCloseTopDialog()).toBe(true);
    expect(onBack).toHaveBeenCalledTimes(2);
    expect(onClose).not.toHaveBeenCalled();

    // List level (customBack=false) -> Escape closes workflow
    closeDisabled.value = false;
    customBack.value = false;
    await nextTick();
    fakeWindow.dispatch("keydown", makeEscapeEvent());
    expect(onClose).toHaveBeenCalledTimes(1);

    mounted.unmount();
    expect(getActiveDialogCount()).toBe(0);
  });
});
