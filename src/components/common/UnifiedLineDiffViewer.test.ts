// @vitest-environment jsdom
import { mount } from "@vue/test-utils";
import { describe, expect, it } from "vitest";
import UnifiedLineDiffViewer from "@/components/common/UnifiedLineDiffViewer.vue";
import type { DiffLine } from "@/utils/diff";

const sampleLines: DiffLine[] = [
  { type: "same", text: "第1行" },
  { type: "same", text: "第2行" },
  { type: "same", text: "第3行" },
  { type: "same", text: "第4行" },
  { type: "del", text: "旧内容" },
  { type: "add", text: "新内容" },
  { type: "same", text: "第5行" },
  { type: "same", text: "第6行" },
  { type: "same", text: "第7行" },
  { type: "same", text: "第8行" },
];

describe("UnifiedLineDiffViewer", () => {
  it("folds unchanged lines around changes and expands a fold block on click", async () => {
    const wrapper = mount(UnifiedLineDiffViewer, {
      props: {
        lines: sampleLines,
        foldUnchanged: true,
        contextRadius: 1,
        resetKey: "doc-1",
      },
    });

    const folds = wrapper.findAll("button.diff-fold");
    expect(folds).toHaveLength(2);
    expect(folds[0].text()).toContain("已折叠 3 行未变动内容");
    expect(folds[1].text()).toContain("已折叠 3 行未变动内容");
    expect(wrapper.text()).toContain("第4行");
    expect(wrapper.text()).toContain("旧内容");
    expect(wrapper.text()).toContain("新内容");
    expect(wrapper.text()).toContain("第5行");
    expect(wrapper.text()).not.toContain("第1行");
    expect(wrapper.text()).not.toContain("第8行");

    await folds[0].trigger("click");
    expect(wrapper.findAll("button.diff-fold")).toHaveLength(1);
    expect(wrapper.text()).toContain("第1行");
    expect(wrapper.text()).toContain("第2行");
    expect(wrapper.text()).toContain("第3行");
    expect(wrapper.text()).not.toContain("第8行");

    await wrapper.setProps({ resetKey: "doc-2" });
    expect(wrapper.findAll("button.diff-fold")).toHaveLength(2);
    expect(wrapper.text()).not.toContain("第1行");
  });

  it("renders all lines when foldUnchanged is false or all lines are unchanged", () => {
    const expanded = mount(UnifiedLineDiffViewer, {
      props: {
        lines: sampleLines,
        foldUnchanged: false,
      },
    });
    expect(expanded.findAll("button.diff-fold")).toHaveLength(0);
    expect(expanded.text()).toContain("第1行");
    expect(expanded.text()).toContain("第8行");

    const allSame = mount(UnifiedLineDiffViewer, {
      props: {
        lines: [
          { type: "same", text: "相同行甲" },
          { type: "same", text: "相同行乙" },
          { type: "same", text: "相同行丙" },
        ],
        foldUnchanged: true,
      },
    });
    expect(allSame.findAll("button.diff-fold")).toHaveLength(0);
    expect(allSame.text()).toContain("相同行甲");
    expect(allSame.text()).toContain("相同行丙");
  });

  it("shows degraded banner when degraded is true", () => {
    const wrapper = mount(UnifiedLineDiffViewer, {
      props: {
        lines: sampleLines,
        degraded: true,
      },
    });
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(true);

    const normal = mount(UnifiedLineDiffViewer, {
      props: {
        lines: sampleLines,
        degraded: false,
      },
    });
    expect(normal.find(".diff-degraded-banner").exists()).toBe(false);
  });

  it("renders optional legend labels and hides legend when omitted", () => {
    const withLegend = mount(UnifiedLineDiffViewer, {
      props: {
        lines: sampleLines,
        legendDelLabel: "本地独有",
        legendAddLabel: "云端独有",
      },
    });
    expect(withLegend.find(".diff-legend").exists()).toBe(true);
    expect(withLegend.find(".legend-del").text()).toContain("本地独有");
    expect(withLegend.find(".legend-add").text()).toContain("云端独有");

    const withoutLegend = mount(UnifiedLineDiffViewer, {
      props: { lines: sampleLines },
    });
    expect(withoutLegend.find(".diff-legend").exists()).toBe(false);
  });

  it("displays emptyText when lines array is empty", () => {
    const defaultEmpty = mount(UnifiedLineDiffViewer, {
      props: { lines: [] },
    });
    expect(defaultEmpty.find(".diff-empty").text()).toBe("（内容完全一致，无行级差异）");

    const customEmpty = mount(UnifiedLineDiffViewer, {
      props: { lines: [], emptyText: "暂无差异内容" },
    });
    expect(customEmpty.find(".diff-empty").text()).toBe("暂无差异内容");
  });
});
