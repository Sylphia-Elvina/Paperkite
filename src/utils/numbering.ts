export type NumberingStyle = "cn" | "cn_num" | "num" | "en" | "none";
export type ChapterCountMode = "book" | "volume";

export interface CatalogNumberingConfig {
  volumeStyle: NumberingStyle;
  chapterStyle: NumberingStyle;
  chapterCountMode: ChapterCountMode;
}

export interface BookNumberingOverride {
  enabled: boolean;
  config: CatalogNumberingConfig;
}

export const DEFAULT_NUMBERING_CONFIG: CatalogNumberingConfig = {
  volumeStyle: "cn",
  chapterStyle: "cn",
  chapterCountMode: "book",
};

export const VOLUME_STYLE_OPTIONS: Array<{
  value: NumberingStyle;
  label: string;
  sample: string;
}> = [
  { value: "cn", label: "中文序号", sample: "第一卷" },
  { value: "cn_num", label: "中文+数字序号", sample: "第1卷" },
  { value: "num", label: "纯数字", sample: "1" },
  { value: "en", label: "英文", sample: "Vol.1" },
  { value: "none", label: "不自动编号", sample: "空白" },
];

export const CHAPTER_STYLE_OPTIONS: Array<{
  value: NumberingStyle;
  label: string;
  sample: string;
}> = [
  { value: "cn", label: "中文序号", sample: "第一章" },
  { value: "cn_num", label: "中文+数字序号", sample: "第1章" },
  { value: "num", label: "纯数字", sample: "1" },
  { value: "en", label: "英文", sample: "Chapter 1" },
  { value: "none", label: "不自动编号", sample: "空白" },
];

export const COUNT_MODE_OPTIONS: Array<{
  value: ChapterCountMode;
  label: string;
  desc: string;
}> = [
  { value: "book", label: "全书连续递增", desc: "跨分卷顺延（如第一卷1~10章，第二卷从第11章起）" },
  { value: "volume", label: "按分卷重新计数", desc: "每个分卷内独立从 1 开始编号" },
];

const CN_DIGITS = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
const CN_SMALL_UNITS = ["", "十", "百", "千"];

function sectionToChinese(section: number, isLeadingSection: boolean): string {
  let out = "";
  let needZero = false;
  const digits = [
    Math.floor(section / 1000) % 10,
    Math.floor(section / 100) % 10,
    Math.floor(section / 10) % 10,
    section % 10,
  ];
  for (let i = 0; i < 4; i++) {
    const d = digits[i];
    const unitPos = 3 - i;
    if (d === 0) {
      if (out.length > 0) needZero = true;
    } else {
      if (needZero) {
        out += "零";
        needZero = false;
      }
      if (d === 1 && unitPos === 1 && out.length === 0 && isLeadingSection) {
        out += "十";
      } else {
        out += CN_DIGITS[d] + CN_SMALL_UNITS[unitPos];
      }
    }
  }
  return out;
}

/**
 * Converts a positive integer into natural Chinese numerals (e.g. 1 -> 一, 12 -> 十二, 105 -> 一百零五).
 */
export function toChineseNumeral(n: number): string {
  const value = Math.floor(n);
  if (value <= 0) return "零";
  if (value >= 100000) return String(value);

  const wan = Math.floor(value / 10000);
  const rest = value % 10000;
  if (wan === 0) {
    return sectionToChinese(rest, true);
  }
  const wanPart = `${sectionToChinese(wan, true)}万`;
  if (rest === 0) return wanPart;
  const zeroBridge = rest < 1000 ? "零" : "";
  return `${wanPart}${zeroBridge}${sectionToChinese(rest, false)}`;
}

const CN_DIGIT_MAP: Record<string, number> = {
  零: 0,
  〇: 0,
  一: 1,
  二: 2,
  两: 2,
  三: 3,
  四: 4,
  五: 5,
  六: 6,
  七: 7,
  八: 8,
  九: 9,
};

