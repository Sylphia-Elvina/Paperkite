/**
 * Reorder a filtered subset (such as items under one tag group) within a full global ID list.
 * Only the slots originally occupied by `visibleIds` are reassigned, keeping every non-visible
 * item in its exact original index.
 */
export function reorderSubsetInGlobalList(
  allIds: string[],
  visibleIds: string[],
  fromVisibleIdx: number,
  toVisibleIdx: number,
): string[] {
  if (
    fromVisibleIdx === toVisibleIdx ||
    fromVisibleIdx < 0 ||
    toVisibleIdx < 0 ||
    fromVisibleIdx >= visibleIds.length ||
    toVisibleIdx >= visibleIds.length
  ) {
    return [...allIds];
  }

  const nextVisible = [...visibleIds];
  const [moved] = nextVisible.splice(fromVisibleIdx, 1);
  nextVisible.splice(toVisibleIdx, 0, moved);

  const visibleSet = new Set(visibleIds);
  const nextAll = [...allIds];
  let cursor = 0;
  for (let i = 0; i < nextAll.length; i += 1) {
    if (visibleSet.has(nextAll[i])) {
      nextAll[i] = nextVisible[cursor];
      cursor += 1;
    }
  }
  return nextAll;
}

/**
 * Move one item up (-1) or down (+1) inside the currently visible subset while preserving
 * all non-visible items' global positions. Returns null if the move is out of bounds.
 */
export function moveIdInSubset(
  allIds: string[],
  visibleIds: string[],
  id: string,
  delta: -1 | 1,
): string[] | null {
  const fromIdx = visibleIds.indexOf(id);
  if (fromIdx < 0) return null;
  const toIdx = fromIdx + delta;
  if (toIdx < 0 || toIdx >= visibleIds.length) return null;
  return reorderSubsetInGlobalList(allIds, visibleIds, fromIdx, toIdx);
}
