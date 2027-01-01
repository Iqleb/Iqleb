import { cleanup, fireEvent, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { usePhaseFocus } from "./usePhaseFocus";

function Harness({ name, reread = false }: { name: string; reread?: boolean }) {
  const root = useRef<HTMLElement>(null);
  usePhaseFocus(name, root);
  return (
    <main ref={root}>
      <input aria-label="field" />
      {name === "idle" && (
        <section className="start">
          <button type="button" data-focus="start">Open files</button>
        </section>
      )}
      {name === "inspecting" && !reread && (
        <>
          <p role="status">Reading</p>
          <div className="inspecting__actions">
            <button type="button" data-focus="reading">Cancel</button>
          </div>
        </>
      )}
      {(name === "ready" || reread) && <h2 className="filename">a.csv</h2>}
    </main>
  );
}

afterEach(cleanup);

describe("usePhaseFocus into inspecting", () => {
  it("focuses Cancel when the read was started from the keyboard", () => {
    const { rerender, container } = render(<Harness name="idle" />);
    fireEvent.keyDown(document, { key: "Enter" });
    (document.activeElement as HTMLElement | null)?.blur();
    rerender(<Harness name="inspecting" />);
    expect(document.activeElement).toBe(container.querySelector('[data-focus="reading"]'));
    expect(container.querySelector("[data-quiet-focus]")).toBeNull();
  });

  it("leaves focus alone when the read was started by a pointer", () => {
    const { rerender } = render(<Harness name="idle" />);
    fireEvent.pointerDown(document.body);
    rerender(<Harness name="inspecting" />);
    expect(document.activeElement).toBe(document.body);
  });

  it("keeps focus that survived the phase change", () => {
    const { rerender, container } = render(<Harness name="idle" />);
    fireEvent.keyDown(document, { key: "Enter" });
    const keep = container.querySelector<HTMLElement>("input")!;
    keep.focus();
    rerender(<Harness name="inspecting" />);
    expect(document.activeElement).toBe(keep);
  });

  it("does not steal focus for a re-read that has no Cancel button", () => {
    const { rerender } = render(<Harness name="ready" />);
    fireEvent.keyDown(document, { key: "Tab" });
    (document.activeElement as HTMLElement | null)?.blur();
    rerender(<Harness name="inspecting" reread />);
    expect(document.activeElement).toBe(document.body);
  });
});
