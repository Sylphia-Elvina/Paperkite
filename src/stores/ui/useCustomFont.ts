import { ref, type Ref } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
import type { CustomFontInfo, ImportCustomFontResult } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";
import { logError } from "@/utils/logger";

export const CUSTOM_FONT_FAMILY_NAME = "PaperkiteCustomFont";

export interface CustomFontPresetRef {
  fontPreset: "sans" | "serif" | "kai" | "custom";
}

function normalizeToArrayBuffer(raw: ArrayBuffer | ArrayBufferView): ArrayBuffer {
  if (raw instanceof ArrayBuffer) return raw;
  const copy = new Uint8Array(raw.byteLength);
  copy.set(new Uint8Array(raw.buffer, raw.byteOffset, raw.byteLength));
  return copy.buffer;
}

export function removeRegisteredCustomFonts(): void {
  if (typeof document === "undefined" || !("fonts" in document) || !document.fonts) return;
  const toRemove: FontFace[] = [];
  document.fonts.forEach((face) => {
    const normalized = face.family.replace(/^['"]|['"]$/g, "");
    if (normalized === CUSTOM_FONT_FAMILY_NAME) {
      toRemove.push(face);
    }
  });
  for (const face of toRemove) {
    document.fonts.delete(face);
  }
}

async function loadCustomFontFace(raw: ArrayBuffer | ArrayBufferView): Promise<FontFace | null> {
  const buffer = normalizeToArrayBuffer(raw);
  if (buffer.byteLength === 0) {
    throw new Error("字体文件为空");
  }
  if (
    typeof FontFace === "undefined" ||
    typeof document === "undefined" ||
    !("fonts" in document) ||
    !document.fonts
  ) {
    return null;
  }
  const face = new FontFace(CUSTOM_FONT_FAMILY_NAME, buffer);
  return await face.load();
}

function activateCustomFontFace(face: FontFace | null): void {
  if (
    !face ||
    typeof document === "undefined" ||
    !("fonts" in document) ||
    !document.fonts
  ) {
    return;
  }
  removeRegisteredCustomFonts();
  document.fonts.add(face);
}

function isNotFoundFontError(err: unknown): boolean {
  if (err && typeof err === "object") {
    const maybeCode = (err as { code?: unknown }).code;
    if (maybeCode === "NOT_FOUND") return true;
  }
  const msg = formatErrorMessage(err);
  return msg.includes("不存在") || msg.includes("未找到");
}

/**
 * Manages local-only custom font lifecycle with verify-before-persist semantics:
 * picked fonts are validated by Rust and the browser FontFace engine BEFORE committing
 * to `<appDataRoot>/fonts/`, so broken files never overwrite an active font.
 */
export function useCustomFont<T extends CustomFontPresetRef>(typography: Ref<T>) {
  const customFontInfo = ref<CustomFontInfo | null>(null);
  const customFontLoading = ref(false);
  const customFontLoaded = ref(false);
  const customFontError = ref<string | null>(null);
  const customFontInitialized = ref(false);

  let customFontSeq = 0;
  let fallbackNotifier: ((msg: string) => void) | null = null;
  let pendingInitPromise: Promise<void> | null = null;

  function clearCustomFontError() {
    customFontError.value = null;
  }

  function fallbackFromCustomFont(
    reason: string,
    options?: { onFallback?: (msg: string) => void; clearInfo?: boolean },
  ) {
    removeRegisteredCustomFonts();
    customFontLoaded.value = false;
    if (options?.clearInfo) {
      customFontInfo.value = null;
    }
    customFontError.value = reason;
    if (typography.value.fontPreset === "custom") {
      typography.value.fontPreset = "sans";
    }
    const notify = options?.onFallback ?? fallbackNotifier;
    notify?.(reason);
  }

  async function ensureCustomFontLoaded(options?: {
    forceReload?: boolean;
    onFallback?: (msg: string) => void;
  }): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    if (options?.onFallback) {
      fallbackNotifier = options.onFallback;
    }
    if (!options?.forceReload && customFontLoaded.value && customFontInfo.value) {
      return true;
    }
    const seq = ++customFontSeq;
    customFontLoading.value = true;
    customFontError.value = null;
    try {
      const rawBytes = await api.readCustomFontBytes();
      if (seq !== customFontSeq) return false;
      const loadedFace = await loadCustomFontFace(rawBytes);
      if (seq !== customFontSeq) return false;
      if (typography.value.fontPreset !== "custom") {
        customFontLoaded.value = false;
        return false;
      }
      activateCustomFontFace(loadedFace);
      customFontLoaded.value = true;
      return true;
    } catch (err) {
      if (seq !== customFontSeq) return false;
      logError("custom-font", err, "加载本机自定义字体失败");
      const notFound = isNotFoundFontError(err);
      if (notFound) {
        customFontInfo.value = null;
      }
      if (typography.value.fontPreset !== "custom") {
        customFontLoaded.value = false;
        return false;
      }
      const reason = notFound
        ? "本地自定义字体文件不存在，已自动回退为系统黑体"
        : `自定义字体加载失败，已自动回退为系统黑体（${formatErrorMessage(err)}）`;
      fallbackFromCustomFont(reason, {
        onFallback: options?.onFallback,
        clearInfo: notFound,
      });
      return false;
    } finally {
      if (seq === customFontSeq) {
        customFontLoading.value = false;
      }
    }
  }

  async function initCustomFont(options?: {
    onFallback?: (msg: string) => void;
  }): Promise<void> {
    if (!isTauriRuntime()) return;
    if (options?.onFallback) {
      fallbackNotifier = options.onFallback;
    }
    if (pendingInitPromise) {
      return pendingInitPromise;
    }
    const seq = ++customFontSeq;
    let task!: Promise<void>;
    task = (async () => {
      try {
        const info = await api.getCustomFontInfo();
        if (seq !== customFontSeq) return;
        customFontInfo.value = info;
        customFontInitialized.value = true;
        if (typography.value.fontPreset === "custom") {
          if (!info) {
            fallbackFromCustomFont("本地自定义字体文件不存在，已自动回退为系统黑体", {
              onFallback: options?.onFallback,
              clearInfo: true,
            });
            return;
          }
          await ensureCustomFontLoaded({
            forceReload: true,
            onFallback: options?.onFallback,
          });
        }
      } catch (err) {
        if (seq !== customFontSeq) return;
        customFontInitialized.value = true;
        logError("custom-font", err, "初始化自定义字体信息失败");
        if (typography.value.fontPreset === "custom") {
          fallbackFromCustomFont("读取自定义字体失败，已自动回退为系统黑体", {
            onFallback: options?.onFallback,
          });
        }
      } finally {
        if (pendingInitPromise === task) {
          pendingInitPromise = null;
        }
      }
    })();
    pendingInitPromise = task;
    return task;
  }

  async function importCustomFont(): Promise<ImportCustomFontResult> {
    if (!isTauriRuntime()) {
      throw new Error("当前环境不支持导入本地字体文件");
    }
    if (customFontLoading.value) {
      throw new Error("正在处理字体文件，请稍候");
    }
    const seq = ++customFontSeq;
    customFontLoading.value = true;
    customFontError.value = null;
    let pendingToken: string | null = null;

    try {
      const picked = await api.pickCustomFontCandidate();
      if (seq !== customFontSeq) {
        if (picked.token) {
          await api.discardCustomFontImport(picked.token).catch(() => {});
        }
        return { imported: false, cancelled: true, info: customFontInfo.value };
      }
      if (picked.cancelled || !picked.picked || !picked.token) {
        return { imported: false, cancelled: true, info: customFontInfo.value };
      }

      pendingToken = picked.token;
      const rawBytes = await api.readCustomFontBytes(pendingToken);
      if (seq !== customFontSeq) {
        await api.discardCustomFontImport(pendingToken).catch(() => {});
        pendingToken = null;
        return { imported: false, cancelled: true, info: customFontInfo.value };
      }

      // Verify candidate font in the rendering engine BEFORE writing anything to disk.
      let loadedFace: FontFace | null;
      try {
        loadedFace = await loadCustomFontFace(rawBytes);
      } catch (loadErr) {
        logError("custom-font", loadErr, "解析待导入自定义字体失败");
        await api.discardCustomFontImport(pendingToken).catch(() => {});
        pendingToken = null;
        const msg = "字体文件无法被渲染引擎解析，请更换其他 .ttf、.otf 或 .woff2 文件";
        if (seq === customFontSeq) {
          customFontError.value = msg;
        }
        throw new Error(msg);
      }

      if (seq !== customFontSeq) {
        await api.discardCustomFontImport(pendingToken).catch(() => {});
        pendingToken = null;
        return { imported: false, cancelled: true, info: customFontInfo.value };
      }

      const committedInfo = await api.commitCustomFontImport(pendingToken);
      pendingToken = null;

      if (seq !== customFontSeq) {
        return { imported: false, cancelled: true, info: customFontInfo.value };
      }

      activateCustomFontFace(loadedFace);
      customFontInfo.value = committedInfo;
      customFontLoaded.value = true;
      customFontInitialized.value = true;
      typography.value.fontPreset = "custom";
      return {
        imported: true,
        cancelled: false,
        info: committedInfo,
      };
    } catch (err) {
      if (pendingToken) {
        await api.discardCustomFontImport(pendingToken).catch(() => {});
      }
      if (seq === customFontSeq && !customFontError.value) {
        customFontError.value = formatErrorMessage(err);
      }
      throw err;
    } finally {
      if (seq === customFontSeq) {
        customFontLoading.value = false;
      }
    }
  }

  async function clearCustomFont(): Promise<void> {
    if (!isTauriRuntime()) return;
    const seq = ++customFontSeq;
    customFontLoading.value = true;
    customFontError.value = null;
    try {
      await api.discardCustomFontImport().catch(() => {});
      await api.clearCustomFont();
      if (seq !== customFontSeq) return;
      removeRegisteredCustomFonts();
      customFontInfo.value = null;
      customFontLoaded.value = false;
      customFontInitialized.value = true;
      if (typography.value.fontPreset === "custom") {
        typography.value.fontPreset = "sans";
      }
    } finally {
      if (seq === customFontSeq) {
        customFontLoading.value = false;
      }
    }
  }

  return {
    customFontInfo,
    customFontLoading,
    customFontLoaded,
    customFontError,
    customFontInitialized,
    initCustomFont,
    ensureCustomFontLoaded,
    importCustomFont,
    clearCustomFont,
    clearCustomFontError,
  };
}
