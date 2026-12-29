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
    hour12: false,
    ...(options.includeSeconds ? { second: "2-digit" } : {}),
  });
}

export function formatTimeOnly(
  iso: string | null | undefined,
  emptyFallback = "",
): string {
  if (!iso) return emptyFallback;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return emptyFallback;
  return d.toLocaleTimeString("zh-CN", { hour12: false });
}

export function formatDateYmd(
  iso: string | null | undefined,
  emptyFallback = "",
): string {
  if (!iso) return emptyFallback;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return emptyFallback;
  return d.toLocaleDateString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  });
}

export function safeDateTimestamp(iso: string | null | undefined): number {
  if (!iso) return 0;
  const t = new Date(iso).getTime();
  return Number.isFinite(t) ? t : 0;
}
