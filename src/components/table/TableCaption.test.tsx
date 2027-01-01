import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ColumnTypesDefault } from "../../columnTypes";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { Tooltip } from "../controls/Tooltip";
import { TableCaption, type ColumnTypesControl } from "./TableCaption";
import { CARD_HOVER_MS, useCards } from "./TypeCard";
import { CODES } from "../../testing/locales";

type Shown = {
  format?: string;
  target?: string;
  path?: string;
  allText?: boolean;
  touched?: boolean;
  setting?: ColumnTypesDefault;
  onChange?: ColumnTypesControl["onChange"] | null;
  bare?: boolean;
  lang?: Lang;
  changed?: number;
};

const announce = vi.fn();
const change = vi.fn();

function Caption({ format = "csv", target = "parquet", path = "/d/a.csv", allText = false, touched = false, setting = "byTarget", onChange = change, bare = false, lang = "en", changed }: Shown) {
  const cards = useCards();
  return (
    <I18nContext.Provider value={makeTranslator(lang)}>
      <AnnounceContext.Provider value={announce}>
        <TableCaption
          path={path}
          format={format}
          target={target}
          rows="First 100 rows"
          columnTypes={bare ? undefined : { allText, touched, setting, onChange: onChange ?? undefined }}
          changed={changed}
          cards={cards}
        />
      </AnnounceContext.Provider>
    </I18nContext.Provider>
  );
}

const show = (props: Shown = {}) => render(<Caption {...props} />);
const line = () => document.querySelector<HTMLElement>("[data-target-line]");
const card = () => document.getElementById(line()!.getAttribute("aria-describedby")!)!;
const cardLines = () => [...card().children].filter((child) => !child.matches(".icon--info")).map((child) => child.textContent);
const box = () => screen.queryByRole("checkbox", { name: "Read every column as text" }) as HTMLInputElement | null;

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  announce.mockReset();
  change.mockReset();
});

