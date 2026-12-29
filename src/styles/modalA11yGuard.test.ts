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

const WRAPPER_SHELL_PATHS = [
  "../components/common/AppDialogFrame.vue",
  "../components/common/AppWorkflowShell.vue",
];

interface AstProp {
  type: number;
  name: string;
  value?: { content?: string };
  arg?: { content?: string };
}

interface AstNode {
  type: number;
  tag?: string;
  props?: AstProp[];
  children?: AstNode[];
}

const NODE_TYPE_ELEMENT = 1;
const PROP_TYPE_ATTRIBUTE = 6;
const PROP_TYPE_DIRECTIVE = 7;

function collectElements(root: AstNode | undefined): AstNode[] {
  const result: AstNode[] = [];
  if (!root) return result;
  const walk = (node: AstNode) => {
    if (node.type === NODE_TYPE_ELEMENT) {
      result.push(node);
    }
    if (Array.isArray(node.children)) {
      for (const child of node.children) {
        walk(child);
      }
    }
  };
  walk(root);
  return result;
}

function getTopLevelElements(root: AstNode | undefined): AstNode[] {
  if (!root || !Array.isArray(root.children)) return [];
  return root.children.filter((child) => child.type === NODE_TYPE_ELEMENT);
}

function getStaticAttr(el: AstNode, attrName: string): string | null {
  for (const prop of el.props ?? []) {
    if (prop.type === PROP_TYPE_ATTRIBUTE && prop.name === attrName) {
      return prop.value?.content ?? "";
    }
  }
  return null;
}

function hasPropOrBind(el: AstNode, attrName: string): boolean {
  for (const prop of el.props ?? []) {
    if (prop.type === PROP_TYPE_ATTRIBUTE && prop.name === attrName) {
      return true;
    }
    if (prop.type === PROP_TYPE_DIRECTIVE && prop.name === "bind" && prop.arg?.content === attrName) {
      return true;
    }
  }
  return false;
}

function hasDirective(el: AstNode, dirName: string, argName?: string): boolean {
  for (const prop of el.props ?? []) {
    if (prop.type === PROP_TYPE_DIRECTIVE && prop.name === dirName) {
      if (!argName || prop.arg?.content === argName) {
        return true;
      }
    }
  }
  return false;
}

function isRequiredModalComponent(relPath: string): boolean {
  const fileName = relPath.split("/").pop() ?? "";
  return fileName.endsWith("Modal.vue") || fileName.endsWith("Dialog.vue");
}

