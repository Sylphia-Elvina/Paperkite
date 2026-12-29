import { describe, expect, it } from "vitest";
import appConfirmDialogSource from "@/components/common/AppConfirmDialog.vue?raw";
import statsOverviewSource from "./StatsOverviewPanel.vue?raw";
import settingsSharedCss from "./settings/settingsShared.css?raw";
import settingsAppearanceSource from "./settings/SettingsAppearancePage.vue?raw";
import settingsSyncServerSource from "./settings/SettingsSyncServerPage.vue?raw";
import settingsSyncPolicySource from "./settings/SettingsSyncPolicyPage.vue?raw";
import settingsSyncMaintenanceSource from "./settings/SettingsSyncMaintenancePage.vue?raw";
import settingsEditorSource from "./settings/SettingsEditorPage.vue?raw";
import settingsNumberingSource from "./settings/SettingsNumberingPage.vue?raw";
import settingsMePanelSource from "./SettingsMePanel.vue?raw";

function stripFineHoverBlocks(source: string): string {
  return source.replace(
    /@media\s*\(hover:\s*hover\)\s*and\s*\(pointer:\s*fine\)\s*\{[\s\S]*?\n\}/g,
    "",
  );
}

describe("Package 1 & 2 stats cleanup, touch hover guards, settings select rows, and permanent font import", () => {
  it("removes redundant refresh button from StatsOverviewPanel and guards row hover", () => {
    expect(statsOverviewSource).not.toContain("refresh-btn");
    expect(statsOverviewSource).not.toContain("RefreshCw");
    expect(statsOverviewSource).toContain("refreshWorkspaceStats");
    expect(stripFineHoverBlocks(statsOverviewSource)).not.toMatch(/:hover\b/);
  });

  it("wraps all interactive :hover rules across settings pages and confirm dialog behind pointer: fine", () => {
    const files: Array<[string, string]> = [
      ["settingsShared.css", settingsSharedCss],
      ["SettingsMePanel.vue", settingsMePanelSource],
      ["SettingsAppearancePage.vue", settingsAppearanceSource],
      ["SettingsSyncServerPage.vue", settingsSyncServerSource],
      ["SettingsSyncPolicyPage.vue", settingsSyncPolicySource],
      ["SettingsSyncMaintenancePage.vue", settingsSyncMaintenanceSource],
      ["SettingsEditorPage.vue", settingsEditorSource],
      ["SettingsNumberingPage.vue", settingsNumberingSource],
      ["AppConfirmDialog.vue", appConfirmDialogSource],
    ];
    for (const [name, src] of files) {
      expect(stripFineHoverBlocks(src), `${name} has unguarded :hover`).not.toMatch(/:hover\b/);
    }
    expect(appConfirmDialogSource).toContain("var(--z-confirm)");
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
    expect(settingsMePanelSource).not.toContain("ui.meSubpage = ");
  });
});
