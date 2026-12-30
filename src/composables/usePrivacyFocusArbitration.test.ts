import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUiStore } from "@/stores/ui";
import { usePrivacyFocusArbitration } from "./usePrivacyFocusArbitration";

describe("usePrivacyFocusArbitration", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("dims chapter body whenever title holds focus and restores on blur", () => {
    const commit = vi.fn();
    const ui = useUiStore();
    ui.setPrivacyEnabled(true);

    const arb = usePrivacyFocusArbitration(commit);
    expect(arb.bodyPrivacyConfig.value.forceDimAll).toBe(false);

    arb.privacyFocusTarget.value = "title";
    expect(arb.bodyPrivacyConfig.value.forceDimAll).toBe(true);

    arb.handleChapterTitleBlur();
    expect(arb.privacyFocusTarget.value).toBe("body");
    expect(arb.bodyPrivacyConfig.value.forceDimAll).toBe(false);
    expect(commit).toHaveBeenCalledTimes(1);
  });

  it("still commits title on blur when focus target is already body", () => {
    const commit = vi.fn();
    const arb = usePrivacyFocusArbitration(commit);
    arb.handleChapterTitleBlur();
    expect(arb.privacyFocusTarget.value).toBe("body");
    expect(commit).toHaveBeenCalledTimes(1);
  });
});
