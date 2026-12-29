import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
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

  it("computes forward/back transition direction across multi-level meSubpage switches", () => {
    const state = useSidebarViewState();
    expect(state.meSubpageDirection.value).toBe("forward");

    state.meSubpage.value = "settings";
    expect(state.meSubpageDirection.value).toBe("forward");

    state.meSubpage.value = "settings-editor";
    expect(state.meSubpageDirection.value).toBe("forward");

    state.goBackMeSubpage();
    expect(state.meSubpage.value).toBe("settings");
    expect(state.meSubpageDirection.value).toBe("back");

    state.goBackMeSubpage();
    expect(state.meSubpage.value).toBe("root");
    expect(state.meSubpageDirection.value).toBe("back");

    // navigateMeSubpage respects meSubpageBackLocked when moving shallower
    state.navigateMeSubpage("sync-policy");
    expect(state.meSubpage.value).toBe("sync-policy");
    expect(state.meSubpageDirection.value).toBe("forward");

    state.meSubpageBackLocked.value = true;
    state.navigateMeSubpage("sync");
    expect(state.meSubpage.value).toBe("sync-policy");

    state.meSubpageBackLocked.value = false;
    state.navigateMeSubpage("sync");
    expect(state.meSubpage.value).toBe("sync");
    expect(state.meSubpageDirection.value).toBe("back");

    // Sibling switch at equal depth uses forward direction
    state.navigateMeSubpage("sync-server");
    expect(state.meSubpageDirection.value).toBe("forward");
    state.navigateMeSubpage("sync-policy");
    expect(state.meSubpage.value).toBe("sync-policy");
    expect(state.meSubpageDirection.value).toBe("forward");
  });

  it("steps back from trash subpage to root and honors back lock", () => {
    const state = useSidebarViewState();
    state.navigateMeSubpage("trash");
    expect(state.meSubpage.value).toBe("trash");
    expect(state.meSubpageDirection.value).toBe("forward");

    state.meSubpageBackLocked.value = true;
    expect(state.goBackMeSubpage()).toBe(true);
    expect(state.meSubpage.value).toBe("trash");

    state.meSubpageBackLocked.value = false;
    expect(state.goBackMeSubpage()).toBe(true);
    expect(state.meSubpage.value).toBe("root");
    expect(state.meSubpageDirection.value).toBe("back");
  });

  it("resets meSubpage to root when leaving the me lobby tab", async () => {
    const state = useSidebarViewState();
    state.lobbyTab.value = "me";
    await nextTick();
    state.navigateMeSubpage("settings-editor");
    expect(state.meSubpage.value).toBe("settings-editor");

    state.lobbyTab.value = "books";
    await nextTick();
    expect(state.meSubpage.value).toBe("root");
  });
});