describe("table caption", () => {
  it("states the rows shown, then the box, then what the target gets", () => {
    show();
    const parts = [...document.querySelector(".data__caption")!.children];
    expect(parts.map((part) => part.className)).toEqual(["", "data__check", "data__line"]);
    expect(parts[1].firstElementChild!.className).toBe("data__alltext");
    expect(parts[0].textContent).toBe("First 100 rows");
    expect(parts[1].textContent).toBe("Read every column as text");
    expect(line()!.textContent).toBe("Parquet gets numbers and dates");
  });

  it("makes the target line a toggle button named by its sentence", () => {
    show();
    const target = screen.getByRole("button", { name: "Parquet gets numbers and dates" });
    expect(target).toBe(line());
    expect(target.getAttribute("aria-expanded")).toBe("false");
    fireEvent.keyDown(target, { key: "Enter" });
    expect(target.getAttribute("aria-expanded")).toBe("true");
    expect(card().hasAttribute("data-open")).toBe(true);
    fireEvent.keyDown(target, { key: " " });
    expect(target.getAttribute("aria-expanded")).toBe("false");
  });

  it("shows the box state and reports a change", () => {
    show({ allText: true });
    expect(box()!.checked).toBe(true);
    fireEvent.click(box()!);
    expect(change).toHaveBeenCalledWith(false);
  });

  it.each([
    ["parquet", false, "Parquet gets numbers and dates"],
    ["parquet", true, "Parquet readers see only text"],
    ["arrow", false, "Arrow gets numbers and dates"],
    ["xlsx", false, "Excel gets number and date cells"],
    ["xlsx", true, "Excel gets text cells"],
    ["ods", true, "ODS gets text cells"],
    ["csv", false, "CSV gets values as their types spell them"],
    ["csv", true, "CSV keeps every value as written"],
    ["tsv", true, "TSV keeps every value as written"],
    ["jsonl", false, "JSONL gets each column’s guessed type"],
    ["jsonl", true, "JSONL gets every value as text"],
  ] as [string, boolean, string][])("says what %s gets when read-as-text is %s", (target, allText, sentence) => {
    show({ target, allText });
    expect(line()!.textContent).toBe(sentence);
  });

  it("explains the sentence in a card, ending with where the choice came from", () => {
    show({ target: "xlsx" });
    expect(card().getAttribute("role")).toBe("tooltip");
    expect(card().firstElementChild!.matches(".icon--info[aria-hidden=true]")).toBe(true);
    expect(cardLines()).toEqual([
      "Excel gets typed cells",
      "Numbers, dates and true or false become cells you can sum and sort, guessed from the first 10,000 rows.",
      "Excel shows 15 significant digits, and a date before 1900 can’t be an Excel date.",
      "Read every column as text keeps each value exactly as written, in text cells.",
      "Guessed by default for Excel · Settings › File types",
    ]);
    expect(card().querySelector("strong")!.textContent).toBe("Excel gets typed cells");
    expect(card().querySelector("[data-source]")!.textContent).toBe("Guessed by default for Excel · Settings › File types");
    expect(card().querySelector("[data-source-where]")!.textContent).toBe("Settings › File types");
  });

  it("says what apps get from a columnar file read as text", () => {
    show({ target: "parquet" });
    expect(cardLines()[3]).toBe(
      "Read every column as text keeps every value exactly as written; apps that read the file then get text.",
    );
    cleanup();
    show({ target: "csv" });
    expect(cardLines()).toContain("Read every column as text keeps every value exactly as written.");
  });

  it("counts the columns that change, with an amber mark, after the target line", () => {
    show({ target: "csv", changed: 1 });
    const parts = [...document.querySelector(".data__caption")!.children];
    const count = parts[parts.length - 1];
    expect(parts[parts.length - 2].className).toBe("data__line");
    expect(count.hasAttribute("data-changed")).toBe(true);
    expect(count.textContent).toBe("1 column changes in CSV");
    expect(count.querySelector(".icon--warning")!.getAttribute("aria-hidden")).toBe("true");
    cleanup();
    show({ target: "csv", changed: 3 });
    expect(document.querySelector("[data-changed]")!.textContent).toBe("3 columns change in CSV");
  });

  it("shows no count when no column changes or no target is chosen", () => {
    show({ target: "csv" });
    expect(document.querySelector("[data-changed]")).toBeNull();
    cleanup();
    show({ target: "", changed: 2 });
    expect(document.querySelector("[data-changed]")).toBeNull();
  });

  it.each(CODES)("names the target in the count in %s", (lang) => {
    show({ lang, target: "csv", changed: 2 });
    const count = document.querySelector("[data-changed]")!.textContent!;
    expect(count).toContain("CSV");
    expect(count).not.toContain("{");
  });

  it("leaves the Excel limits out of an ODS card", () => {
    show({ target: "ods" });
    expect(cardLines().join(" ")).not.toContain("Excel");
  });

  it("opens the card on a press and on keyboard focus, and closes it on Escape", () => {
    show();
    expect(line()!.tabIndex).toBe(0);
    fireEvent.click(line()!);
    expect(card().hasAttribute("data-open")).toBe(true);
    fireEvent.keyDown(document, { key: "Escape" });
    expect(card().hasAttribute("data-open")).toBe(false);
    vi.spyOn(line()!, "matches").mockReturnValue(true);
    fireEvent.focus(line()!);
    expect(card().hasAttribute("data-open")).toBe(true);
    fireEvent.blur(line()!);
    expect(card().hasAttribute("data-open")).toBe(false);
  });

  it("opens no card under a tooltip that lies over the sentence, until the pointer leaves the tooltip", () => {
    vi.useFakeTimers();
    const wait = (ms: number) => act(() => void vi.advanceTimersByTime(ms));
    render(
      <>
        <Tooltip label="a long value">
          <button type="button">a long…</button>
        </Tooltip>
        <Caption />
      </>,
    );
    fireEvent.mouseEnter(screen.getByRole("button", { name: "a long…" }), { clientX: 40, clientY: 90 });
    wait(250);
    document.querySelector(".tooltip")!.getBoundingClientRect = () => new DOMRect(0, 100, 80, 24);
    fireEvent.mouseMove(line()!, { clientX: 40, clientY: 110 });
    fireEvent.mouseEnter(line()!, { clientX: 40, clientY: 110 });
    fireEvent.mouseMove(line()!, { clientX: 41, clientY: 110 });
    wait(CARD_HOVER_MS);
    expect(document.querySelector(".tooltip")).not.toBeNull();
    expect(card().hasAttribute("data-open")).toBe(false);
    fireEvent.mouseMove(line()!, { clientX: 90, clientY: 110 });
    wait(CARD_HOVER_MS);
    expect(document.querySelector(".tooltip")).toBeNull();
    expect(card().hasAttribute("data-open")).toBe(true);
  });

  it.each([
    [{ setting: "byTarget", target: "csv", allText: true }, "On by default for text targets · Settings › File types"],
    [{ setting: "byTarget", target: "parquet", allText: false }, "Guessed by default for Parquet · Settings › File types"],
    [{ setting: "guessed", target: "csv", allText: false }, "Guessed by default · Settings › File types"],
    [{ setting: "text", target: "parquet", allText: true }, "On by default · Settings › File types"],
    [{ setting: "byTarget", target: "parquet", allText: true, touched: true }, "Set for this file"],
    [{ setting: "text", target: "parquet", allText: false, touched: true }, "Set for this file"],
  ] as [Shown, string][])("says where the choice came from: %j", (props, source) => {
    show(props);
    expect(card().querySelector("[data-source]")!.textContent).toBe(source);
  });

  it("keeps the sentence but not the box when the choice can't be changed now", () => {
    show({ onChange: null, allText: true, target: "csv" });
    expect(box()).toBeNull();
    expect(line()!.textContent).toBe("CSV keeps every value as written");
  });

  it("says the file sets the types, with no box, for a format that stores them", () => {
    show({ format: "parquet", target: "csv", allText: true });
    expect(box()).toBeNull();
    expect(line()!.textContent).toBe("Types set by the file");
    expect(cardLines()).toEqual([
      "Parquet stores each column’s type",
      "Each one is read from the file, so nothing is guessed.",
      "Read every column as text appears only for CSV and other delimited text, where types are guessed.",
    ]);
  });

  it("shows only the rows for an input that neither guesses nor stores types, and without a target", () => {
    show({ format: "xlsx" });
    expect(document.querySelector(".data__caption")!.textContent).toBe("First 100 rows");
    cleanup();
    show({ target: "" });
    expect(line()).toBeNull();
    expect(box()).not.toBeNull();
    cleanup();
    show({ bare: true });
    expect(document.querySelector(".data__caption")!.textContent).toBe("First 100 rows");
  });

  it.each(CODES)("has every caption and card string in %s", (lang) => {
    const t = makeTranslator(lang);
    show({ lang, target: "csv", allText: true });
    expect(screen.getByRole("checkbox", { name: t("allStrings") })).toBeTruthy();
    expect(line()!.textContent).toBe(t("captionTextKept", { format: "CSV" }));
    expect(cardLines()).toEqual([
      t("cardTextKeptTitle", { format: "CSV" }),
      t("cardTextKept1"),
      t("cardTextKept2"),
      `${t("sourceTextTargets")} · ${t("sourceSettings")}`,
    ]);
  });
});

