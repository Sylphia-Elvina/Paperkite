// @vitest-environment jsdom
import { defineComponent, h, nextTick, onBeforeUnmount, onMounted, ref, Transition } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, isTauriRuntime } from "@/api/tauri";
import MobileBottomSheet from "@/components/mobile/MobileBottomSheet.vue";
import MobileEntityPreviewSheet from "@/components/mobile/MobileEntityPreviewSheet.vue";
import MobileLeftDrawer from "@/components/mobile/MobileLeftDrawer.vue";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookMeta, EntityCard } from "@/types/models";
import {
  createComponentGlobal,
  createDeferred,
  createPointerEvent,
  createTestPinia,
  createTouchEvent,
  dispatchWindowKeydown,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import { popDialog, pushDialog, tryCloseTopDialog } from "@/utils/dialogStack";

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: vi.fn(() => false),
  api: {
    openExternalUrl: vi.fn().mockResolvedValue(undefined),
    copyChapterToClipboard: vi.fn().mockResolvedValue({ wordCount: 0 }),
  },
}));

vi.mock("@/utils/clipboard", () => ({
  writeClipboardText: vi.fn().mockResolvedValue(undefined),
}));

interface DetailStubControl {
  flushImpl: () => boolean | Promise<boolean>;
  flushCalls: number;
  moreMenuCalls: number;
  mountCount: number;
  unmountCount: number;
  mountedIds: string[];
  lastInstanceId: number | null;
}

function createDetailStubControl(): DetailStubControl {
  return {
    flushImpl: () => true,
    flushCalls: 0,
    moreMenuCalls: 0,
    mountCount: 0,
    unmountCount: 0,
    mountedIds: [],
    lastInstanceId: null,
  };
}

let entityControl: DetailStubControl;
let noteControl: DetailStubControl;
let outlineControl: DetailStubControl;
let nextStubInstanceId = 1;

function createDetailEditorStub(name: string, controlGetter: () => DetailStubControl, idProp: string) {
  return defineComponent({
    name,
    props: {
      entityId: { type: String, default: "" },
      noteId: { type: String, default: "" },
      scopeKey: { type: String, default: "" },
      scope: { type: Object, default: () => ({}) },
      title: { type: String, default: "" },
    },
    emits: ["saved", "deleted", "open-appearances", "open-snapshots"],
    setup(props, { expose }) {
      const instanceId = nextStubInstanceId++;
      const ctrl = controlGetter();
      onMounted(() => {
        ctrl.mountCount += 1;
        ctrl.lastInstanceId = instanceId;
        const propVal = (props as Record<string, unknown>)[idProp];
        ctrl.mountedIds.push(typeof propVal === "string" ? propVal : "");
      });
      onBeforeUnmount(() => {
        ctrl.unmountCount += 1;
      });
      expose({
        flushSave: async () => {
          ctrl.flushCalls += 1;
          return await ctrl.flushImpl();
        },
        openMoreMenu: () => {
          ctrl.moreMenuCalls += 1;
        },
      });
      return () =>
        h(
          "div",
          {
            class: `stub-${name}`,
            "data-instance-id": String(instanceId),
          },
          [
            h("button", { type: "button", class: `stub-${name}-focus` }, `${name}操作`),
            h("input", { type: "text", class: `stub-${name}-input` }),
          ],
        );
    },
  });
}

const EntityTabEditorStub = createDetailEditorStub("EntityTabEditor", () => entityControl, "entityId");
const NoteTabEditorStub = createDetailEditorStub("NoteTabEditor", () => noteControl, "noteId");
const OutlineTabEditorStub = createDetailEditorStub("OutlineTabEditor", () => outlineControl, "scopeKey");

const MobileDrawerChapterPreviewStub = defineComponent({
  name: "MobileDrawerChapterPreview",
  props: {
    chapterId: { type: String, required: true },
    readonly: { type: Boolean, default: false },
  },
  setup(props, { expose }) {
    expose({
      flushSave: async () => true,
      getSnapshotRequest: async () => ({
        bookId: "book-1",
        target: { chapter: { chapterId: props.chapterId } },
        title: "第一章",
      }),
    });
    return () =>
      h("div", { class: "stub-chapter-preview", "data-readonly": String(props.readonly) }, [
        h("button", { type: "button", class: "stub-chapter-focus" }, "预览操作"),
      ]);
  },
});

const CatalogSidebarStub = defineComponent({
  name: "CatalogSidebar",
  emits: ["open-conflict"],
  setup() {
    return () =>
      h("div", { class: "stub-catalog-sidebar" }, [
        h("button", { type: "button", class: "stub-catalog-btn" }, "第一章"),
        h("input", { type: "text", class: "stub-catalog-input" }),
        h("div", { class: "cm-editor" }, [
          h("div", { class: "cm-content", contenteditable: "true" }, "编辑区"),
        ]),
        h("div", { class: "stub-hscroll" }, [
          h("span", { class: "stub-hscroll-child" }, "横向滚动内容"),
        ]),
      ]);
  },
});

const simpleSidebarStub = (name: string) =>
  defineComponent({
    name,
    setup() {
      return () => h("div", { class: `stub-${name}` }, name);
    },
  });

function createDrawerStubs() {
  return {
    transition: false,
    CatalogSidebar: CatalogSidebarStub,
    EntityListSidebar: simpleSidebarStub("EntityListSidebar"),
    OutlineListSidebar: simpleSidebarStub("OutlineListSidebar"),
    NoteListSidebar: simpleSidebarStub("NoteListSidebar"),
    BookSearchSidebar: simpleSidebarStub("BookSearchSidebar"),
    EntityTabEditor: EntityTabEditorStub,
    OutlineTabEditor: OutlineTabEditorStub,
    NoteTabEditor: NoteTabEditorStub,
    MobileDrawerChapterPreview: MobileDrawerChapterPreviewStub,
  };
}

