import { describe, expect, it } from "vitest";
import appVueSource from "@/App.vue?raw";
import appConfirmDialogSource from "@/components/common/AppConfirmDialog.vue?raw";
import appDialogFrameSource from "@/components/common/AppDialogFrame.vue?raw";
import appWorkflowShellSource from "@/components/common/AppWorkflowShell.vue?raw";
import bookshelfPanelSource from "@/components/lobby/BookshelfPanel.vue?raw";
import mobileBookHubSource from "@/views/mobile/MobileBookHubView.vue?raw";
import statsOverviewSource from "./StatsOverviewPanel.vue?raw";
import settingsEditorSource from "./settings/SettingsEditorPage.vue?raw";
import settingsNumberingSource from "./settings/SettingsNumberingPage.vue?raw";
import settingsSyncPolicySource from "./settings/SettingsSyncPolicyPage.vue?raw";
import settingsMePanelSource from "./SettingsMePanel.vue?raw";

const allStyleSources = import.meta.glob("../../**/*.{vue,css}", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

function extractStyleContent(relPath: string, source: string): string {
  if (relPath.endsWith(".css")) return source;
  const blocks = source.match(/<style\b[^>]*>[\s\S]*?<\/style>/g);
  return blocks ? blocks.join("\n") : "";
}

function stripCssCommentsAndFineHoverBlocks(css: string): string {
  const withoutComments = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const headerRe = /@media\s*\(hover:\s*hover\)\s*and\s*\(pointer:\s*fine\)\s*\{/g;
  let result = "";
  let cursor = 0;

  while (cursor < withoutComments.length) {
    headerRe.lastIndex = cursor;
    const match = headerRe.exec(withoutComments);
    if (!match) {
      result += withoutComments.slice(cursor);
      break;
    }

    result += withoutComments.slice(cursor, match.index);
    let idx = match.index + match[0].length;
    let depth = 1;
    while (idx < withoutComments.length && depth > 0) {
      const ch = withoutComments[idx];
      if (ch === "{") depth += 1;
      else if (ch === "}") depth -= 1;
      idx += 1;
    }
    cursor = idx;
  }

  return result;
}

describe("Package 1-4 stats cleanup, repo-wide touch hover guard, settings select rows, and overlay layering", () => {
  it("removes redundant refresh button from StatsOverviewPanel and guards row hover", () => {
    expect(statsOverviewSource).not.toContain("refresh-btn");
    expect(statsOverviewSource).not.toContain("RefreshCw");
    expect(statsOverviewSource).toContain("refreshWorkspaceStats");
    expect(
      stripCssCommentsAndFineHoverBlocks(extractStyleContent("StatsOverviewPanel.vue", statsOverviewSource)),
    ).not.toMatch(/:hover\b/);
  });

  it("wraps all :hover rules across every .vue and .css file in src/ behind @media (hover: hover) and (pointer: fine)", () => {
    const entries = Object.entries(allStyleSources).sort(([a], [b]) => a.localeCompare(b));
    expect(entries.length).toBeGreaterThanOrEqual(60);

    const violations: string[] = [];
    for (const [relPath, source] of entries) {
      const css = extractStyleContent(relPath, source);
      if (!css) continue;
      if (/:hover\b/.test(stripCssCommentsAndFineHoverBlocks(css))) {
        violations.push(relPath);
      }
    }
    expect(violations).toEqual([]);

    expect(appConfirmDialogSource).toContain("var(--z-confirm)");
    expect(appDialogFrameSource).toContain("var(--z-dialog)");
    expect(appWorkflowShellSource).toContain("var(--z-workflow)");
    expect(appVueSource).toContain("var(--z-toast)");
    expect(appVueSource).toContain("tryCloseTopDialog");
    expect(bookshelfPanelSource).toContain("BookEditModal");
    expect(mobileBookHubSource).toContain("BookEditModal");
    expect(bookshelfPanelSource).not.toContain("AppModalShell");
    expect(mobileBookHubSource).not.toContain("AppModalShell");
  });

  it("uses SettingsSelectRow for all 7 upgraded settings options and permanent custom font import UI", () => {
    expect(settingsSyncPolicySource).toContain('label="同步模式"');
    expect(settingsEditorSource).toContain('label="正文字体"');
    expect(settingsEditorSource).toContain('label="作用文档"');
    expect(settingsEditorSource).toContain('label="段落空行"');
    expect(settingsNumberingSource).toContain('label="分卷编号格式"');
    expect(settingsNumberingSource).toContain('label="章节编号格式"');
    expect(settingsNumberingSource).toContain('label="跨分卷章节编号"');

    // Permanent import row + conditional custom option only after import + delete action
    expect(settingsEditorSource).toContain("导入本机字体");
    expect(settingsEditorSource).toContain("if (!ui.customFontInfo)");
    expect(settingsEditorSource).toContain("handleClearCustomFont");
  });

  it("wires dual-platform meSubpage transitions and navigateMeSubpage in SettingsMePanel", () => {
    expect(settingsMePanelSource).toContain('<Transition :name="meTransitionName">');
    expect(settingsMePanelSource).toContain("pk-page-forward");
    expect(settingsMePanelSource).toContain("pk-page-back");
    expect(settingsMePanelSource).toContain("pk-tab-fade");
    expect(settingsMePanelSource).toContain("ui.navigateMeSubpage(");
    expect(settingsMePanelSource).toContain("SettingsTrashPage");
    expect(settingsMePanelSource).not.toContain("ui.meSubpage = ");
    expect(settingsMePanelSource).not.toContain("open-trash");
    expect(appVueSource).not.toContain("TrashModal");
    expect(appVueSource).toContain('Transition name="pk-workflow-page"');
  });
});