describe("table caption live region", () => {
  it("is silent when the table first shows and when the box is flipped by hand", () => {
    const { rerender } = show();
    expect(announce).not.toHaveBeenCalled();
    rerender(<Caption allText touched />);
    expect(announce).not.toHaveBeenCalled();
  });

  it("says so when a new target flips the untouched box", () => {
    const { rerender } = show({ target: "parquet" });
    rerender(<Caption target="csv" allText />);
    expect(announce).toHaveBeenCalledTimes(1);
    expect(announce).toHaveBeenLastCalledWith("Every column is now read as text. CSV keeps every value as written.");
    rerender(<Caption target="parquet" />);
    expect(announce).toHaveBeenLastCalledWith("Column types are guessed again. Parquet gets numbers and dates.");
  });

  it("is silent when the target changes and the box does not", () => {
    const { rerender } = show({ target: "parquet" });
    rerender(<Caption target="xlsx" />);
    expect(announce).not.toHaveBeenCalled();
  });

  it("is silent when another file arrives with the other state", () => {
    const { rerender } = show({ path: "/d/a.csv" });
    rerender(<Caption path="/d/b.csv" allText />);
    expect(announce).not.toHaveBeenCalled();
  });

  it("isolates the sentence in Arabic", () => {
    const t = makeTranslator("ar");
    const { rerender } = show({ lang: "ar", target: "parquet" });
    rerender(<Caption lang="ar" target="csv" allText />);
    expect(announce).toHaveBeenLastCalledWith(t("allTextNowOn", { sentence: t("captionTextKept", { format: "CSV" }) }));
    expect(announce.mock.calls[0][0]).toContain("⁨");
  });
});