const CN_UNIT_MAP: Record<string, number> = {
  十: 10,
  百: 100,
  千: 1000,
};

/**
 * Parses a Chinese or Arabic numeral token into a positive integer, returning null when unrecognized.
 */
export function parseNumeralToken(raw: string): number | null {
  const s = raw.trim();
  if (!s) return null;
  if (/^\d+$/.test(s)) {
    const parsed = Number.parseInt(s, 10);
    return parsed > 0 ? parsed : null;
  }

  let total = 0;
  let section = 0;
  let current = 0;
  let hasDigit = false;

  for (const ch of s) {
    if (ch in CN_DIGIT_MAP) {
      current = CN_DIGIT_MAP[ch];
      hasDigit = true;
    } else if (ch in CN_UNIT_MAP) {
      const unit = CN_UNIT_MAP[ch];
      if (!hasDigit && unit === 10) {
        current = 1;
      }
      section += current * unit;
      current = 0;
      hasDigit = false;
    } else if (ch === "万") {
      section = (section + current) * 10000;
      total += section;
      section = 0;
      current = 0;
      hasDigit = false;
    } else {
      return null;
    }
  }
  const result = total + section + current;
  return result > 0 ? result : null;
}

/**
 * Extracts a leading volume or chapter ordinal from an existing title.
 */
export function extractLeadingOrdinal(title: string, kind: "volume" | "chapter"): number | null {
  const trimmed = title.trim();
  if (!trimmed) return null;

  const unitPattern = kind === "volume" ? "[卷部篇册集]" : "[章回节幕话]";
  const cnPattern = new RegExp(`^第([零〇一二两三四五六七八九十百千万\\d]+)${unitPattern}`);
  const cnMatch = trimmed.match(cnPattern);
  if (cnMatch) {
    return parseNumeralToken(cnMatch[1]);
  }

  const enPattern = kind === "volume" ? /^(?:vol\.?|volume)\s*(\d+)/i : /^(?:ch\.?|chap\.?|chapter)\s*(\d+)/i;
  const enMatch = trimmed.match(enPattern);
  if (enMatch) {
    return parseNumeralToken(enMatch[1]);
  }

  const numMatch = trimmed.match(/^(\d+)(?:[\s.、\-:：]|$)/);
  if (numMatch) {
    return parseNumeralToken(numMatch[1]);
  }

  return null;
}

/**
 * Smart non-colliding ordinal calculation:
 * - If any existing title in scope carries a recognizable leading ordinal, returns max(ordinals) + 1.
 *   This prevents collisions after deleting a middle chapter AND avoids skipping numbers when a prologue exists.
 * - Otherwise falls back to existingCount + 1.
 */
export function computeNextOrdinal(titles: string[], kind: "volume" | "chapter"): number {
  let maxFound = 0;
  for (const t of titles) {
    const num = extractLeadingOrdinal(t, kind);
    if (num !== null && num > maxFound) {
      maxFound = num;
    }
  }
  if (maxFound > 0) {
    return maxFound + 1;
  }
  return titles.length + 1;
}

/**
 * Formats an auto-numbering prefix (with a trailing space when non-empty for smooth title typing).
 */
export function formatNumberingPrefix(
  kind: "volume" | "chapter",
  style: NumberingStyle,
  index: number,
): string {
  if (style === "none") return "";
  const safeIdx = Math.max(1, Math.floor(index));
  if (kind === "volume") {
    switch (style) {
      case "cn":
        return `第${toChineseNumeral(safeIdx)}卷 `;
      case "cn_num":
        return `第${safeIdx}卷 `;
      case "num":
        return `${safeIdx} `;
      case "en":
        return `Vol.${safeIdx} `;
    }
  } else {
    switch (style) {
      case "cn":
        return `第${toChineseNumeral(safeIdx)}章 `;
      case "cn_num":
        return `第${safeIdx}章 `;
      case "num":
        return `${safeIdx} `;
      case "en":
        return `Chapter ${safeIdx} `;
    }
  }
  return "";
}

