import { describe, expect, it } from "vitest";
import appVueSource from "@/App.vue?raw";
import appConfirmDialogSource from "@/components/common/AppConfirmDialog.vue?raw";
import appDialogFrameSource from "@/components/common/AppDialogFrame.vue?raw";
import appWorkflowShellSource from "@/components/common/AppWorkflowShell.vue?raw";
import conflictMergeModalSource from "@/components/ConflictMergeModal.vue?raw";
import globalSearchSource from "@/components/GlobalSearchModal.vue?raw";
import snapshotModalSource from "@/components/SnapshotModal.vue?raw";
import syncPreviewModalSource from "@/components/SyncPreviewModal.vue?raw";
import catalogRenumberModalSource from "@/components/catalog/CatalogRenumberModal.vue?raw";
import moveToVolumeModalSource from "@/components/catalog/MoveToVolumeModal.vue?raw";
import authorProfileModalSource from "@/components/lobby/AuthorProfileModal.vue?raw";
import bookEditModalSource from "@/components/lobby/BookEditModal.vue?raw";
import bookshelfPanelSource from "@/components/lobby/BookshelfPanel.vue?raw";
import mobileBottomSheetSource from "@/components/mobile/MobileBottomSheet.vue?raw";
import mobileEntityPreviewSheetSource from "@/components/mobile/MobileEntityPreviewSheet.vue?raw";
import mobileLeftDrawerSource from "@/components/mobile/MobileLeftDrawer.vue?raw";
import mobilePunctuationBarSource from "@/components/mobile/MobilePunctuationBar.vue?raw";
import transferDialogSource from "@/components/transfer/TransferDialog.vue?raw";
import transferImportPanelSource from "@/components/transfer/TransferImportPanel.vue?raw";
import batchMoveVolumeModalSource from "@/components/workspace/BatchMoveVolumeModal.vue?raw";
import batchTagModalSource from "@/components/workspace/BatchTagModal.vue?raw";
import bookSearchSidebarSource from "@/components/workspace/BookSearchSidebar.vue?raw";
import createItemModalSource from "@/components/workspace/CreateItemModal.vue?raw";
import quickToolsConfigModalSource from "@/components/workspace/QuickToolsConfigModal.vue?raw";
import tagManagerModalSource from "@/components/workspace/TagManagerModal.vue?raw";
import mobileSheetSharedCss from "@/styles/mobileSheetShared.css?raw";
import searchSharedCss from "@/styles/searchShared.css?raw";
import mobileBookHubSource from "@/views/mobile/MobileBookHubView.vue?raw";
import statsOverviewSource from "./StatsOverviewPanel.vue?raw";
import settingsSharedCss from "./settings/settingsShared.css?raw";
import settingsAppearanceSource from "./settings/SettingsAppearancePage.vue?raw";
import settingsSyncServerSource from "./settings/SettingsSyncServerPage.vue?raw";
import settingsSyncPolicySource from "./settings/SettingsSyncPolicyPage.vue?raw";
import settingsSyncMaintenanceSource from "./settings/SettingsSyncMaintenancePage.vue?raw";
import settingsEditorSource from "./settings/SettingsEditorPage.vue?raw";
import settingsNumberingSource from "./settings/SettingsNumberingPage.vue?raw";
import settingsTrashSource from "./settings/SettingsTrashPage.vue?raw";
import settingsMePanelSource from "./SettingsMePanel.vue?raw";

function stripFineHoverBlocks(source: string): string {
  const headerRe = /@media\s*\(hover:\s*hover\)\s*and\s*\(pointer:\s*fine\)\s*\{/g;
  let result = "";
  let cursor = 0;

  while (cursor < source.length) {
    headerRe.lastIndex = cursor;
    const match = headerRe.exec(source);
    if (!match) {
      result += source.slice(cursor);
      break;
    }

    result += source.slice(cursor, match.index);
    let idx = match.index + match[0].length;
    let depth = 1;
    while (idx < source.length && depth > 0) {
      const ch = source[idx];
      if (ch === "{") depth += 1;
      else if (ch === "}") depth -= 1;
      idx += 1;
    }
    cursor = idx;
  }

  return result;
}

describe("Package 1-4 stats cleanup, touch hover guards, settings select rows, and overlay layering", () => {
  it("removes redundant refresh button from StatsOverviewPanel and guards row hover", () => {
    expect(statsOverviewSource).not.toContain("refresh-btn");
    expect(statsOverviewSource).not.toContain("RefreshCw");
    expect(statsOverviewSource).toContain("refreshWorkspaceStats");
    expect(stripFineHoverBlocks(statsOverviewSource)).not.toMatch(/:hover\b/);
  });

  it("wraps all interactive :hover rules across settings pages, overlays, dialogs, search, and mobile sheets behind pointer: fine", () => {
    const files: Array<[string, string]> = [
      ["settingsShared.css", settingsSharedCss],
      ["SettingsMePanel.vue", settingsMePanelSource],
      ["SettingsAppearancePage.vue", settingsAppearanceSource],
      ["SettingsSyncServerPage.vue", settingsSyncServerSource],
      ["SettingsSyncPolicyPage.vue", settingsSyncPolicySource],
      ["SettingsSyncMaintenancePage.vue", settingsSyncMaintenanceSource],
      ["SettingsEditorPage.vue", settingsEditorSource],
      ["SettingsNumberingPage.vue", settingsNumberingSource],
      ["SettingsTrashPage.vue", settingsTrashSource],
      ["AppConfirmDialog.vue", appConfirmDialogSource],
      ["AppDialogFrame.vue", appDialogFrameSource],
      ["AppWorkflowShell.vue", appWorkflowShellSource],
      ["BookEditModal.vue", bookEditModalSource],
      ["AuthorProfileModal.vue", authorProfileModalSource],
      ["CreateItemModal.vue", createItemModalSource],
      ["QuickToolsConfigModal.vue", quickToolsConfigModalSource],
      ["TagManagerModal.vue", tagManagerModalSource],
      ["CatalogRenumberModal.vue", catalogRenumberModalSource],
      ["MoveToVolumeModal.vue", moveToVolumeModalSource],
      ["BatchMoveVolumeModal.vue", batchMoveVolumeModalSource],
      ["BatchTagModal.vue", batchTagModalSource],
      ["GlobalSearchModal.vue", globalSearchSource],
      ["BookSearchSidebar.vue", bookSearchSidebarSource],
      ["SyncPreviewModal.vue", syncPreviewModalSource],
      ["SnapshotModal.vue", snapshotModalSource],
      ["ConflictMergeModal.vue", conflictMergeModalSource],
      ["TransferDialog.vue", transferDialogSource],
      ["TransferImportPanel.vue", transferImportPanelSource],
      ["MobileBottomSheet.vue", mobileBottomSheetSource],
      ["MobileEntityPreviewSheet.vue", mobileEntityPreviewSheetSource],
      ["MobileLeftDrawer.vue", mobileLeftDrawerSource],
      ["MobilePunctuationBar.vue", mobilePunctuationBarSource],
      ["mobileSheetShared.css", mobileSheetSharedCss],
      ["searchShared.css", searchSharedCss],
    ];
    for (const [name, src] of files) {
      expect(stripFineHoverBlocks(src), `${name} has unguarded :hover`).not.toMatch(/:hover\b/);
    }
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
