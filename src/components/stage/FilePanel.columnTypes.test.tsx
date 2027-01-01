import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { makeTranslator, type Lang } from "../../i18n";
import type { ColumnTypeArg, DesktopInspection, NoteDetail } from "../../ipc.generated";
import { NO_DIALECT } from "../../state";
import { PHASES, outcome } from "../../testing/stagePanels";
import { openAllSettings } from "../../testing/settingsTab";
import { columns, readyPhase, tableStage, typedTable } from "../../testing/tableViews";
import { columnTypeLabel } from "../table/types";
import type { GuessedType } from "../table/readAs";

const GUESSED: GuessedType[] = [
  { name: "price", type: "float" },
  { name: "day", type: "date" },
  { name: "note", type: "string" },
];

type Shown = {
  info?: DesktopInspection;
  hand?: ColumnTypeArg[];
  allText?: boolean;
  guessed?: GuessedType[] | null;
  lang?: Lang;
};

const onColumn = vi.fn();
const onAll = vi.fn();
const onGuess = vi.fn();

function show({ info = typedTable(), hand = [], allText = false, guessed = GUESSED, lang = "en" }: Shown = {}) {
  return render(
    tableStage(
      readyPhase(info),
      { dialect: { ...NO_DIALECT, allStrings: allText }, columnTypesTouched: true, types: { hand, guessed, onColumn, onAll, onGuess } },
      lang,
    ),
  );
}

afterEach(() => {
  cleanup();
  onColumn.mockReset();
  onAll.mockReset();
  onGuess.mockReset();
  document.documentElement.removeAttribute("dir");
});

const typeButtons = () => [...document.querySelectorAll<HTMLElement>(".data__typebtn")];
const corner = () => document.querySelector<HTMLElement>(".data__corner");
const menu = () => screen.queryByRole("menu");
const radios = () => within(menu()!).getAllByRole("menuitemradio");
const said = () => document.querySelector("p.visually-hidden[aria-atomic]:not([data-opened-file], [data-drag-heading])")!.textContent;
const headers = () => [...document.querySelectorAll<HTMLElement>(".data thead th[data-type]")];

