import { cleanup, renderHook } from "@testing-library/react";
import { useContext } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { RemoveShownContext } from "./useStageActions";

afterEach(cleanup);

describe("RemoveShownContext", () => {
  it("offers no removal without a provider", () => {
    expect(renderHook(() => useContext(RemoveShownContext)).result.current).toBeNull();
  });
});
