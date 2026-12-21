/**
 * Compresses a user-selected image file using an offscreen Canvas so avatars and book covers
 * remain crisp while staying lightweight (~20-60 KB) for WebDAV incremental sync.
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
    ctx.drawImage(img, 0, 0, width, height);

    const preferPng = file.type === "image/png" && width <= 256 && height <= 256;
    return preferPng
      ? canvas.toDataURL("image/png")
      : canvas.toDataURL("image/jpeg", quality);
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