describe("the type button of a column header", () => {
  it("names the column, its type and where the type came from, and has a menu", () => {
    show({ hand: [{ name: "day", readAs: "date32" }] });
    expect(typeButtons().map((button) => button.getAttribute("aria-label"))).toEqual([
      "price: Decimal number, detected. Change the type",
      "day: Date, set by you. Change the type",
      "note: Text, detected. Change the type",
    ]);
    for (const button of typeButtons()) {
      expect(button.getAttribute("aria-haspopup")).toBe("menu");
      expect(button.getAttribute("aria-expanded")).toBe("false");
    }
  });

  it("says nothing of detection while every column is read as text", () => {
    show({ info: typedTable("csv", { columns: columns(["price", "string"], ["day", "string"]) }), allText: true });
    expect(typeButtons()[0].getAttribute("aria-label")).toBe("price: Text. Change the type");
  });

  it("opens the column's menu, chooses a type and returns focus to the button", () => {
    show();
    const [price] = typeButtons();
    fireEvent.click(price);
    expect(price.getAttribute("aria-expanded")).toBe("true");
    expect(menu()!.getAttribute("aria-label")).toBe("Type of price");
    expect(radios().map((item) => item.getAttribute("aria-checked"))).toEqual(["false", "false", "true", "false", "false", "false"]);
    expect(within(radios()[2]).getByText("Detected")).toBeTruthy();
    fireEvent.click(radios()[0]);
    expect(onColumn).toHaveBeenCalledTimes(1);
    expect(onColumn).toHaveBeenCalledWith("price", "text");
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(typeButtons()[0]);
  });

  it.each(["text", "int64", "float64", "boolean", "date32", "timestamp"])("offers %s from the keyboard", (readAs) => {
    show();
    const [, day] = typeButtons();
    day.focus();
    fireEvent.click(day);
    const at = ["text", "int64", "float64", "boolean", "date32", "timestamp"].indexOf(readAs);
    fireEvent.keyDown(menu()!, { key: "Home" });
    for (let step = 0; step < at; step += 1) fireEvent.keyDown(menu()!, { key: "ArrowDown" });
    expect(document.activeElement).toBe(radios()[at]);
    fireEvent.click(document.activeElement!);
    expect(onColumn).toHaveBeenCalledWith("day", readAs);
    expect(document.activeElement).toBe(typeButtons()[1]);
  });

  it("closes on Escape with focus back on the button and chooses nothing", () => {
    show();
    fireEvent.click(typeButtons()[2]);
    fireEvent.keyDown(menu()!, { key: "Escape" });
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(typeButtons()[2]);
    expect(onColumn).not.toHaveBeenCalled();
  });

  it("closes when the table scrolls and gives focus back to the button", () => {
    show();
    fireEvent.click(typeButtons()[0]);
    fireEvent.scroll(document.querySelector(".data__scroll")!);
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(typeButtons()[0]);
  });

  it("asks for the guessed types when a menu opens while every column is read as text", () => {
    show({ allText: true, guessed: null });
    fireEvent.click(typeButtons()[0]);
    expect(onGuess).toHaveBeenCalledTimes(1);
    cleanup();
    show();
    fireEvent.click(typeButtons()[0]);
    expect(onGuess).toHaveBeenCalledTimes(1);
  });

  it("moves between the type buttons with the arrow keys and keeps the names to themselves", () => {
    show();
    const [first, second] = typeButtons();
    first.focus();
    fireEvent.keyDown(first, { key: "ArrowRight" });
    expect(document.activeElement).toBe(second);
    fireEvent.keyDown(second, { key: "End" });
    expect(document.activeElement).toBe(typeButtons()[2]);
    const names = [...document.querySelectorAll<HTMLElement>(".data__col")];
    names[2].focus();
    fireEvent.keyDown(names[2], { key: "Home" });
    expect(document.activeElement).toBe(names[0]);
  });

  it("keeps the type card on the name", () => {
    show();
    const name = headers()[0].querySelector<HTMLElement>(".data__col")!;
    expect(document.getElementById(name.getAttribute("aria-describedby")!)!.getAttribute("role")).toBe("tooltip");
    expect(typeButtons()[0].hasAttribute("aria-describedby")).toBe(false);
  });

  it("says in the card how a column set by hand is written while every other column is read as text", () => {
    const types = { hand: [{ name: "price", readAs: "float64" as const }], guessed: GUESSED, onColumn, onAll, onGuess };
    render(tableStage(readyPhase(typedTable()), { target: "tsv", dialect: { ...NO_DIALECT, allStrings: true }, columnTypesTouched: true, types }));
    const card = (at: number) => document.getElementById(headers()[at].querySelector(".data__col")!.getAttribute("aria-describedby")!)!.textContent;
    expect(card(0)).toContain("Written to TSV as a number");
    expect(card(0)).not.toContain("Written to TSV as text");
    expect(card(2)).toContain("Written to TSV as text");
  });

  it("reads in Arabic", () => {
    show({ lang: "ar" });
    const t = makeTranslator("ar");
    expect(typeButtons()[0].getAttribute("aria-label")).toBe(t("typeButtonDetected", { column: "price", type: columnTypeLabel("float", t) }));
    expect(corner()!.getAttribute("aria-label")).toBe(t("typesCorner"));
  });
});

describe("the all-columns menu", () => {
  it("opens from the corner button and reads every column as text, announced once", () => {
    show();
    expect(corner()!.getAttribute("aria-label")).toBe("Column types for every column");
    fireEvent.click(corner()!);
    expect(menu()!.getAttribute("aria-label")).toBe("All columns");
    expect(within(menu()!).queryByRole("menuitem")).toBeNull();
    fireEvent.click(radios()[0]);
    expect(onAll).toHaveBeenCalledTimes(1);
    expect(onAll).toHaveBeenCalledWith(true);
    expect(said()).toBe("Every column is read as text");
    expect(document.activeElement).toBe(corner());
  });

  it("detects the types again, announced once", () => {
    show({ allText: true });
    fireEvent.click(corner()!);
    fireEvent.click(radios()[1]);
    expect(onAll).toHaveBeenCalledWith(false);
    expect(said()).toBe("Column types detected");
  });

  it("ticks neither choice while a column is set by hand", () => {
    show({ allText: true, hand: [{ name: "price", readAs: "float64" }] });
    fireEvent.click(corner()!);
    expect(radios().map((item) => item.getAttribute("aria-checked"))).toEqual(["false", "false"]);
  });

  it("opens on a right-click of a header with a way to that column's own menu", () => {
    show();
    fireEvent.contextMenu(headers()[1], { clientX: 40, clientY: 12 });
    expect(menu()!.getAttribute("aria-label")).toBe("All columns");
    const change = within(menu()!).getByRole("menuitem");
    expect(change.textContent).toBe("Change type…Date");
    fireEvent.click(change);
    expect(menu()!.getAttribute("aria-label")).toBe("Type of day");
    fireEvent.keyDown(menu()!, { key: "Escape" });
    expect(document.activeElement).toBe(typeButtons()[1]);
  });
});

