// @vitest-environment jsdom
import { createCommentVNode, defineComponent, h, nextTick, ref } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, describe, expect, it, vi } from "vitest";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import AppDialogPortal from "@/components/common/AppDialogPortal.vue";
import AppWorkflowShell from "@/components/common/AppWorkflowShell.vue";
import { vBackdropClose } from "@/directives/backdropClose";
import {
  dispatchWindowKeydown,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import { tryCloseTopDialog } from "@/utils/dialogStack";

const globalMountOptions = {
  directives: {
    "backdrop-close": vBackdropClose,
  },
};

describe("AppDialogFrame, AppDialogPortal & AppWorkflowShell runtime integration", () => {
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

  afterEach(() => {
    while (wrappers.length > 0) {
      wrappers.pop()?.unmount();
    }
    const activeDialogs = getActiveDialogCount();
    resetDialogEnvironment();
    expect(activeDialogs).toBe(0);
  });

  it("omits footer for comment-only/empty slots and renders when footer has real nodes", async () => {
    const showAction = ref(false);
    const Host = defineComponent({
      setup() {
        return () =>
          h(
            AppDialogFrame,
            { title: "测试弹窗" },
            {
              default: () => h("p", "正文"),
              footer: () =>
                showAction.value ? h("button", { type: "button" }, "确定") : createCommentVNode("v-if"),
            },
          );
      },
    });

    const wrapper = track(mount(Host, { global: globalMountOptions, attachTo: document.body }));
    await nextTick();
    expect(wrapper.find(".pk-dialog-foot").exists()).toBe(false);

    showAction.value = true;
    await nextTick();
    expect(wrapper.find(".pk-dialog-foot").exists()).toBe(true);

    unmountTracked(wrapper);
    expect(getActiveDialogCount()).toBe(0);
  });

  it("teleports via AppDialogPortal, traps Tab focus inside, and isolates Escape/back to top-most dialog", async () => {
    const bottomClosed = vi.fn();
    const topClosed = vi.fn();
    const topOpen = ref(true);
    const topLocked = ref(true);

    const Host = defineComponent({
      setup() {
        return () =>
          h("div", [
            h(AppDialogPortal, null, {
              default: () =>
                h(
                  AppDialogFrame,
                  { title: "底层弹窗", onClose: bottomClosed },
                  { default: () => h("button", { type: "button", class: "bottom-btn" }, "底层按钮") },
                ),
            }),
            h(AppDialogPortal, null, {
              default: () =>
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
                      {
                        default: () =>
                          h("input", {
                            type: "text",
                            class: "top-input",
                            "data-autofocus": "",
                          }),
                        footer: () =>
                          h("button", { type: "button", class: "top-confirm-btn" }, "确定"),
                      },
                    )
                  : null,
            }),
          ]);
      },
    });

    const wrapper = track(mount(Host, { global: globalMountOptions, attachTo: document.body }));
    await nextTick();
    await nextTick();

    // Mounted in body via Teleport with two active dialogs on dialogStack
    expect(document.body.querySelectorAll(".pk-dialog-mask").length).toBe(2);
    expect(getActiveDialogCount()).toBe(2);

    // Tab focus trap cycles inside top dialog
    const confirmBtn = document.body.querySelector<HTMLButtonElement>(".top-confirm-btn");
    const topInput = document.body.querySelector<HTMLInputElement>(".top-input");
    expect(confirmBtn).not.toBeNull();
    expect(topInput).not.toBeNull();
    confirmBtn?.focus();
    const tabEv = dispatchWindowKeydown("Tab");
    expect(tabEv.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(topInput);

    // Locked top blocks both Escape and Android back without leaking to bottom
    const escBlocked = dispatchWindowKeydown("Escape");
    expect(escBlocked.defaultPrevented).toBe(true);
    expect(topClosed).not.toHaveBeenCalled();
    expect(bottomClosed).not.toHaveBeenCalled();
    expect(tryCloseTopDialog()).toBe(true);
    expect(topClosed).not.toHaveBeenCalled();

    // Unlock top -> Escape closes only top, leaving bottom open
    topLocked.value = false;
    await nextTick();
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(topClosed).toHaveBeenCalledTimes(1);
    expect(bottomClosed).not.toHaveBeenCalled();
    expect(getActiveDialogCount()).toBe(1);

    // Next back press closes bottom
    expect(tryCloseTopDialog()).toBe(true);
    expect(bottomClosed).toHaveBeenCalledTimes(1);

    unmountTracked(wrapper);
    expect(getActiveDialogCount()).toBe(0);
  });

  it("AppWorkflowShell routes Escape & tryCloseTopDialog to back when customBack is true and locks when closeDisabled", async () => {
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

    const wrapper = track(mount(Host, { global: globalMountOptions, attachTo: document.body }));
    await nextTick();

    // Detail subpage active -> Escape & Android back trigger back, NOT close
    dispatchWindowKeydown("Escape");
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();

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
    dispatchWindowKeydown("Escape");
    expect(onClose).toHaveBeenCalledTimes(1);

    unmountTracked(wrapper);
    expect(getActiveDialogCount()).toBe(0);
  });
});
