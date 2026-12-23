export const DEFAULT_MOBILE_PUNCTUATIONS: string[] = [
  "“”",
  "，",
  "。",
  "……",
  "——",
  "（）",
  "《》",
  "：",
  "！",
  "？",
  "、",
  "；",
];

const PAIRED_SNIPPETS = new Set(["“”", "‘’", "（）", "《》", "「」", "『』", "【】", '""', "()", "[]"]);

export function punctuationCursorOffset(snippet: string): number {
  if (PAIRED_SNIPPETS.has(snippet) && snippet.length === 2) {
    return 1;
  }
  return 0;
}
