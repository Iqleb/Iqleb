import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useRovingArrows } from "./useRovingArrows";

const VALUES = ["a", "b", "c"] as const;
type Value = (typeof VALUES)[number];

function Group({ start = "a", rtl = false, onChange }: { start?: Value; rtl?: boolean; onChange: (value: Value) => void }) {
  const [value, setValue] = useState<Value>(start);
  const onKeyDown = useRovingArrows(VALUES, value, (next) => {
    setValue(next);
    onChange(next);
  });
  return (
    <div role="radiogroup" style={{ direction: rtl ? "rtl" : "ltr" }} onKeyDown={onKeyDown}>
      {VALUES.map((item) => (
        <button key={item} role="radio" aria-checked={item === value}>
          {item}
        </button>
      ))}
    </div>
  );
}

function setup(props: { start?: Value; rtl?: boolean } = {}) {
  const onChange = vi.fn();
  render(<Group {...props} onChange={onChange} />);
  const item = (name: Value) => screen.getByRole("radio", { name });
  const press = (key: string, modifiers = {}) =>
    fireEvent.keyDown(document.activeElement === document.body ? screen.getByRole("radiogroup") : document.activeElement!, {
      key,
      ...modifiers,
    });
  return { onChange, item, press };
}

afterEach(cleanup);

describe("useRovingArrows", () => {
  it("steps from the focused item, wraps and moves focus", () => {
    const { onChange, item, press } = setup();
    item("a").focus();
    press("ArrowRight");
    press("ArrowRight");
    press("ArrowRight");
    press("ArrowLeft");
    expect(onChange.mock.calls).toEqual([["b"], ["c"], ["a"], ["c"]]);
    expect(document.activeElement).toBe(item("c"));
  });

  it("mirrors the arrows in a right-to-left group", () => {
    const { onChange, item, press } = setup({ rtl: true });
    item("a").focus();
    press("ArrowLeft");
    press("ArrowRight");
    expect(onChange.mock.calls).toEqual([["b"], ["a"]]);
  });

  it("jumps to the ends with Home and End", () => {
    const { onChange, item, press } = setup({ start: "b" });
    item("b").focus();
    press("End");
    press("Home");
    expect(onChange.mock.calls).toEqual([["c"], ["a"]]);
  });

  it("steps from the selected value when no item is focused", () => {
    const { onChange, press } = setup({ start: "b" });
    press("ArrowRight");
    expect(onChange).toHaveBeenCalledExactlyOnceWith("c");
  });

  it.each(["ctrlKey", "metaKey", "altKey", "shiftKey"])("leaves a chord with %s alone", (modifier) => {
    const { onChange, item, press } = setup();
    item("a").focus();
    expect(press("ArrowRight", { [modifier]: true })).toBe(true);
    expect(onChange).not.toHaveBeenCalled();
  });

  it("leaves other keys alone and claims the ones it handles", () => {
    const { onChange, item, press } = setup();
    item("a").focus();
    for (const key of ["Enter", "a", "ArrowUp", "ArrowDown", "Tab"]) expect(press(key), key).toBe(true);
    expect(onChange).not.toHaveBeenCalled();
    expect(press("ArrowRight")).toBe(false);
  });
});
