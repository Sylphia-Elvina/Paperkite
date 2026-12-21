import { defineStore } from "pinia";
import { ref, type Component } from "vue";

export type ContextMenuEntry =
  | {
      type?: "item";
      id: string;
      label: string;
      icon?: Component;
      danger?: boolean;
      disabled?: boolean;
      action: () => void | Promise<void>;
    }
  | {
      type: "divider";
      id?: string;
    };

export interface ContextMenuState {
  x: number;
  y: number;
  items: ContextMenuEntry[];
}

export const useContextMenuStore = defineStore("contextMenu", () => {
  const menu = ref<ContextMenuState | null>(null);

  function open(event: MouseEvent, items: ContextMenuEntry[]) {
    event.preventDefault();
    event.stopPropagation();

    // Trim leading/trailing/duplicate dividers
    const cleaned: ContextMenuEntry[] = [];
    for (const item of items) {
      if (item.type === "divider") {
        if (cleaned.length === 0 || cleaned[cleaned.length - 1].type === "divider") continue;
      }
      cleaned.push(item);
    }
    while (cleaned.length > 0 && cleaned[cleaned.length - 1].type === "divider") {
      cleaned.pop();
    }
    if (cleaned.length === 0) {
      menu.value = null;
      return;
    }

    const menuWidth = 176;
    const itemCount = cleaned.filter((i) => i.type !== "divider").length;
    const dividerCount = cleaned.length - itemCount;
    const estHeight = itemCount * 33 + dividerCount * 9 + 12;

    const x = Math.max(8, Math.min(event.clientX, window.innerWidth - menuWidth - 8));
    const y = Math.max(8, Math.min(event.clientY, window.innerHeight - estHeight - 8));
    menu.value = { x, y, items: cleaned };
  }

  function close() {
    menu.value = null;
  }

  return {
    menu,
    open,
    close,
  };
});
