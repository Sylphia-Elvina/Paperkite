import type { App } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
import type { LogLevel } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";

const IPC_BURST_WINDOW_MS = 2_000;
const IPC_BURST_MAX = 3;

let lastKey = "";
let windowStart = 0;
let seenInWindow = 0;
let globalHooksInstalled = false;

function shouldSendToBackend(level: LogLevel, source: string, message: string): boolean {
  const now = Date.now();
  const key = `${level}|${source}|${message}`;
  if (key === lastKey && now - windowStart <= IPC_BURST_WINDOW_MS) {
    seenInWindow += 1;
    return seenInWindow <= IPC_BURST_MAX;
  }
  lastKey = key;
  windowStart = now;
  seenInWindow = 1;
  return true;
}

function extractStack(err: unknown): string | undefined {
  if (err instanceof Error && typeof err.stack === "string" && err.stack.trim()) {
    return err.stack.trim();
  }
  return undefined;
}

export function writeLog(
  level: LogLevel,
  source: string,
  errOrMessage: unknown,
  detail?: string,
): void {
  const message = formatErrorMessage(errOrMessage, "");
  if (!message) return;

  const stack = extractStack(errOrMessage);
  const combinedDetail =
    detail && stack && !detail.includes(stack)
      ? `${detail}\n${stack}`
      : detail || stack || null;

  if (!isTauriRuntime()) {
    if (level === "error") {
      console.error(`[Paperkite][${source}]`, message, combinedDetail ?? "");
    } else if (level === "warn") {
      console.warn(`[Paperkite][${source}]`, message, combinedDetail ?? "");
    }
    return;
  }

  if (!shouldSendToBackend(level, source, message)) {
    return;
  }

  void api.writeClientLog(level, source, message, combinedDetail).catch(() => {
    // Logging must never throw secondary errors.
  });
}

export function logError(source: string, err: unknown, detail?: string): void {
  writeLog("error", source, err, detail);
}

export function logWarn(source: string, err: unknown, detail?: string): void {
  writeLog("warn", source, err, detail);
}

export function logInfo(source: string, message: string, detail?: string): void {
  writeLog("info", source, message, detail);
}

export function installGlobalErrorLogging(app: App): void {
  if (globalHooksInstalled) return;
  globalHooksInstalled = true;

  app.config.errorHandler = (err, _instance, info) => {
    logError("vue", err, info ? `Vue lifecycle/hook: ${info}` : undefined);
  };

  if (typeof window !== "undefined") {
    window.addEventListener("error", (event) => {
      const target = event.error ?? event.message;
      const loc =
        event.filename || event.lineno
          ? `${event.filename || "unknown"}:${event.lineno}:${event.colno}`
          : undefined;
      logError("window", target, loc);
    });

    window.addEventListener("unhandledrejection", (event) => {
      logError("promise", event.reason);
    });
  }
}
