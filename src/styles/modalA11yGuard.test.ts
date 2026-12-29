import { parse } from "vue/compiler-sfc";
import { describe, expect, it } from "vitest";

const vueSources = import.meta.glob("../**/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

const BACKDROP_DIRECTIVE_ALLOWLIST = new Set([
  "../components/common/AppModalShell.vue",
  "../components/mobile/MobileBottomSheet.vue",
  "../components/mobile/MobileEntityPreviewSheet.vue",
  "../components/mobile/MobileLeftDrawer.vue",
]);

const SWIPE_DRAWER_ALLOWLIST = new Set([
  "../components/mobile/MobileBottomSheet.vue",
  "../components/mobile/MobileEntityPreviewSheet.vue",
  "../components/mobile/MobileLeftDrawer.vue",
]);

function isRequiredModalComponent(relPath: string): boolean {
  const fileName = relPath.split("/").pop() ?? "";
  return (
    fileName.endsWith("Modal.vue") ||
    fileName === "TransferDialog.vue" ||
    fileName === "AppConfirmDialog.vue"
  );
}

describe("modal accessibility static guard", () => {
  it("restricts raw v-backdrop-close to AppModalShell and ARIA-annotated mobile swipe drawers", () => {
    const entries = Object.entries(vueSources).sort(([a], [b]) => a.localeCompare(b));
    expect(entries.length).toBeGreaterThan(0);

    const violations: string[] = [];

    for (const [relPath, source] of entries) {
      const { descriptor } = parse(source, { filename: relPath });
      const template = descriptor.template?.content ?? "";
      if (!template.includes("v-backdrop-close")) continue;

      if (!BACKDROP_DIRECTIVE_ALLOWLIST.has(relPath)) {
        violations.push(`${relPath}: raw v-backdrop-close used outside AppModalShell allowlist`);
        continue;
      }

      if (SWIPE_DRAWER_ALLOWLIST.has(relPath)) {
        if (!/role\s*=\s*["']dialog["']/.test(template)) {
          violations.push(`${relPath}: missing role="dialog"`);
        }
        if (!/aria-modal\s*=\s*["']true["']/.test(template)) {
          violations.push(`${relPath}: missing aria-modal="true"`);
        }
      }
    }

    expect(violations).toEqual([]);
  });

  it("requires every *Modal.vue, TransferDialog.vue, and AppConfirmDialog.vue to use AppModalShell with accessible name", () => {
    const entries = Object.entries(vueSources)
      .filter(([relPath]) => isRequiredModalComponent(relPath))
      .sort(([a], [b]) => a.localeCompare(b));

    // 15 modal components (SyncSettingsModal migrated to native multi-level settings pages).
    expect(entries.length).toBeGreaterThanOrEqual(15);

    const violations: string[] = [];

    for (const [relPath, source] of entries) {
      const { descriptor } = parse(source, { filename: relPath });
      const script = descriptor.scriptSetup?.content ?? descriptor.script?.content ?? "";
      const template = descriptor.template?.content ?? "";

      if (!/import\s+AppModalShell\s+from\s+["']@\/components\/common\/AppModalShell\.vue["']/.test(script)) {
        violations.push(`${relPath}: missing AppModalShell import`);
      }

      const openingTagMatch = template.match(/<AppModalShell\b[\s\S]*?>/);
      if (!openingTagMatch) {
        violations.push(`${relPath}: missing <AppModalShell> usage in template`);
        continue;
      }

      const openingTag = openingTagMatch[0];
      if (!/(?::?aria-label|:?aria-labelledby)\s*=/.test(openingTag)) {
        violations.push(`${relPath}: <AppModalShell> missing aria-label or aria-labelledby`);
      }
    }

    expect(violations).toEqual([]);
  });
});
