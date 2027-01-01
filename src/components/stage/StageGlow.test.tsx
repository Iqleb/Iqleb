import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Phase } from "../../state";
import { StageGlow, glowFor } from "./StageGlow";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const converting = (percent: number | null) => ({ name: "converting", percent }) as Phase;
const glow = () => document.querySelector<HTMLElement>(".glow");

describe("StageGlow", () => {
  it("is absent unless a conversion runs, finished or was stopped", () => {
    for (const phase of [{ name: "idle" }, { name: "ready" }, { name: "ready", lastOutcome: "failed" }, { name: "inspecting" }]) {
      expect(glowFor(phase as Phase)).toBeNull();
    }
    render(<StageGlow phase={{ name: "idle" } as Phase} />);
    expect(glow()).toBeNull();
  });

  it("follows the real progress through a custom property, never a style attribute in markup", () => {
    const view = render(<StageGlow phase={converting(58.4)} />);
    expect(glow()?.getAttribute("data-state")).toBe("progress");
    expect(glow()?.getAttribute("aria-hidden")).toBe("true");
    expect(glow()?.style.getPropertyValue("--p")).toBe("58%");
    view.rerender(<StageGlow phase={converting(86)} />);
    expect(glow()?.style.getPropertyValue("--p")).toBe("86%");
  });

  it("starts low before the engine reports progress", () => {
    render(<StageGlow phase={converting(null)} />);
    expect(glow()?.style.getPropertyValue("--p")).toBe("6%");
  });

  it("moves in steps of ten under reduced motion", () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce") }));
    render(<StageGlow phase={converting(58)} />);
    expect(glow()?.style.getPropertyValue("--p")).toBe("60%");
  });

  it("blooms at done and greys when stopped", () => {
    expect(glowFor({ name: "done" } as Phase)?.state).toBe("done");
    expect(glowFor({ name: "ready", lastOutcome: "stopped" } as Phase)?.state).toBe("stopped");
  });
});
