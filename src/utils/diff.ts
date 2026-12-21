export interface DiffLine {
  type: "same" | "add" | "del";
  text: string;
}

/**
 * Lightweight line-based LCS diff for snapshot inspection and conflict preview.
 */
export function computeLineDiff(oldText: string, newText: string): DiffLine[] {
  const a = oldText.replace(/\r\n/g, "\n").split("\n");
  const b = newText.replace(/\r\n/g, "\n").split("\n");
  const m = a.length;
  const n = b.length;

  // Fallback for very large chapters to keep UI snappy
  if (m * n > 250_000) {
    const out: DiffLine[] = [];
    const maxLen = Math.max(m, n);
    for (let i = 0; i < maxLen; i += 1) {
      if (a[i] === b[i]) {
        if (a[i] !== undefined) out.push({ type: "same", text: a[i] });
      } else {
        if (a[i] !== undefined) out.push({ type: "del", text: a[i] });
        if (b[i] !== undefined) out.push({ type: "add", text: b[i] });
      }
    }
    return out;
  }

  const dp: Uint32Array[] = Array.from({ length: m + 1 }, () => new Uint32Array(n + 1));
  for (let i = m - 1; i >= 0; i -= 1) {
    for (let j = n - 1; j >= 0; j -= 1) {
      if (a[i] === b[j]) {
        dp[i][j] = dp[i + 1][j + 1] + 1;
      } else {
        dp[i][j] = dp[i + 1][j] >= dp[i][j + 1] ? dp[i + 1][j] : dp[i][j + 1];
      }
    }
  }

  const result: DiffLine[] = [];
  let i = 0;
  let j = 0;
  while (i < m && j < n) {
    if (a[i] === b[j]) {
      result.push({ type: "same", text: a[i] });
      i += 1;
      j += 1;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      result.push({ type: "del", text: a[i] });
      i += 1;
    } else {
      result.push({ type: "add", text: b[j] });
      j += 1;
    }
  }
  while (i < m) {
    result.push({ type: "del", text: a[i++] });
  }
  while (j < n) {
    result.push({ type: "add", text: b[j++] });
  }
  return result;
}

export interface ConflictDiffBlock {
  id: number;
  kind: "same" | "diff";
  leftLines: string[];
  rightLines: string[];
}

/**
 * Groups line-level diffs into side-by-side blocks so users can compare
 * current vs conflict versions and adopt either side per block.
 */
export function computeSideBySideBlocks(leftText: string, rightText: string): ConflictDiffBlock[] {
  const lines = computeLineDiff(leftText, rightText);
  const blocks: ConflictDiffBlock[] = [];
  let nextId = 0;

  let i = 0;
  while (i < lines.length) {
    if (lines[i].type === "same") {
      const same: string[] = [];
      while (i < lines.length && lines[i].type === "same") {
        same.push(lines[i].text);
        i += 1;
      }
      blocks.push({ id: nextId++, kind: "same", leftLines: same, rightLines: same });
    } else {
      const left: string[] = [];
      const right: string[] = [];
      while (i < lines.length && lines[i].type !== "same") {
        if (lines[i].type === "del") {
          left.push(lines[i].text);
        } else {
          right.push(lines[i].text);
        }
        i += 1;
      }
      blocks.push({ id: nextId++, kind: "diff", leftLines: left, rightLines: right });
    }
  }

  return blocks;
}
