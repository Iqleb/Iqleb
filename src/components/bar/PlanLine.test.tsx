import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PlanPart } from "../../plan";
import { PlanLine } from "./PlanLine";

const parts: PlanPart[] = [
  { id: "pageSize", text: "A4", said: "A4", set: true },
  { id: "margin", text: "No margin", said: "no margin", set: false },
];
const name = "Settings: A4 (set by you), no margin, next to the original. Change them";

function heights(scroll: number, client: number) {
  vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(scroll);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(client);
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe("plan line", () => {
  it("says the route's settings and where the file is saved, in order", () => {
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    const line = screen.getByRole("button", { name });
    expect(Array.from(line.querySelectorAll(".planline__part"), (part) => part.textContent)).toEqual([
      "A4",
      "No margin",
      "Next to the original",
    ]);
    expect(line.getAttribute("aria-haspopup")).toBe("dialog");
    expect(line.getAttribute("aria-expanded")).toBe("false");
    expect(line.hasAttribute("data-cut")).toBe(false);
  });

  it("keeps its parts apart as words, so what it shows can be found in its name", () => {
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    expect(screen.getByRole("button", { name }).textContent!.trim()).toBe("A4 No margin Next to the original");
  });

  it("puts the dot on the hand-set parts only", () => {
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    expect(Array.from(document.querySelectorAll(".planline__part"), (part) => part.hasAttribute("data-set"))).toEqual([
      true,
      false,
      false,
    ]);
  });

  it("isolates each part so the order survives a right-to-left row", () => {
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    expect(document.querySelectorAll(".planline__part > bdi")).toHaveLength(3);
  });

  it("toggles the settings and reports them open", () => {
    const onToggle = vi.fn();
    render(<PlanLine parts={parts} name={name} open onToggle={onToggle} />);
    const line = screen.getByRole("button", { name });
    expect(line.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(line);
    expect(onToggle).toHaveBeenCalledOnce();
  });

  it("keeps the whole sentence in the tooltip when parts are cut", () => {
    vi.useFakeTimers();
    heights(40, 20);
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    const line = screen.getByRole("button", { name });
    expect(line.hasAttribute("data-cut")).toBe(true);
    vi.spyOn(line, "matches").mockReturnValue(true);
    act(() => line.focus());
    act(() => void vi.advanceTimersByTime(10));
    expect(document.querySelector(".tooltip")?.textContent).toBe("A4 · No margin · Next to the original");
  });

  it("keeps the whole sentence in the tooltip when even its first part is shortened", () => {
    vi.useFakeTimers();
    heights(20, 20);
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(125);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(40);
    render(<PlanLine parts={[]} name={name} open={false} onToggle={vi.fn()} />);
    const line = screen.getByRole("button", { name });
    expect(line.getAttribute("data-cut")).toBe("text");
    vi.spyOn(line, "matches").mockReturnValue(true);
    act(() => line.focus());
    act(() => void vi.advanceTimersByTime(10));
    expect(document.querySelector(".tooltip")?.textContent).toBe("Next to the original");
  });

  it("explains itself with the title it is given, and with the settings title otherwise", () => {
    vi.useFakeTimers();
    const tip = (title?: string) => {
      render(<PlanLine parts={parts} name={name} title={title} open={false} onToggle={vi.fn()} />);
      const line = screen.getByRole("button", { name });
      vi.spyOn(line, "matches").mockReturnValue(true);
      act(() => line.focus());
      act(() => void vi.advanceTimersByTime(1000));
      const text = document.querySelector(".tooltip")?.textContent;
      cleanup();
      return text;
    };
    expect(tip("The older scan.pdf is replaced when the new file is complete")).toBe(
      "The older scan.pdf is replaced when the new file is complete",
    );
    expect(tip()).toBe("Change these settings");
  });

  it("ends with the destination parts it is given, the replaced file strong and without a dot", () => {
    const place: PlanPart[] = [
      { id: "saved", text: "In Field photos", said: "in Field photos", set: false },
      { id: "replaces", text: "Replaces scan.pdf", said: "Replaces scan.pdf", set: false, strong: true },
    ];
    render(<PlanLine parts={parts} place={place} name={name} open={false} onToggle={vi.fn()} />);
    const shown = Array.from(document.querySelectorAll(".planline__part"));
    expect(shown.map((part) => part.textContent)).toEqual(["A4", "No margin", "In Field photos", "Replaces scan.pdf"]);
    expect(shown.map((part) => part.hasAttribute("data-strong"))).toEqual([false, false, false, true]);
    expect(shown[3].hasAttribute("data-set")).toBe(false);
  });

  it("ends in an ellipsis only while parts are cut", () => {
    heights(20, 20);
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    const line = screen.getByRole("button", { name });
    expect(line.querySelector(".planline__more")).toBeNull();
    heights(40, 20);
    fireEvent(window, new Event("resize"));
    const more = line.querySelector(".planline__more")!;
    expect(more.textContent).toBe("…");
    expect(more.getAttribute("aria-hidden")).toBe("true");
    expect(more.previousElementSibling?.className).toBe("planline__parts");
    expect(more.nextElementSibling?.className).toContain("icon--chevron-down");
    expect(screen.getByRole("button", { name })).toBe(line);
  });

  it("shows its ellipsis when the first part stands whole and a longer one behind it finds no room", () => {
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(130);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
      return this.textContent === "Next to the original" ? 90 : 130;
    });
    heights(36, 18);
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    expect(screen.getByRole("button", { name }).getAttribute("data-cut")).toBe("parts");
  });

  it("keeps the ellipsis right behind the last part that fits, and gives the room back once all parts fit", () => {
    const widths: Record<string, number> = { A4: 14.4, "No margin": 80.2, "Next to the original": 130 };
    vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) {
      return this.textContent === "Next to the original" ? 18 : 0;
    });
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      return { width: widths[this.textContent!] } as DOMRect;
    });
    heights(36, 18);
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    const box = document.querySelector<HTMLElement>(".planline__parts")!;
    expect(box.style.maxInlineSize).toBe("95px");
    heights(18, 18);
    fireEvent(window, new Event("resize"));
    expect(box.style.maxInlineSize).toBe("");
  });

  it("measures again when what stands beside it changes", () => {
    heights(18, 18);
    const { rerender } = render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    heights(36, 18);
    rerender(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    expect(screen.getByRole("button", { name }).getAttribute("data-cut")).toBe("parts");
  });

  it("measures again when the width of the bar changes, as when an island is resized", () => {
    const watched: Element[] = [];
    let changed = () => {};
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: () => void) {
          changed = callback;
        }
        observe(element: Element) {
          watched.push(element);
        }
        disconnect() {
          watched.length = 0;
        }
      },
    );
    heights(20, 20);
    const { unmount } = render(
      <div className="bar__row">
        <PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />
      </div>,
    );
    const line = screen.getByRole("button", { name });
    expect(watched).toEqual([line.closest(".bar__row")]);
    heights(40, 20);
    act(() => changed());
    expect(line.hasAttribute("data-cut")).toBe(true);
    unmount();
    expect(watched).toEqual([]);
    vi.unstubAllGlobals();
  });

  it("measures again when the window changes size", () => {
    heights(20, 20);
    render(<PlanLine parts={parts} name={name} open={false} onToggle={vi.fn()} />);
    const line = screen.getByRole("button", { name });
    expect(line.hasAttribute("data-cut")).toBe(false);
    heights(40, 20);
    fireEvent(window, new Event("resize"));
    expect(line.hasAttribute("data-cut")).toBe(true);
  });
});
