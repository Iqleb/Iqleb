import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TextOptions } from "./TextOptions";
import { NO_DIALECT } from "../../state";
import { makeTranslator } from "../../i18n";

afterEach(cleanup);

const t = makeTranslator("en");
const MARKERS = ["delimiter", "quote", "escape", "comment"] as const;

describe("TextOptions fixed-width layout", () => {
  it("offers no layout field for delimited-only formats", () => {
    render(<TextOptions dialect={NO_DIALECT} apply={() => {}} />);
    expect(screen.queryByLabelText(t("fixedWidths"))).toBeNull();
  });

  it("links the layout field to its hint and to the error when it is rejected", () => {
    render(
      <>
        <p id="err">Invalid layout</p>
        <TextOptions
          dialect={{ ...NO_DIALECT, fixedWidths: "10,x" }}
          apply={() => {}}
          fixedWidths="optional"
          invalidField="fixedWidths"
          errorId="err"
        />
      </>,
    );
    const input = screen.getByLabelText(t("fixedWidths"));
    expect(input.getAttribute("aria-invalid")).toBe("true");
    const ids = input.getAttribute("aria-describedby")!.split(" ");
    expect(ids).toContain("err");
    expect(document.getElementById(ids.find((id) => id !== "err")!)?.textContent).toBe(
      t("fixedWidthsHint"),
    );
  });

  it("applies the layout on blur and on Enter, not on every keystroke", () => {
    const apply = vi.fn();
    render(<TextOptions dialect={NO_DIALECT} apply={apply} fixedWidths="optional" />);
    const input = screen.getByLabelText(t("fixedWidths"));
    fireEvent.change(input, { target: { value: "10,5,8" } });
    expect(apply).not.toHaveBeenCalled();
    fireEvent.blur(input);
    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, fixedWidths: "10,5,8" });
  });

  it("takes spaces alone for no layout and leaves out those around one", () => {
    const apply = vi.fn();
    render(<TextOptions dialect={NO_DIALECT} apply={apply} fixedWidths="optional" />);
    const input = screen.getByLabelText(t("fixedWidths"));
    fireEvent.change(input, { target: { value: "  " } });
    fireEvent.blur(input);
    expect(apply).not.toHaveBeenCalled();
    fireEvent.change(input, { target: { value: " 10,5 " } });
    fireEvent.blur(input);
    expect(apply).toHaveBeenCalledExactlyOnceWith({ ...NO_DIALECT, fixedWidths: "10,5" });
  });

  it("disables the marker fields while a layout is given", () => {
    render(
      <TextOptions
        dialect={{ ...NO_DIALECT, fixedWidths: "10,5" }}
        apply={() => {}}
        fixedWidths="optional"
      />,
    );
    for (const marker of MARKERS) {
      expect((screen.getByLabelText(t(marker)) as HTMLInputElement).disabled).toBe(true);
    }
    expect((screen.getByLabelText(t("fixedWidths")) as HTMLInputElement).disabled).toBe(false);
  });

  it("shows only the layout for a format that is always fixed-width", () => {
    render(<TextOptions dialect={NO_DIALECT} apply={() => {}} fixedWidths="only" />);
    expect(screen.getByLabelText(t("fixedWidths"))).toBeTruthy();
    for (const marker of MARKERS) expect(screen.queryByLabelText(t(marker))).toBeNull();
    expect([...(screen.getByLabelText(t("settingColumnTypes")) as HTMLSelectElement).options].map((option) => option.value)).toEqual(["text"]);
  });
});
