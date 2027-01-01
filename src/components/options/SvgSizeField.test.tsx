import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { makeTranslator } from "../../i18n";
import { RowsContext } from "./SettingRow";
import { SvgSizeField } from "./SvgSizeField";

afterEach(cleanup);

describe("SvgSizeField", () => {
  it("starts empty, which is the SVG's own size, and says how to fill it", () => {
    render(<SvgSizeField options={{ quality: 90, lossless: false, stripMetadata: true }} setOptions={vi.fn()} />);
    expect((screen.getByPlaceholderText("2x, 800w, 600h") as HTMLInputElement).value).toBe("");
    expect(screen.getByText(/never stretched/)).toBeTruthy();
  });

  it("is named by its caption alone, with the hint as its description", () => {
    render(
      <RowsContext.Provider value={{ only: ["svgSize"], set: [] }}>
        <SvgSizeField options={{ quality: 90, lossless: false, stripMetadata: true }} setOptions={vi.fn()} />
      </RowsContext.Provider>,
    );
    const field = screen.getByRole("textbox", { name: "Picture size" });
    expect(document.getElementById(field.getAttribute("aria-describedby")!)?.textContent).toBe(makeTranslator("en")("svgSizeHint"));
  });

  it("says in its name, once, that it was set by hand", () => {
    render(
      <RowsContext.Provider value={{ only: ["svgSize"], set: ["svgSize"] }}>
        <SvgSizeField options={{ quality: 90, lossless: false, stripMetadata: true, svgSize: "2x" }} setOptions={vi.fn()} />
      </RowsContext.Provider>,
    );
    expect(screen.getByRole("textbox", { name: "Picture size, set by you" })).toBeTruthy();
    expect(screen.getAllByText(", set by you")).toHaveLength(1);
  });

  it("reports what is typed and keeps the other image options", () => {
    const setOptions = vi.fn();
    const options = { quality: 70, lossless: true, stripMetadata: false };
    render(<SvgSizeField options={options} setOptions={setOptions} />);
    fireEvent.change(screen.getByPlaceholderText("2x, 800w, 600h"), { target: { value: "2x" } });
    expect(setOptions).toHaveBeenCalledWith({ ...options, svgSize: "2x" });
  });
});
