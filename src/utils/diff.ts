export interface DiffLine {
  type: "same" | "add" | "del";
  text: string;
}

export interface LineDiffResult {
  lines: DiffLine[];
  degraded: boolean;
}

export interface ConflictDiffBlock {
  id: number;
  kind: "same" | "diff";
  leftLines: string[];
  rightLines: string[];
}

export interface SideBySideDiffResult {
  blocks: ConflictDiffBlock[];
  degraded: boolean;
}

const MYERS_MAX_D = 1600;
const MYERS_MAX_TOTAL_OPS = 12_000_000;

interface AnchorPair {
  aIdx: number;
  bIdx: number;
}

interface DiffBudget {
  degraded: boolean;
  ops: number;
}

type DiffTask =
  | { kind: "same"; aStart: number; aEnd: number }
  | { kind: "range"; aStart: number; aEnd: number; bStart: number; bEnd: number };

function splitNormalizedLines(text: string): string[] {
  return text.replace(/\r\n?/g, "\n").split("\n");
}

function appendLines(
  out: DiffLine[],
  type: DiffLine["type"],
  lines: string[],
  start: number,
  end: number,
) {
  for (let i = start; i < end; i += 1) {
    out.push({ type, text: lines[i] });
  }
}

function appendLinearFallback(
  out: DiffLine[],
  a: string[],
  aStart: number,
  aEnd: number,
  b: string[],
  bStart: number,
  bEnd: number,
) {
  const n = aEnd - aStart;
  const m = bEnd - bStart;
  const maxLen = Math.max(n, m);
  for (let i = 0; i < maxLen; i += 1) {
    const hasA = i < n;
    const hasB = i < m;
    if (hasA && hasB && a[aStart + i] === b[bStart + i]) {
      out.push({ type: "same", text: a[aStart + i] });
    } else {
      if (hasA) out.push({ type: "del", text: a[aStart + i] });
      if (hasB) out.push({ type: "add", text: b[bStart + i] });
    }
  }
}

/**
 * Finds the longest increasing subsequence of unique non-blank matching lines
 * between a[aStart..aEnd) and b[bStart..bEnd) using O(K log K) patience sorting.
 */
function findPatienceAnchors(
  a: string[],
  aStart: number,
  aEnd: number,
  b: string[],
  bStart: number,
  bEnd: number,
): AnchorPair[] {
  const uniqueA = new Map<string, number>();
  for (let i = aStart; i < aEnd; i += 1) {
    const line = a[i];
    if (line.trim().length === 0) continue;
    uniqueA.set(line, uniqueA.has(line) ? -1 : i);
  }
  if (uniqueA.size === 0) return [];

  const uniqueB = new Map<string, number>();
  for (let j = bStart; j < bEnd; j += 1) {
    const line = b[j];
    if (line.trim().length === 0) continue;
    if (!uniqueA.has(line) || uniqueA.get(line) === -1) continue;
    uniqueB.set(line, uniqueB.has(line) ? -1 : j);
  }
  if (uniqueB.size === 0) return [];

  const candidates: AnchorPair[] = [];
  for (let i = aStart; i < aEnd; i += 1) {
    const line = a[i];
    if (line.trim().length === 0) continue;
    if (uniqueA.get(line) !== i) continue;
    const bIdx = uniqueB.get(line);
    if (bIdx === undefined || bIdx === -1) continue;
    candidates.push({ aIdx: i, bIdx });
  }
  if (candidates.length === 0) return [];

  const kLen = candidates.length;
  const pileTops: number[] = [];
  const prev = new Int32Array(kLen);
  prev.fill(-1);

  for (let c = 0; c < kLen; c += 1) {
    const targetB = candidates[c].bIdx;
    let lo = 0;
    let hi = pileTops.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (candidates[pileTops[mid]].bIdx < targetB) {
        lo = mid + 1;
      } else {
        hi = mid;
      }
    }
    if (lo > 0) {
      prev[c] = pileTops[lo - 1];
    }
    if (lo === pileTops.length) {
      pileTops.push(c);
    } else {
      pileTops[lo] = c;
    }
  }

  const anchors: AnchorPair[] = [];
  let cursor = pileTops[pileTops.length - 1];
  while (cursor !== -1) {
    anchors.push(candidates[cursor]);
    cursor = prev[cursor];
  }
  anchors.reverse();
  return anchors;
}

/**
 * Computes Myers Shortest Edit Script for a subrange within edit-distance and
 * total-step budgets. Returns false when budget is exceeded.
 */
