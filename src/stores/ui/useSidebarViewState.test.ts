import { describe, expect, it } from "vitest";
import { useSidebarViewState } from "@/stores/ui/useSidebarViewState";

describe("useSidebarViewState meSubpage navigation", () => {
  it("steps back from sync subpages to sync overview and then root", () => {
    const state = useSidebarViewState();
    for (const sub of ["sync-server", "sync-policy", "sync-maintenance"] as const) {
      state.meSubpage.value = sub;
      expect(state.goBackMeSubpage()).toBe(true);
      expect(state.meSubpage.value).toBe("sync");
      expect(state.goBackMeSubpage()).toBe(true);
      expect(state.meSubpage.value).toBe("root");
      expect(state.goBackMeSubpage()).toBe(false);
    }
  });

  it("steps back from settings subpages to settings overview and then root", () => {
    const state = useSidebarViewState();
    state.meSubpage.value = "settings-editor";
    expect(state.goBackMeSubpage()).toBe(true);
    expect(state.meSubpage.value).toBe("settings");
    expect(state.goBackMeSubpage()).toBe(true);
    expect(state.meSubpage.value).toBe("root");
  });

  it("blocks subpage back navigation while meSubpageBackLocked is true", () => {
    const state = useSidebarViewState();
    state.meSubpage.value = "sync-server";
    state.meSubpageBackLocked.value = true;
    expect(state.goBackMeSubpage()).toBe(true);
    expect(state.meSubpage.value).toBe("sync-server");

    state.meSubpageBackLocked.value = false;
    expect(state.goBackMeSubpage()).toBe(true);
    expect(state.meSubpage.value).toBe("sync");
  });
});
