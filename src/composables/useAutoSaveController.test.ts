import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAutoSaveController } from "./useAutoSaveController";

function createDeferred<T = void>() {
  let resolve!: (val: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("useAutoSaveController", () => {
  const originalWindow = globalThis.window;

  beforeEach(() => {
    vi.useFakeTimers();
    Object.defineProperty(globalThis, "window", {
      value: {
        setTimeout: globalThis.setTimeout.bind(globalThis),
        clearTimeout: globalThis.clearTimeout.bind(globalThis),
      },
      configurable: true,
      writable: true,
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    Object.defineProperty(globalThis, "window", {
      value: originalWindow,
      configurable: true,
      writable: true,
    });
  });

  it("coalesces edits arriving during an in-flight save without losing dirty state", async () => {
    let draft = "第一版";
    const savedPayloads: string[] = [];
    const first = createDeferred<void>();
    const second = createDeferred<void>();
    let callIdx = 0;

    const ctrl = useAutoSaveController({
      delayMs: 2000,
      capture: () => draft,
      persist: async (snap) => {
        savedPayloads.push(snap);
        callIdx += 1;
        if (callIdx === 1) {
          await first.promise;
        } else {
          await second.promise;
        }
      },
    });

    ctrl.markDirty();
    expect(ctrl.saveState.value).toBe("dirty");

    const p1 = ctrl.saveNow();
    expect(ctrl.saveState.value).toBe("saving");
    expect(savedPayloads).toEqual(["第一版"]);

    // User keeps typing while first IPC is in-flight.
    draft = "第二版";
    ctrl.markDirty();
    draft = "第三版";
    ctrl.markDirty();

    // First IPC finishes -> must immediately coalesce and save latest draft ("第三版") before marking saved.
    first.resolve();
    await Promise.resolve();
    await Promise.resolve();
    expect(savedPayloads).toEqual(["第一版", "第三版"]);
    expect(ctrl.saveState.value).toBe("saving");

    second.resolve();
    const ok = await p1;
    expect(ok).toBe(true);
    expect(ctrl.saveState.value).toBe("saved");
    expect(ctrl.isDirty.value).toBe(false);
  });

  it("keeps dirty state on save error and retries on flush returning false if still failing", async () => {
    const errors: unknown[] = [];
    let shouldFail = true;
    const persist = vi.fn(async () => {
      if (shouldFail) {
        throw new Error("disk full");
      }
    });

    const ctrl = useAutoSaveController({
      delayMs: 2000,
      capture: () => "待保存正文",
      persist,
      onError: (err) => errors.push(err),
    });

    ctrl.markDirty();
    await vi.advanceTimersByTimeAsync(2000);
    expect(ctrl.saveState.value).toBe("dirty");
    expect(ctrl.isDirty.value).toBe(true);
    expect(errors).toHaveLength(1);

    // Flush retries and returns false when still failing.
    const failFlush = await ctrl.flush();
    expect(failFlush).toBe(false);
    expect(ctrl.saveState.value).toBe("dirty");
    expect(persist).toHaveBeenCalledTimes(2);

    // Once disk recovers, flush succeeds and transitions to saved.
    shouldFail = false;
    const okFlush = await ctrl.flush();
    expect(okFlush).toBe(true);
    expect(ctrl.saveState.value).toBe("saved");
    expect(ctrl.isDirty.value).toBe(false);
  });

  it("isolates late in-flight responses after reset across document switches or restore", async () => {
    const gate = createDeferred<void>();
    const onError = vi.fn();

    const ctrl = useAutoSaveController({
      delayMs: 2000,
      capture: () => "旧章节内容",
      persist: async () => {
        await gate.promise;
        throw new Error("late error from old doc");
      },
      onError,
    });

    ctrl.markDirty();
    const savePromise = ctrl.saveNow();
    expect(ctrl.saveState.value).toBe("saving");

    // Simulate switching doc / restoring snapshot while old save is still in-flight.
    ctrl.reset("saved");
    expect(ctrl.saveState.value).toBe("saved");
    expect(ctrl.isDirty.value).toBe(false);

    gate.resolve();
    await savePromise;

    // Late rejection from previous epoch must NOT mark the new document dirty or call onError.
    expect(ctrl.saveState.value).toBe("saved");
    expect(ctrl.isDirty.value).toBe(false);
    expect(onError).not.toHaveBeenCalled();
  });

  it("persists new-epoch edits when saveNow() is called while a pre-reset save is still in-flight", async () => {
    let draft = "文档A旧稿";
    const savedPayloads: string[] = [];
    const oldGate = createDeferred<void>();
    let callIdx = 0;

    const ctrl = useAutoSaveController({
      delayMs: 2000,
      capture: () => draft,
      persist: async (snap) => {
        savedPayloads.push(snap);
        callIdx += 1;
        if (callIdx === 1) {
          await oldGate.promise;
        }
      },
    });

    ctrl.markDirty();
    const oldPromise = ctrl.saveNow();

    // Switch to Doc B while Doc A's save is still pending.
    ctrl.reset("saved");
    draft = "文档B新稿";
    ctrl.markDirty();
    expect(ctrl.saveState.value).toBe("dirty");

    // Calling saveNow() must wait for Doc A and then actually save Doc B instead of returning stale true.
    const newSavePromise = ctrl.saveNow();
    oldGate.resolve();
    const [oldOk, newOk] = await Promise.all([oldPromise, newSavePromise]);

    expect(oldOk).toBe(true);
    expect(newOk).toBe(true);
    expect(savedPayloads).toEqual(["文档A旧稿", "文档B新稿"]);
    expect(ctrl.saveState.value).toBe("saved");
    expect(ctrl.isDirty.value).toBe(false);
  });

  it("serializes concurrent saveNow() and flush() callers after reset() without double-persisting", async () => {
    let draft = "文档A初稿";
    const savedPayloads: string[] = [];
    const oldGate = createDeferred<void>();
    const newGate = createDeferred<void>();
    let callIdx = 0;

    const ctrl = useAutoSaveController({
      delayMs: 2000,
      capture: () => draft,
      persist: async (snap) => {
        savedPayloads.push(snap);
        callIdx += 1;
        if (callIdx === 1) {
          await oldGate.promise;
        } else {
          await newGate.promise;
        }
      },
    });

    ctrl.markDirty();
    const oldSave = ctrl.saveNow();

    // Switch epoch while old save is still in-flight, then mark new doc dirty.
    ctrl.reset("saved");
    draft = "新建笔记正文";
    ctrl.markDirty();

    // Two concurrent callers (e.g. timer/shortcut + tab switch flush) wait on oldGate.
    const callerA = ctrl.saveNow();
    const callerB = ctrl.flush();

    oldGate.resolve();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();

    // Exactly one new-epoch persist call must be launched (no duplicate note creation).
    expect(savedPayloads).toEqual(["文档A初稿", "新建笔记正文"]);

    newGate.resolve();
    const [okOld, okA, okB] = await Promise.all([oldSave, callerA, callerB]);
    expect(okOld).toBe(true);
    expect(okA).toBe(true);
    expect(okB).toBe(true);
    expect(savedPayloads).toEqual(["文档A初稿", "新建笔记正文"]);
  });

  it("returns to dirty instead of stuck saving when canSave turns false mid-flight, and supports waitForInFlight + resume", async () => {
    let canSave = true;
    let draft = "初稿";
    const gate = createDeferred<void>();
    const persist = vi.fn(async () => {
      await gate.promise;
    });

    const ctrl = useAutoSaveController({
      delayMs: 1000,
      canSave: () => canSave,
      capture: () => draft,
      persist,
    });

    ctrl.markDirty();
    const savePromise = ctrl.saveNow();
    expect(ctrl.saveState.value).toBe("saving");

    // While first persist is in-flight, user clears required name so canSave becomes false and marks dirty again.
    draft = "";
    canSave = false;
    ctrl.markDirty();

    let waitResolved = false;
    const waitP = ctrl.waitForInFlight().then(() => {
      waitResolved = true;
    });
    expect(waitResolved).toBe(false);

    gate.resolve();
    const ok = await savePromise;
    await waitP;

    expect(waitResolved).toBe(true);
    expect(ok).toBe(false);
    expect(ctrl.saveState.value).toBe("dirty");
    expect(ctrl.isDirty.value).toBe(true);

    // Restoring validity + cancel + resume schedules automatic save cleanly.
    canSave = true;
    draft = "有效名称";
    ctrl.cancel();
    ctrl.resume();
    await vi.advanceTimersByTimeAsync(1000);
    expect(persist).toHaveBeenCalledTimes(2);
    expect(ctrl.saveState.value).toBe("saved");
  });

  it("blocks markDirty, saveNow, and flush while suspended and resumes cleanly after resume()", async () => {
    let draft = "待删草稿";
    const persist = vi.fn(async () => {});

    const ctrl = useAutoSaveController({
      delayMs: 1000,
      capture: () => draft,
      persist,
    });

    ctrl.markDirty();
    ctrl.suspend();
    expect(ctrl.isSuspended.value).toBe(true);

    // Neither debounce timers, saveNow(), nor flush() may persist while suspended.
    draft = "挂起期输入";
    ctrl.markDirty();
    await vi.advanceTimersByTimeAsync(3000);
    expect(await ctrl.saveNow()).toBe(true);
    expect(await ctrl.flush()).toBe(true);
    expect(persist).not.toHaveBeenCalled();

    // Resuming (e.g. delete API failed) lifts suspension and persists pending edits.
    ctrl.resume();
    expect(ctrl.isSuspended.value).toBe(false);
    await vi.advanceTimersByTimeAsync(1000);
    expect(persist).toHaveBeenCalledTimes(1);
    expect(persist).toHaveBeenCalledWith("挂起期输入");

    // Resetting also clears suspended state for the next document.
    ctrl.suspend();
    ctrl.reset("saved");
    expect(ctrl.isSuspended.value).toBe(false);
  });

  it("supports dynamic delayMs getter so changing auto-save delay takes effect immediately", async () => {
    let dynamicDelayMs = 1000;
    const persist = vi.fn(async () => {});
    const ctrl = useAutoSaveController({
      delayMs: () => dynamicDelayMs,
      capture: () => "draft",
      persist,
    });

    ctrl.markDirty();
    await vi.advanceTimersByTimeAsync(999);
    expect(persist).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(persist).toHaveBeenCalledTimes(1);

    // Switch delay to 5000ms dynamically
    dynamicDelayMs = 5000;
    ctrl.markDirty();
    await vi.advanceTimersByTimeAsync(3000);
    expect(persist).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(persist).toHaveBeenCalledTimes(2);
  });

  it("falls back to 2000ms when dynamic delayMs getter returns invalid values", async () => {
    let dynamicDelayMs: number = Number.NaN;
    const persist = vi.fn(async () => {});
    const ctrl = useAutoSaveController({
      delayMs: () => dynamicDelayMs,
      capture: () => "draft",
      persist,
    });

    for (const invalid of [Number.NaN, -100, Number.POSITIVE_INFINITY]) {
      dynamicDelayMs = invalid;
      const beforeCalls = persist.mock.calls.length;
      ctrl.markDirty();
      await vi.advanceTimersByTimeAsync(1999);
      expect(persist).toHaveBeenCalledTimes(beforeCalls);
      await vi.advanceTimersByTimeAsync(1);
      expect(persist).toHaveBeenCalledTimes(beforeCalls + 1);
    }
  });
});
