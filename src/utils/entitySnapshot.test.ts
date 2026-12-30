import { describe, expect, it } from "vitest";
import {
  classifySnapshotBucket,
  ENTITY_SNAPSHOT_FALLBACK_TEXT,
  entityCardToSnapshotJson,
  formatEntitySnapshotReadable,
} from "@/utils/entitySnapshot";

describe("entitySnapshot utilities", () => {
  it("classifies manual, system, and auto snapshot reasons into three buckets", () => {
    expect(classifySnapshotBucket("manual")).toBe("manual");
    expect(classifySnapshotBucket("auto")).toBe("auto");
    expect(classifySnapshotBucket("before_restore")).toBe("system");
    expect(classifySnapshotBucket("before_replace")).toBe("system");
    expect(classifySnapshotBucket("before_drop")).toBe("system");
    expect(classifySnapshotBucket("pre-sync")).toBe("system");
    expect(classifySnapshotBucket("pre-batch-format")).toBe("system");
    expect(classifySnapshotBucket("pre-conflict-resolve")).toBe("system");
  });

  it("normalizes entity card payload and renders clean readable Chinese text", () => {
    const json = entityCardToSnapshotJson({
      name: " 角色甲 ",
      icon: "user",
      aliases: [" 甲别名 ", "角色甲", ""],
      highlightEnabled: true,
      colorToken: "character",
      summaryFields: [{ label: "身份", value: "组织成员" }],
      detailMarkdown: "第一行\r\n第二行",
      tags: [" 核心 ", ""],
      extensions: {},
    });

    const readable = formatEntitySnapshotReadable(json);
    expect(readable).toContain("名称：角色甲");
    expect(readable).toContain("图标与色标：人物 · 靛蓝");
    expect(readable).toContain("正文高亮：开启");
    expect(readable).toContain("别名：甲别名");
    expect(readable).toContain("标签：核心");
    expect(readable).toContain("身份：组织成员");
    expect(readable).toContain("第一行\n第二行");
    expect(readable).not.toContain("{");
  });

  it("returns readable Chinese fallback instead of raw JSON when snapshot content is malformed or missing name", () => {
    const broken = formatEntitySnapshotReadable("{broken");
    expect(broken).toBe(ENTITY_SNAPSHOT_FALLBACK_TEXT);
    expect(broken).not.toContain("{");

    const missingName = formatEntitySnapshotReadable('{"icon":"user","aliases":[]}');
    expect(missingName).toBe(ENTITY_SNAPSHOT_FALLBACK_TEXT);
    expect(missingName).not.toContain("{");

    expect(formatEntitySnapshotReadable("")).toBe("");
  });
});