function appendMyersDiff(
  out: DiffLine[],
  a: string[],
  aStart: number,
  aEnd: number,
  b: string[],
  bStart: number,
  bEnd: number,
  budget: DiffBudget,
): boolean {
  const n = aEnd - aStart;
  const m = bEnd - bStart;
  const maxD = Math.min(n + m, MYERS_MAX_D);
  if (budget.ops >= MYERS_MAX_TOTAL_OPS) {
    return false;
  }

  const offset = maxD;
  const v = new Int32Array(2 * maxD + 1);
  const trace: Int32Array[] = [];

  let reachedD = -1;
  for (let d = 0; d <= maxD; d += 1) {
    if (budget.ops >= MYERS_MAX_TOTAL_OPS) {
      return false;
    }
    trace.push(v.slice(offset - d, offset + d + 1));

    for (let k = -d; k <= d; k += 2) {
      budget.ops += 1;
      if (budget.ops > MYERS_MAX_TOTAL_OPS) {
        return false;
      }
      let x: number;
      if (k === -d || (k !== d && v[offset + k - 1] < v[offset + k + 1])) {
        x = v[offset + k + 1];
      } else {
        x = v[offset + k - 1] + 1;
      }
      let y = x - k;
      while (x >= 0 && y >= 0 && x < n && y < m && a[aStart + x] === b[bStart + y]) {
        budget.ops += 1;
        if (budget.ops > MYERS_MAX_TOTAL_OPS) {
          return false;
        }
        x += 1;
        y += 1;
      }
      v[offset + k] = x;
      if (x === n && y === m) {
        reachedD = d;
        break;
      }
    }

    if (reachedD !== -1) break;
  }

  if (reachedD === -1) {
    return false;
  }

  const reversed: DiffLine[] = [];
  let x = n;
  let y = m;

  for (let d = reachedD; d > 0; d -= 1) {
    const prevV = trace[d];
    const k = x - y;
    let prevK: number;
    if (k === -d || (k !== d && prevV[d + k - 1] < prevV[d + k + 1])) {
      prevK = k + 1;
    } else {
      prevK = k - 1;
    }
    const prevX = prevV[d + prevK];
    const prevY = prevX - prevK;

    while (x > prevX && y > prevY) {
      x -= 1;
      y -= 1;
      reversed.push({ type: "same", text: a[aStart + x] });
    }

    if (x === prevX) {
      reversed.push({ type: "add", text: b[bStart + prevY] });
    } else {
      reversed.push({ type: "del", text: a[aStart + prevX] });
    }
    x = prevX;
    y = prevY;
  }

  while (x > 0 && y > 0) {
    x -= 1;
    y -= 1;
    reversed.push({ type: "same", text: a[aStart + x] });
  }

  for (let i = reversed.length - 1; i >= 0; i -= 1) {
    out.push(reversed[i]);
  }
  return true;
}

/**
 * Computes line-level diff using:
 * 1) CRLF / CR normalization
 * 2) Common prefix / suffix trimming
 * 3) Iterative Patience unique non-blank line anchors (O(K log K) LIS)
 * 4) Budgeted Myers SES fallback with graceful linear degradation on extreme diffs
 */
export function computeLineDiffResult(oldText: string, newText: string): LineDiffResult {
  const a = splitNormalizedLines(oldText);
  const b = splitNormalizedLines(newText);
  const out: DiffLine[] = [];
  const budget: DiffBudget = { degraded: false, ops: 0 };

  const stack: DiffTask[] = [{ kind: "range", aStart: 0, aEnd: a.length, bStart: 0, bEnd: b.length }];

  while (stack.length > 0) {
    const task = stack.pop()!;
    if (task.kind === "same") {
      appendLines(out, "same", a, task.aStart, task.aEnd);
      continue;
    }

    let { aStart, aEnd, bStart, bEnd } = task;

    // Trim common prefix directly to output
    while (aStart < aEnd && bStart < bEnd && a[aStart] === b[bStart]) {
      out.push({ type: "same", text: a[aStart] });
      aStart += 1;
      bStart += 1;
    }

    // Trim common suffix and defer it on the stack
    let suffixEndA = aEnd;
    let suffixEndB = bEnd;
    while (aStart < suffixEndA && bStart < suffixEndB && a[suffixEndA - 1] === b[suffixEndB - 1]) {
      suffixEndA -= 1;
      suffixEndB -= 1;
    }
    if (suffixEndA < aEnd) {
      stack.push({ kind: "same", aStart: suffixEndA, aEnd });
      aEnd = suffixEndA;
      bEnd = suffixEndB;
    }

    if (aStart === aEnd) {
      appendLines(out, "add", b, bStart, bEnd);
      continue;
    }
    if (bStart === bEnd) {
      appendLines(out, "del", a, aStart, aEnd);
      continue;
    }

    const anchors = findPatienceAnchors(a, aStart, aEnd, b, bStart, bEnd);
    if (anchors.length > 0) {
      let prevA = aEnd;
      let prevB = bEnd;
      for (let i = anchors.length - 1; i >= 0; i -= 1) {
        const anchor = anchors[i];
        if (anchor.aIdx + 1 < prevA || anchor.bIdx + 1 < prevB) {
          stack.push({
            kind: "range",
            aStart: anchor.aIdx + 1,
            aEnd: prevA,
            bStart: anchor.bIdx + 1,
            bEnd: prevB,
          });
        }
        stack.push({ kind: "same", aStart: anchor.aIdx, aEnd: anchor.aIdx + 1 });
        prevA = anchor.aIdx;
        prevB = anchor.bIdx;
      }
      if (aStart < prevA || bStart < prevB) {
        stack.push({ kind: "range", aStart, aEnd: prevA, bStart, bEnd: prevB });
      }
      continue;
    }

    const ok = appendMyersDiff(out, a, aStart, aEnd, b, bStart, bEnd, budget);
    if (!ok) {
      budget.degraded = true;
      appendLinearFallback(out, a, aStart, aEnd, b, bStart, bEnd);
    }
  }

  return { lines: out, degraded: budget.degraded };
}

/**
 * Lightweight line-based diff for snapshot inspection and conflict preview.
 */
export function computeLineDiff(oldText: string, newText: string): DiffLine[] {
  return computeLineDiffResult(oldText, newText).lines;
}

/**
 * Groups line-level diffs into side-by-side blocks along with degradation metadata.
 */
export function computeSideBySideBlocksResult(
  leftText: string,
  rightText: string,
): SideBySideDiffResult {
  const { lines, degraded } = computeLineDiffResult(leftText, rightText);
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

  return { blocks, degraded };
}

/**
 * Groups line-level diffs into side-by-side blocks so users can compare
 * current vs conflict versions and adopt either side per block.
 */
export function computeSideBySideBlocks(leftText: string, rightText: string): ConflictDiffBlock[] {
  return computeSideBySideBlocksResult(leftText, rightText).blocks;
}
