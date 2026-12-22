/**
 * Splits a newline-separated string into unique trimmed items, preserving order.
 */
export function parseLineList(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of raw.split(/\r?\n/)) {
    const item = part.trim();
    if (!item || seen.has(item)) continue;
    seen.add(item);
    out.push(item);
  }
  return out;
}

export function joinLineList(items: string[]): string {
  return items.map((s) => s.trim()).filter((s) => s.length > 0).join("\n");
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
