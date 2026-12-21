/**
 * Splits a Chinese enumeration-comma (、) separated string into unique trimmed items.
 * Strictly uses `、` as the only separator per project specification.
 */
export function parseDunhaoList(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of raw.split("、")) {
    const item = part.trim();
    if (!item || seen.has(item)) continue;
    seen.add(item);
    out.push(item);
  }
  return out;
}

export function joinDunhaoList(items: string[]): string {
  return items.filter((s) => s.trim().length > 0).join("、");
}

/**
 * Computes the ordered tag list with item counts from a collection of tagged records
 * and a persisted custom tag order array.
 */
export function computeOrderedTags(
  items: Array<{ tags: string[] }>,
  savedOrder: string[],
): Array<{ name: string; count: number }> {
  const counts = new Map<string, number>();
  for (const item of items) {
    const uniqueInItem = new Set(item.tags.map((t) => t.trim()).filter(Boolean));
    for (const tag of uniqueInItem) {
      counts.set(tag, (counts.get(tag) ?? 0) + 1);
    }
  }

  const ordered: Array<{ name: string; count: number }> = [];
  const placed = new Set<string>();

  for (const name of savedOrder) {
    const count = counts.get(name);
    if (count !== undefined && !placed.has(name)) {
      ordered.push({ name, count });
      placed.add(name);
    }
  }

  for (const [name, count] of counts.entries()) {
    if (!placed.has(name)) {
      ordered.push({ name, count });
      placed.add(name);
    }
  }

  return ordered;
}