describe("where column types can be chosen", () => {
  it.each(["csv", "tsv", "psv", "txt", "fwf"])("offers the buttons for %s", (format) => {
    show({ info: typedTable(format) });
    expect(typeButtons()).toHaveLength(3);
    expect(corner()).not.toBeNull();
  });

  it.each(["parquet", "arrow", "avro", "orc", "xlsx", "ods", "json", "jsonl", "sqlite"])("keeps the read-only card for %s", (format) => {
    show({ info: typedTable(format) });
    expect(typeButtons()).toHaveLength(0);
    expect(corner()).toBeNull();
    fireEvent.contextMenu(headers()[0]);
    expect(menu()).toBeNull();
    expect(headers()[0].querySelector(".data__col .data__type")).not.toBeNull();
  });

  it("offers nothing while converting, when done, or over the read-back preview", () => {
    const types = { hand: [], guessed: GUESSED, onColumn, onAll, onGuess };
    const table = typedTable();
    render(tableStage({ ...PHASES.converting, info: table }, { types }));
    expect(typeButtons()).toHaveLength(0);
    expect(corner()).toBeNull();
    cleanup();
    render(tableStage({ ...PHASES.done, info: table, outcome }, { types }));
    expect(typeButtons()).toHaveLength(0);
    cleanup();
    render(tableStage({ ...PHASES.done, info: table, outcome, readBack: typedTable("parquet") }, { types }));
    expect(typeButtons()).toHaveLength(0);
    expect(corner()).toBeNull();
  });
});

describe("a declared type the engine could not keep", () => {
  const fell = [{ kind: "declaredTypeFallback", key: "Int64", columns: ["note"], count: 4 }] as unknown as NoteDetail[];
  const LINE = "Set to Whole number by you. A value at line 4 doesn’t fit, so every value of this column is kept as written.";

  it("shows Text with the change mark and the engine's line in the card", () => {
    show({ info: typedTable("csv", { noteDetails: fell }), hand: [{ name: "note", readAs: "int64" }] });
    const header = headers()[2];
    expect(header.getAttribute("data-type")).toBe("string");
    expect(typeButtons()[2].getAttribute("aria-label")).toBe("note: Text, set by you. Change the type");
    expect(header.querySelector('.data__mark[data-mark="changed"]')).not.toBeNull();
    const card = document.getElementById(header.querySelector(".data__col")!.getAttribute("aria-describedby")!)!;
    expect(card.querySelector('[data-line="changed"]')!.textContent).toBe(LINE);
    fireEvent.click(typeButtons()[2]);
    expect(radios().map((item) => item.getAttribute("aria-checked"))).toEqual(["false", "true", "false", "false", "false", "false"]);
  });

  it("lists the notice in the Changes tab and counts it in the notice token", () => {
    show({ info: typedTable("csv", { noteDetails: fell }), hand: [{ name: "note", readAs: "int64" }] });
    expect(document.body.textContent).toContain("note is kept as text");
    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    fireEvent.click(screen.getByRole("tab", { name: /Changes/ }));
    const panel = screen.getByRole("complementary", { name: "Inspector" });
    expect(panel.textContent).toContain("note is kept as text");
    expect(panel.textContent).toContain(LINE);
  });
});

