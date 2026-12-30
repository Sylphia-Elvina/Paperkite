import type { EntityCard, SummaryField } from "@/types/models";
import { ENTITY_ICON_OPTIONS, HIGHLIGHT_COLOR_OPTIONS } from "@/utils/entityIcons";

export interface EntitySnapshotPayload {
  name: string;
  icon: string;
  aliases: string[];
  highlightEnabled: boolean;
  colorToken: string;
  summaryFields: SummaryField[];
  detailMarkdown: string;
  tags: string[];
  extensions?: Record<string, unknown>;
}

export type SnapshotBucket = "manual" | "system" | "auto";

export function classifySnapshotBucket(reason: string): SnapshotBucket {
  if (reason === "manual") return "manual";
  if (reason === "auto") return "auto";
  return "system";
}

export function normalizeEntitySnapshotPayload(
  source: Pick<
    EntityCard,
    | "name"
    | "icon"
    | "aliases"
    | "highlightEnabled"
    | "colorToken"
    | "summaryFields"
    | "detailMarkdown"
    | "tags"
    | "extensions"
  >,
): EntitySnapshotPayload {
  const trimmedName = source.name.trim();
  return {
    name: trimmedName,
    icon: source.icon?.trim() || "sparkles",
    aliases: (source.aliases ?? [])
      .map((a) => a.trim())
      .filter((a) => a.length > 0 && a !== trimmedName),
    highlightEnabled: source.highlightEnabled ?? true,
    colorToken: source.colorToken?.trim() || "character",
    summaryFields: (source.summaryFields ?? []).map((f) => ({
      label: f.label ?? "",
      value: f.value ?? "",
    })),
    detailMarkdown: (source.detailMarkdown ?? "").replace(/\r\n/g, "\n").replace(/\r/g, "\n"),
    tags: (source.tags ?? []).map((t) => t.trim()).filter((t) => t.length > 0),
    extensions: source.extensions ?? {},
  };
}

export function entityCardToSnapshotJson(
  source: Pick<
    EntityCard,
    | "name"
    | "icon"
    | "aliases"
    | "highlightEnabled"
    | "colorToken"
    | "summaryFields"
    | "detailMarkdown"
    | "tags"
    | "extensions"
  >,
): string {
  return JSON.stringify(normalizeEntitySnapshotPayload(source));
}

const ICON_LABEL_MAP = new Map<string, string>(
  ENTITY_ICON_OPTIONS.map((opt) => [opt.id, opt.label]),
);
const COLOR_LABEL_MAP = new Map<string, string>(
  HIGHLIGHT_COLOR_OPTIONS.map((opt) => [opt.token, opt.label]),
);

function resolveIconLabel(iconId: string): string {
  return ICON_LABEL_MAP.get(iconId) ?? iconId ?? "默认";
}

function resolveColorLabel(colorToken: string): string {
  return COLOR_LABEL_MAP.get(colorToken) ?? colorToken ?? "靛蓝";
}

export const ENTITY_SNAPSHOT_FALLBACK_TEXT =
  "快照内容格式异常或版本不兼容，无法按字段预览";

/**
 * Formats a normalized EntitySnapshotPayload JSON string into clean, readable Chinese text
 * for snapshot preview and line-level diff without exposing raw JSON syntax.
 */
export function formatEntitySnapshotReadable(rawJson: string): string {
  const trimmed = rawJson.trim();
  if (!trimmed) return "";

  let parsed: Partial<EntitySnapshotPayload> | null = null;
  try {
    const value = JSON.parse(trimmed);
    if (value && typeof value === "object" && !Array.isArray(value)) {
      parsed = value as Partial<EntitySnapshotPayload>;
    }
  } catch {
    return ENTITY_SNAPSHOT_FALLBACK_TEXT;
  }

  if (!parsed || typeof parsed.name !== "string") {
    return ENTITY_SNAPSHOT_FALLBACK_TEXT;
  }

  const lines: string[] = [];
  lines.push(`名称：${parsed.name.trim() || "未命名设定"}`);

  const iconLabel = resolveIconLabel(parsed.icon?.trim() || "sparkles");
  const colorLabel = resolveColorLabel(parsed.colorToken?.trim() || "character");
  lines.push(`图标与色标：${iconLabel} · ${colorLabel}`);

  const highlightText = parsed.highlightEnabled === false ? "关闭" : "开启";
  lines.push(`正文高亮：${highlightText}`);

  const aliases = Array.isArray(parsed.aliases)
    ? parsed.aliases.map((a) => String(a).trim()).filter(Boolean)
    : [];
  lines.push(`别名：${aliases.length > 0 ? aliases.join("、") : "无"}`);

  const tags = Array.isArray(parsed.tags)
    ? parsed.tags.map((t) => String(t).trim()).filter(Boolean)
    : [];
  lines.push(`标签：${tags.length > 0 ? tags.join("、") : "无"}`);

  const fields = Array.isArray(parsed.summaryFields)
    ? parsed.summaryFields
        .map((f) => ({
          label: String(f?.label ?? "").trim(),
          value: String(f?.value ?? "").trim(),
        }))
        .filter((f) => f.label || f.value)
    : [];

  lines.push("");
  lines.push("【核心属性】");
  if (fields.length === 0) {
    lines.push("（暂无核心属性）");
  } else {
    for (const f of fields) {
      lines.push(`${f.label || "属性"}：${f.value || "（空）"}`);
    }
  }

  const detail =
    typeof parsed.detailMarkdown === "string"
      ? parsed.detailMarkdown.replace(/\r\n/g, "\n").replace(/\r/g, "\n").trim()
      : "";
  lines.push("");
  lines.push("【详细设定】");
  lines.push(detail || "（暂无详细设定）");

  return lines.join("\n");
}
