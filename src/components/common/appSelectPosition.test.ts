import { describe, expect, it } from "vitest";
import { computeSelectMenuStyle } from "./appSelectPosition";
import appSelectSource from "./AppSelect.vue?raw";

describe("AppSelect positioning & narrow-screen description layout", () => {
  it("expands narrow right-hand select menu up to 260px and right-aligns to trigger", () => {
    const style = computeSelectMenuStyle({
      rect: { top: 120, bottom: 156, left: 204, right: 356, width: 152 },
      viewportWidth: 375,
      viewportHeight: 812,
      hasDescription: true,
    });

    expect(style.width).toBe("260px");
    // Right-aligned: 356 - 260 = 96px (>= 8px margin)
    expect(style.left).toBe("96px");
    expect(style.top).toBe("160px");
  });

  it("clamps menu width and left offset on ultra-narrow viewports", () => {
    const style = computeSelectMenuStyle({
      rect: { top: 100, bottom: 136, left: 100, right: 230, width: 130 },
      viewportWidth: 240,
      viewportHeight: 600,
      hasDescription: true,
    });

    expect(style.width).toBe("224px");
    expect(style.left).toBe("8px");
  });

  it("keeps trigger width when options have no descriptions", () => {
    const style = computeSelectMenuStyle({
      rect: { top: 120, bottom: 156, left: 180, right: 340, width: 160 },
      viewportWidth: 400,
      viewportHeight: 800,
      hasDescription: false,
    });

    expect(style.width).toBe("160px");
    expect(style.left).toBe("180px");
  });

  it("flips upward when bottom space is insufficient", () => {
    const style = computeSelectMenuStyle({
      rect: { top: 520, bottom: 556, left: 100, right: 280, width: 180 },
      viewportWidth: 400,
      viewportHeight: 600,
      hasDescription: true,
    });

    expect(style.bottom).toBe("84px");
    expect(style.top).toBeUndefined();
  });

  it("renders description rows with --z-popover-select, accessible combobox, listener guards, and strict hover guard", () => {
    expect(appSelectSource).toContain("opt.description");
    expect(appSelectSource).toContain("var(--z-popover-select)");
    expect(appSelectSource).toContain('role="combobox"');
    expect(appSelectSource).toContain("useId()");
    expect(appSelectSource).toContain("attachWindowListeners()");
    expect(appSelectSource).toContain("if (!open.value) return;");
    expect(appSelectSource).toContain('event.key === "Tab"');
    expect(appSelectSource).toContain("() => props.disabled");

    const withoutFineBlock = appSelectSource.replace(
      /@media\s*\(hover:\s*hover\)\s*and\s*\(pointer:\s*fine\)\s*\{[\s\S]*?\n\}/g,
      "",
    );
    expect(withoutFineBlock).not.toMatch(/:hover\b/);
  });
});
