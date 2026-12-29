export interface HighlightSegment {
  text: string;
  highlight: boolean;
}

/**
 * Safely splits plain text into highlighted and non-highlighted runs without HTML injection.
 */
export function splitHighlightSegments(
  text: string,
  query: string,
  caseSensitive: boolean,
): HighlightSegment[] {
  const needle = query.trim();
  if (!text || !needle) {
    return text ? [{ text, highlight: false }] : [];
  }

  const haystack = caseSensitive ? text : text.toLowerCase();
  const target = caseSensitive ? needle : needle.toLowerCase();
  const step = target.length;
  if (step === 0) {
    return [{ text, highlight: false }];
  }

  const segments: HighlightSegment[] = [];
  let cursor = 0;
  while (cursor < text.length) {
    const idx = haystack.indexOf(target, cursor);
    if (idx === -1) {
      segments.push({ text: text.slice(cursor), highlight: false });
      break;
    }
    if (idx > cursor) {
      segments.push({ text: text.slice(cursor, idx), highlight: false });
    }
    segments.push({ text: text.slice(idx, idx + step), highlight: true });
    cursor = idx + step;
  }
  return segments;
}