export function formatNumberingPreview(
  kind: "volume" | "chapter",
  style: NumberingStyle,
): string {
  if (style === "none") return "留空手动输入";
  const p1 = formatNumberingPrefix(kind, style, 1).trim();
  const p2 = formatNumberingPrefix(kind, style, 2).trim();
  return `${p1}、${p2} …`;
}

export function isNumberingStyle(val: unknown): val is NumberingStyle {
  return val === "cn" || val === "cn_num" || val === "num" || val === "en" || val === "none";
}

export function sanitizeNumberingConfig(
  raw: unknown,
  fallback: CatalogNumberingConfig = DEFAULT_NUMBERING_CONFIG,
): CatalogNumberingConfig {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return { ...fallback };
  }
  const obj = raw as Record<string, unknown>;
  return {
    volumeStyle: isNumberingStyle(obj.volumeStyle) ? obj.volumeStyle : fallback.volumeStyle,
    chapterStyle: isNumberingStyle(obj.chapterStyle) ? obj.chapterStyle : fallback.chapterStyle,
    chapterCountMode:
      obj.chapterCountMode === "book" || obj.chapterCountMode === "volume"
        ? obj.chapterCountMode
        : fallback.chapterCountMode,
  };
}

export function parseBookNumberingOverride(
  extensions: Record<string, unknown> | undefined,
  fallbackGlobal: CatalogNumberingConfig,
): BookNumberingOverride {
  const raw = extensions?.numbering;
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    const obj = raw as Record<string, unknown>;
    const enabled = Boolean(obj.enabled);
    return {
      enabled,
      config: sanitizeNumberingConfig(obj.config, fallbackGlobal),
    };
  }
  return {
    enabled: false,
    config: { ...fallbackGlobal },
  };
}

const HEAD_SPECIAL_RE = /^(?:楔子|序章|序幕|序言|前言|引子|开篇)(?:[\s:：·\-—]|$)/;
const TAIL_SPECIAL_RE = /^(?:番外|后记|尾声|完本感言|感言|附录|终章后记)(?:[\s:：·\-—]|$)/;

/**
 * Sorts volumes or chapters by their leading ordinal (Strategy 2):
 * - Prologue-like items (楔子/序章/前言...) move to the start (preserving relative order).
 * - Epilogue-like items (番外/后记/尾声...) move to the end (preserving relative order).
 * - Plain unnumbered interludes (e.g. 幕间/间章) stay pinned at their original slot index
 *   within the middle region, while numbered items fill the remaining slots in ascending ordinal order.
 */
export function sortItemsByTitleOrdinal<T extends { title: string }>(
  items: T[],
  kind: "volume" | "chapter",
): T[] {
  if (items.length <= 1) return [...items];

  const heads: T[] = [];
  const tails: T[] = [];
  const middle: Array<{ item: T; ordinal: number | null }> = [];

  for (const item of items) {
    const t = item.title.trim();
    if (kind === "chapter" && HEAD_SPECIAL_RE.test(t)) {
      heads.push(item);
    } else if (kind === "chapter" && TAIL_SPECIAL_RE.test(t)) {
      tails.push(item);
    } else {
      middle.push({ item, ordinal: extractLeadingOrdinal(t, kind) });
    }
  }

  const numbered = middle
    .filter((m): m is { item: T; ordinal: number } => m.ordinal !== null)
    .sort((a, b) => a.ordinal - b.ordinal);

  let numCursor = 0;
  const resolvedMiddle = middle.map((entry) => {
    if (entry.ordinal === null) {
      return entry.item;
    }
    return numbered[numCursor++].item;
  });

  return [...heads, ...resolvedMiddle, ...tails];
}

/**
 * Strips a recognized leading volume/chapter ordinal prefix while preserving the subtitle.
 */
