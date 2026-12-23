export interface FormatShortDateTimeOptions {
  includeSeconds?: boolean;
  emptyFallback?: string;
}

export function formatShortDateTime(
  iso: string | null | undefined,
  options: FormatShortDateTimeOptions = {},
): string {
  if (!iso) return options.emptyFallback ?? "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return options.emptyFallback ?? "";
  return d.toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    ...(options.includeSeconds ? { second: "2-digit" } : {}),
  });
}
