// @vitest-environment jsdom
import { nextTick } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";
import BookEditModal from "@/components/lobby/BookEditModal.vue";
import { useUiStore } from "@/stores/ui";
import {
  createComponentGlobal,
  createImeEnterEvent,
  createPointerEvent,
  createTestPinia,
  dispatchWindowKeydown,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import { tryCloseTopDialog } from "@/utils/dialogStack";

describe("BookEditModal", () => {
  const wrappers: VueWrapper[] = [];

  afterEach(() => {
    while (wrappers.length > 0) {
      wrappers.pop()?.unmount();
    }
    const activeDialogs = getActiveDialogCount();
    vi.restoreAllMocks();
    resetDialogEnvironment();
    expect(activeDialogs).toBe(0);
  });

  function mountModal(
    props: {
      mode: "create" | "edit";
      initialTitle?: string;
      initialSummary?: string;
      submitting?: boolean;
    },
    options?: { mobile?: boolean },
  ) {
    const pinia = createTestPinia();
    const ui = useUiStore();
    ui.isMobileViewport = options?.mobile ?? false;

    const wrapper = mount(BookEditModal, {
      props,
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    wrappers.push(wrapper);
    return { wrapper, ui };
  }

  function clickBackdropMask(mask: HTMLElement) {
    mask.dispatchEvent(createPointerEvent("pointerdown", { pointerType: "mouse", button: 0 }));
    mask.dispatchEvent(createPointerEvent("pointerup", { pointerType: "mouse", button: 0 }));
    mask.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
  }

  it("renders create and edit mode copy, rows, and responsive autofocus attribute", async () => {
    const { wrapper: createWrapper } = mountModal({ mode: "create" }, { mobile: false });
    await nextTick();

    expect(createWrapper.find(".pk-dialog-title").text()).toBe("新建书籍");
    expect(createWrapper.find(".btn-primary").text()).toBe("确认创建");
    const createLabels = createWrapper.findAll(".field > span").map((el) => el.text());
    expect(createLabels).toEqual(["书名", "简介（可选）"]);
    expect(createWrapper.find("textarea").attributes("rows")).toBe("3");
    expect(createWrapper.find('input[type="text"]').attributes("data-autofocus")).toBeDefined();

    await createWrapper.setProps({ submitting: true });
    expect(createWrapper.find(".btn-primary").text()).toBe("创建中…");

    createWrapper.unmount();
    wrappers.pop();
    expect(getActiveDialogCount()).toBe(0);

    const { wrapper: editWrapper } = mountModal(
      { mode: "edit", initialTitle: "作品甲", initialSummary: "简介测试" },
      { mobile: true },
    );
    await nextTick();

    expect(editWrapper.find(".pk-dialog-title").text()).toBe("编辑书籍信息");
    expect(editWrapper.find(".btn-primary").text()).toBe("保存修改");
    const editLabels = editWrapper.findAll(".field > span").map((el) => el.text());
    expect(editLabels).toEqual(["书名", "简介"]);
    expect(editWrapper.find("textarea").attributes("rows")).toBe("4");
    expect(editWrapper.find('input[type="text"]').attributes("data-autofocus")).toBeUndefined();

    await editWrapper.setProps({ submitting: true });
    expect(editWrapper.find(".btn-primary").text()).toBe("保存中…");
  });

  it("trims title and summary on click and Enter submit, blocking whitespace-only title", async () => {
    const { wrapper } = mountModal({ mode: "create" });
    await nextTick();

    const titleInput = wrapper.find('input[type="text"]');
    const summaryInput = wrapper.find("textarea");
    const submitBtn = wrapper.find(".btn-primary");

    // Empty / whitespace-only title disables button and ignores Enter
    await titleInput.setValue("   \t  ");
    await summaryInput.setValue("  仅简介  ");
    expect((submitBtn.element as HTMLButtonElement).disabled).toBe(true);
    await titleInput.trigger("keydown.enter");
    expect(wrapper.emitted("submit")).toBeUndefined();

    // Valid title trims both fields on button click
    await titleInput.setValue("  作品甲  ");
    await summaryInput.setValue("  简介测试  ");
    expect((submitBtn.element as HTMLButtonElement).disabled).toBe(false);
    await submitBtn.trigger("click");

    expect(wrapper.emitted("submit")).toEqual([[{ title: "作品甲", summary: "简介测试" }]]);

    // Enter key also trims and submits
    await titleInput.setValue("  作品乙  ");
    await summaryInput.setValue("  补充说明  ");
    await titleInput.trigger("keydown.enter");

    expect(wrapper.emitted("submit")).toEqual([
      [{ title: "作品甲", summary: "简介测试" }],
      [{ title: "作品乙", summary: "补充说明" }],
    ]);
  });

  it("protects dirty user drafts from async initial prop backfill and resets dirty flags on mode switch", async () => {
    const { wrapper } = mountModal({
      mode: "edit",
      initialTitle: "旧书名",
      initialSummary: "旧简介",
    });
    await nextTick();

    const titleInput = wrapper.find('input[type="text"]');
    const summaryInput = wrapper.find("textarea");

    // Neither field touched yet: async backfill updates both
    await wrapper.setProps({ initialTitle: "回填书名", initialSummary: "回填简介" });
    expect((titleInput.element as HTMLInputElement).value).toBe("回填书名");
    expect((summaryInput.element as HTMLTextAreaElement).value).toBe("回填简介");

    // User edits title only: title becomes dirty, summary remains clean
    await titleInput.setValue("用户草稿标题");
    await wrapper.setProps({ initialTitle: "延迟远端标题", initialSummary: "延迟远端简介" });
    expect((titleInput.element as HTMLInputElement).value).toBe("用户草稿标题");
    expect((summaryInput.element as HTMLTextAreaElement).value).toBe("延迟远端简介");

    // User edits summary too: both remain protected
    await summaryInput.setValue("用户草稿简介");
    await wrapper.setProps({ initialTitle: "二次远端标题", initialSummary: "二次远端简介" });
    expect((titleInput.element as HTMLInputElement).value).toBe("用户草稿标题");
    expect((summaryInput.element as HTMLTextAreaElement).value).toBe("用户草稿简介");

    // Clearing dirty inputs back to empty string must still resist late backfill
    await titleInput.setValue("");
    await summaryInput.setValue("");
    await wrapper.setProps({ initialTitle: "三次远端标题", initialSummary: "三次远端简介" });
    expect((titleInput.element as HTMLInputElement).value).toBe("");
    expect((summaryInput.element as HTMLTextAreaElement).value).toBe("");

    // Switching mode resets dirty flags and syncs latest initial values
    await wrapper.setProps({
      mode: "create",
      initialTitle: "新模式标题",
      initialSummary: "新模式简介",
    });
    expect((titleInput.element as HTMLInputElement).value).toBe("新模式标题");
    expect((summaryInput.element as HTMLTextAreaElement).value).toBe("新模式简介");

    // After reset, subsequent prop updates sync again
    await wrapper.setProps({
      initialTitle: "同步后标题",
      initialSummary: "同步后简介",
    });
    expect((titleInput.element as HTMLInputElement).value).toBe("同步后标题");
    expect((summaryInput.element as HTMLTextAreaElement).value).toBe("同步后简介");
  });

  it("ignores IME composition Enter events (isComposing and keyCode 229)", async () => {
    const { wrapper } = mountModal({
      mode: "create",
      initialTitle: "测试作品",
      initialSummary: "简介测试",
    });
    await nextTick();

    const titleEl = wrapper.find('input[type="text"]').element as HTMLInputElement;
    titleEl.dispatchEvent(createImeEnterEvent("isComposing"));
    titleEl.dispatchEvent(createImeEnterEvent("keyCode229"));
    await nextTick();

    expect(wrapper.emitted("submit")).toBeUndefined();

    // Non-composing Enter still submits normally
    await wrapper.find('input[type="text"]').trigger("keydown.enter");
    expect(wrapper.emitted("submit")).toEqual([[{ title: "测试作品", summary: "简介测试" }]]);
  });

  it("blocks all close paths and disables buttons while submitting, and closes normally otherwise", async () => {
    const { wrapper } = mountModal({
      mode: "edit",
      initialTitle: "作品甲",
      initialSummary: "简介测试",
      submitting: true,
    });
    await nextTick();

    const cancelBtn = wrapper.find(".btn-ghost");
    const closeBtn = wrapper.find(".pk-dialog-close");
    const submitBtn = wrapper.find(".btn-primary");
    const maskEl = wrapper.find(".pk-dialog-mask").element as HTMLElement;
    const cardEl = wrapper.find(".pk-dialog-card").element as HTMLElement;

    expect((cancelBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((submitBtn.element as HTMLButtonElement).disabled).toBe(true);

    await cancelBtn.trigger("click");
    await closeBtn.trigger("click");
    await wrapper.find('input[type="text"]').trigger("keydown.enter");
    dispatchWindowKeydown("Escape");
    tryCloseTopDialog();
    clickBackdropMask(maskEl);
    await nextTick();

    expect(wrapper.emitted("close")).toBeUndefined();
    expect(wrapper.emitted("submit")).toBeUndefined();

    // Once submitting finishes, all close paths work normally
    await wrapper.setProps({ submitting: false });
    expect((cancelBtn.element as HTMLButtonElement).disabled).toBe(false);
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(false);
    expect((submitBtn.element as HTMLButtonElement).disabled).toBe(false);

    // Dragging from card to backdrop mask does not close
    cardEl.dispatchEvent(createPointerEvent("pointerdown", { pointerType: "mouse", button: 0 }));
    maskEl.dispatchEvent(createPointerEvent("pointerup", { pointerType: "mouse", button: 0 }));
    maskEl.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    await nextTick();
    expect(wrapper.emitted("close")).toBeUndefined();

    await cancelBtn.trigger("click");
    expect(wrapper.emitted("close")?.length).toBe(1);

    await closeBtn.trigger("click");
    expect(wrapper.emitted("close")?.length).toBe(2);

    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(wrapper.emitted("close")?.length).toBe(3);

    tryCloseTopDialog();
    await nextTick();
    expect(wrapper.emitted("close")?.length).toBe(4);

    clickBackdropMask(maskEl);
    await nextTick();
    expect(wrapper.emitted("close")?.length).toBe(5);
  });
});
