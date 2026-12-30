import { computed, readonly, ref, type ComputedRef, type Ref } from "vue";

export type AutoSaveState = "saved" | "dirty" | "saving";

export interface UseAutoSaveControllerOptions<TSnapshot> {
  delayMs?: number | (() => number);
  canSave?: () => boolean;
  capture: () => TSnapshot;
  persist: (snapshot: TSnapshot) => Promise<void>;
  onError?: (err: unknown, snapshot: TSnapshot) => void;
  onStateChange?: (state: AutoSaveState) => void;
}

export interface AutoSaveController {
  saveState: Ref<AutoSaveState>;
  editVersion: Readonly<Ref<number>>;
  isDirty: ComputedRef<boolean>;
  isSuspended: Readonly<Ref<boolean>>;
  hasPending: () => boolean;
  markDirty: (schedule?: boolean) => void;
  saveNow: () => Promise<boolean>;
  flush: () => Promise<boolean>;
  waitForInFlight: () => Promise<void>;
  suspend: () => void;
  resume: () => void;
  reset: (nextState?: AutoSaveState) => void;
  cancel: () => void;
}

/**
 * Unified debounced auto-save controller with single-flight coalescing,
 * edit-version tracking, and reset-epoch isolation across document switches.
 */
export function useAutoSaveController<TSnapshot>(
  options: UseAutoSaveControllerOptions<TSnapshot>,
): AutoSaveController {
  function resolveDelayMs(): number {
    const raw = typeof options.delayMs === "function" ? options.delayMs() : options.delayMs;
    return typeof raw === "number" && Number.isFinite(raw) && raw >= 0 ? raw : 2000;
  }
  const saveState = ref<AutoSaveState>("saved");
  const editVersion = ref(0);
  const savedVersion = ref(0);
  const lastSaveFailed = ref(false);
  const suspended = ref(false);

  let resetVersion = 0;
  let timer: number | null = null;
  let inFlightPromise: Promise<boolean> | null = null;
  let inFlightResetVersion: number | null = null;

  function setState(next: AutoSaveState) {
    if (saveState.value !== next) {
      saveState.value = next;
      options.onStateChange?.(next);
    }
  }

  function clearTimer() {
    if (timer !== null) {
      window.clearTimeout(timer);
      timer = null;
    }
  }

  const isDirty = computed(
    () => editVersion.value > savedVersion.value || lastSaveFailed.value,
  );

  function hasPending(): boolean {
    return (
      editVersion.value > savedVersion.value ||
      lastSaveFailed.value ||
      timer !== null ||
      inFlightPromise !== null
    );
  }

  function markDirty(schedule = true) {
    editVersion.value += 1;
    lastSaveFailed.value = false;
    const sameEpochInFlight =
      inFlightPromise !== null && inFlightResetVersion === resetVersion;
    if (!sameEpochInFlight) {
      setState("dirty");
    }
    clearTimer();
    if (!suspended.value && schedule && (!options.canSave || options.canSave())) {
      timer = window.setTimeout(() => {
        timer = null;
        void saveNow();
      }, resolveDelayMs());
    }
  }

  async function saveNow(): Promise<boolean> {
    clearTimer();
    while (inFlightPromise) {
      if (inFlightResetVersion === resetVersion) {
        return inFlightPromise;
      }
      // Wait for stale-epoch in-flight persistence to settle before persisting the new epoch.
      await inFlightPromise;
    }

    if (suspended.value) {
      return true;
    }

    if (editVersion.value <= savedVersion.value && !lastSaveFailed.value) {
      setState("saved");
      return true;
    }

    if (options.canSave && !options.canSave()) {
      return editVersion.value <= savedVersion.value && !lastSaveFailed.value;
    }

    const epochAtStart = resetVersion;
    const run = async (): Promise<boolean> => {
      let succeeded = true;
      while (editVersion.value > savedVersion.value || lastSaveFailed.value) {
        clearTimer();
        if (suspended.value) {
          break;
        }
        if (options.canSave && !options.canSave()) {
          succeeded = editVersion.value <= savedVersion.value && !lastSaveFailed.value;
          if (!succeeded) {
            setState("dirty");
          }
          break;
        }
        const capturedVersion = editVersion.value;
        const capturedReset = resetVersion;
        const snapshot = options.capture();
        lastSaveFailed.value = false;
        setState("saving");

        try {
          await options.persist(snapshot);
          if (resetVersion !== capturedReset) {
            return true;
          }
          savedVersion.value = Math.max(savedVersion.value, capturedVersion);
          if (editVersion.value <= savedVersion.value) {
            setState("saved");
            break;
          }
        } catch (err) {
          if (resetVersion !== capturedReset) {
            return false;
          }
          lastSaveFailed.value = true;
          setState("dirty");
          options.onError?.(err, snapshot);
          succeeded = false;
          break;
        }
      }
      return succeeded && editVersion.value <= savedVersion.value && !lastSaveFailed.value;
    };

    const promise = run();
    inFlightPromise = promise;
    inFlightResetVersion = epochAtStart;
    try {
      return await promise;
    } finally {
      if (inFlightPromise === promise) {
        inFlightPromise = null;
        inFlightResetVersion = null;
      }
    }
  }

  async function flush(): Promise<boolean> {
    clearTimer();
    while (inFlightPromise) {
      await inFlightPromise;
    }
    if (suspended.value) {
      return true;
    }
    if (editVersion.value > savedVersion.value || lastSaveFailed.value) {
      return saveNow();
    }
    return true;
  }

  async function waitForInFlight(): Promise<void> {
    while (inFlightPromise) {
      await inFlightPromise;
    }
  }

  function suspend() {
    suspended.value = true;
    clearTimer();
  }

  function resume() {
    suspended.value = false;
    if (
      timer === null &&
      inFlightPromise === null &&
      (editVersion.value > savedVersion.value || lastSaveFailed.value) &&
      (!options.canSave || options.canSave())
    ) {
      timer = window.setTimeout(() => {
        timer = null;
        void saveNow();
      }, resolveDelayMs());
    }
  }

  function reset(nextState: AutoSaveState = "saved") {
    clearTimer();
    suspended.value = false;
    resetVersion += 1;
    savedVersion.value = editVersion.value;
    lastSaveFailed.value = false;
    setState(nextState);
  }

  function cancel() {
    clearTimer();
  }

  return {
    saveState,
    editVersion: readonly(editVersion),
    isDirty,
    isSuspended: readonly(suspended),
    hasPending,
    markDirty,
    saveNow,
    flush,
    waitForInFlight,
    suspend,
    resume,
    reset,
    cancel,
  };
}
