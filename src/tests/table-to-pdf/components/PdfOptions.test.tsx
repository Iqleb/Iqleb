import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { PdfOptions } from "../../../components/options/PdfOptions";
import type { PdfPageEstimateState } from "../../../hooks/usePdfPageEstimate";
import type { PdfOptions as PdfOptionsValue } from "../../../state";
import { PDF_DEFAULTS } from "../fixtures";

afterEach(cleanup);

function renderOptions(props: { options?: PdfOptionsValue; tables?: boolean; pictures?: boolean; sheets?: boolean; estimate?: PdfPageEstimateState | null } = {}) {
  const setOptions = vi.fn();
  render(
    <PdfOptions
      options={PDF_DEFAULTS}
      setOptions={setOptions}
      {...props}
    />,
  );
  return setOptions;
}

describe("PdfOptions for a table", () => {
  it("offers the three orientations and reports a choice", () => {
    const setOptions = renderOptions({ tables: true });
    const select = screen.getByRole("combobox", { name: "Orientation" });
    expect([...select.querySelectorAll("option")].map((o) => o.value)).toEqual(["auto", "portrait", "landscape"]);
    fireEvent.change(select, { target: { value: "landscape" } });
    expect(setOptions).toHaveBeenCalledWith({ ...PDF_DEFAULTS, orientation: "landscape" });
  });

  it("toggles header repetition with a labelled checkbox", () => {
    const setOptions = renderOptions({ tables: true });
    const box = screen.getByRole("checkbox", { name: "Repeat the header row on every page" });
    expect((box as HTMLInputElement).checked).toBe(true);
    fireEvent.click(box);
    expect(setOptions).toHaveBeenCalledWith({ ...PDF_DEFAULTS, repeatHeader: false });
  });

  it("offers only the sizes a table can print on, and A4 is its default", () => {
    const setOptions = renderOptions({ tables: true });
    const select = screen.getByRole<HTMLSelectElement>("combobox", { name: "Page size" });
    expect([...select.options].map((option) => option.textContent)).toEqual(["A4", "US Letter"]);
    expect(select.value).toBe("a4");
    fireEvent.change(select, { target: { value: "letter" } });
    expect(setOptions).toHaveBeenLastCalledWith({ ...PDF_DEFAULTS, pageSize: "letter" });
    cleanup();
    const back = renderOptions({ tables: true, options: { ...PDF_DEFAULTS, pageSize: "letter" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Page size" }), { target: { value: "a4" } });
    expect(back).toHaveBeenLastCalledWith(PDF_DEFAULTS);
  });

  it("offers a picture's own size too when pictures are printed beside the tables", () => {
    const setOptions = renderOptions({ tables: true, pictures: true });
    const select = screen.getByRole<HTMLSelectElement>("combobox", { name: "Page size" });
    expect([...select.options].map((option) => option.value)).toEqual(["original", "a4", "letter"]);
    expect(select.value).toBe("original");
    fireEvent.change(select, { target: { value: "a4" } });
    expect(setOptions).toHaveBeenLastCalledWith({ ...PDF_DEFAULTS, pageSize: "a4" });
  });

  it("offers the sheet layout only when every sheet is converted", () => {
    renderOptions({ tables: true });
    expect(screen.queryByRole("combobox", { name: "Sheets" })).toBeNull();
    cleanup();
    const setOptions = renderOptions({ tables: true, sheets: true });
    const select = screen.getByRole("combobox", { name: "Sheets" });
    expect([...select.querySelectorAll("option")].map((o) => o.value)).toEqual(["combined", "separate"]);
    fireEvent.change(select, { target: { value: "separate" } });
    expect(setOptions).toHaveBeenCalledWith({ ...PDF_DEFAULTS, sheets: "separate" });
  });

  it("keeps the table controls off the image options", () => {
    renderOptions();
    expect(screen.queryByRole("combobox", { name: "Orientation" })).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
  });
});

describe("the page estimate", () => {
  it("announces the counted pages and the ceiling in a status region", () => {
    renderOptions({ tables: true, estimate: { status: "ready", pages: 12, maxPages: 5000 } });
    expect(screen.getByRole("status").textContent).toBe("About 12 pages (a PDF holds up to 5,000 pages)");
  });

  it("uses the singular for one page", () => {
    renderOptions({ tables: true, estimate: { status: "ready", pages: 1, maxPages: 5000 } });
    expect(screen.getByRole("status").textContent).toContain("About 1 page ");
  });

  it("says it is counting while the estimate is pending", () => {
    renderOptions({ tables: true, estimate: { status: "pending" } });
    expect(screen.getByRole("status").textContent).toBe("Counting pages…");
  });

  it("shows the refusal when the table would not fit the ceiling", () => {
    renderOptions({
      tables: true,
      estimate: {
        status: "refused",
        error: { kind: "internal", message: "it would hold more than 5,000 pages", fields: {} },
      },
    });
    expect(screen.getByRole("status").textContent).toContain("5,000 pages");
  });

  it("shows nothing without an estimate", () => {
    renderOptions({ tables: true, estimate: null });
    expect(screen.queryByRole("status")).toBeNull();
  });
});
