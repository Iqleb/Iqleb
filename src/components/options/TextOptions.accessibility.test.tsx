import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { makeTranslator } from "../../i18n";
import type { TextReading } from "../../ipc.generated";
import { NO_DIALECT, type Dialect } from "../../state";
import { TextOptions } from "./TextOptions";

afterEach(cleanup);

const t = makeTranslator("en");
const READING: TextReading = { delimiter: ";", delimiterSource: "detected", encoding: "UTF-8", encodingSource: "default" };

function descriptions(element: HTMLElement): string[] {
  return (element.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? "");
}

function show(apply: (next: Dialect) => void = () => {}, extra: { invalidField?: "delimiter"; errorId?: string } = {}) {
  render(
    <>
      <TextOptions dialect={NO_DIALECT} apply={apply} reading={READING} {...extra} />
      <p id="error-text">bad delimiter</p>
    </>,
  );
}

describe("TextOptions keyboard and screen-reader access", () => {
  it("reads the encoding in use to a screen reader with the encoding control", () => {
    show();

    expect(descriptions(screen.getByLabelText(t("inputEncoding")))).toEqual(["In use: UTF-8 (the default)"]);
  });

  it("reads the hint and then the delimiter in use with the delimiter field", () => {
    show();

    expect(descriptions(screen.getByLabelText(t("delimiter")))).toEqual([
      t("delimiterHint"),
      "In use: semicolons (detected)",
    ]);
  });

  it("keeps the error last when the delimiter is refused", () => {
    show(() => {}, { invalidField: "delimiter", errorId: "error-text" });

    expect(descriptions(screen.getByLabelText(t("delimiter")))).toEqual([
      t("delimiterHint"),
      "In use: semicolons (detected)",
      "bad delimiter",
    ]);
  });

  it("re-reads with another encoding chosen from the keyboard", () => {
    const apply = vi.fn();
    show(apply);
    const select = screen.getByLabelText(t("inputEncoding"));

    select.focus();
    fireEvent.change(select, { target: { value: "windows-1252" } });

    expect(document.activeElement).toBe(select);
    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, encoding: "windows-1252" });
  });

  it("leaves every control reachable with Tab", () => {
    show();

    for (const label of ["inputEncoding", "delimiter", "quote", "escape", "comment", "noHeader", "settingColumnTypes"] as const) {
      const control = screen.getByLabelText(t(label)) as HTMLInputElement;
      expect(control.tabIndex, label).toBe(0);
      expect(control.disabled, label).toBe(false);
    }
  });
});
