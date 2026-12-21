export interface RectLike {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

export interface TooltipPositionInput {
  anchor: RectLike;
  tooltipWidth: number;
  tooltipHeight: number;
  viewportWidth: number;
  viewportHeight: number;
  gap?: number;
  margin?: number;
}

export interface TooltipPositionResult {
  left: number;
  top: number;
  placement: "bottom" | "top";
}

function clamp(value: number, min: number, max: number): number {
  if (max < min) return min;
  return Math.min(Math.max(value, min), max);
}

/**
 * Computes fixed viewport coordinates for a floating tooltip anchored to an element.
 * Prefers placing the tooltip below the anchor and automatically flips above when
 * bottom space is insufficient, while clamping horizontally within viewport margins.
 */
export function computeTooltipPosition(input: TooltipPositionInput): TooltipPositionResult {
  const gap = input.gap ?? 8;
  const margin = input.margin ?? 8;
  const { anchor, tooltipWidth, tooltipHeight, viewportWidth, viewportHeight } = input;

  const centeredLeft = anchor.left + anchor.width / 2 - tooltipWidth / 2;
  const maxLeft = Math.max(margin, viewportWidth - tooltipWidth - margin);
  const left = Math.round(clamp(centeredLeft, margin, maxLeft));

  const belowTop = anchor.bottom + gap;
  const aboveTop = anchor.top - gap - tooltipHeight;
  const fitsBelow = belowTop + tooltipHeight + margin <= viewportHeight;
  const fitsAbove = aboveTop >= margin;

  let placement: "bottom" | "top";
  let rawTop: number;

  if (fitsBelow) {
    placement = "bottom";
    rawTop = belowTop;
  } else if (fitsAbove) {
    placement = "top";
    rawTop = aboveTop;
  } else {
    const spaceBelow = viewportHeight - anchor.bottom;
    const spaceAbove = anchor.top;
    if (spaceAbove > spaceBelow) {
      placement = "top";
      rawTop = aboveTop;
    } else {
      placement = "bottom";
      rawTop = belowTop;
    }
  }

  const maxTop = Math.max(margin, viewportHeight - tooltipHeight - margin);
  const top = Math.round(clamp(rawTop, margin, maxTop));

  return { left, top, placement };
}
