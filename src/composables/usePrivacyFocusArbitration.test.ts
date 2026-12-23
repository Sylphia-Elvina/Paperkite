import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useUiStore } from "@/stores/ui";
import { usePrivacyFocusArbitration } from "./usePrivacyFocusArbitration";

describe("usePrivacyFocusArbitration", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("dims chapter body whenever title or plot holds focus", () => {
    const commit = vi.fn();
    const ui = useUiStore();
    ui.setPrivacyEnabled(true);

    const arb = usePrivacyFocusArbitration(commit);
    expect(arb.bodyPrivacyConfig.value.forceDimAll).toBe(false);
    expect(arb.plotPrivacyConfig.value.dimWhenUnfocused).toBe(true);

    arb.privacyFocusTarget.value = "title";
    expect(arb.bodyPrivacyConfig.value.forceDimAll).toBe(true);

    arb.handleChapterTitleBlur();
    expect(arb.privacyFocusTarget.value).toBe("body");
    expect(commit).toHaveBeenCalledTimes(1);
  });

  it("restores body focus only when plot focus leaves host container", () => {
    const arb = usePrivacyFocusArbitration(() => {});
    arb.privacyFocusTarget.value = "plot";

    const fakeChild = {} as Node;
    const fakeOutside = {} as Node;
    const fakeHost = { contains: (node: Node) => node === fakeChild } as unknown as HTMLElement;

    arb.handlePlotFocusOut({ currentTarget: fakeHost, relatedTarget: fakeChild } as unknown as FocusEvent);
    expect(arb.privacyFocusTarget.value).toBe("plot");

    arb.handlePlotFocusOut({ currentTarget: fakeHost, relatedTarget: fakeOutside } as unknown as FocusEvent);
    expect(arb.privacyFocusTarget.value).toBe("body");
  });
});
