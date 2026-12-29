export interface DialogStackEntry {
  id: number;
  getContainer: () => HTMLElement | null;
  canClose: () => boolean;
  onClose: () => void;
  isLeaving?: () => boolean;
}

interface PopoverEntry {
  id: number;
  onClose: () => void;
}

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "area[href]",
  "button:not([disabled])",
  "input:not([disabled]):not([type='hidden'])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "[tabindex]:not([tabindex='-1'])",
  "[contenteditable='true']",
].join(",");

const stack: DialogStackEntry[] = [];
const popovers: PopoverEntry[] = [];
const listeners = new Set<(count: number) => void>();
let nextDialogId = 1;
let nextPopoverId = 1;
let listenerAttached = false;

function notifyStackListeners(): void {
  const count = stack.length + popovers.length;
  for (const listener of listeners) {
    listener(count);
  }
}

function findActiveTopDialog(): DialogStackEntry | undefined {
  for (let i = stack.length - 1; i >= 0; i -= 1) {
    const entry = stack[i];
    if (!entry.isLeaving?.()) {
      return entry;
    }
  }
  return undefined;
}

function isElementVisible(el: HTMLElement): boolean {
  if (!el.isConnected) return false;
  if (el.hidden) return false;
  if (el.getAttribute("aria-hidden") === "true") return false;
  if (typeof window !== "undefined" && typeof window.getComputedStyle === "function") {
    const style = window.getComputedStyle(el);
    if (style.display === "none" || style.visibility === "hidden") {
      return false;
    }
  }
  return true;
}

export function getFocusableElements(container: HTMLElement): HTMLElement[] {
  const nodes = Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  return nodes.filter((el) => isElementVisible(el) && el.tabIndex >= 0);
}

export function focusInitialElement(container: HTMLElement | null): void {
  if (!container) return;
  const active = document.activeElement;
  if (active instanceof HTMLElement && container.contains(active) && active !== container) {
    return;
  }
  const autoFocusTarget = container.querySelector<HTMLElement>("[autofocus], [data-autofocus]");
  if (autoFocusTarget && isElementVisible(autoFocusTarget)) {
    autoFocusTarget.focus();
    return;
  }
  const focusables = getFocusableElements(container);
  if (focusables.length > 0) {
    focusables[0].focus();
    return;
  }
  container.focus();
}

export function isEditableFocusTarget(el: HTMLElement | null): boolean {
  if (!el) return false;
  if (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT") {
    return true;
  }
  if (el.isContentEditable) return true;
  const attr = typeof el.getAttribute === "function" ? el.getAttribute("contenteditable") : null;
  if (attr !== null && attr !== "false") return true;
  if (typeof el.closest === "function") {
    return Boolean(el.closest(".cm-editor, .cm-content, [contenteditable='true']"));
  }
  return false;
}

export function restoreFocusSafely(
  el: HTMLElement | null,
  options?: { skipEditable?: boolean },
): void {
  if (!el || !el.isConnected) return;
  if ("disabled" in el && (el as HTMLButtonElement).disabled) return;
  if (options?.skipEditable && isEditableFocusTarget(el)) return;
  try {
    el.focus({ preventScroll: true });
  } catch {
    try {
      el.focus();
    } catch {
      // Ignore focus errors on detached/unfocusable nodes
    }
  }
}

export function trapTabKey(event: KeyboardEvent, container: HTMLElement): void {
  const focusables = getFocusableElements(container);
  if (focusables.length === 0) {
    event.preventDefault();
    container.focus();
    return;
  }
  const first = focusables[0];
  const last = focusables[focusables.length - 1];
  const active = document.activeElement as HTMLElement | null;

  if (event.shiftKey) {
    if (!active || !container.contains(active) || active === first || active === container) {
      event.preventDefault();
      last.focus();
    }
  } else if (!active || !container.contains(active) || active === last) {
    event.preventDefault();
    first.focus();
  }
}

function handleGlobalKeydown(event: KeyboardEvent): void {
  if (event.defaultPrevented || (stack.length === 0 && popovers.length === 0)) return;

  if (event.key === "Escape") {
    if (tryCloseTopDialog()) {
      event.preventDefault();
    }
    return;
  }

  if (event.key === "Tab") {
    const top = findActiveTopDialog();
    const container = top?.getContainer();
    if (container) {
      trapTabKey(event, container);
    }
  }
}

export function registerTopPopover(onClose: () => void): () => void {
  const id = nextPopoverId++;
  popovers.push({ id, onClose });
  syncGlobalListener();
  notifyStackListeners();
  let removed = false;
  return () => {
    if (removed) return;
    removed = true;
    const idx = popovers.findIndex((item) => item.id === id);
    if (idx >= 0) {
      popovers.splice(idx, 1);
      syncGlobalListener();
      notifyStackListeners();
    }
  };
}

export function closeTopPopover(): boolean {
  const top = popovers[popovers.length - 1];
  if (!top) return false;
  top.onClose();
  return true;
}

export function closeAllPopovers(): void {
  if (popovers.length === 0) return;
  const snapshot = popovers.slice().reverse();
  for (const entry of snapshot) {
    entry.onClose();
  }
}

export function tryCloseTopDialog(): boolean {
  if (closeTopPopover()) return true;
  const top = findActiveTopDialog();
  if (!top) return false;
  if (top.canClose()) {
    top.onClose();
  }
  return true;
}

export function subscribeDialogStack(listener: (count: number) => void): () => void {
  listeners.add(listener);
  listener(stack.length + popovers.length);
  return () => {
    listeners.delete(listener);
  };
}

function syncGlobalListener(): void {
  if (typeof window === "undefined") return;
  const hasAny = stack.length > 0 || popovers.length > 0;
  if (hasAny && !listenerAttached) {
    window.addEventListener("keydown", handleGlobalKeydown, false);
    listenerAttached = true;
  } else if (!hasAny && listenerAttached) {
    window.removeEventListener("keydown", handleGlobalKeydown, false);
    listenerAttached = false;
  }
}

export function pushDialog(entry: Omit<DialogStackEntry, "id">): number {
  const id = nextDialogId++;
  stack.push({ id, ...entry });
  syncGlobalListener();
  notifyStackListeners();
  return id;
}

export function popDialog(id: number): void {
  const idx = stack.findIndex((item) => item.id === id);
  if (idx >= 0) {
    stack.splice(idx, 1);
    syncGlobalListener();
    notifyStackListeners();
  }
}

export function isTopDialog(id: number): boolean {
  return stack.length > 0 && stack[stack.length - 1].id === id;
}

export function getActiveDialogCount(): number {
  return stack.filter((entry) => !entry.isLeaving?.()).length + popovers.length;
}
