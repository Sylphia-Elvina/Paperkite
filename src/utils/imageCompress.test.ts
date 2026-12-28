import { afterEach, describe, expect, it, vi } from "vitest";
import { compressImageFileToDataUrl } from "./imageCompress";

interface MockCanvasOptions {
  imageWidth: number;
  imageHeight: number;
  sampleAlphaBytes?: number[];
  webpSupported?: boolean;
}

function setupCanvasMocks(opts: MockCanvasOptions) {
  const drawImageCalls: Array<{ width: number; height: number }> = [];
  const fillCalls: Array<{ fillStyle: string; w: number; h: number }> = [];
  const toDataURLCalls: Array<{ type: string; quality?: number }> = [];
  const getImageDataSpy = vi.fn(() => ({
    data: new Uint8ClampedArray(opts.sampleAlphaBytes ?? [255, 255, 255, 255]),
  }));

  const createObjectURL = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:img-test");
  const revokeObjectURL = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});

  class FakeImage {
    width = opts.imageWidth;
    height = opts.imageHeight;
    onload: (() => void) | null = null;
    onerror: (() => void) | null = null;
    set src(_val: string) {
      queueMicrotask(() => this.onload?.());
    }
  }

  const fakeDocument = {
    createElement: (tag: string) => {
      if (tag !== "canvas") {
        throw new Error(`unexpected tag: ${tag}`);
      }
      const ctx = {
        fillStyle: "",
        fillRect: (_x: number, _y: number, w: number, h: number) => {
          fillCalls.push({ fillStyle: ctx.fillStyle, w, h });
        },
        drawImage: (_img: unknown, _x: number, _y: number, w: number, h: number) => {
          drawImageCalls.push({ width: w, height: h });
        },
        getImageData: getImageDataSpy,
      };
      return {
        width: 0,
        height: 0,
        getContext: () => ctx,
        toDataURL: (type: string, quality?: number) => {
          toDataURLCalls.push({ type, quality });
          if (type === "image/webp") {
            return opts.webpSupported === false
              ? "data:image/png;base64,fallback"
              : "data:image/webp;base64,mock";
          }
          if (type === "image/png") {
            return "data:image/png;base64,mock";
          }
          return "data:image/jpeg;base64,mock";
        },
      };
    },
  };

  vi.stubGlobal("Image", FakeImage);
  vi.stubGlobal("document", fakeDocument);

  return {
    createObjectURL,
    revokeObjectURL,
    drawImageCalls,
    fillCalls,
    toDataURLCalls,
    getImageDataSpy,
  };
}

describe("compressImageFileToDataUrl", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("keeps PNG format for small PNG images (<= 256px)", async () => {
    const mocks = setupCanvasMocks({ imageWidth: 200, imageHeight: 200 });
    const file = new File(["png"], "avatar.png", { type: "image/png" });

    const out = await compressImageFileToDataUrl(file, 256, 256, 0.88);
    expect(out).toBe("data:image/png;base64,mock");
    expect(mocks.toDataURLCalls).toEqual([{ type: "image/png", quality: undefined }]);
    expect(mocks.fillCalls).toEqual([]);
    expect(mocks.revokeObjectURL).toHaveBeenCalledWith("blob:img-test");
  });

  it("prefers WebP for large PNG images (> 256px) to preserve transparency", async () => {
    const mocks = setupCanvasMocks({ imageWidth: 600, imageHeight: 800, webpSupported: true });
    const file = new File(["png"], "cover.png", { type: "image/png" });

    const out = await compressImageFileToDataUrl(file, 480, 640, 0.85);
    expect(out).toBe("data:image/webp;base64,mock");
    expect(mocks.toDataURLCalls).toEqual([{ type: "image/webp", quality: 0.85 }]);
    expect(mocks.fillCalls).toEqual([]);
  });

  it("falls back to PNG when WebP encoding is unsupported for transparent images", async () => {
    const mocks = setupCanvasMocks({ imageWidth: 600, imageHeight: 800, webpSupported: false });
    const file = new File(["png"], "cover.png", { type: "image/png" });

    const out = await compressImageFileToDataUrl(file, 480, 640, 0.85);
    expect(out).toBe("data:image/png;base64,mock");
    expect(mocks.toDataURLCalls).toEqual([
      { type: "image/webp", quality: 0.85 },
      { type: "image/png", quality: undefined },
    ]);
  });

  it("detects alpha via pixel sampling for unknown MIME types and avoids JPEG", async () => {
    const mocks = setupCanvasMocks({
      imageWidth: 400,
      imageHeight: 400,
      sampleAlphaBytes: [255, 0, 0, 128],
      webpSupported: true,
    });
    const file = new File(["raw"], "sticker", { type: "" });

    const out = await compressImageFileToDataUrl(file, 480, 640, 0.85);
    expect(out).toBe("data:image/webp;base64,mock");
    expect(mocks.getImageDataSpy).toHaveBeenCalledTimes(1);
    expect(mocks.fillCalls).toEqual([]);
  });

  it("paints white background before encoding opaque images as JPEG", async () => {
    const mocks = setupCanvasMocks({
      imageWidth: 600,
      imageHeight: 600,
      sampleAlphaBytes: [10, 20, 30, 255],
    });
    const file = new File(["jpg"], "photo.jpg", { type: "image/jpeg" });

    const out = await compressImageFileToDataUrl(file, 480, 640, 0.85);
    expect(out).toBe("data:image/jpeg;base64,mock");
    expect(mocks.fillCalls).toEqual([{ fillStyle: "#ffffff", w: 480, h: 480 }]);
    expect(mocks.toDataURLCalls).toEqual([{ type: "image/jpeg", quality: 0.85 }]);
  });
});
