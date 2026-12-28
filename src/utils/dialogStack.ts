export interface DialogStackEntry {
  id: number;
  getContainer: () => HTMLElement | null;
  canClose: () => boolean;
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
let nextDialogId = 1;
let listenerAttached = false;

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

export function restoreFocusSafely(el: HTMLElement | null): void {
  if (!el || !el.isConnected) return;
  if ("disabled" in el && (el as HTMLButtonElement).disabled) return;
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
  if (event.defaultPrevented || stack.length === 0) return;
  const top = stack[stack.length - 1];
  if (!top) return;

  if (event.key === "Escape") {
    event.preventDefault();
    if (top.canClose()) {
      top.onClose();
    }
    return;
  }

  if (event.key === "Tab") {
    const container = top.getContainer();
    if (container) {
      trapTabKey(event, container);
    }
  }
}

function syncGlobalListener(): void {
  if (typeof window === "undefined") return;
  if (stack.length > 0 && !listenerAttached) {
    window.addEventListener("keydown", handleGlobalKeydown, false);
    listenerAttached = true;
  } else if (stack.length === 0 && listenerAttached) {
    window.removeEventListener("keydown", handleGlobalKeydown, false);
    listenerAttached = false;
  }
}

export function pushDialog(entry: Omit<DialogStackEntry, "id">): number {
  const id = nextDialogId++;
  stack.push({ id, ...entry });
  syncGlobalListener();
  return id;
}

export function popDialog(id: number): void {
  const idx = stack.findIndex((item) => item.id === id);
  if (idx >= 0) {
    stack.splice(idx, 1);
    syncGlobalListener();
  }
}

export function isTopDialog(id: number): boolean {
  return stack.length > 0 && stack[stack.length - 1].id === id;
}

export function getActiveDialogCount(): number {
  return stack.length;
}
