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
  const anchorEl = ref<HTMLElement | null>(null);

  function cleanEntries(items: ContextMenuEntry[]): ContextMenuEntry[] {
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
    return cleaned;
  }

  function estimateHeight(cleaned: ContextMenuEntry[]): number {
    const itemCount = cleaned.filter((i) => i.type !== "divider").length;
    const dividerCount = cleaned.length - itemCount;
    return itemCount * 34 + dividerCount * 9 + 12;
  }

  function openAt(
    rawX: number,
    rawY: number,
    items: ContextMenuEntry[],
    menuWidth = 184,
    anchor: HTMLElement | null = null,
  ) {
    const cleaned = cleanEntries(items);
    if (cleaned.length === 0) {
      menu.value = null;
      anchorEl.value = null;
      return;
    }

    const estHeight = estimateHeight(cleaned);
    const x = Math.max(8, Math.min(rawX, window.innerWidth - menuWidth - 8));
    const y = Math.max(8, Math.min(rawY, window.innerHeight - estHeight - 8));
    anchorEl.value = anchor;
    menu.value = { x, y, items: cleaned };
  }

  function open(event: MouseEvent, items: ContextMenuEntry[]) {
    event.preventDefault();
    event.stopPropagation();
    openAt(event.clientX, event.clientY, items);
  }

  function openNearElement(
    el: HTMLElement | null,
    items: ContextMenuEntry[],
    options?: { align?: "left" | "right"; menuWidth?: number },
  ) {
    const cleaned = cleanEntries(items);
    if (cleaned.length === 0) {
      close();
      return;
    }
    const menuWidth = options?.menuWidth ?? 184;
    const align = options?.align ?? "right";
    if (!el) {
      openAt(window.innerWidth - menuWidth - 12, 56, cleaned, menuWidth, null);
      return;
    }
    const rect = el.getBoundingClientRect();
    const estHeight = estimateHeight(cleaned);
    const rawX = align === "right" ? rect.right - menuWidth : rect.left;
    const fitsBelow = rect.bottom + 6 + estHeight <= window.innerHeight - 8;
    const rawY = fitsBelow ? rect.bottom + 6 : rect.top - estHeight - 6;
    openAt(rawX, rawY, cleaned, menuWidth, el);
  }

  function toggleNearElement(
    el: HTMLElement | null,
    items: ContextMenuEntry[],
    options?: { align?: "left" | "right"; menuWidth?: number },
  ) {
    if (menu.value && el && anchorEl.value === el) {
      close();
      return;
    }
    openNearElement(el, items, options);
  }

  function close() {
    menu.value = null;
    anchorEl.value = null;
  }

  return {
    menu,
    anchorEl,
    open,
    openAt,
    openNearElement,
    toggleNearElement,
    close,
  };
});
