import { Clipboard, Copy, Scissors, TextSelect } from "@lucide/vue";
import type { ContextMenuEntry } from "@/stores/contextMenu";

function isTextInputElement(el: Element | null): el is HTMLInputElement | HTMLTextAreaElement {
  if (!el) return false;
  if (el instanceof HTMLTextAreaElement) return true;
  if (el instanceof HTMLInputElement) {
    const type = (el.type || "text").toLowerCase();
    return ["text", "search", "url", "tel", "email", "password"].includes(type);
  }
  return false;
}

function getEditableTarget(event: MouseEvent): HTMLElement | null {
  const target = event.target as HTMLElement | null;
  if (!target) return null;
  if (isTextInputElement(target)) return target;
  const cmContent = target.closest(".cm-content") as HTMLElement | null;
  if (cmContent) return cmContent;
  const editable = target.closest("[contenteditable='true']") as HTMLElement | null;
  return editable;
}

function getSelectedText(target: HTMLElement): string {
  if (isTextInputElement(target)) {
    const start = target.selectionStart ?? 0;
    const end = target.selectionEnd ?? 0;
    return start !== end ? target.value.slice(start, end) : "";
  }
  return window.getSelection()?.toString() ?? "";
}

async function writeClipboard(text: string): Promise<void> {
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    document.execCommand("copy");
  }
}

async function readClipboard(): Promise<string> {
  try {
    return await navigator.clipboard.readText();
  } catch {
    return "";
  }
}

function insertTextIntoTarget(target: HTMLElement, text: string) {
  if (!text) return;
  if (isTextInputElement(target)) {
    target.focus();
    const start = target.selectionStart ?? target.value.length;
    const end = target.selectionEnd ?? target.value.length;
    target.setRangeText(text, start, end, "end");
    target.dispatchEvent(new Event("input", { bubbles: true }));
    return;
  }
  target.focus();
  document.execCommand("insertText", false, text);
}

/**
 * Builds a minimal Cut / Copy / Paste / Select All context menu when right-clicking
 * inside a text input, textarea, or CodeMirror editor. Returns null elsewhere.
 */
export function buildEditableContextMenu(event: MouseEvent): ContextMenuEntry[] | null {
  const target = getEditableTarget(event);
  if (!target) return null;

  const isReadOnly =
    isTextInputElement(target) ? target.readOnly || target.disabled : target.getAttribute("contenteditable") === "false";
  const selected = getSelectedText(target);
  const hasSelection = selected.length > 0;

  return [
    {
      id: "edit-cut",
      label: "剪切",
      icon: Scissors,
      disabled: isReadOnly || !hasSelection,
      action: async () => {
        if (isReadOnly || !hasSelection) return;
        await writeClipboard(selected);
        if (isTextInputElement(target)) {
          target.focus();
          const start = target.selectionStart ?? 0;
          const end = target.selectionEnd ?? 0;
          target.setRangeText("", start, end, "start");
          target.dispatchEvent(new Event("input", { bubbles: true }));
        } else {
          target.focus();
          document.execCommand("delete");
        }
      },
    },
    {
      id: "edit-copy",
      label: "复制",
      icon: Copy,
      disabled: !hasSelection,
      action: async () => {
        if (!hasSelection) return;
        await writeClipboard(selected);
      },
    },
    {
      id: "edit-paste",
      label: "粘贴",
      icon: Clipboard,
      disabled: isReadOnly,
      action: async () => {
        if (isReadOnly) return;
        const text = await readClipboard();
        if (text) {
          insertTextIntoTarget(target, text);
        }
      },
    },
    { type: "divider", id: "edit-div" },
    {
      id: "edit-select-all",
      label: "全选",
      icon: TextSelect,
      action: () => {
        target.focus();
        if (isTextInputElement(target)) {
          target.select();
        } else {
          const sel = window.getSelection();
          if (sel) {
            const range = document.createRange();
            range.selectNodeContents(target);
            sel.removeAllRanges();
            sel.addRange(range);
          }
        }
      },
    },
  ];
}