describe("modal accessibility static guard", () => {
  it("restricts raw v-backdrop-close to AppModalShell and dialogStack-managed mobile swipe drawers", () => {
    const entries = Object.entries(vueSources).sort(([a], [b]) => a.localeCompare(b));
    expect(entries.length).toBeGreaterThan(0);

    const violations: string[] = [];

    for (const [relPath, source] of entries) {
      const { descriptor } = parse(source, { filename: relPath });
      const script = descriptor.scriptSetup?.content ?? descriptor.script?.content ?? "";
      const elements = collectElements(descriptor.template?.ast as AstNode | undefined);

      const hasBackdropDirective = elements.some((el) => hasDirective(el, "backdrop-close"));
      if (!hasBackdropDirective) continue;

      if (!BACKDROP_DIRECTIVE_ALLOWLIST.has(relPath)) {
        violations.push(`${relPath}: raw v-backdrop-close used outside AppModalShell allowlist`);
        continue;
      }

      if (SWIPE_DRAWER_ALLOWLIST.has(relPath)) {
        const dialogEl = elements.find((el) => getStaticAttr(el, "role") === "dialog");
        if (!dialogEl) {
          violations.push(`${relPath}: missing role="dialog" element`);
        } else if (getStaticAttr(dialogEl, "aria-modal") !== "true") {
          violations.push(`${relPath}: dialog element missing aria-modal="true"`);
        }
        if (!script.includes("pushDialog") || !script.includes("popDialog")) {
          violations.push(`${relPath}: mobile swipe drawer must integrate with dialogStack`);
        }
        if (!script.includes("onBeforeUnmount")) {
          violations.push(`${relPath}: mobile swipe drawer must clean up dialogStack on unmount`);
        }
        const hasTouchCancel = elements.some((el) => hasDirective(el, "on", "touchcancel"));
        if (!hasTouchCancel) {
          violations.push(`${relPath}: mobile swipe drawer missing @touchcancel reset handler`);
        }
      }
    }

    expect(violations).toEqual([]);
  });

  it("ensures AppDialogFrame and AppWorkflowShell are single-root AppModalShell wrappers with accessible naming and close lock", () => {
    const violations: string[] = [];

    for (const relPath of WRAPPER_SHELL_PATHS) {
      const source = vueSources[relPath];
      if (!source) {
        violations.push(`${relPath}: missing shell component`);
        continue;
      }
      const { descriptor } = parse(source, { filename: relPath });
      const script = descriptor.scriptSetup?.content ?? descriptor.script?.content ?? "";
      const topEls = getTopLevelElements(descriptor.template?.ast as AstNode | undefined);

      if (
        !/import\s+AppModalShell\s+from\s+["']@\/components\/common\/AppModalShell\.vue["']/.test(
          script,
        )
      ) {
        violations.push(`${relPath}: missing AppModalShell import`);
      }

      if (topEls.length !== 1 || topEls[0].tag !== "AppModalShell") {
        violations.push(`${relPath}: root element must be a single <AppModalShell>`);
        continue;
      }

      const rootEl = topEls[0];
      if (!hasPropOrBind(rootEl, "aria-label") || !hasPropOrBind(rootEl, "aria-labelledby")) {
        violations.push(`${relPath}: <AppModalShell> must forward aria-label and aria-labelledby`);
      }
      if (!hasDirective(rootEl, "bind", "close-disabled")) {
        violations.push(`${relPath}: <AppModalShell> must forward :close-disabled`);
      }
      if (
        relPath.endsWith("AppWorkflowShell.vue") &&
        !hasDirective(rootEl, "bind", "escape-as-back")
      ) {
        violations.push(`${relPath}: <AppModalShell> must forward :escape-as-back`);
      }
    }

    expect(violations).toEqual([]);
  });

  it("requires every *Modal.vue, TransferDialog.vue, and AppConfirmDialog.vue to use AppModalShell, AppDialogFrame, or AppWorkflowShell with accessible name", () => {
    const entries = Object.entries(vueSources)
      .filter(([relPath]) => isRequiredModalComponent(relPath))
      .sort(([a], [b]) => a.localeCompare(b));

    // 15 modal components (TrashModal migrated to SettingsTrashPage; BookEditModal unified book create/edit).
    expect(entries.length).toBeGreaterThanOrEqual(15);

    const violations: string[] = [];

    for (const [relPath, source] of entries) {
      const { descriptor } = parse(source, { filename: relPath });
      const script = descriptor.scriptSetup?.content ?? descriptor.script?.content ?? "";
      const rootAst = descriptor.template?.ast as AstNode | undefined;
      const elements = collectElements(rootAst);

      const hasModalShellImport =
        /import\s+AppModalShell\s+from\s+["']@\/components\/common\/AppModalShell\.vue["']/.test(
          script,
        );
      const hasDialogFrameImport =
        /import\s+AppDialogFrame\s+from\s+["']@\/components\/common\/AppDialogFrame\.vue["']/.test(
          script,
        );
      const hasWorkflowShellImport =
        /import\s+AppWorkflowShell\s+from\s+["']@\/components\/common\/AppWorkflowShell\.vue["']/.test(
          script,
        );

      if (!hasModalShellImport && !hasDialogFrameImport && !hasWorkflowShellImport) {
        violations.push(
          `${relPath}: missing AppModalShell, AppDialogFrame, or AppWorkflowShell import`,
        );
      }

      const shellEl = elements.find(
        (el) =>
          el.tag === "AppModalShell" ||
          el.tag === "AppDialogFrame" ||
          el.tag === "AppWorkflowShell",
      );
      if (!shellEl) {
        violations.push(
          `${relPath}: missing <AppModalShell>, <AppDialogFrame>, or <AppWorkflowShell> in template`,
        );
        continue;
      }

      if (
        !hasPropOrBind(shellEl, "aria-label") &&
        !hasPropOrBind(shellEl, "aria-labelledby") &&
        !hasPropOrBind(shellEl, "title")
      ) {
        violations.push(`${relPath}: overlay shell missing aria-label, aria-labelledby, or title`);
      }

      if (shellEl.tag === "AppDialogFrame" || shellEl.tag === "AppWorkflowShell") {
        const topEls = getTopLevelElements(rootAst);
        if (topEls.length !== 1 || topEls[0].tag !== shellEl.tag) {
          violations.push(
            `${relPath}: components using <${shellEl.tag}> must keep it as the single root element for outer <Transition> enter/leave animations`,
          );
        }
      }
    }

    expect(violations).toEqual([]);
  });

  it("enforces AppDialogPortal host contract: no v-if on portal itself and exactly one direct child element", () => {
    const entries = Object.entries(vueSources).sort(([a], [b]) => a.localeCompare(b));
    const violations: string[] = [];
    let portalCount = 0;

    for (const [relPath, source] of entries) {
      const { descriptor } = parse(source, { filename: relPath });
      const elements = collectElements(descriptor.template?.ast as AstNode | undefined);

      for (const el of elements) {
        if (el.tag !== "AppDialogPortal") continue;
        portalCount += 1;

        if (
          hasDirective(el, "if") ||
          hasDirective(el, "else-if") ||
          hasDirective(el, "else")
        ) {
          violations.push(
            `${relPath}: <AppDialogPortal> must not carry v-if/v-else-if/v-else (put v-if on its single child so leave transition runs)`,
          );
        }

        const directChildren = (el.children ?? []).filter(
          (child) => child.type === NODE_TYPE_ELEMENT,
        );
        if (directChildren.length !== 1) {
          violations.push(
            `${relPath}: <AppDialogPortal> must wrap exactly 1 direct child element (found ${directChildren.length})`,
          );
        }
      }
    }

    expect(portalCount).toBeGreaterThanOrEqual(15);
    expect(violations).toEqual([]);
  });
});
