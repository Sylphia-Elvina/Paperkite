import { compileStyle, parse } from "vue/compiler-sfc";
import { describe, expect, it } from "vitest";
import baseCss from "./base.css?raw";
import tokensCss from "./tokens.css?raw";
import appearanceSettingsTs from "../stores/ui/useAppearanceSettings.ts?raw";

const vueSources = import.meta.glob("../**/*.vue", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

const cssSources = import.meta.glob("../**/*.css", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

function normalizeRelToSrc(relFromStylesDir: string): string {
  const parts = ["src", "styles", ...relFromStylesDir.replace(/\\/g, "/").split("/")];
  const stack: string[] = [];
  for (const part of parts) {
    if (!part || part === ".") continue;
    if (part === "..") stack.pop();
    else stack.push(part);
  }
  return stack.join("/");
}

const cssBySrcPath = new Map<string, string>(
  Object.entries(cssSources).map(([key, content]) => [normalizeRelToSrc(key), content]),
);

function resolveStyleSrcContent(vueRelPath: string, srcAttr: string): string | null {
  if (srcAttr.startsWith("@/")) {
    return cssBySrcPath.get(`src/${srcAttr.slice(2)}`) ?? null;
  }
  const vueSrcPath = normalizeRelToSrc(vueRelPath);
  const vueDirParts = vueSrcPath.split("/").slice(0, -1);
  const stack = [...vueDirParts];
  for (const part of srcAttr.replace(/\\/g, "/").split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") stack.pop();
    else stack.push(part);
  }
  return cssBySrcPath.get(stack.join("/")) ?? null;
}

function extractRuntimeCssVarDefinitions(source: string): Set<string> {
  const defs = new Set<string>();
  const re = /setProperty\(\s*["'](--[a-zA-Z0-9_-]+)["']/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(source)) !== null) {
    defs.add(match[1]);
  }
  return defs;
}

function extractCssVarDefinitions(source: string): Set<string> {
  const stripped = source.replace(/\/\*[\s\S]*?\*\//g, "");
  const defs = new Set<string>();
  const re = /(--[a-zA-Z0-9_-]+)\s*:/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(stripped)) !== null) {
    defs.add(match[1]);
  }
  return defs;
}

function extractCssVarReferences(source: string): string[] {
  const stripped = source.replace(/\/\*[\s\S]*?\*\//g, "");
  const refs: string[] = [];
  const re = /var\(\s*(--[a-zA-Z0-9_-]+)/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(stripped)) !== null) {
    refs.push(match[1]);
  }
  return refs;
}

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

        let styleContent = style.content;
        let styleLabel = `${relPath} (style[${idx}])`;
        if (style.src) {
          const resolvedContent = resolveStyleSrcContent(relPath, style.src);
          if (resolvedContent === null) {
            violations.push(`${relPath} (style[${idx}]): unresolved scoped style src="${style.src}"`);
            continue;
          }
          styleContent = resolvedContent;
          styleLabel = `${relPath} (style[${idx}] src=${style.src})`;
        }

        const stripped = styleContent.replace(/\/\*[\s\S]*?\*\//g, "");
        if (/(?:::v-global|:global)\s*\(/.test(stripped)) {
          violations.push(
            `${styleLabel}: found :global()/::v-global() inside <style scoped>`,
          );
        }

        const compiled = compileStyle({
          source: styleContent,
          filename: relPath,
          id: `data-v-test-${idx}`,
          scoped: true,
        });
        expect(compiled.errors).toEqual([]);

        if (/html\[data-paperkite-ime-(?:open|visible)=["']?1["']?\]\s*[,{]/.test(compiled.code)) {
          violations.push(`${styleLabel}: compiled bare html[data-paperkite-ime-*] rule`);
        }
        if (/(?:^|[},])\s*\[data-theme=["']?dark["']?\]\s*\{/.test(compiled.code)) {
          violations.push(`${styleLabel}: compiled bare [data-theme="dark"] rule`);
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

  it("never references undefined CSS custom properties in stylesheets or Vue SFC styles", () => {
    const styleSheets = Object.entries(cssSources).sort(([a], [b]) => a.localeCompare(b));
    expect(styleSheets.length).toBeGreaterThanOrEqual(6);

    const globalDefined = extractRuntimeCssVarDefinitions(appearanceSettingsTs);
    for (const [, css] of styleSheets) {
      for (const name of extractCssVarDefinitions(css)) {
        globalDefined.add(name);
      }
    }

    const violations: string[] = [];

    for (const [filePath, css] of styleSheets) {
      for (const refName of extractCssVarReferences(css)) {
        if (!globalDefined.has(refName)) {
          violations.push(`${filePath}: undefined CSS variable ${refName}`);
        }
      }
    }

    const entries = Object.entries(vueSources).sort(([a], [b]) => a.localeCompare(b));
    for (const [relPath, source] of entries) {
      const { descriptor } = parse(source, { filename: relPath });
      const localDefined = extractCssVarDefinitions(source);
      for (const [idx, style] of descriptor.styles.entries()) {
        let styleContent = style.content;
        if (style.src) {
          const resolvedContent = resolveStyleSrcContent(relPath, style.src);
          if (resolvedContent !== null) {
            styleContent = resolvedContent;
            for (const name of extractCssVarDefinitions(styleContent)) {
              localDefined.add(name);
            }
          }
        }
        for (const refName of extractCssVarReferences(styleContent)) {
          if (!globalDefined.has(refName) && !localDefined.has(refName)) {
            violations.push(`${relPath} (style[${idx}]): undefined CSS variable ${refName}`);
          }
        }
      }
    }

    expect(violations).toEqual([]);
  });
});
