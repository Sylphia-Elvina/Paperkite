import { describe, expect, it } from "vitest";
import { formatErrorMessage } from "@/utils/error";

describe("formatErrorMessage", () => {
  it("formats strings and falls back when blank", () => {
    expect(formatErrorMessage("网络连接失败")).toBe("网络连接失败");
    expect(formatErrorMessage("  需要认证  ")).toBe("需要认证");
    expect(formatErrorMessage("   ")).toBe("操作失败");
    expect(formatErrorMessage("", "自定义兜底")).toBe("自定义兜底");
  });

  it("extracts messages from Error instances and nested causes", () => {
    expect(formatErrorMessage(new Error("读取文件失败"))).toBe("读取文件失败");
    const withCause = new Error("");
    (withCause as { cause?: unknown }).cause = { code: "IO_ERROR", message: "磁盘空间不足" };
    expect(formatErrorMessage(withCause)).toBe("磁盘空间不足");
  });

  it("extracts message from Rust PaperkiteError objects", () => {
    expect(
      formatErrorMessage({
        code: "SYNC_ERROR",
        message: "Sync error: WebDAV 认证失败，请检查账号与应用密码",
      })
    ).toBe("Sync error: WebDAV 认证失败，请检查账号与应用密码");
    expect(formatErrorMessage({ code: "NETWORK_ERROR" })).toBe("NETWORK_ERROR");
  });

  it("never returns [object Object] for plain, empty, or circular objects", () => {
    expect(formatErrorMessage({ detail: "bad gateway", status: 502 })).toBe(
      '{"detail":"bad gateway","status":502}'
    );
    expect(formatErrorMessage({})).toBe("操作失败");
    expect(formatErrorMessage(null)).toBe("操作失败");
    expect(formatErrorMessage(undefined)).toBe("操作失败");

    const circular: Record<string, unknown> = {};
    circular.self = circular;
    const formatted = formatErrorMessage(circular);
    expect(formatted).toBe("操作失败");
    expect(formatted).not.toContain("[object Object]");
  });
});
