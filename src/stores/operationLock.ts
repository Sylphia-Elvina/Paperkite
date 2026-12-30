import { defineStore } from "pinia";
import { computed, ref } from "vue";

export interface OperationLockAction {
  label: string;
  onClick: () => void;
}

export interface OperationLockOptions {
  title: string;
  detail?: string;
  /** Delay before showing the visible progress card to avoid flicker on fast tasks. Defaults to 180ms. */
  delayMs?: number;
  actionButton?: OperationLockAction;
}

export interface OperationLockState {
  token: number;
  title: string;
  detail: string | null;
  actionButton: OperationLockAction | null;
}

/**
 * Lightweight full-screen modal operation lock.
 * Blocks typing, shortcuts, tab switching, and back navigation during short
 * high-risk disk or network mutations instead of layering complex concurrent
 * edit-while-mutating state machines.
 */
export const useOperationLockStore = defineStore("operationLock", () => {
  const activeLock = ref<OperationLockState | null>(null);
  const cardVisible = ref(false);

  let nextToken = 1;
  let revealTimer: number | null = null;

  const isLocked = computed(() => activeLock.value !== null);

  function clearRevealTimer() {
    if (revealTimer !== null) {
      window.clearTimeout(revealTimer);
      revealTimer = null;
    }
  }

  function blurActiveElement() {
    if (typeof document === "undefined") return;
    const active = document.activeElement;
    if (active instanceof HTMLElement) {
      active.blur();
    }
  }

  function beginLock(options: OperationLockOptions): number {
    clearRevealTimer();
    const token = nextToken++;
    activeLock.value = {
      token,
      title: options.title,
      detail: options.detail ?? null,
      actionButton: options.actionButton ?? null,
    };
    blurActiveElement();

    const delayMs = options.delayMs ?? 180;
    if (delayMs <= 0) {
      cardVisible.value = true;
    } else {
      cardVisible.value = false;
      revealTimer = window.setTimeout(() => {
        revealTimer = null;
        if (activeLock.value?.token === token) {
          cardVisible.value = true;
        }
      }, delayMs);
    }

    return token;
  }

  function updateDetail(token: number, detail: string | null) {
    if (activeLock.value?.token !== token) return;
    activeLock.value = {
      ...activeLock.value,
      detail,
    };
  }

  function endLock(token: number) {
    if (activeLock.value?.token !== token) {
      return;
    }
    clearRevealTimer();
    activeLock.value = null;
    cardVisible.value = false;
  }

  async function runLocked<T>(
    options: OperationLockOptions,
    task: () => Promise<T>,
  ): Promise<T | undefined> {
    if (activeLock.value !== null) {
      return undefined;
    }
    const token = beginLock(options);
    try {
      return await task();
    } finally {
      endLock(token);
    }
  }

  return {
    activeLock,
    cardVisible,
    isLocked,
    beginLock,
    updateDetail,
    endLock,
    runLocked,
  };
});
