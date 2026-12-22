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
  prompt?: {
    placeholder: string;
    confirmId: string;
    maxLength?: number;
  };
}

export interface ConfirmOptions {
  title?: string;
  message: string;
  confirmText?: string;
  cancelText?: string;
  danger?: boolean;
}

export interface PromptOptions {
  title?: string;
  message?: string;
  defaultValue?: string;
  placeholder?: string;
  confirmText?: string;
  cancelText?: string;
  maxLength?: number;
}

export interface ChooseOptions {
  title?: string;
  message: string;
  actions: DialogAction[];
  cancelId?: string;
}

export const useDialogStore = defineStore("dialog", () => {
  const active = ref<ActiveDialogState | null>(null);
  const promptInput = ref("");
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
    promptInput.value = "";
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

  async function prompt(options: PromptOptions): Promise<string | null> {
    if (resolver && active.value) {
      resolver(active.value.cancelId);
    }
    promptInput.value = options.defaultValue ?? "";
    const cancelId = "cancel";
    const confirmId = "confirm";
    active.value = {
      title: options.title ?? "输入内容",
      message: options.message ?? "",
      cancelId,
      prompt: {
        placeholder: options.placeholder ?? "",
        confirmId,
        maxLength: options.maxLength,
      },
      actions: [
        { id: cancelId, label: options.cancelText ?? "取消", variant: "ghost" },
        { id: confirmId, label: options.confirmText ?? "确定", variant: "primary" },
      ],
    };
    const choice = await new Promise<string>((resolve) => {
      resolver = resolve;
    });
    if (choice !== confirmId) return null;
    return promptInput.value;
  }

  function cancel() {
    if (active.value) {
      resolveCurrent(active.value.cancelId);
    }
  }

  return {
    active,
    promptInput,
    choose,
    confirm,
    prompt,
    resolveCurrent,
    cancel,
  };
});
