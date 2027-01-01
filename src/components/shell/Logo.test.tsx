import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Logo } from "./Logo";

describe("Logo", () => {
  it("renders the decorative Mirror Point master by default", () => {
    const { container } = render(<Logo />);
    const svg = container.querySelector("svg")!;
    expect(svg.getAttribute("aria-hidden")).toBe("true");
    expect(svg.getAttribute("focusable")).toBe("false");
    expect(svg.getAttribute("width")).toBe("28");
    expect(svg.getAttribute("height")).toBe("28");
    expect(svg.getAttribute("viewBox")).toBe("0 0 512 512");
    const [green, warm] = container.querySelectorAll("polyline");
    expect(green.getAttribute("points")).toBe("112,128 208,256 112,384");
    expect(warm.getAttribute("points")).toBe("400,128 304,256 400,384");
    expect(green.getAttribute("stroke-width")).toBe("72");
  });

  it("switches to the optical master at small sizes", () => {
    const { container } = render(<Logo size={16} />);
    const [green, warm] = container.querySelectorAll("polyline");
    expect(green.getAttribute("points")).toBe("64,96 192,256 64,416");
    expect(warm.getAttribute("points")).toBe("448,96 320,256 448,416");
    expect(green.getAttribute("stroke-width")).toBe("64");
  });

  it("gives each instance its own gradient ids", () => {
    const { container } = render(
      <>
        <Logo />
        <Logo />
      </>,
    );
    const ids = [...container.querySelectorAll("linearGradient")].map((g) => g.id);
    expect(new Set(ids).size).toBe(4);
    for (const svg of container.querySelectorAll("svg")) {
      const own = new Set([...svg.querySelectorAll("linearGradient")].map((g) => g.id));
      for (const line of svg.querySelectorAll("polyline")) {
        expect(own).toContain(/^url\(#(.+)\)$/.exec(line.getAttribute("stroke")!)![1]);
      }
    }
  });

  it("uses brand tokens for its stops", () => {
    const { container } = render(<Logo />);
    const stops = [...container.querySelectorAll("stop")].map((s) => s.style.stopColor);
    expect(stops).toEqual([
      "var(--iq-green-light)",
      "var(--iq-green-core)",
      "var(--iq-green-deep)",
      "var(--iq-red-light)",
      "var(--iq-red-core)",
      "var(--iq-red-deep)",
    ]);
  });
});
