const MAYBE_ALPHA_TYPES = new Set(["image/png", "image/webp", "image/gif"]);
const ALPHA_SAMPLE_MAX_DIM = 32;

function sampleHasAlpha(img: HTMLImageElement, width: number, height: number): boolean {
  try {
    const sw = Math.max(1, Math.min(width, ALPHA_SAMPLE_MAX_DIM));
    const sh = Math.max(1, Math.min(height, ALPHA_SAMPLE_MAX_DIM));
    const sampleCanvas = document.createElement("canvas");
    sampleCanvas.width = sw;
    sampleCanvas.height = sh;
    const sampleCtx = sampleCanvas.getContext("2d");
    if (!sampleCtx) return false;
    sampleCtx.drawImage(img, 0, 0, sw, sh);
    const { data } = sampleCtx.getImageData(0, 0, sw, sh);
    for (let i = 3; i < data.length; i += 4) {
      if (data[i] < 255) {
        return true;
      }
    }
    return false;
  } catch {
    return false;
  }
}

/**
 * Compresses a user-selected image file using an offscreen Canvas so avatars and book covers
 * remain crisp while staying lightweight (~20-60 KB) for WebDAV incremental sync.
 * Preserves alpha channels via WebP (or PNG fallback) instead of turning transparent images black.
 */
export async function compressImageFileToDataUrl(
  file: File,
  maxWidth: number,
  maxHeight: number,
  quality = 0.86,
): Promise<string> {
  const objectUrl = URL.createObjectURL(file);
  try {
    const img = await loadImage(objectUrl);
    const ratio = Math.min(1, maxWidth / img.width, maxHeight / img.height);
    const width = Math.max(1, Math.round(img.width * ratio));
    const height = Math.max(1, Math.round(img.height * ratio));

    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      throw new Error("无法初始化画布上下文以处理图片");
    }

    const mimeType = file.type.toLowerCase();
    const mayHaveAlpha =
      MAYBE_ALPHA_TYPES.has(mimeType) || sampleHasAlpha(img, width, height);

    if (mayHaveAlpha) {
      ctx.drawImage(img, 0, 0, width, height);
      if (mimeType === "image/png" && width <= 256 && height <= 256) {
        return canvas.toDataURL("image/png");
      }
      const webpDataUrl = canvas.toDataURL("image/webp", quality);
      if (webpDataUrl.startsWith("data:image/webp")) {
        return webpDataUrl;
      }
      return canvas.toDataURL("image/png");
    }

    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, width, height);
    ctx.drawImage(img, 0, 0, width, height);
    return canvas.toDataURL("image/jpeg", quality);
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("无法读取所选图片文件"));
    img.src = src;
  });
}
