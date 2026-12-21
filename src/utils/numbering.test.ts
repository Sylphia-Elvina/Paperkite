import { describe, expect, it } from "vitest";
import {
  buildCatalogRenumberPlan,
  computeNextOrdinal,
  DEFAULT_NUMBERING_CONFIG,
  extractLeadingOrdinal,
  formatNumberingPrefix,
  parseBookNumberingOverride,
  parseNumeralToken,
  sortItemsByTitleOrdinal,
  splitLeadingOrdinalPrefix,
  toChineseNumeral,
} from "./numbering";

describe("numbering utilities", () => {
  it("converts integers to natural Chinese numerals", () => {
    expect(toChineseNumeral(0)).toBe("零");
    expect(toChineseNumeral(1)).toBe("一");
    expect(toChineseNumeral(10)).toBe("十");
    expect(toChineseNumeral(12)).toBe("十二");
    expect(toChineseNumeral(105)).toBe("一百零五");
    expect(toChineseNumeral(1010)).toBe("一千零一十");
    expect(toChineseNumeral(10005)).toBe("一万零五");
    expect(toChineseNumeral(100000)).toBe("100000");
  });

  it("parses Arabic and Chinese numeral tokens", () => {
    expect(parseNumeralToken("42")).toBe(42);
    expect(parseNumeralToken("十二")).toBe(12);
    expect(parseNumeralToken("一百零五")).toBe(105);
    expect(parseNumeralToken("两千零八")).toBe(2008);
    expect(parseNumeralToken("一万零三")).toBe(10003);
    expect(parseNumeralToken("0")).toBeNull();
    expect(parseNumeralToken("无效")).toBeNull();
  });

  it("extracts leading ordinals across Chinese, English, and numeric conventions", () => {
    expect(extractLeadingOrdinal("第十二章 风起云涌", "chapter")).toBe(12);
    expect(extractLeadingOrdinal("Chapter 7 Awakening", "chapter")).toBe(7);
    expect(extractLeadingOrdinal("3. 暗流", "chapter")).toBe(3);
    expect(extractLeadingOrdinal("楔子 旧梦", "chapter")).toBeNull();
    expect(extractLeadingOrdinal("第二卷 初入京城", "volume")).toBe(2);
    expect(extractLeadingOrdinal("Vol.4 终局", "volume")).toBe(4);
  });

  it("computes non-colliding next ordinals", () => {
    expect(computeNextOrdinal(["楔子", "第一章 甲", "第三章 丙"], "chapter")).toBe(4);
    expect(computeNextOrdinal(["无编号一", "无编号二"], "chapter")).toBe(3);
    expect(computeNextOrdinal([], "volume")).toBe(1);
  });

  it("formats prefixes and parses per-book override safely", () => {
    expect(formatNumberingPrefix("volume", "cn", 3)).toBe("第三卷 ");
    expect(formatNumberingPrefix("chapter", "en", 5)).toBe("Chapter 5 ");
    expect(formatNumberingPrefix("chapter", "none", 5)).toBe("");

    const fallback = DEFAULT_NUMBERING_CONFIG;
    expect(parseBookNumberingOverride(undefined, fallback)).toEqual({
      enabled: false,
      config: fallback,
    });
    expect(
      parseBookNumberingOverride(
        {
          numbering: {
            enabled: true,
            config: { volumeStyle: "en", chapterStyle: "invalid", chapterCountMode: "volume" },
          },
        },
        fallback,
      ),
    ).toEqual({
      enabled: true,
      config: { volumeStyle: "en", chapterStyle: "cn", chapterCountMode: "volume" },
    });
  });

  it("sorts chapters by ordinal while placing prologues first, epilogues last, and keeping interludes pinned", () => {
    const items = [
      { id: "c3", title: "第三章 交锋" },
      { id: "ep", title: "番外 归途" },
      { id: "mid", title: "幕间 茶馆闲谈" },
      { id: "c1", title: "第一章 启程" },
      { id: "pro", title: "楔子 雪夜" },
      { id: "c2", title: "第二章 迷雾" },
    ];

    const sorted = sortItemsByTitleOrdinal(items, "chapter");
    expect(sorted.map((x) => x.id)).toEqual(["pro", "c1", "mid", "c2", "c3", "ep"]);
  });

  it("splits leading prefixes and builds renumber plans for both count modes", () => {
    expect(splitLeadingOrdinalPrefix("第10章：长夜将尽", "chapter")).toEqual({
      hasOrdinal: true,
      suffix: "长夜将尽",
    });
    expect(splitLeadingOrdinalPrefix("番外 尾声", "chapter")).toEqual({
      hasOrdinal: false,
      suffix: "番外 尾声",
    });

    const volumes = [
      { id: "v1", title: "Vol.2 卷甲" },
      { id: "v2", title: "Vol.5 卷乙" },
    ];
    const rootChapters = [
      { id: "r0", title: "楔子 开篇" },
      { id: "r1", title: "第9章 试剑" },
    ];
    const volChapters: Record<string, Array<{ id: string; title: string }>> = {
      v1: [
        { id: "c1", title: "第4章 启程" },
        { id: "c2", title: "幕间 杂谈" },
      ],
      v2: [
        { id: "c3", title: "第8章 重逢" },
        { id: "c4", title: "番外 留白" },
      ],
    };

    const bookPlan = buildCatalogRenumberPlan(volumes, rootChapters, (vid) => volChapters[vid], {
      volumeStyle: "cn",
      chapterStyle: "cn_num",
      chapterCountMode: "book",
    });
    expect(bookPlan).toEqual([
      { kind: "volume", id: "v1", oldTitle: "Vol.2 卷甲", newTitle: "第一卷 卷甲" },
      { kind: "volume", id: "v2", oldTitle: "Vol.5 卷乙", newTitle: "第二卷 卷乙" },
      { kind: "chapter", id: "r1", oldTitle: "第9章 试剑", newTitle: "第1章 试剑" },
      { kind: "chapter", id: "c1", oldTitle: "第4章 启程", newTitle: "第2章 启程" },
      { kind: "chapter", id: "c3", oldTitle: "第8章 重逢", newTitle: "第3章 重逢" },
    ]);

    const perVolumePlan = buildCatalogRenumberPlan(
      volumes,
      rootChapters,
      (vid) => volChapters[vid],
      {
        volumeStyle: "none",
        chapterStyle: "en",
        chapterCountMode: "volume",
      },
    );
    expect(perVolumePlan).toEqual([
      { kind: "chapter", id: "r1", oldTitle: "第9章 试剑", newTitle: "Chapter 1 试剑" },
      { kind: "chapter", id: "c1", oldTitle: "第4章 启程", newTitle: "Chapter 1 启程" },
      { kind: "chapter", id: "c3", oldTitle: "第8章 重逢", newTitle: "Chapter 1 重逢" },
    ]);
  });
});
