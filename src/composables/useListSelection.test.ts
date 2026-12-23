import { describe, expect, it } from "vitest";
import { useListSelection } from "./useListSelection";

describe("useListSelection", () => {
  it("enters, toggles, selects all, and exits cleanly", () => {
    const sel = useListSelection();
    expect(sel.active.value).toBe(false);
    expect(sel.selectedCount.value).toBe(0);

    sel.enter("a");
    expect(sel.active.value).toBe(true);
    expect(sel.isSelected("a")).toBe(true);
    expect(sel.selectedCount.value).toBe(1);

    sel.toggle("b");
    expect(sel.selectedCount.value).toBe(2);

    sel.toggle("a");
    expect(sel.isSelected("a")).toBe(false);
    expect(sel.selectedCount.value).toBe(1);

    sel.toggleAll(["a", "b", "c"]);
    expect(sel.isAllSelected(["a", "b", "c"])).toBe(true);
    expect(sel.selectedCount.value).toBe(3);

    sel.toggleAll(["a", "b", "c"]);
    expect(sel.selectedCount.value).toBe(0);

    sel.exit();
    expect(sel.active.value).toBe(false);
  });

  it("handles volume group partial/full selection and pruning", () => {
    const sel = useListSelection();
    sel.enter("ch1");
    expect(sel.isGroupPartiallySelected(["ch1", "ch2"])).toBe(true);
    expect(sel.isGroupFullySelected(["ch1", "ch2"])).toBe(false);

    sel.toggleGroup(["ch1", "ch2"]);
    expect(sel.isGroupFullySelected(["ch1", "ch2"])).toBe(true);
    expect(sel.isGroupPartiallySelected(["ch1", "ch2"])).toBe(false);

    sel.toggleGroup(["ch1", "ch2"]);
    expect(sel.selectedCount.value).toBe(0);

    sel.selectAll(["ch1", "ch2", "ch3"]);
    sel.pruneToValid(["ch1", "ch3"]);
    expect(sel.selectedCount.value).toBe(2);
    expect(sel.isSelected("ch2")).toBe(false);
  });
});
