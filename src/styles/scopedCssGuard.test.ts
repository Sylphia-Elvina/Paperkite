import { compileStyle, parse } from "vue/compiler-sfc";
import { describe, expect, it } from "vitest";
import baseCss from "./base.css?raw";
import tokensCss from "./tokens.css?raw";

const vueSources = import.meta.glob("../**/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

describe("Vue SFC scoped CSS regression guard", () => {
  it("never uses :global(...) inside <style scoped> or emits bare html/theme rules", () => {
    // In @vue/compiler-sfc, `:global(X) Y` replaces the ENTIRE selector with `X`,
    // silently dropping `Y` (e.g. `:global(html[data-paperkite-ime-open="1"]) .nav`
    // compiles to `html[data-paperkite-ime-open="1"] { display: none }` and hides <html>).
    const entries = Object.entries(vueSources).sort(([a], [b]) => a.localeCompare(b));
    expect(entries.length).toBeGreaterThan(0);

    const violations: string[] = [];
    for (const [relPath, source] of entries) {
      const { descriptor } = parse(source, { filename: relPath });
      for (const [idx, style] of descriptor.styles.entries()) {
        if (!style.scoped) continue;

        const stripped = style.content.replace(/\/\*[\s\S]*?\*\//g, "");
        if (/(?:::v-global|:global)\s*\(/.test(stripped)) {
          violations.push(
            `${relPath} (style[${idx}]): found :global()/::v-global() inside <style scoped>`,
          );
        }

        const compiled = compileStyle({
          source: style.content,
          filename: relPath,
          id: `data-v-test-${idx}`,
          scoped: true,
        });
        expect(compiled.errors).toEqual([]);

        if (/html\[data-paperkite-ime-(?:open|visible)=["']?1["']?\]\s*[,{]/.test(compiled.code)) {
          violations.push(`${relPath} (style[${idx}]): compiled bare html[data-paperkite-ime-*] rule`);
        }
        if (/(?:^|[},])\s*\[data-theme=["']?dark["']?\]\s*\{/.test(compiled.code)) {
          violations.push(`${relPath} (style[${idx}]): compiled bare [data-theme="dark"] rule`);
        }
      }
    }

    expect(violations).toEqual([]);
  });

  it("hides only .pk-ime-hide-bar (never bare <html>) when IME is open in global base.css", () => {
    expect(baseCss).toMatch(
      /html\[data-paperkite-ime-open="1"\]\s+\.pk-ime-hide-bar\s*,\s*html\[data-paperkite-ime-visible="1"\]\s+\.pk-ime-hide-bar\s*\{\s*display:\s*none;\s*\}/,
    );
    expect(baseCss).not.toMatch(/html\[data-paperkite-ime-(?:open|visible)="1"\]\s*[,{]/);

    expect(vueSources["../views/LobbyView.vue"]).toContain("mobile-bottom-nav pk-ime-hide-bar");
    expect(vueSources["../views/mobile/MobileBookHubView.vue"]).toContain(
      "hub-bottom-nav pk-ime-hide-bar",
    );
  });

  it("defines entity foreground color tokens across light, paper, and dark themes", () => {
    for (const token of [
      "--entity-character-fg",
      "--entity-location-fg",
      "--entity-faction-fg",
      "--entity-artifact-fg",
    ]) {
      const matches = tokensCss.match(new RegExp(`${token}:`, "g")) ?? [];
      expect(matches.length).toBe(3);
    }

    const sidebarVue = vueSources["../components/workspace/EntityListSidebar.vue"];
    expect(sidebarVue).toContain("pk-entity-tone");
    expect(sidebarVue).not.toMatch(/--hl-|tone-place|tone-item/);
  });
});