function makeBook(): BookMeta {
  return {
    schemaVersion: 1,
    id: "book-1",
    title: "测试作品",
    author: "作者甲",
    summary: "测试简介",
    status: "ongoing",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    volumes: [
      { id: "vol-1", title: "第一卷", order: 0, collapsed: false },
      { id: "vol-2", title: "第二卷", order: 1, collapsed: false },
    ],
    chapters: [
      {
        id: "ch-1",
        volumeId: "vol-1",
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 1200,
        updatedAt: "2026-01-01T00:00:00Z",
        hasConflict: false,
      },
    ],
    bookOutlines: [
      { id: "out-1", title: "总纲", order: 0, updatedAt: "2026-01-01T00:00:00Z" },
    ],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
}

function makeEntity(overrides: Partial<EntityCard> = {}): EntityCard {
  return {
    schemaVersion: 1,
    id: "ent-1",
    name: "角色甲",
    icon: "user",
    aliases: ["甲哥", "小甲"],
    highlightEnabled: true,
    colorToken: "character",
    summaryFields: [
      { label: "身份", value: "测试宗门弟子" },
      { label: "武器", value: "长剑" },
    ],
    detailMarkdown: "性格**沉稳**。\n\n[安全链接](https://example.com/lore)",
    tags: ["主角", "剑修"],
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    extensions: {},
    ...overrides,
  };
}

function seedWorkspace(ws: ReturnType<typeof useWorkspaceStore>) {
  ws.currentBook = makeBook();
  ws.currentChapterId = "ch-1";
  ws.chapterContent = "角色甲手持长剑来到山门前。";
  ws.entities = [makeEntity(), makeEntity({ id: "ent-2", name: "角色乙", aliases: ["乙兄"] })];
  ws.bookNotes = [
    {
      schemaVersion: 1,
      id: "note-1",
      scope: "book",
      bookId: "book-1",
      title: "灵感一",
      tags: [],
      content: "第一条笔记",
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: "2026-01-01T00:00:00Z",
      extensions: {},
    },
    {
      schemaVersion: 1,
      id: "note-2",
      scope: "book",
      bookId: "book-1",
      title: "灵感二",
      tags: [],
      content: "第二条笔记",
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: "2026-01-01T00:00:00Z",
      extensions: {},
    },
  ];
}

function dispatchBackdropClick(mask: Element) {
  mask.dispatchEvent(createPointerEvent("pointerdown", { pointerType: "mouse", button: 0 }));
  mask.dispatchEvent(createPointerEvent("pointerup", { pointerType: "mouse", button: 0 }));
  mask.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
}

function dispatchTouchBackdropTap(mask: Element) {
  mask.dispatchEvent(
    createPointerEvent("pointerdown", {
      pointerType: "touch",
      button: 0,
      pointerId: 2,
      clientX: 20,
      clientY: 20,
    }),
  );
  mask.dispatchEvent(
    createPointerEvent("pointerup", {
      pointerType: "touch",
      button: 0,
      pointerId: 2,
      clientX: 20,
      clientY: 20,
    }),
  );
}

function dispatchPanelToMaskDrag(
  panel: Element,
  mask: Element,
  pointerType: "mouse" | "touch" = "mouse",
) {
  const pointerId = pointerType === "touch" ? 2 : 1;
  panel.dispatchEvent(
    createPointerEvent("pointerdown", {
      pointerType,
      button: 0,
      pointerId,
      clientX: 120,
      clientY: 120,
    }),
  );
  mask.dispatchEvent(
    createPointerEvent("pointerup", {
      pointerType,
      button: 0,
      pointerId,
      clientX: 20,
      clientY: 20,
    }),
  );
  mask.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
}

async function swipeLeftAndAssertNoOffset(
  target: Element,
  panelEl: HTMLElement,
  startX = 220,
  endX = 110,
  y = 200,
) {
  target.dispatchEvent(createTouchEvent("touchstart", [{ clientX: startX, clientY: y }]));
  target.dispatchEvent(createTouchEvent("touchmove", [{ clientX: endX, clientY: y }]));
  await nextTick();
  expect(panelEl.style.transform).toBe("");
  target.dispatchEvent(
    createTouchEvent("touchend", [], { changedTouches: [{ clientX: endX, clientY: y }] }),
  );
}

function createOutsideFocusHost() {
  const input = document.createElement("input");
  input.type = "text";
  input.className = "outside-input";

  const cmEditor = document.createElement("div");
  cmEditor.className = "cm-editor";
  const cmContent = document.createElement("div");
  cmContent.className = "cm-content";
  cmContent.setAttribute("contenteditable", "true");
  cmContent.tabIndex = 0;
  cmEditor.appendChild(cmContent);

  const button = document.createElement("button");
  button.type = "button";
  button.className = "outside-button";
  button.textContent = "触发按钮";

  document.body.append(input, cmEditor, button);
  return { input, cmEditor, cmContent, button };
}

describe("Mobile swipe sheets integration", () => {
  const wrappers: Array<VueWrapper<any>> = [];

  function track<T extends VueWrapper<any>>(w: T): T {
    wrappers.push(w);
    return w;
  }

  function unmountTracked(w: VueWrapper<any>) {
    w.unmount();
    const idx = wrappers.indexOf(w);
    if (idx >= 0) wrappers.splice(idx, 1);
  }

  beforeEach(() => {
    entityControl = createDetailStubControl();
    noteControl = createDetailStubControl();
    outlineControl = createDetailStubControl();
    nextStubInstanceId = 1;
    vi.mocked(isTauriRuntime).mockReturnValue(false);
    vi.mocked(api.openExternalUrl).mockClear();
    resetDialogEnvironment();
  });

  afterEach(() => {
    while (wrappers.length > 0) {
      wrappers.pop()?.unmount();
    }
    const activeDialogs = getActiveDialogCount();
    vi.restoreAllMocks();
    resetDialogEnvironment();
    expect(activeDialogs).toBe(0);
  });

  describe("MobileLeftDrawer lifecycle, back stack & flush guards", () => {
    it("pushes/pops dialogStack on open/close and leaves zero entries on unmount", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );
      expect(getActiveDialogCount()).toBe(0);

      ui.openMobileLeftDrawer("catalog");
      await nextTick();
      expect(getActiveDialogCount()).toBe(1);
      expect(wrapper.find(".mobile-drawer-mask").exists()).toBe(true);

      ui.closeMobileLeftDrawer();
      await nextTick();
      expect(getActiveDialogCount()).toBe(0);

      ui.openMobileLeftDrawer("catalog");
      await nextTick();
      expect(getActiveDialogCount()).toBe(1);

      unmountTracked(wrapper);
      expect(getActiveDialogCount()).toBe(0);
    });

    it("handles Escape/tryCloseTopDialog as back-then-close while backdrop click closes entire drawer", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();

      dispatchWindowKeydown("Escape");
      await flushPromises();
      await nextTick();
      expect(entityControl.flushCalls).toBe(1);
      expect(ui.mobileLeftDetail).toBeNull();
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      ui.openMobileLeftDetail({ kind: "entity-appearances", id: "ent-1", name: "角色甲" });
      await nextTick();
      expect(tryCloseTopDialog()).toBe(true);
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent-1" });
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      expect(tryCloseTopDialog()).toBe(true);
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDetail).toBeNull();
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      dispatchWindowKeydown("Escape");
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(false);

      // Re-open with detail active -> backdrop click flushes and closes drawer while remembering detail
      ui.openMobileLeftDetail({ kind: "note", id: "note-1" });
      await nextTick();
      dispatchBackdropClick(wrapper.find(".mobile-drawer-mask").element);
      await flushPromises();
      await nextTick();
      expect(noteControl.flushCalls).toBe(1);
      expect(ui.mobileLeftDrawerOpen).toBe(false);
      expect(ui.mobileLeftDetail).toEqual({ kind: "note", id: "note-1" });
    });

    it("dismisses drawer on swipe-left past threshold and verifies @after-leave resetDrawerSwipe binding", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const CaptureTransitionStub = defineComponent({
        name: "Transition",
        props: { name: { type: String, default: "" } },
        emits: ["after-leave"],
        setup(_, { slots }) {
          return () => slots.default?.();
        },
      });

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, {
            stubs: { ...createDrawerStubs(), transition: CaptureTransitionStub },
          }),
          attachTo: document.body,
        }),
      );

      ui.openMobileLeftDrawer("catalog");
      await nextTick();
      const panelEl = wrapper.find(".mobile-left-drawer").element as HTMLElement;

      // Drag left past 54px dismiss threshold
      panelEl.dispatchEvent(createTouchEvent("touchstart", [{ clientX: 240, clientY: 160 }]));
      panelEl.dispatchEvent(createTouchEvent("touchmove", [{ clientX: 160, clientY: 160 }]));
      await nextTick();
      expect(panelEl.style.transform).toContain("translate3d(-80px, 0px, 0px)");

      // Explicitly emit after-leave on CaptureTransitionStub to verify template @after-leave="resetDrawerSwipe" binding
      const drawerTransition = wrapper
        .findAllComponents(CaptureTransitionStub)
        .find((c) => c.props("name") === "pk-drawer-left");
      expect(drawerTransition).toBeDefined();
      drawerTransition!.vm.$emit("after-leave");
      await nextTick();
      expect(panelEl.style.transform).toBe("");

      // Drag again past threshold and release to dismiss drawer
      panelEl.dispatchEvent(createTouchEvent("touchstart", [{ clientX: 240, clientY: 160 }]));
      panelEl.dispatchEvent(createTouchEvent("touchmove", [{ clientX: 160, clientY: 160 }]));
      await nextTick();
      expect(panelEl.style.transform).toContain("translate3d(-80px, 0px, 0px)");

      panelEl.dispatchEvent(
        createTouchEvent("touchend", [], { changedTouches: [{ clientX: 160, clientY: 160 }] }),
      );
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(false);
    });

    it("ignores swipe-left starting in detail overlay, input, .cm-editor, or horizontally scrolled ancestor", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      ui.openMobileLeftDrawer("catalog");
      await nextTick();
      const panelEl = wrapper.find(".mobile-left-drawer").element as HTMLElement;

      // 1) input
      await swipeLeftAndAssertNoOffset(wrapper.find(".stub-catalog-input").element, panelEl);
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      // 2) .cm-editor / .cm-content
      await swipeLeftAndAssertNoOffset(wrapper.find(".cm-content").element, panelEl);
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      // 3) horizontally scrolled ancestor
      const hscrollEl = wrapper.find(".stub-hscroll").element as HTMLElement;
      Object.defineProperty(hscrollEl, "scrollWidth", { value: 400, configurable: true });
      Object.defineProperty(hscrollEl, "clientWidth", { value: 160, configurable: true });
      Object.defineProperty(hscrollEl, "scrollLeft", { value: 48, configurable: true });
      await swipeLeftAndAssertNoOffset(wrapper.find(".stub-hscroll-child").element, panelEl);
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      // 4) detail overlay open
      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();
      await swipeLeftAndAssertNoOffset(wrapper.find(".drawer-detail-overlay").element, panelEl);
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent-1" });
    });

    it("blocks close/back/tab switch when flushSave returns false and resets swipe offset", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      entityControl.flushImpl = () => false;

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();

      // Back button blocked
      await wrapper.find(".drawer-back-btn").trigger("click");
      await flushPromises();
      expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent-1" });
      expect(entityControl.flushCalls).toBe(1);

      // Tool tab switch blocked
      const tabs = wrapper.findAll(".drawer-tool-tab");
      await tabs[2].trigger("click");
      await flushPromises();
      expect(ui.bookLeftTool).toBe("entities");
      expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent-1" });
      expect(entityControl.flushCalls).toBe(2);

      // Backdrop close blocked
      dispatchBackdropClick(wrapper.find(".mobile-drawer-mask").element);
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(entityControl.flushCalls).toBe(3);

      // Swipe close also blocked (start swipe on list, open detail before touchend so
      // handleCloseDrawer runs flushSave -> false -> resetDrawerSwipe)
      ui.mobileLeftDetail = null;
      await nextTick();
      const panelEl = wrapper.find(".mobile-left-drawer").element as HTMLElement;
      panelEl.dispatchEvent(createTouchEvent("touchstart", [{ clientX: 240, clientY: 160 }]));
      panelEl.dispatchEvent(createTouchEvent("touchmove", [{ clientX: 140, clientY: 160 }]));
      await nextTick();
      expect(panelEl.style.transform).toContain("translate3d(-100px, 0px, 0px)");

      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();
      panelEl.dispatchEvent(
        createTouchEvent("touchend", [], { changedTouches: [{ clientX: 140, clientY: 160 }] }),
      );
      await flushPromises();
      await nextTick();

      expect(entityControl.flushCalls).toBe(4);
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(panelEl.style.transform).toBe("");
    });

    it("ignores backdrop click while leaving and resets swipe offset when flushSave rejects", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      // Leaving state ignores backdrop click without re-entering handleCloseDrawer
      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();
      const maskEl = wrapper.find(".mobile-drawer-mask").element;
      maskEl.classList.add("pk-drawer-left-leave-active");
      dispatchBackdropClick(maskEl);
      await flushPromises();
      expect(entityControl.flushCalls).toBe(0);
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      maskEl.classList.remove("pk-drawer-left-leave-active");

      // Swipe-left close when flushSave rejects resets transform and avoids unhandled rejection
      entityControl.flushImpl = () => Promise.reject(new Error("flush boom"));
      ui.mobileLeftDetail = null;
      await nextTick();
      const panelEl = wrapper.find(".mobile-left-drawer").element as HTMLElement;
      panelEl.dispatchEvent(createTouchEvent("touchstart", [{ clientX: 240, clientY: 160 }]));
      panelEl.dispatchEvent(createTouchEvent("touchmove", [{ clientX: 140, clientY: 160 }]));
      await nextTick();
      expect(panelEl.style.transform).toContain("translate3d(-100px, 0px, 0px)");

      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();
      panelEl.dispatchEvent(
        createTouchEvent("touchend", [], { changedTouches: [{ clientX: 140, clientY: 160 }] }),
      );
      await flushPromises();
      await nextTick();

      expect(entityControl.flushCalls).toBe(1);
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(panelEl.style.transform).toBe("");

      // Lock must be released after rejection
      entityControl.flushImpl = () => true;
      dispatchBackdropClick(maskEl);
      await flushPromises();
      await nextTick();
      expect(entityControl.flushCalls).toBe(2);
      expect(ui.mobileLeftDrawerOpen).toBe(false);
    });

    it("guards concurrent close/back/tab switches with drawerNavBusy lock", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const deferred = createDeferred<boolean>();
      entityControl.flushImpl = () => deferred.promise;

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();

      // Fire close, back, tab switch, and another backdrop click while flush is pending
      dispatchBackdropClick(wrapper.find(".mobile-drawer-mask").element);
      await wrapper.find(".drawer-back-btn").trigger("click");
      await wrapper.findAll(".drawer-tool-tab")[3].trigger("click");
      dispatchWindowKeydown("Escape");
      await nextTick();

      expect(entityControl.flushCalls).toBe(1);
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent-1" });
      expect(ui.bookLeftTool).toBe("entities");

      deferred.resolve(true);
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(false);

      // Lock must be released so subsequent tab switches and closes work normally
      entityControl.flushImpl = () => true;
      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      await nextTick();
      await wrapper.findAll(".drawer-tool-tab")[3].trigger("click");
      await flushPromises();
      await nextTick();
      expect(entityControl.flushCalls).toBe(2);
      expect(ui.bookLeftTool).toBe("notes");
      expect(ui.mobileLeftDetail).toBeNull();

      dispatchBackdropClick(wrapper.find(".mobile-drawer-mask").element);
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(false);
    });

    it("preserves editor instance key on 'new' -> saved id promotion and recreates when switching to another id", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      // Entity: new -> ent-1 keeps same instance, ent-1 -> ent-2 recreates
      ui.openMobileLeftDetail({ kind: "entity", id: "new" });
      await nextTick();
      const entEditor = wrapper.findComponent(EntityTabEditorStub);
      const initialEntInstance = entEditor.attributes("data-instance-id");
      expect(entityControl.mountCount).toBe(1);
      expect(entityControl.unmountCount).toBe(0);

      entEditor.vm.$emit("saved", "ent-1");
      await nextTick();
      expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent-1" });
      expect(wrapper.findComponent(EntityTabEditorStub).attributes("data-instance-id")).toBe(
        initialEntInstance,
      );
      expect(entityControl.mountCount).toBe(1);
      expect(entityControl.unmountCount).toBe(0);

      ui.openMobileLeftDetail({ kind: "entity", id: "ent-2" });
      await nextTick();
      expect(entityControl.mountCount).toBe(2);
      expect(entityControl.unmountCount).toBe(1);
      expect(wrapper.findComponent(EntityTabEditorStub).attributes("data-instance-id")).not.toBe(
        initialEntInstance,
      );

      // Note: new -> note-1 keeps same instance, note-1 -> note-2 recreates
      ui.openMobileLeftDetail({ kind: "note", id: "new" });
      await nextTick();
      const noteEditor = wrapper.findComponent(NoteTabEditorStub);
      const initialNoteInstance = noteEditor.attributes("data-instance-id");
      expect(noteControl.mountCount).toBe(1);
      expect(noteControl.unmountCount).toBe(0);

      noteEditor.vm.$emit("saved", "note-1");
      await nextTick();
      expect(ui.mobileLeftDetail).toEqual({ kind: "note", id: "note-1" });
      expect(wrapper.findComponent(NoteTabEditorStub).attributes("data-instance-id")).toBe(
        initialNoteInstance,
      );
      expect(noteControl.mountCount).toBe(1);
      expect(noteControl.unmountCount).toBe(0);

      ui.openMobileLeftDetail({ kind: "note", id: "note-2" });
      await nextTick();
      expect(noteControl.mountCount).toBe(2);
      expect(noteControl.unmountCount).toBe(1);
      expect(wrapper.findComponent(NoteTabEditorStub).attributes("data-instance-id")).not.toBe(
        initialNoteInstance,
      );
    });

    it("restores remembered note detail when reopening drawer after backdrop close", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      ui.openMobileLeftDetail({ kind: "note", id: "note-1" });
      await nextTick();
      expect(wrapper.findComponent(NoteTabEditorStub).exists()).toBe(true);
      expect(wrapper.findComponent(NoteTabEditorStub).props("noteId")).toBe("note-1");

      // Backdrop close keeps remembered detail
      dispatchBackdropClick(wrapper.find(".mobile-drawer-mask").element);
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(false);
      expect(ui.mobileLeftDetail).toEqual({ kind: "note", id: "note-1" });

      // Reopening drawer restores NoteTabEditor on note-1
      ui.openMobileLeftDrawer();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(wrapper.findComponent(NoteTabEditorStub).exists()).toBe(true);
      expect(wrapper.findComponent(NoteTabEditorStub).props("noteId")).toBe("note-1");
    });

    it("clears remembered detail on two-step Escape so reopening lands on list view", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      // Open note-1 and dismiss via backdrop first to confirm memory persists
      ui.openMobileLeftDetail({ kind: "note", id: "note-1" });
      await nextTick();
      dispatchBackdropClick(wrapper.find(".mobile-drawer-mask").element);
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDetail).toEqual({ kind: "note", id: "note-1" });

      ui.openMobileLeftDrawer();
      await nextTick();
      expect(wrapper.findComponent(NoteTabEditorStub).exists()).toBe(true);

      // First Escape pops back to list and clears detail memory
      dispatchWindowKeydown("Escape");
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(ui.mobileLeftDetail).toBeNull();
      expect(wrapper.findComponent(NoteTabEditorStub).exists()).toBe(false);

      // Second Escape closes drawer
      dispatchWindowKeydown("Escape");
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(false);
      expect(ui.mobileLeftDetail).toBeNull();

      // Reopening lands on the list view
      ui.openMobileLeftDrawer();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(ui.mobileLeftDetail).toBeNull();
      expect(wrapper.findComponent(NoteTabEditorStub).exists()).toBe(false);
    });

    it("blocks catalog open-conflict when drawer detail flushSave fails, and closes before emitting when it succeeds", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const wrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );

      // Keep entity detail open while switching list view behind overlay to catalog
      ui.openMobileLeftDetail({ kind: "entity", id: "ent-1" });
      ui.bookLeftTool = "catalog";
      await nextTick();

      entityControl.flushImpl = () => false;
      const catalogStub = wrapper.findComponent(CatalogSidebarStub);
      expect(catalogStub.exists()).toBe(true);
      catalogStub.vm.$emit("open-conflict", "ch-1");
      await flushPromises();
      await nextTick();

      expect(entityControl.flushCalls).toBe(1);
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      expect(wrapper.emitted("open-conflict")).toBeUndefined();

      // Verify drawer closes before emitting open-conflict once flush succeeds
      let drawerOpenAtEmit: boolean | null = null;
      const orderWrapper = track(
        mount(MobileLeftDrawer, {
          props: {
            onOpenConflict: () => {
              drawerOpenAtEmit = ui.mobileLeftDrawerOpen;
            },
          },
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );
      unmountTracked(wrapper);
      await nextTick();

      entityControl.flushImpl = () => true;
      entityControl.flushCalls = 0;
      orderWrapper.findComponent(CatalogSidebarStub).vm.$emit("open-conflict", "ch-1");
      await flushPromises();
      await nextTick();

      expect(entityControl.flushCalls).toBe(1);
      expect(drawerOpenAtEmit).toBe(false);
      expect(ui.mobileLeftDrawerOpen).toBe(false);
    });
  });

  describe("MobileBottomSheet privacy subpage & leaving guard", () => {
    it("routes Escape, tryCloseTopDialog, and backdrop click from privacy subpage back to root before emitting close", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);
      ui.mobileBottomSheetSubpage = "privacy";

      const wrapper = track(
        mount(MobileBottomSheet, {
          props: { docKind: "chapter", docWordCount: 1200, docContent: ws.chapterContent },
          global: createComponentGlobal(pinia, { stubs: { transition: false } }),
          attachTo: document.body,
        }),
      );
      await nextTick();

      // Escape: privacy -> root
      dispatchWindowKeydown("Escape");
      await nextTick();
      expect(ui.mobileBottomSheetSubpage).toBe("root");
      expect(wrapper.emitted("close")).toBeUndefined();

      // tryCloseTopDialog: privacy -> root
      ui.mobileBottomSheetSubpage = "privacy";
      await nextTick();
      expect(tryCloseTopDialog()).toBe(true);
      await nextTick();
      expect(ui.mobileBottomSheetSubpage).toBe("root");
      expect(wrapper.emitted("close")).toBeUndefined();

      // Backdrop click: privacy -> root
      ui.mobileBottomSheetSubpage = "privacy";
      await nextTick();
      dispatchBackdropClick(wrapper.find(".pk-sheet-mask").element);
      await nextTick();
      expect(ui.mobileBottomSheetSubpage).toBe("root");
      expect(wrapper.emitted("close")).toBeUndefined();

      // Root level: Escape emits close
      dispatchWindowKeydown("Escape");
      await nextTick();
      expect(wrapper.emitted("close")).toHaveLength(1);
    });

    it("ignores repeated backdrop click & tryCloseTopDialog during leave transition without blocking lower stack entries", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      const lowerClosed = vi.fn();
      const lowerDialogId = pushDialog({
        getContainer: () => null,
        canClose: () => true,
        onClose: lowerClosed,
      });

      const showSheet = ref(true);
      const onClose = vi.fn();
      const Host = defineComponent({
        setup() {
          return () =>
            h(Transition, { name: "pk-sheet-up" }, () =>
              showSheet.value
                ? h(MobileBottomSheet, {
                    docKind: "chapter",
                    docWordCount: 1200,
                    docContent: ws.chapterContent,
                    onClose,
                  })
                : null,
            );
        },
      });

      try {
        const wrapper = track(
          mount(Host, {
            global: createComponentGlobal(pinia, { stubs: { transition: false } }),
            attachTo: document.body,
          }),
        );
        await nextTick();
        expect(getActiveDialogCount()).toBe(2);

        const maskEl = wrapper.find(".pk-sheet-mask").element;
        maskEl.classList.add("pk-sheet-up-leave-active");

        expect(getActiveDialogCount()).toBe(1);
        dispatchBackdropClick(maskEl);
        expect(onClose).not.toHaveBeenCalled();

        // Pull-down gesture past dismiss threshold is also ignored while leaving
        const handleBarEl = wrapper.find(".pk-sheet-handle-bar").element;
        handleBarEl.dispatchEvent(createTouchEvent("touchstart", [{ clientX: 180, clientY: 100 }]));
        handleBarEl.dispatchEvent(createTouchEvent("touchmove", [{ clientX: 180, clientY: 700 }]));
        handleBarEl.dispatchEvent(
          createTouchEvent("touchend", [], { changedTouches: [{ clientX: 180, clientY: 700 }] }),
        );
        expect(onClose).not.toHaveBeenCalled();

        expect(tryCloseTopDialog()).toBe(true);
        expect(onClose).not.toHaveBeenCalled();
        expect(lowerClosed).toHaveBeenCalledTimes(1);
      } finally {
        popDialog(lowerDialogId);
      }
    });
  });

  describe("MobileEntityPreviewSheet rendering & actions", () => {
    it("highlights matched alias, renders tags/summary/markdown, intercepts links, skips focus restore on edit, and ignores leaving closes", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      ui.isMobileViewport = true;

      const { button } = createOutsideFocusHost();
      button.focus();
      expect(document.activeElement).toBe(button);

      const card = makeEntity({
        detailMarkdown: [
          "包含**重点**。",
          "",
          "<script>window.__xss = 1;</script>",
          '<img src="x" onerror="alert(1)" />',
          "",
          "[好链](https://example.com/safe)",
          "[脚本链](javascript:alert(1))",
          "[明文链](http://example.com/insecure)",
        ].join("\n"),
      });

      const lowerClosed = vi.fn();
      const lowerDialogId = pushDialog({
        getContainer: () => null,
        canClose: () => true,
        onClose: lowerClosed,
      });

      const showPreview = ref(true);
      const matchedTerm = ref("甲哥");
      const emittedClose: unknown[] = [];
      const emittedEdit: string[] = [];

      const Host = defineComponent({
        setup() {
          return () =>
            showPreview.value
              ? h(MobileEntityPreviewSheet, {
                  card,
                  matchedTerm: matchedTerm.value,
                  onClose: () => emittedClose.push(true),
                  onEdit: (id: string) => emittedEdit.push(id),
                })
              : null;
        },
      });

      try {
        const wrapper = track(
          mount(Host, {
            global: createComponentGlobal(pinia, { stubs: { transition: false } }),
            attachTo: document.body,
          }),
        );
        await nextTick();
        expect(getActiveDialogCount()).toBe(2);

        // Matched alias highlighted while other alias is not
        let aliasChips = wrapper.findAll(".alias-chip");
        expect(aliasChips).toHaveLength(2);
        expect(aliasChips[0].text()).toBe("甲哥");
        expect(aliasChips[0].classes()).toContain("is-matched");
        expect(aliasChips[1].text()).toBe("小甲");
        expect(aliasChips[1].classes()).not.toContain("is-matched");

        // When matchedTerm equals card.name, no alias chip is highlighted
        matchedTerm.value = card.name;
        await nextTick();
        aliasChips = wrapper.findAll(".alias-chip");
        expect(aliasChips.every((chip) => !chip.classes().includes("is-matched"))).toBe(true);

        // Tags & summary fields
        expect(wrapper.findAll(".tag-pill").map((n) => n.text())).toEqual(["主角", "剑修"]);
        const summaryItems = wrapper.findAll(".summary-item");
        expect(summaryItems).toHaveLength(2);
        expect(summaryItems[0].text()).toContain("身份");
        expect(summaryItems[0].text()).toContain("测试宗门弟子");
        expect(summaryItems[1].text()).toContain("武器");
        expect(summaryItems[1].text()).toContain("长剑");

        // Rendered markdown sanitized by real DOMPurify in jsdom
        const md = wrapper.find(".pk-markdown");
        expect(md.find("strong").text()).toBe("重点");
        expect(md.find("script").exists()).toBe(false);
        expect(md.find("img").exists()).toBe(false);
        expect(md.html()).not.toContain("onerror");

        const links = md.findAll("a");
        expect(links).toHaveLength(3);
        const goodLink = links[0];
        expect(goodLink.attributes("href")).toBe("https://example.com/safe");
        expect(goodLink.attributes("rel")).toBe("noopener noreferrer");
        expect(goodLink.attributes("target")).toBe("_blank");

        const jsLink = links[1];
        const httpLink = links[2];
        expect(jsLink.attributes("href")).toBeUndefined();
        expect(jsLink.attributes("rel")).toBeUndefined();
        expect(jsLink.attributes("target")).toBeUndefined();
        expect(httpLink.attributes("href")).toBeUndefined();
        expect(httpLink.attributes("rel")).toBeUndefined();
        expect(httpLink.attributes("target")).toBeUndefined();

        // Click interception with Tauri runtime active: safe link forwards, unsafe links do not
        vi.mocked(isTauriRuntime).mockReturnValue(true);
        try {
          const goodClick = new MouseEvent("click", { bubbles: true, cancelable: true });
          goodLink.element.dispatchEvent(goodClick);
          expect(goodClick.defaultPrevented).toBe(true);
          expect(api.openExternalUrl).toHaveBeenCalledTimes(1);
          expect(api.openExternalUrl).toHaveBeenCalledWith("https://example.com/safe");

          vi.mocked(api.openExternalUrl).mockClear();
          for (const unsafeLink of [jsLink, httpLink]) {
            const unsafeClick = new MouseEvent("click", { bubbles: true, cancelable: true });
            unsafeLink.element.dispatchEvent(unsafeClick);
            expect(unsafeClick.defaultPrevented).toBe(true);
          }
          expect(api.openExternalUrl).not.toHaveBeenCalled();
        } finally {
          vi.mocked(isTauriRuntime).mockReturnValue(false);
        }

        // Leaving state ignores repeated close & lets lower dialog receive back action
        const maskEl = wrapper.find(".preview-sheet-mask").element;
        maskEl.classList.add("pk-sheet-up-leave-active");
        expect(getActiveDialogCount()).toBe(1);
        dispatchBackdropClick(maskEl);
        expect(emittedClose).toHaveLength(0);

        // Pull-down gesture past dismiss threshold is also ignored while leaving
        const headEl = wrapper.find(".preview-sheet-head").element;
        headEl.dispatchEvent(createTouchEvent("touchstart", [{ clientX: 180, clientY: 100 }]));
        headEl.dispatchEvent(createTouchEvent("touchmove", [{ clientX: 180, clientY: 220 }]));
        headEl.dispatchEvent(
          createTouchEvent("touchend", [], { changedTouches: [{ clientX: 180, clientY: 220 }] }),
        );
        expect(emittedClose).toHaveLength(0);

        expect(tryCloseTopDialog()).toBe(true);
        expect(lowerClosed).toHaveBeenCalledTimes(1);
        expect(emittedClose).toHaveLength(0);
        maskEl.classList.remove("pk-sheet-up-leave-active");

        // Click edit emits edit(card.id) and skips focus restore when closed via v-if
        const editBtn = wrapper.find(".edit-btn");
        (editBtn.element as HTMLButtonElement).focus();
        expect(document.activeElement).toBe(editBtn.element);
        await editBtn.trigger("click");
        expect(emittedEdit).toEqual(["ent-1"]);

        showPreview.value = false;
        await nextTick();
        expect(document.activeElement).not.toBe(button);
      } finally {
        popDialog(lowerDialogId);
      }
    });
  });

  describe("Cross-sheet contracts", () => {
    it("closes nested AppDialogPortal modals strictly before drawer/sheet subpages and root", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      const ctxMenu = useContextMenuStore(pinia);
      seedWorkspace(ws);

      // 1) MobileLeftDrawer -> chapter detail -> MoveToVolumeModal
      const drawerWrapper = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );
      ui.openMobileLeftDetail({ kind: "chapter", chapterId: "ch-1" });
      await nextTick();
      await drawerWrapper.find(".drawer-more-btn").trigger("click");
      const moveItem = ctxMenu.menu?.items.find((i) => i.type !== "divider" && i.id === "drawer-ch-move");
      expect(moveItem && moveItem.type !== "divider").toBe(true);
      if (moveItem && moveItem.type !== "divider") {
        await moveItem.action();
      }
      ctxMenu.close();
      await nextTick();

      expect(getActiveDialogCount()).toBe(2);
      expect(document.body.textContent).toContain("移至分卷");

      dispatchWindowKeydown("Escape");
      await nextTick();
      expect(getActiveDialogCount()).toBe(1);
      expect(ui.mobileLeftDetail).toEqual({ kind: "chapter", chapterId: "ch-1" });
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      expect(tryCloseTopDialog()).toBe(true);
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDetail).toBeNull();
      expect(ui.mobileLeftDrawerOpen).toBe(true);

      dispatchWindowKeydown("Escape");
      await flushPromises();
      await nextTick();
      expect(ui.mobileLeftDrawerOpen).toBe(false);
      expect(getActiveDialogCount()).toBe(0);

      unmountTracked(drawerWrapper);

      // 2) MobileBottomSheet -> QuickToolsConfigModal, then privacy subpage -> root -> close
      ui.bookRightTab = "general";
      ui.mobileBottomSheetSubpage = "root";
      const sheetWrapper = track(
        mount(MobileBottomSheet, {
          props: { docKind: "chapter", docWordCount: 1200, docContent: ws.chapterContent },
          global: createComponentGlobal(pinia, { stubs: { transition: false } }),
          attachTo: document.body,
        }),
      );
      await nextTick();
      await sheetWrapper.find(".reset-link").trigger("click");
      await nextTick();
      expect(getActiveDialogCount()).toBe(2);
      expect(document.body.textContent).toContain("自定义常用功能");

      // First Escape closes QuickToolsConfigModal only
      dispatchWindowKeydown("Escape");
      await nextTick();
      expect(getActiveDialogCount()).toBe(1);
      expect(sheetWrapper.emitted("close")).toBeUndefined();

      // Enter privacy subpage from root, then back returns to root before closing
      ui.mobileBottomSheetSubpage = "privacy";
      await nextTick();
      expect(tryCloseTopDialog()).toBe(true);
      await nextTick();
      expect(ui.mobileBottomSheetSubpage).toBe("root");
      expect(sheetWrapper.emitted("close")).toBeUndefined();

      // Final Escape emits close
      dispatchWindowKeydown("Escape");
      await nextTick();
      expect(sheetWrapper.emitted("close")).toHaveLength(1);
    });

    it("prevents accidental close when pointerdown starts inside panel and ends on mask across all three sheets", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);

      // MobileLeftDrawer
      const drawer = track(
        mount(MobileLeftDrawer, {
          global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
          attachTo: document.body,
        }),
      );
      ui.openMobileLeftDrawer("catalog");
      await nextTick();
      dispatchPanelToMaskDrag(
        drawer.find(".mobile-left-drawer").element,
        drawer.find(".mobile-drawer-mask").element,
        "mouse",
      );
      dispatchPanelToMaskDrag(
        drawer.find(".mobile-left-drawer").element,
        drawer.find(".mobile-drawer-mask").element,
        "touch",
      );
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(true);
      // Direct mask click closes symmetrically
      dispatchBackdropClick(drawer.find(".mobile-drawer-mask").element);
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(false);
      // Direct touch tap on mask also closes
      ui.openMobileLeftDrawer("catalog");
      await nextTick();
      dispatchTouchBackdropTap(drawer.find(".mobile-drawer-mask").element);
      await flushPromises();
      expect(ui.mobileLeftDrawerOpen).toBe(false);
      unmountTracked(drawer);

      // MobileBottomSheet
      const sheet = track(
        mount(MobileBottomSheet, {
          props: { docKind: "chapter", docWordCount: 1200, docContent: ws.chapterContent },
          global: createComponentGlobal(pinia, { stubs: { transition: false } }),
          attachTo: document.body,
        }),
      );
      await nextTick();
      dispatchPanelToMaskDrag(
        sheet.find(".pk-sheet-panel").element,
        sheet.find(".pk-sheet-mask").element,
        "mouse",
      );
      dispatchPanelToMaskDrag(
        sheet.find(".pk-sheet-panel").element,
        sheet.find(".pk-sheet-mask").element,
        "touch",
      );
      expect(sheet.emitted("close")).toBeUndefined();
      // Direct mask click closes
      dispatchBackdropClick(sheet.find(".pk-sheet-mask").element);
      expect(sheet.emitted("close")).toHaveLength(1);
      // Direct touch tap on mask also closes
      dispatchTouchBackdropTap(sheet.find(".pk-sheet-mask").element);
      expect(sheet.emitted("close")).toHaveLength(2);
      unmountTracked(sheet);

      // MobileEntityPreviewSheet
      const preview = track(
        mount(MobileEntityPreviewSheet, {
          props: { card: makeEntity() },
          global: createComponentGlobal(pinia, { stubs: { transition: false } }),
          attachTo: document.body,
        }),
      );
      await nextTick();
      dispatchPanelToMaskDrag(
        preview.find(".preview-sheet-panel").element,
        preview.find(".preview-sheet-mask").element,
        "mouse",
      );
      dispatchPanelToMaskDrag(
        preview.find(".preview-sheet-panel").element,
        preview.find(".preview-sheet-mask").element,
        "touch",
      );
      expect(preview.emitted("close")).toBeUndefined();
      // Direct mask click closes
      dispatchBackdropClick(preview.find(".preview-sheet-mask").element);
      expect(preview.emitted("close")).toHaveLength(1);
      // Direct touch tap on mask also closes
      dispatchTouchBackdropTap(preview.find(".preview-sheet-mask").element);
      expect(preview.emitted("close")).toHaveLength(2);
      unmountTracked(preview);
    });

    it("skips focus restore for editable targets on mobile viewport, restores button focus, and skips restore on MobileBottomSheet.editEntity", async () => {
      const pinia = createTestPinia();
      const ui = useUiStore(pinia);
      const ws = useWorkspaceStore(pinia);
      seedWorkspace(ws);
      ui.isMobileViewport = true;

      const { input, cmContent, button } = createOutsideFocusHost();

      const cases: Array<{ name: string; target: HTMLElement; shouldRestore: boolean }> = [
        { name: "input", target: input, shouldRestore: false },
        { name: "cm-content", target: cmContent, shouldRestore: false },
        { name: "button", target: button, shouldRestore: true },
      ];

      for (const tc of cases) {
        // MobileLeftDrawer
        tc.target.focus();
        expect(document.activeElement, `drawer:before:${tc.name}`).toBe(tc.target);
        const drawer = track(
          mount(MobileLeftDrawer, {
            global: createComponentGlobal(pinia, { stubs: createDrawerStubs() }),
            attachTo: document.body,
          }),
        );
        try {
          ui.openMobileLeftDrawer("catalog");
          await nextTick();
          const innerBtn = drawer.find(".stub-catalog-btn").element as HTMLButtonElement;
          innerBtn.focus();
          expect(document.activeElement, `drawer:inner:${tc.name}`).toBe(innerBtn);
          ui.closeMobileLeftDrawer();
          await nextTick();
          if (tc.shouldRestore) {
            expect(document.activeElement, `drawer:${tc.name}`).toBe(tc.target);
          } else {
            expect(document.activeElement, `drawer:${tc.name}`).not.toBe(tc.target);
          }
        } finally {
          unmountTracked(drawer);
        }

        // MobileBottomSheet (use v-if host so onBeforeUnmount runs while DOM is still connected)
        tc.target.focus();
        expect(document.activeElement, `sheet:before:${tc.name}`).toBe(tc.target);
        ui.bookRightTab = "general";
        const showSheet = ref(true);
        const SheetHost = defineComponent({
          setup() {
            return () =>
              showSheet.value
                ? h(MobileBottomSheet, {
                    docKind: "chapter",
                    docWordCount: 1200,
                    docContent: ws.chapterContent,
                  })
                : null;
          },
        });
        const sheet = track(
          mount(SheetHost, {
            global: createComponentGlobal(pinia, { stubs: { transition: false } }),
            attachTo: document.body,
          }),
        );
        try {
          await nextTick();
          const innerBtn = sheet.find(".reset-link").element as HTMLButtonElement;
          innerBtn.focus();
          expect(document.activeElement, `sheet:inner:${tc.name}`).toBe(innerBtn);
          showSheet.value = false;
          await nextTick();
          if (tc.shouldRestore) {
            expect(document.activeElement, `sheet:${tc.name}`).toBe(tc.target);
          } else {
            expect(document.activeElement, `sheet:${tc.name}`).not.toBe(tc.target);
          }
        } finally {
          unmountTracked(sheet);
        }

        // MobileEntityPreviewSheet (use v-if host so onBeforeUnmount runs while DOM is still connected)
        tc.target.focus();
        expect(document.activeElement, `preview:before:${tc.name}`).toBe(tc.target);
        const showPreview = ref(true);
        const PreviewHost = defineComponent({
          setup() {
            return () =>
              showPreview.value ? h(MobileEntityPreviewSheet, { card: makeEntity() }) : null;
          },
        });
        const preview = track(
          mount(PreviewHost, {
            global: createComponentGlobal(pinia, { stubs: { transition: false } }),
            attachTo: document.body,
          }),
        );
        try {
          await nextTick();
          const innerBtn = preview.find(".edit-btn").element as HTMLButtonElement;
          innerBtn.focus();
          expect(document.activeElement, `preview:inner:${tc.name}`).toBe(innerBtn);
          showPreview.value = false;
          await nextTick();
          if (tc.shouldRestore) {
            expect(document.activeElement, `preview:${tc.name}`).toBe(tc.target);
          } else {
            expect(document.activeElement, `preview:${tc.name}`).not.toBe(tc.target);
          }
        } finally {
          unmountTracked(preview);
        }
      }

      // MobileBottomSheet.editEntity skips focus restore even when previous focus was a button
      button.focus();
      expect(document.activeElement, "sheet-edit:before").toBe(button);
      ui.bookRightTab = "appearances";
      const showSheetForEdit = ref(true);
      const EditSheetHost = defineComponent({
        setup() {
          return () =>
            showSheetForEdit.value
              ? h(MobileBottomSheet, {
                  docKind: "chapter",
                  docWordCount: 1200,
                  docContent: ws.chapterContent,
                })
              : null;
        },
      });
      const sheet = track(
        mount(EditSheetHost, {
          global: createComponentGlobal(pinia, { stubs: { transition: false } }),
          attachTo: document.body,
        }),
      );
      try {
        await nextTick();
        const editBtn = sheet.find(".m-edit-btn");
        expect(editBtn.exists()).toBe(true);
        (editBtn.element as HTMLButtonElement).focus();
        expect(document.activeElement, "sheet-edit:inner").toBe(editBtn.element);
        await editBtn.trigger("click");
        expect(ui.mobileLeftDrawerOpen).toBe(true);
        expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent-1" });
        showSheetForEdit.value = false;
        await nextTick();
        expect(document.activeElement).not.toBe(button);
      } finally {
        unmountTracked(sheet);
      }
    });
  });
});