export function splitLeadingOrdinalPrefix(
  title: string,
  kind: "volume" | "chapter",
): { hasOrdinal: boolean; suffix: string } {
  const trimmed = title.trim();
  if (!trimmed) return { hasOrdinal: false, suffix: "" };

  const unitPattern = kind === "volume" ? "[卷部篇册集]" : "[章回节幕话]";
  const cnRe = new RegExp(
    `^第[零〇一二两三四五六七八九十百千万\\d]+${unitPattern}(?:[\\s.、:：\\-—]+)?(.*)$`,
  );
  const cnMatch = trimmed.match(cnRe);
  if (cnMatch) {
    return { hasOrdinal: true, suffix: cnMatch[1].trim() };
  }

  const enRe =
    kind === "volume"
      ? /^(?:vol\.?|volume)\s*\d+(?:[\s.、:：\-—]+)?(.*)$/i
      : /^(?:ch\.?|chap\.?|chapter)\s*\d+(?:[\s.、:：\-—]+)?(.*)$/i;
  const enMatch = trimmed.match(enRe);
  if (enMatch) {
    return { hasOrdinal: true, suffix: enMatch[1].trim() };
  }

  const numRe = /^(\d+)(?:[\s.、:：\-—]+(.*)|)$/;
  const numMatch = trimmed.match(numRe);
  if (numMatch) {
    return { hasOrdinal: true, suffix: (numMatch[2] ?? "").trim() };
  }

  return { hasOrdinal: false, suffix: trimmed };
}

export interface RenumberChangeItem {
  kind: "volume" | "chapter";
  id: string;
  oldTitle: string;
  newTitle: string;
}

/**
 * Builds a previewable renumber plan based on current catalog order and active numbering settings.
 * Unnumbered special items (e.g. 楔子, 番外, 幕间) are safely preserved untouched.
 */
export function buildCatalogRenumberPlan(
  volumes: Array<{ id: string; title: string }>,
  rootChapters: Array<{ id: string; title: string }>,
  chaptersByVolume: (volumeId: string) => Array<{ id: string; title: string }>,
  config: CatalogNumberingConfig,
): RenumberChangeItem[] {
  const changes: RenumberChangeItem[] = [];

  if (config.volumeStyle !== "none") {
    let volSeq = 0;
    for (const vol of volumes) {
      const parsed = splitLeadingOrdinalPrefix(vol.title, "volume");
      if (!parsed.hasOrdinal) continue;
      volSeq += 1;
      const prefix = formatNumberingPrefix("volume", config.volumeStyle, volSeq);
      const nextTitle = parsed.suffix ? `${prefix}${parsed.suffix}` : prefix.trim();
      if (nextTitle !== vol.title) {
        changes.push({
          kind: "volume",
          id: vol.id,
          oldTitle: vol.title,
          newTitle: nextTitle,
        });
      }
    }
  }

  if (config.chapterStyle !== "none") {
    let bookSeq = 0;

    const processGroup = (chs: Array<{ id: string; title: string }>) => {
      let localSeq = 0;
      for (const ch of chs) {
        const t = ch.title.trim();
        if (HEAD_SPECIAL_RE.test(t) || TAIL_SPECIAL_RE.test(t)) continue;
        const parsed = splitLeadingOrdinalPrefix(t, "chapter");
        if (!parsed.hasOrdinal) continue;

        const seq = config.chapterCountMode === "volume" ? ++localSeq : ++bookSeq;
        const prefix = formatNumberingPrefix("chapter", config.chapterStyle, seq);
        const nextTitle = parsed.suffix ? `${prefix}${parsed.suffix}` : prefix.trim();
        if (nextTitle !== ch.title) {
          changes.push({
            kind: "chapter",
            id: ch.id,
            oldTitle: ch.title,
            newTitle: nextTitle,
          });
        }
      }
    };

    processGroup(rootChapters);
    for (const vol of volumes) {
      processGroup(chaptersByVolume(vol.id));
    }
  }

  return changes;
}