describe("the caption box and the Settings tab", () => {
  const box = () => screen.getByRole("checkbox", { name: "Read every column as text" }) as HTMLInputElement;
  const select = () => document.querySelector<HTMLSelectElement>('.inspect__settings [data-setting="columnTypes"] select')!;

  it("shows the mixed state while a column is set by hand and clears the choices when ticked", () => {
    show({ hand: [{ name: "day", readAs: "text" }] });
    expect(box().getAttribute("aria-checked")).toBe("mixed");
    expect(box().indeterminate).toBe(true);
    fireEvent.click(box());
    expect(onAll).toHaveBeenCalledWith(true);
    expect(said()).toBe("Every column is read as text");
  });

  it("is a plain box when no column is set by hand", () => {
    show({ allText: true });
    expect(box().checked).toBe(true);
    expect(box().hasAttribute("aria-checked")).toBe(false);
    fireEvent.click(box());
    expect(onAll).toHaveBeenCalledWith(false);
  });

  it("offers Set per column in the select only while a column is set by hand", () => {
    show();
    openAllSettings();
    expect([...select().options].map((option) => option.textContent)).toEqual(["Every column as text", "Detected"]);
    expect(select().value).toBe("detected");
    fireEvent.change(select(), { target: { value: "text" } });
    expect(onAll).toHaveBeenCalledWith(true);
    cleanup();
    onAll.mockReset();
    show({ hand: [{ name: "day", readAs: "text" }] });
    openAllSettings();
    expect([...select().options].map((option) => option.textContent)).toEqual(["Every column as text", "Detected", "Set per column"]);
    expect(select().value).toBe("perColumn");
    fireEvent.change(select(), { target: { value: "detected" } });
    expect(onAll).toHaveBeenCalledWith(false);
    expect(said()).toBe("Column types detected");
  });

  it("names the row Column types with both flags in its why", () => {
    show();
    openAllSettings();
    const row = document.querySelector<HTMLElement>('.inspect__settings [data-setting="columnTypes"]')!;
    expect(row.textContent).toContain("Column types");
    act(() => select().focus());
    const panel = screen.getByRole("complementary", { name: "Inspector" });
    expect(panel.textContent).toContain("To set one column, click its type icon in the table’s header.");
    expect(panel.textContent).toContain("--all-strings");
    expect(panel.textContent).toContain("--column-type");
  });
});

describe("a table cut by a column layout, which holds text only", () => {
  const phases = {
    ready: readyPhase,
    converting: (info: DesktopInspection) => ({ ...PHASES.converting, info }),
    done: (info: DesktopInspection) => ({ ...PHASES.done, info }),
  };
  const cut = (format: string, hand: ColumnTypeArg[] = [], fixedWidths = "3", target = "xlsx", phase: keyof typeof phases = "ready") => {
    const info = typedTable(format, { columns: columns(["age", hand.length > 0 ? "integer" : "string"], ["name", "string"]), sample: [["101", "Ada"]] });
    const types = { hand, guessed: [{ name: "age", type: "string" as const }], onColumn, onAll, onGuess };
    render(tableStage(phases[phase](info), { target, dialect: { ...NO_DIALECT, fixedWidths }, types }));
  };
  const line = () => document.querySelector("[data-target-line]")!;
  const card = (opener: Element) => document.getElementById(opener.getAttribute("aria-describedby")!)!;
  const origins = () => headers().map((header) => header.querySelector("[data-origin]")!.textContent);
  const choices = () => [...document.querySelectorAll<HTMLOptionElement>('.inspect__settings [data-setting="columnTypes"] option')].map((option) => option.textContent);

  it.each(["fwf", "txt"])("says that a %s table gives text cells and offers no detection", (format) => {
    cut(format);
    expect(line().textContent).toBe("Excel gets text cells");
    expect(document.getElementById(line().getAttribute("aria-describedby")!)!.querySelector("[data-source]")).toBeNull();
    expect(screen.queryByRole("checkbox", { name: "Read every column as text" })).toBeNull();
    expect(typeButtons()[0].getAttribute("aria-label")).toBe("age: Text. Change the type");
    fireEvent.click(corner()!);
    expect(radios().map((item) => [item.textContent, item.getAttribute("aria-checked")])).toEqual([["Every column as textAs written", "true"]]);
    fireEvent.keyDown(menu()!, { key: "Escape" });
    openAllSettings();
    expect(choices()).toEqual(["Every column as text"]);
  });

  it("speaks of numbers once a column is set by hand, and of no detection", () => {
    cut("fwf", [{ name: "age", readAs: "int64" }]);
    expect(line().textContent).toBe("Excel gets number and date cells");
    fireEvent.click(document.querySelector("button.planline")!);
    expect(document.querySelector('.adjust [data-setting="columnTypes"]')!.textContent).toContain("the default is Every column as text");
    openAllSettings();
    expect(choices()).toEqual(["Every column as text", "Set per column"]);
  });

  it.each([
    ["json", "Types set per column"],
    ["parquet", "Parquet gets numbers and dates"],
    ["xlsx", "Excel gets number and date cells"],
    ["csv", "CSV gets values as their types spell them"],
  ])("speaks of no guess for %s once a column is set by hand", (target, sentence) => {
    cut("fwf", [{ name: "age", readAs: "int64" }], "3", target);
    expect(line().textContent).toBe(sentence);
    expect(card(line()).textContent).toBe(
      "Types set per columnClick a type icon in the table’s header to change one column, or right-click the header for all.",
    );
    cleanup();
    cut("fwf", [{ name: "age", readAs: "int64" }], "3", target, "converting");
    expect(card(line()).textContent).toBe("Types set per column");
  });

  it.each(["fwf", "txt"])("says where the types of a %s table come from, also while it converts and when only the original can be shown after", (format) => {
    for (const phase of ["ready", "converting", "done"] as const) {
      cut(format, [{ name: "age", readAs: "int64" }], "3", "xlsx", phase);
      expect(origins(), phase).toEqual(["Set by you", "Kept exactly as written"]);
      cleanup();
    }
  });

  it("says nothing of it over a result that was read back", () => {
    const types = { hand: [{ name: "age", readAs: "int64" as const }], guessed: null, onColumn, onAll, onGuess };
    const readBack = typedTable("parquet", { columns: columns(["age", "integer"]), sample: [["101"]] });
    render(tableStage({ ...PHASES.done, readBack }, { dialect: { ...NO_DIALECT, fixedWidths: "3" }, types }));
    expect(origins()).toEqual(["From the file’s schema"]);
  });

  it("speaks the same way of a CSV that is read as text without a layout", () => {
    const types = { hand: [{ name: "day", readAs: "date32" as const }], guessed: GUESSED, onColumn, onAll, onGuess };
    render(tableStage(readyPhase(typedTable()), { target: "json", dialect: { ...NO_DIALECT, allStrings: true }, columnTypesTouched: true, types }));
    expect(line().textContent).toBe("Types set per column");
    expect(card(line()).textContent).toBe(
      "Types set per columnClick a type icon in the table’s header to change one column, or right-click the header for all.Set for this file",
    );
  });

  it("leaves the word to the guess where the other columns are guessed", () => {
    const types = { hand: [{ name: "day", readAs: "text" as const }], guessed: GUESSED, onColumn, onAll, onGuess };
    render(tableStage(readyPhase(typedTable()), { target: "json", types }));
    expect(line().textContent).toBe("JSON gets each column’s guessed type");
  });

  it("explains the choice without the detection it does not have", () => {
    cut("fwf");
    openAllSettings();
    const select = document.querySelector('.inspect__settings [data-setting="columnTypes"] select')!;
    const explained = select.getAttribute("aria-describedby")!.split(" ").map((id) => document.getElementById(id)?.textContent).join(" ");
    expect(explained).toContain("Click a type icon in the table’s header to change one column");
    expect(explained).not.toContain("Detected");
  });

  it("is not one while the layout holds only a space", () => {
    cut("txt", [], " ");
    expect(screen.getByRole("checkbox", { name: "Read every column as text" })).toBeTruthy();
    openAllSettings();
    expect(choices()).toEqual(["Every column as text", "Detected"]);
  });
});

