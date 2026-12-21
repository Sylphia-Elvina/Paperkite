/**
 * Computes a reordered copy of a chip/tag list when moving `fromIndex`
 * before or after `targetIndex`. Returns `null` when the order is unchanged
 * or indices are out of range.
 */
export function reorderChipList<T>(
  items: readonly T[],
  fromIndex: number,
  targetIndex: number,
  position: "before" | "after",
): T[] | null {
  if (
    fromIndex < 0 ||
    fromIndex >= items.length ||
    targetIndex < 0 ||
    targetIndex >= items.length ||
    fromIndex === targetIndex
  ) {
    return null;
  }

  const next = [...items];
  const [moved] = next.splice(fromIndex, 1);
  let insertIndex = targetIndex > fromIndex ? targetIndex - 1 : targetIndex;
  if (position === "after") {
    insertIndex += 1;
  }
  if (insertIndex === fromIndex) {
    return null;
  }
  next.splice(insertIndex, 0, moved);
  return next;
}
