import { describe, expect, it } from "vitest";
import {
  ENTITY_READABLE_FALLBACK_TEXT,
  formatDocumentForDisplay,
  formatEntityJsonReadable,
  formatNoteJsonReadable,
  formatProfileJsonReadable,
  NOTE_READABLE_FALLBACK_TEXT,
  PROFILE_READABLE_FALLBACK_TEXT,
  resolveReadableDocKind,
} from "@/utils/readableContent";

describe("resolveReadableDocKind", () => {
  it("prioritizes profile.json relPath over generic kind", () => {
    expect(resolveReadableDocKind("other", "profile.json")).toBe("profile");
    expect(resolveReadableDocKind("note", "nested/profile.json")).toBe("profile");
    expect(resolveReadableDocKind("other", "dir\\profile.json")).toBe("profile");
  });

  it("maps known kinds and falls back to other", () => {
    expect(resolveReadableDocKind("chapter", "books/b1/chapters/c1.txt")).toBe("chapter");
    expect(resolveReadableDocKind("outline")).toBe("outline");
    expect(resolveReadableDocKind("entity")).toBe("entity");
    expect(resolveReadableDocKind("note")).toBe("note");
    expect(resolveReadableDocKind("profile")).toBe("profile");
    expect(resolveReadableDocKind("stats", "stats.json")).toBe("other");
    expect(resolveReadableDocKind("index", "workspace.json")).toBe("other");
  });
});

describe("formatEntityJsonReadable", () => {
  it("returns empty string without error for blank input", () => {
    expect(formatEntityJsonReadable("   \n ")).toEqual({ text: "", parseError: null });
  });

  it("formats valid entity JSON into readable Chinese text", () => {
    const raw = JSON.stringify({
      name: "角色甲",
      icon: "sparkles",
      colorToken: "character",
      highlightEnabled: true,
      aliases: ["甲某"],
      tags: ["主要角色"],
      summaryFields: [{ label: "身份", value: "旅人" }],
      detailMarkdown: "第一行\r\n第二行",
    });
    const res = formatEntityJsonReadable(raw);
    expect(res.parseError).toBeNull();
    expect(res.text).toBe(
      [
        "名称：角色甲",
        "图标与色标：默认 · 靛蓝",
        "正文高亮：开启",
        "别名：甲某",
        "标签：主要角色",
        "",
        "【核心属性】",
        "身份：旅人",
        "",
        "【详细设定】",
        "第一行\n第二行",
      ].join("\n"),
    );
  });

  it("returns fallback text and parseError for malformed or incompatible entity JSON", () => {
    expect(formatEntityJsonReadable("{broken")).toEqual({
      text: ENTITY_READABLE_FALLBACK_TEXT,
      parseError: ENTITY_READABLE_FALLBACK_TEXT,
    });
    expect(formatEntityJsonReadable("[]")).toEqual({
      text: ENTITY_READABLE_FALLBACK_TEXT,
      parseError: ENTITY_READABLE_FALLBACK_TEXT,
    });
    expect(formatEntityJsonReadable(JSON.stringify({ aliases: [] }))).toEqual({
      text: ENTITY_READABLE_FALLBACK_TEXT,
      parseError: ENTITY_READABLE_FALLBACK_TEXT,
    });
  });
});

