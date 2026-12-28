import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useOperationLockStore } from "./operationLock";

describe("useOperationLockStore", () => {
  const originalWindow = globalThis.window;

  beforeEach(() => {
    vi.useFakeTimers();
    setActivePinia(createPinia());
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

  it("delays revealing the progress card for fast operations and unlocks on completion or error", async () => {
    const lock = useOperationLockStore();
    expect(lock.isLocked).toBe(false);

    let resolveTask!: () => void;
    const runPromise = lock.runLocked(
      { title: "正在批量处理…", delayMs: 180 },
      async () => {
        await new Promise<void>((res) => {
          resolveTask = res;
        });
        return 42;
      },
    );

    expect(lock.isLocked).toBe(true);
    expect(lock.cardVisible).toBe(false);

    // Concurrent re-entry is blocked while locked.
    const nested = vi.fn(async () => "ignored");
    const skipped = await lock.runLocked({ title: "重复操作" }, nested);
    expect(skipped).toBeUndefined();
    expect(nested).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(180);
    expect(lock.cardVisible).toBe(true);

    resolveTask();
    await expect(runPromise).resolves.toBe(42);
    expect(lock.isLocked).toBe(false);
    expect(lock.cardVisible).toBe(false);

    // Error must still release lock cleanly.
    await expect(
      lock.runLocked({ title: "失败操作", delayMs: 0 }, async () => {
        expect(lock.cardVisible).toBe(true);
        throw new Error("磁盘错误");
      }),
    ).rejects.toThrow("磁盘错误");
    expect(lock.isLocked).toBe(false);
  });

  it("ignores stale endLock tokens when a newer lock is active", () => {
    const lock = useOperationLockStore();
    const tokenA = lock.beginLock({ title: "锁 A", delayMs: 0 });
    const tokenB = lock.beginLock({ title: "锁 B", delayMs: 0 });

    lock.endLock(tokenA);
    expect(lock.isLocked).toBe(true);
    expect(lock.activeLock?.title).toBe("锁 B");

    lock.endLock(tokenB);
    expect(lock.isLocked).toBe(false);
  });
});
