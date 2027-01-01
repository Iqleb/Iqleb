import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { PdfOptions } from "../../../components/options/PdfOptions";

afterEach(cleanup);

function renderOptions(pageSize: "original" | "a4" | "letter" = "original") {
  const setOptions = vi.fn();
  render(
    <PdfOptions
      options={{ pageSize, marginMm: 5, orientation: "auto", repeatHeader: true, sheets: "combined" }}
      setOptions={setOptions}
    />,
  );
  return setOptions;
}

describe("PdfOptions", () => {
  it("offers the three page sizes and reports a choice", () => {
    const setOptions = renderOptions();
    const select = screen.getByRole("combobox", { name: "Page size" });
    expect([...select.querySelectorAll("option")].map((o) => o.value)).toEqual(["original", "a4", "letter"]);
    fireEvent.change(select, { target: { value: "letter" } });
    expect(setOptions).toHaveBeenCalledWith({ pageSize: "letter", marginMm: 5, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const });
  });

  it("clamps the margin into the allowed range", () => {
    const setOptions = renderOptions("a4");
    fireEvent.change(screen.getByRole("spinbutton", { name: "Margin (0–50 mm)" }), {
      target: { value: "80" },
    });
    expect(setOptions).toHaveBeenCalledWith({ pageSize: "a4", marginMm: 50, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const });
  });
});