describe("formatNoteJsonReadable", () => {
  it("returns empty string without error for blank input", () => {
    expect(formatNoteJsonReadable("")).toEqual({ text: "", parseError: null });
  });

  it("formats valid note JSON and handles empty optional fields", () => {
    const raw = JSON.stringify({
      title: "灵感记录",
      tags: ["剧情", " 伏笔 "],
      content: "第一段\r\n第二段\r第三段",
    });
    const res = formatNoteJsonReadable(raw);
    expect(res.parseError).toBeNull();
    expect(res.text).toBe(
      ["标题：灵感记录", "标签：剧情、伏笔", "", "【笔记正文】", "第一段\n第二段\n第三段"].join(
        "\n",
      ),
    );

    const minimal = formatNoteJsonReadable(JSON.stringify({ content: "  " }));
    expect(minimal.parseError).toBeNull();
    expect(minimal.text).toBe(
      ["标题：无标题笔记", "标签：无", "", "【笔记正文】", "（暂无正文）"].join("\n"),
    );
  });

  it("rejects corrupted JSON, arrays, and objects missing both title and content", () => {
    for (const bad of ["{not-json", '["a"]', JSON.stringify({ tags: ["x"] }), "null", "123"]) {
      expect(formatNoteJsonReadable(bad)).toEqual({
        text: NOTE_READABLE_FALLBACK_TEXT,
        parseError: NOTE_READABLE_FALLBACK_TEXT,
      });
    }
  });
});

describe("formatProfileJsonReadable", () => {
  it("returns empty string without error for blank input", () => {
    expect(formatProfileJsonReadable(" \t ")).toEqual({ text: "", parseError: null });
  });

  it("formats valid AuthorProfile JSON using real nickname/bio/avatarPath fields", () => {
    const raw = JSON.stringify({
      schemaVersion: 1,
      nickname: "测试作者",
      bio: "第一行签名\r\n第二行签名",
      avatarPath: "assets/avatar.png",
      updatedAt: "2026-01-01T00:00:00Z",
    });
    const res = formatProfileJsonReadable(raw);
    expect(res.parseError).toBeNull();
    expect(res.text).toBe(
      [
        "笔名：测试作者",
        "头像文件：assets/avatar.png",
        "",
        "【个人签名】",
        "第一行签名\n第二行签名",
      ].join("\n"),
    );

    const noAvatar = formatProfileJsonReadable(
      JSON.stringify({ nickname: "", bio: "", avatarPath: null }),
    );
    expect(noAvatar.parseError).toBeNull();
    expect(noAvatar.text).toBe(
      ["笔名：未设置", "头像文件：未设置", "", "【个人签名】", "（暂无签名）"].join("\n"),
    );
  });

  it("outputs 头像文件：未设置 when avatarPath is empty, whitespace, or undefined", () => {
    for (const avatarPath of ["", "   ", undefined]) {
      const payload =
        avatarPath === undefined
          ? { nickname: "测试作者", bio: "签名" }
          : { nickname: "测试作者", bio: "签名", avatarPath };
      const res = formatProfileJsonReadable(JSON.stringify(payload));
      expect(res.parseError).toBeNull();
      expect(res.text).toContain("头像文件：未设置");
    }
  });

  it("rejects corrupted JSON, arrays, and objects missing both nickname and bio", () => {
    for (const bad of ["{invalid", "[]", JSON.stringify({ avatarPath: null }), "42"]) {
      expect(formatProfileJsonReadable(bad)).toEqual({
        text: PROFILE_READABLE_FALLBACK_TEXT,
        parseError: PROFILE_READABLE_FALLBACK_TEXT,
      });
    }
  });
});

describe("formatDocumentForDisplay", () => {
  it("normalizes line endings for plain text kinds and delegates JSON kinds", () => {
    expect(formatDocumentForDisplay("甲\r\n乙\r丙", "chapter")).toEqual({
      text: "甲\n乙\n丙",
      parseError: null,
    });
    expect(formatDocumentForDisplay("大纲\r\n行二", "outline")).toEqual({
      text: "大纲\n行二",
      parseError: null,
    });
    expect(formatDocumentForDisplay("其他\r\n文本", "other")).toEqual({
      text: "其他\n文本",
      parseError: null,
    });

    const noteRes = formatDocumentForDisplay(
      JSON.stringify({ title: "备忘", content: "内容" }),
      "note",
    );
    expect(noteRes.text).toContain("标题：备忘");

    const profileRes = formatDocumentForDisplay(
      JSON.stringify({ nickname: "作者甲", bio: "简介" }),
      "profile",
    );
    expect(profileRes.text).toContain("笔名：作者甲");
  });
});
