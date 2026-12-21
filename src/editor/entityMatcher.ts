import type { EntityCard } from "@/types/models";

export interface EntityMatch {
  from: number;
  to: number;
  term: string;
  entityId: string;
  colorToken: string;
}

interface PatternEntry {
  term: string;
  entityId: string;
  colorToken: string;
}

interface TrieNode {
  children: Map<string, number>;
  fail: number;
  outputs: PatternEntry[];
}

/**
 * Zero-dependency Aho-Corasick multi-pattern matcher with leftmost-longest
 * disambiguation for non-intrusive entity highlighting.
 */
export class EntityMatcher {
  private readonly nodes: TrieNode[] = [];
  public readonly isEmpty: boolean;

  constructor(entities: EntityCard[]) {
    const seen = new Map<string, PatternEntry>();

    for (const card of entities) {
      if (!card.highlightEnabled) continue;
      const colorToken = normalizeColorToken(card.colorToken);
      const terms = [card.name, ...card.aliases];
      for (const raw of terms) {
        const term = raw.trim();
        if (!term) continue;
        if (!seen.has(term)) {
          seen.set(term, {
            term,
            entityId: card.id,
            colorToken,
          });
        }
      }
    }

    this.isEmpty = seen.size === 0;
    if (this.isEmpty) return;

    this.nodes.push({ children: new Map(), fail: 0, outputs: [] });

    for (const entry of seen.values()) {
      let state = 0;
      for (let i = 0; i < entry.term.length; i += 1) {
        const ch = entry.term[i];
        let next = this.nodes[state].children.get(ch);
        if (next === undefined) {
          next = this.nodes.length;
          this.nodes.push({ children: new Map(), fail: 0, outputs: [] });
          this.nodes[state].children.set(ch, next);
        }
        state = next;
      }
      this.nodes[state].outputs.push(entry);
    }

    // BFS to compute failure links
    const queue: number[] = [];
    for (const child of this.nodes[0].children.values()) {
      this.nodes[child].fail = 0;
      queue.push(child);
    }

    let head = 0;
    while (head < queue.length) {
      const current = queue[head++];
      for (const [ch, child] of this.nodes[current].children.entries()) {
        queue.push(child);
        let fallback = this.nodes[current].fail;
        while (fallback !== 0 && !this.nodes[fallback].children.has(ch)) {
          fallback = this.nodes[fallback].fail;
        }
        const failTarget = this.nodes[fallback].children.get(ch) ?? 0;
        this.nodes[child].fail = failTarget;
        if (this.nodes[failTarget].outputs.length > 0) {
          this.nodes[child].outputs.push(...this.nodes[failTarget].outputs);
        }
      }
    }
  }

  /**
   * Finds non-overlapping entity matches in `text`, preferring leftmost then longest match.
   */
  findMatches(text: string, baseOffset = 0): EntityMatch[] {
    if (this.isEmpty || !text) return [];

    const candidates: EntityMatch[] = [];
    let state = 0;

    for (let i = 0; i < text.length; i += 1) {
      const ch = text[i];
      while (state !== 0 && !this.nodes[state].children.has(ch)) {
        state = this.nodes[state].fail;
      }
      state = this.nodes[state].children.get(ch) ?? 0;
      const outputs = this.nodes[state].outputs;
      if (outputs.length > 0) {
        for (const entry of outputs) {
          const to = i + 1;
          const from = to - entry.term.length;
          candidates.push({
            from: baseOffset + from,
            to: baseOffset + to,
            term: entry.term,
            entityId: entry.entityId,
            colorToken: entry.colorToken,
          });
        }
      }
    }

    if (candidates.length <= 1) return candidates;

    // Leftmost first, then longest first
    candidates.sort((a, b) => a.from - b.from || b.to - a.to);

    const resolved: EntityMatch[] = [];
    let lastEnd = -1;
    for (const mat of candidates) {
      if (mat.from >= lastEnd) {
        resolved.push(mat);
        lastEnd = mat.to;
      }
    }
    return resolved;
  }
}

export function countMentionedEntities(
  matcher: EntityMatcher,
  text: string,
): Map<string, number> {
  const counts = new Map<string, number>();
  if (matcher.isEmpty || !text) return counts;
  for (const m of matcher.findMatches(text)) {
    counts.set(m.entityId, (counts.get(m.entityId) ?? 0) + 1);
  }
  return counts;
}

function normalizeColorToken(token: string): string {
  const allowed = new Set(["character", "location", "faction", "artifact"]);
  if (allowed.has(token)) return token;
  return "character";
}
