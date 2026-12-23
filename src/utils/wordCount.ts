/**
 * Counts visible non-whitespace characters for Chinese novel writing conventions.
 */
export function countNovelWords(text: string): number {
  let count = 0;
  for (const ch of text) {
    if (!/\s/.test(ch)) {
      count += 1;
    }
  }
  return count;
}
