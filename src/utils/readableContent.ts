import {
  ENTITY_SNAPSHOT_FALLBACK_TEXT,
  formatEntitySnapshotReadable,
} from "@/utils/entitySnapshot";

export type ReadableDocKind =
  | "chapter"
  | "outline"
  | "entity"
  | "note"
  | "profile"
  | "other";

export interface ReadableFormatResult {
  text: string;
  parseError: string | null;
}

export const ENTITY_READABLE_FALLBACK_TEXT =
  "设定内容格式异常或版本不兼容，无法按字段预览";

export const NOTE_READABLE_FALLBACK_TEXT =
  "笔记内容格式异常或版本不兼容，无法按字段预览";

export const PROFILE_READABLE_FALLBACK_TEXT =
  "作者资料格式异常或版本不兼容，无法按字段预览";

function normalizeNewlines(raw: string): string {
  return raw.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
}

function parsePlainJsonObject(rawJson: string): Record<string, unknown> | null {
  try {
    const value: unknown = JSON.parse(rawJson);
    if (value && typeof value === "object" && !Array.isArray(value)) {
      return value as Record<string, unknown>;
    }
    return null;
  } catch {
    return null;
  }
}

export function resolveReadableDocKind(
  kind: string,
  relPath?: string | null,
): ReadableDocKind {
  if (typeof relPath === "string") {
    const normalizedPath = relPath.trim().replace(/\\/g, "/");
    if (normalizedPath === "profile.json" || normalizedPath.endsWith("/profile.json")) {
      return "profile";
    }
  }

  switch (kind) {
    case "chapter":
    case "outline":
    case "entity":
    case "note":
    case "profile":
      return kind;
    default:
      return "other";
  }
}

export function formatEntityJsonReadable(rawJson: string): ReadableFormatResult {
  if (!rawJson.trim()) {
    return { text: "", parseError: null };
  }
  const text = formatEntitySnapshotReadable(rawJson);
  if (text === ENTITY_SNAPSHOT_FALLBACK_TEXT) {
    return {
      text: ENTITY_READABLE_FALLBACK_TEXT,
      parseError: ENTITY_READABLE_FALLBACK_TEXT,
    };
  }
  return { text, parseError: null };
}

export function formatNoteJsonReadable(rawJson: string): ReadableFormatResult {
  const trimmed = rawJson.trim();
  if (!trimmed) {
    return { text: "", parseError: null };
  }

  const parsed = parsePlainJsonObject(trimmed);
  if (
    !parsed ||
    (typeof parsed.content !== "string" && typeof parsed.title !== "string")
  ) {
    return {
      text: NOTE_READABLE_FALLBACK_TEXT,
      parseError: NOTE_READABLE_FALLBACK_TEXT,
    };
  }

  const title = typeof parsed.title === "string" ? parsed.title.trim() : "";
  const tags = Array.isArray(parsed.tags)
    ? parsed.tags.map((t) => String(t).trim()).filter(Boolean)
    : [];
  const content =
    typeof parsed.content === "string"
      ? normalizeNewlines(parsed.content).trim()
      : "";

  const lines: string[] = [];
  lines.push(`标题：${title || "无标题笔记"}`);
  lines.push(`标签：${tags.length > 0 ? tags.join("、") : "无"}`);
  lines.push("");
  lines.push("【笔记正文】");
  lines.push(content || "（暂无正文）");

  return { text: lines.join("\n"), parseError: null };
}

export function formatProfileJsonReadable(rawJson: string): ReadableFormatResult {
  const trimmed = rawJson.trim();
  if (!trimmed) {
    return { text: "", parseError: null };
  }

  const parsed = parsePlainJsonObject(trimmed);
  if (
    !parsed ||
    (typeof parsed.nickname !== "string" && typeof parsed.bio !== "string")
  ) {
    return {
      text: PROFILE_READABLE_FALLBACK_TEXT,
      parseError: PROFILE_READABLE_FALLBACK_TEXT,
    };
  }

  const nickname =
    typeof parsed.nickname === "string" ? parsed.nickname.trim() : "";
  const bio =
    typeof parsed.bio === "string" ? normalizeNewlines(parsed.bio).trim() : "";

  const lines: string[] = [];
  lines.push(`笔名：${nickname || "未设置"}`);
  if (typeof parsed.avatarPath === "string" && parsed.avatarPath.trim()) {
    lines.push(`头像文件：${parsed.avatarPath.trim()}`);
  } else {
    lines.push("头像文件：未设置");
  }
  lines.push("");
  lines.push("【个人签名】");
  lines.push(bio || "（暂无签名）");

  return { text: lines.join("\n"), parseError: null };
}

export function formatDocumentForDisplay(
  raw: string,
  kind: ReadableDocKind,
): ReadableFormatResult {
  switch (kind) {
    case "entity":
      return formatEntityJsonReadable(raw);
    case "note":
      return formatNoteJsonReadable(raw);
    case "profile":
      return formatProfileJsonReadable(raw);
    case "chapter":
    case "outline":
    case "other":
      return { text: normalizeNewlines(raw), parseError: null };
  }
}
