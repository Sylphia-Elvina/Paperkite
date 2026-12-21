import { defineStore } from "pinia";
import { ref } from "vue";

export interface DialogAction {
  id: string;
  label: string;
  variant?: "primary" | "danger" | "outline" | "ghost";
}

export interface ActiveDialogState {
  title: string;
  message: string;
  actions: DialogAction[];
  cancelId: string;
}

export interface ConfirmOptions {
  title?: string;
  message: string;
  confirmText?: string;
  cancelText?: string;
  danger?: boolean;
}

export interface ChooseOptions {
  title?: string;
  message: string;
  actions: DialogAction[];
  cancelId?: string;
}

export const useDialogStore = defineStore("dialog", () => {
  const active = ref<ActiveDialogState | null>(null);
  let resolver: ((actionId: string) => void) | null = null;

  function resolveCurrent(actionId: string) {
    const fn = resolver;
    resolver = null;
    active.value = null;
    fn?.(actionId);
  }

  function choose(options: ChooseOptions): Promise<string> {
    if (resolver && active.value) {
      resolver(active.value.cancelId);
    }
    const cancelId = options.cancelId ?? "cancel";
    active.value = {
      title: options.title ?? "确认操作",
      message: options.message,
      actions: options.actions,
      cancelId,
    };
    return new Promise<string>((resolve) => {
      resolver = resolve;
    });
  }

  async function confirm(options: ConfirmOptions): Promise<boolean> {
    const choice = await choose({
      title: options.title ?? "确认操作",
      message: options.message,
      cancelId: "cancel",
      actions: [
        { id: "cancel", label: options.cancelText ?? "取消", variant: "ghost" },
        {
          id: "confirm",
          label: options.confirmText ?? "确定",
          variant: options.danger ? "danger" : "primary",
        },
      ],
    });
    return choice === "confirm";
  }

  function cancel() {
    if (active.value) {
      resolveCurrent(active.value.cancelId);
    }
  }

  return {
    active,
    choose,
    confirm,
    resolveCurrent,
    cancel,
  };
});
