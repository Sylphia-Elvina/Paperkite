/**
 * Extracts a human-readable error message from unknown errors, including
 * Tauri/Rust serialized structured errors ({ code, message }), Error instances,
 * strings, and arbitrary objects. Never returns "[object Object]".
 */
export function formatErrorMessage(err: unknown, fallback = "操作失败"): string {
  if (err == null) {
    return fallback;
  }
  if (typeof err === "string") {
    const trimmed = err.trim();
    return trimmed || fallback;
  }
  if (typeof err === "number" || typeof err === "boolean" || typeof err === "bigint") {
    return String(err);
  }
  if (err instanceof Error) {
    const msg = err.message?.trim();
    if (msg) return msg;
    const causeMsg =
      "cause" in err && (err as { cause?: unknown }).cause != null
        ? formatErrorMessage((err as { cause?: unknown }).cause, "")
        : "";
    return causeMsg || err.name || fallback;
  }
  if (typeof err === "object") {
    const record = err as Record<string, unknown>;
    if (typeof record.message === "string" && record.message.trim()) {
      return record.message.trim();
    }
    if (typeof record.error === "string" && record.error.trim()) {
      return record.error.trim();
    }
    if ("cause" in record && record.cause != null) {
      const nested = formatErrorMessage(record.cause, "");
      if (nested) return nested;
    }
    if (typeof record.code === "string" && record.code.trim()) {
      return record.code.trim();
    }
    try {
      const serialized = JSON.stringify(err);
      if (serialized && serialized !== "{}" && serialized !== "[]") {
        return serialized;
      }
    } catch {
      // Ignore circular reference errors and fall through to fallback
    }
    return fallback;
  }
  const text = String(err).trim();
  return text && text !== "[object Object]" ? text : fallback;
}
