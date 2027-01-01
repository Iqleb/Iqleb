import { cleanup, fireEvent, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { usePhaseFocus } from "./usePhaseFocus";

function Harness({ name }: { name: string }) {
  const root = useRef<HTMLElement>(null);
  usePhaseFocus(name, root);
  return (
    <main ref={root}>
      <input aria-label="delimiter" />
      {name === "idle" && (
        <section className="start">
          <h2>Drop files or a folder</h2>
          <button type="button" data-focus="start">Open files</button>
          <button type="button">Open a folder</button>
        </section>
      )}
      {name === "inspecting" && <h2 className="filename">a.csv</h2>}
      {name === "ready" && (
        <>
          <h2 className="filename">a.csv</h2>
          <button type="button" data-focus="file">Convert</button>
        </>
      )}
      {name === "converting" && (
        <>
          <h2 className="filename">a.csv</h2>
          <div role="progressbar" />
          <button type="button" data-focus="progress">Cancel</button>
        </>
      )}
      {name === "done" && (
        <>
          <button type="button">Open</button>
          <button type="button" data-focus="done">Show in folder</button>
        </>
      )}
      {name === "sheets:false" && (
        <>
          <h2 className="filename">Converting</h2>
          <div data-focus="progress" />
        </>
      )}
      {name === "sheets:true" && <h2 className="filename">2 of 2 sheets converted</h2>}
    </main>
  );
}

afterEach(cleanup);

describe("usePhaseFocus", () => {
  it("moves lost focus to Show in folder when the conversion is done", () => {
    const { rerender, container } = render(<Harness name="ready" />);
    (document.activeElement as HTMLElement | null)?.blur();
    rerender(<Harness name="done" />);
    const title = container.querySelector('[data-focus="done"]')!;
    expect(document.activeElement).toBe(title);
    expect(title.hasAttribute("tabindex")).toBe(false);
  });

  it("leaves focus that survived the phase change alone", () => {
    const { rerender, getByLabelText } = render(<Harness name="ready" />);
    getByLabelText("delimiter").focus();
    rerender(<Harness name="converting" />);
    expect(document.activeElement).toBe(getByLabelText("delimiter"));
  });

  it("focuses Cancel when Convert unmounts", () => {
    const { rerender, getByRole } = render(<Harness name="ready" />);
    getByRole("button").focus();
    rerender(<Harness name="converting" />);
    expect(document.activeElement).toBe(getByRole("button", { name: "Cancel" }));
  });

  it("follows a queue from its meter to its summary heading", () => {
    const { rerender, getByRole, container } = render(<Harness name="ready" />);
    getByRole("button", { name: "Convert" }).focus();
    rerender(<Harness name="sheets:false" />);
    const meter = container.querySelector('[data-focus="progress"]')!;
    expect(document.activeElement).toBe(meter);
    expect(meter.getAttribute("tabindex")).toBe("-1");
    rerender(<Harness name="sheets:true" />);
    expect(document.activeElement).toBe(container.querySelector(".filename"));
  });

  it("does nothing while inspecting", () => {
    const { rerender } = render(<Harness name="idle" />);
    rerender(<Harness name="inspecting" />);
    expect(document.activeElement).toBe(document.body);
  });

  it("does not steal focus on first render", () => {
    render(<Harness name="idle" />);
    expect(document.activeElement).toBe(document.body);
  });

  it("hides the ring after a pointer led the change and shows it once a key is pressed", () => {
    const { rerender, container } = render(<Harness name="ready" />);
    fireEvent.pointerDown(document.body);
    rerender(<Harness name="done" />);
    const title = container.querySelector('[data-focus="done"]')!;
    expect(document.activeElement).toBe(title);
    expect(title.hasAttribute("data-quiet-focus")).toBe(true);
    fireEvent.keyDown(document.body, { key: "Shift" });
    expect(title.hasAttribute("data-quiet-focus")).toBe(false);
  });

  it("keeps the ring when the keyboard led the change", () => {
    const { rerender, container } = render(<Harness name="ready" />);
    fireEvent.keyDown(document.body, { key: "Enter" });
    rerender(<Harness name="done" />);
    expect(container.querySelector('[data-focus="done"]')!.hasAttribute("data-quiet-focus")).toBe(false);
  });

  it("drops the quiet mark when focus leaves", () => {
    const { rerender, container, getByLabelText } = render(<Harness name="ready" />);
    fireEvent.pointerDown(document.body);
    rerender(<Harness name="done" />);
    getByLabelText("delimiter").focus();
    expect(container.querySelector('[data-focus="done"]')!.hasAttribute("data-quiet-focus")).toBe(false);
  });

  it("returns to Convert when a conversion is stopped or fails", () => {
    const { rerender, getByRole } = render(<Harness name="converting" />);
    getByRole("button", { name: "Cancel" }).focus();
    rerender(<Harness name="ready" />);
    expect(document.activeElement).toBe(getByRole("button", { name: "Convert" }));
  });

  it("focuses Open files after starting over", () => {
    const { rerender, getByRole } = render(<Harness name="done" />);
    rerender(<Harness name="idle" />);
    const drop = getByRole("button", { name: "Open files" });
    expect(document.activeElement).toBe(drop);
    expect(drop.hasAttribute("tabindex")).toBe(false);
  });
});
