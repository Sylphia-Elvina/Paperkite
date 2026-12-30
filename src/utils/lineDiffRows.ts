import type { DiffLine } from "@/utils/diff";

export interface DisplayDiffRow {
  kind: "line" | "fold";
  type?: DiffLine["type"];
  text?: string;
  foldKey?: string;
  foldedCount?: number;
}

export interface BuildDisplayDiffRowsOptions {
  foldUnchanged?: boolean;
  contextRadius?: number;
  expandedFoldKeys?: ReadonlySet<string>;
}

export function buildDisplayDiffRows(
  lines: DiffLine[],
  options: BuildDisplayDiffRowsOptions = {},
): DisplayDiffRow[] {
  const foldUnchanged = options.foldUnchanged ?? true;
  const rawRadius = options.contextRadius ?? 1;
  const contextRadius = Number.isFinite(rawRadius)
    ? Math.max(0, Math.floor(rawRadius))
    : 1;
  const expandedFoldKeys = options.expandedFoldKeys;

  if (!foldUnchanged || !lines.some((line) => line.type !== "same")) {
    return lines.map((line) => ({
      kind: "line",
      type: line.type,
      text: line.text,
    }));
  }

  const visible = new Array<boolean>(lines.length).fill(false);
  for (let i = 0; i < lines.length; i += 1) {
    if (lines[i].type !== "same") {
      const start = Math.max(0, i - contextRadius);
      const end = Math.min(lines.length - 1, i + contextRadius);
      for (let j = start; j <= end; j += 1) {
        visible[j] = true;
      }
    }
  }

  const rows: DisplayDiffRow[] = [];
  let runStart: number | null = null;

  const flushHiddenRun = (endInclusive: number) => {
    if (runStart === null) return;
    const foldKey = `${runStart}-${endInclusive}`;
    if (expandedFoldKeys?.has(foldKey)) {
      for (let k = runStart; k <= endInclusive; k += 1) {
        rows.push({
          kind: "line",
          type: lines[k].type,
          text: lines[k].text,
        });
      }
    } else {
      rows.push({
        kind: "fold",
        foldKey,
        foldedCount: endInclusive - runStart + 1,
      });
    }
    runStart = null;
  };

  for (let i = 0; i < lines.length; i += 1) {
    if (visible[i]) {
      flushHiddenRun(i - 1);
      rows.push({
        kind: "line",
        type: lines[i].type,
        text: lines[i].text,
      });
    } else if (runStart === null) {
      runStart = i;
    }
  }
  flushHiddenRun(lines.length - 1);

  return rows;
}
