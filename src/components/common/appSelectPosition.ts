export interface SelectMenuPositionInput {
  rect: {
    top: number;
    bottom: number;
    left: number;
    right: number;
    width: number;
  };
  viewportWidth: number;
  viewportHeight: number;
  hasDescription: boolean;
}

const VIEWPORT_MARGIN = 8;
const MENU_GAP = 4;
const MIN_DESC_MENU_WIDTH = 260;

/**
 * Computes fixed floating coordinates and clamped width for AppSelect popovers.
 * When options contain descriptions and the trigger is narrow (e.g. mobile right-hand select),
 * expands the menu width up to 260px (clamped to viewport) and right-aligns to the trigger.
 */
export function computeSelectMenuStyle(input: SelectMenuPositionInput): Record<string, string> {
  const { rect, viewportWidth, viewportHeight, hasDescription } = input;
  const maxViewportWidth = Math.max(120, viewportWidth - VIEWPORT_MARGIN * 2);
  const desiredWidth = hasDescription
    ? Math.max(rect.width, Math.min(MIN_DESC_MENU_WIDTH, maxViewportWidth))
    : rect.width;
  const width = Math.min(desiredWidth, maxViewportWidth);

  const preferredLeft = width > rect.width ? rect.right - width : rect.left;
  const left = Math.max(
    VIEWPORT_MARGIN,
    Math.min(preferredLeft, viewportWidth - width - VIEWPORT_MARGIN),
  );

  const spaceBelow = viewportHeight - rect.bottom - VIEWPORT_MARGIN;
  const spaceAbove = rect.top - VIEWPORT_MARGIN;
  const maxAllowed = hasDescription ? 300 : 260;
  const openUpward = spaceBelow < 160 && spaceAbove > spaceBelow;
  const available = Math.max(
    120,
    Math.min(maxAllowed, (openUpward ? spaceAbove : spaceBelow) - MENU_GAP),
  );

  const style: Record<string, string> = {
    left: `${Math.round(left)}px`,
    width: `${Math.round(width)}px`,
    maxHeight: `${Math.round(available)}px`,
  };
  if (openUpward) {
    style.bottom = `${Math.round(viewportHeight - rect.top + MENU_GAP)}px`;
  } else {
    style.top = `${Math.round(rect.bottom + MENU_GAP)}px`;
  }
  return style;
}
