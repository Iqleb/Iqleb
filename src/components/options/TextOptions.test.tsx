import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TextOptions } from "./TextOptions";
import { INPUT_ENCODINGS, NO_DIALECT, type Dialect } from "../../state";
import { makeTranslator } from "../../i18n";
import { CODES } from "../../testing/locales";

afterEach(cleanup);

const t = makeTranslator("en");

function renderOptions(dialect: Dialect = NO_DIALECT) {
  const apply = vi.fn();
  const utils = render(
    <TextOptions dialect={dialect} apply={apply} />,
  );
  return { apply, ...utils };
}

describe("TextOptions delimiter field", () => {
  it("starts at the dialect's delimiter and does not commit while typing", () => {
    const { apply } = renderOptions({ ...NO_DIALECT, delimiter: ";" });
    const input = screen.getByLabelText(t("delimiter")) as HTMLInputElement;
    expect(input.value).toBe(";");

    fireEvent.change(input, { target: { value: "|" } });
    expect(input.value).toBe("|");
    expect(apply).not.toHaveBeenCalled();
  });

  it("commits the new delimiter on blur", () => {
    const { apply } = renderOptions(NO_DIALECT);
    const input = screen.getByLabelText(t("delimiter"));

    fireEvent.change(input, { target: { value: ";" } });
    fireEvent.blur(input);

    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, delimiter: ";" });
  });

  it("does not call apply on blur when the delimiter didn't change", () => {
    const { apply } = renderOptions({ ...NO_DIALECT, delimiter: ";" });
    const input = screen.getByLabelText(t("delimiter"));

    fireEvent.blur(input);

    expect(apply).not.toHaveBeenCalled();
  });

  it("commits on Enter, once, and stays in the field", () => {
    const { apply } = renderOptions(NO_DIALECT);
    const input = screen.getByLabelText(t("delimiter")) as HTMLInputElement;

    fireEvent.change(input, { target: { value: "\t" } });
    input.focus();
    fireEvent.keyDown(input, { key: "Enter" });

    expect(apply).toHaveBeenCalledExactlyOnceWith({ ...NO_DIALECT, delimiter: "\t" });
    expect(document.activeElement).toBe(input);
  });

  it("resyncs the draft when the dialect prop changes externally (e.g. a new file)", () => {
    const { apply, rerender } = renderOptions({ ...NO_DIALECT, delimiter: ";" });
    const input = screen.getByLabelText(t("delimiter")) as HTMLInputElement;

    fireEvent.change(input, { target: { value: "|" } });
    expect(input.value).toBe("|");

    rerender(
      <TextOptions dialect={{ ...NO_DIALECT, delimiter: "," }} apply={apply} />,
    );

    expect(input.value).toBe(",");
  });
});

describe("TextOptions record markers", () => {
  it("commits quote, escape, and comment markers on blur", () => {
    const { apply } = renderOptions(NO_DIALECT);
    const quote = screen.getByLabelText(t("quote"));
    const escape = screen.getByLabelText(t("escape"));
    const comment = screen.getByLabelText(t("comment"));

    fireEvent.change(quote, { target: { value: "'" } });
    fireEvent.blur(quote);
    fireEvent.change(escape, { target: { value: "\\" } });
    fireEvent.blur(escape);
    fireEvent.change(comment, { target: { value: "#" } });
    fireEvent.blur(comment);

    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, quote: "'" });
    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, escape: "\\" });
    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, comment: "#" });
  });
});

describe("TextOptions checkboxes", () => {
  it("applies noHeader immediately on change, without waiting for blur", () => {
    const { apply } = renderOptions(NO_DIALECT);
    fireEvent.click(screen.getByRole("checkbox", { name: t("noHeader") }));
    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, noHeader: true });
  });

  it("applies a choice of column types immediately", () => {
    const { apply } = renderOptions(NO_DIALECT);
    fireEvent.change(screen.getByRole("combobox", { name: t("settingColumnTypes") }), { target: { value: "text" } });
    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, allStrings: true });
  });

  it("offers the supported input encodings and applies a choice immediately", () => {
    const { apply } = renderOptions(NO_DIALECT);
    const select = screen.getByRole("combobox", { name: t("inputEncoding") }) as HTMLSelectElement;
    expect(Array.from(select.options).map((option) => option.value)).toEqual(["", ...INPUT_ENCODINGS.map(({ value }) => value)]);
    expect(INPUT_ENCODINGS).toContainEqual({ value: "windows-1250", label: "Windows-1250" });
    expect(select.value).toBe("");

    fireEvent.change(select, { target: { value: "utf-16le" } });

    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, encoding: "utf-16le" });
  });

  it.each(CODES)("names the first encoding choice in a word or two and says what it tries in the explanation in %s", (lang) => {
    const words = makeTranslator(lang);
    expect(words("inputEncodingAuto").length).toBeLessThan(12);
    expect(words("whyEncoding")).toMatch(/UTF-8.*UTF-16.*Windows-1252.*1256/);
  });

  it("reflects the dialect's current checkbox state", () => {
    renderOptions({ ...NO_DIALECT, noHeader: true, allStrings: true });
    expect(screen.getByRole("checkbox", { name: t("noHeader") })).toHaveProperty("checked", true);
    expect(screen.getByRole("combobox", { name: t("settingColumnTypes") })).toHaveProperty("value", "text");
  });
});
