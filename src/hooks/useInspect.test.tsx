import { cleanup, renderHook } from "@testing-library/react";
import { useContext, type ReactNode } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { InspectContext, OutlineMarkContext, useOutlineMark } from "./useInspect";

afterEach(cleanup);

describe("useInspect", () => {
  it("offers no inspect control without a provider", () => {
    expect(renderHook(() => useContext(InspectContext)).result.current).toBeNull();
  });

  it("marks no target current without a provider", () => {
    const { result } = renderHook(() => useOutlineMark());
    expect(result.current("page-1")).toEqual({ "data-outline-target": "page-1", "data-outline-current": undefined });
  });

  it("moves the current mark as the target changes", () => {
    let current: string | null = "page-1";
    const wrapper = ({ children }: { children: ReactNode }) => (
      <OutlineMarkContext.Provider value={current}>{children}</OutlineMarkContext.Provider>
    );
    const view = renderHook(() => useOutlineMark(), { wrapper });
    const marked = () => ["page-1", "page-2"].map((target) => view.result.current(target)["data-outline-current"]);
    expect(marked()).toEqual(["", undefined]);
    current = "page-2";
    view.rerender();
    expect(marked()).toEqual([undefined, ""]);
    current = null;
    view.rerender();
    expect(marked()).toEqual([undefined, undefined]);
  });
});
