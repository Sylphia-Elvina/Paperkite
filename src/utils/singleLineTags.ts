/**
 * Computes how many tag pills can fully fit on a single horizontal line.
 * When not all pills fit, reserves space for a trailing "+N" overflow pill.
 * Always keeps at least 1 pill (which will CSS-ellipsis internally if it alone exceeds width).
 */
export function computeSingleLineVisibleCount(
  containerWidth: number,
  itemWidths: number[],
  overflowWidthForHidden: (hiddenCount: number) => number,
  gap: number,
): number {
  const n = itemWidths.length;
  if (n === 0) return 0;
  if (containerWidth <= 0) return n;

  // Check if every tag fits without any overflow pill
  let totalAll = 0;
  for (let i = 0; i < n; i += 1) {
    totalAll += itemWidths[i];
    if (i > 0) totalAll += gap;
  }
  if (totalAll <= containerWidth + 0.5) {
    return n;
  }

  // Try fitting the maximum prefix k in [1..n-1] alongside the "+hidden" pill
  let prefixWidth = 0;
  let best = 1;
  for (let k = 1; k < n; k += 1) {
    prefixWidth += itemWidths[k - 1] + (k > 1 ? gap : 0);
    const hidden = n - k;
    const needed = prefixWidth + gap + overflowWidthForHidden(hidden);
    if (needed <= containerWidth + 0.5) {
      best = k;
    } else {
      break;
    }
  }
  return best;
}