describe("the Columns outline footer", () => {
  const foot = () => document.querySelector(".outline__foot")!.textContent;

  it("says the types are set per column and how to change them", () => {
    show({ hand: [{ name: "day", readAs: "text" }] });
    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    expect(foot()).toBe(
      "Types set per column. Click a type icon in the table’s header to change one column, or right-click the header for all.",
    );
  });

  it("keeps the detected line and adds the hint for a table whose types can change", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    expect(foot()).toBe(
      "Types detected from the first 10,000 rows. Click a type icon in the table’s header to change one column, or right-click the header for all.",
    );
  });

  it("adds no hint for a file that sets its own types", () => {
    show({ info: typedTable("parquet") });
    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    expect(foot()).toBe("Types set by the file.");
  });
});

describe("the palette", () => {
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
  const search = (text: string) => {
    fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
    fireEvent.change(screen.getByRole("combobox"), { target: { value: text } });
    return screen.queryAllByRole("option").map((option) => option.querySelector("bdi")!.textContent);
  };

  it("lists and runs the column type commands for a table whose types can change", () => {
    show();
    expect(search("column types")).toEqual(expect.arrayContaining(["Every column as text", "Detect column types"]));
    fireEvent.click(screen.getByRole("option", { name: /Every column as text/ }));
    expect(onAll).toHaveBeenCalledWith(true);
    expect(said()).toBe("Every column is read as text");
  });

  it("lists neither for a file that sets its own types", () => {
    show({ info: typedTable("parquet") });
    expect(search("Detect column types")).toEqual([]);
  });

  it("lists neither for a table cut by a column layout", () => {
    const types = { hand: [], guessed: GUESSED, onColumn, onAll, onGuess };
    render(tableStage(readyPhase(typedTable("fwf")), { dialect: { ...NO_DIALECT, fixedWidths: "3,4" }, types }));
    expect(search("Detect column types")).toEqual([]);
  });
});
