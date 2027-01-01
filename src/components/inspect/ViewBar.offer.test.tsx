import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { makeTranslator } from "../../i18n";
import { NO_DIALECT } from "../../state";
import { PHASES } from "../../testing/stagePanels";
import { TYPED, asWritten, columns, readyPhase, tableStage, typedTable, writtenReadings } from "../../testing/tableViews";

const t = makeTranslator("en");
let readings = writtenReadings();

beforeEach(() => {
  readings = writtenReadings();
  host.invoke = readings.invoke;
});

afterEach(async () => {
  await readings.release();
  cleanup();
});

const openInspect = () => fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
const bar = () => document.querySelector<HTMLElement>(".viewbar");
const radios = () => within(bar()!).queryAllByRole("radio").map((radio) => radio.textContent);
const status = () => bar()!.querySelector(".viewbar__status")!.textContent;

describe("the view bar's choice", () => {
  it("is not drawn until Inspect opens, and sits between the header and the preview", () => {
    render(tableStage(readyPhase(typedTable())));
    expect(bar()).toBeNull();
    openInspect();
    const stage = document.querySelector(".filestage")!;
    const order = [...stage.children].map((child) => child.className.split(" ")[0]);
    expect(order.indexOf("viewbar")).toBeGreaterThan(order.indexOf("filehead"));
    expect(order.indexOf("viewbar")).toBeLessThan(order.indexOf("data"));
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    expect(bar()).toBeNull();
  });

  it.each(["csv", "tsv", "psv", "txt", "fwf"])("offers As stored and As written for a %s file read with types", async (format) => {
    const info = typedTable(format);
    render(tableStage(readyPhase(info, `/d/orders.${format}`)));
    openInspect();
    expect(within(bar()!).getByRole("radiogroup", { name: "View" })).toBeTruthy();
    await readings.asked[0].answer(asWritten(info));
    expect(radios()).toEqual(["As stored", "As written", "Differences"]);
  });

  it.each(["parquet", "xlsx", "json", "avro", "sqlite", "arrow"])("says the types are set by the file for %s and offers no choice", (format) => {
    render(tableStage(readyPhase(typedTable(format), `/d/orders.${format}`)));
    openInspect();
    expect(radios()).toEqual([]);
    expect(status()).toBe("Types set by the file");
    expect(readings.asked).toEqual([]);
  });

  it.each(["csv", "tsv", "psv", "txt", "fwf"])("says every column is read as text for a %s file read that way, with no choice and no second reading", (format) => {
    const info = typedTable(format, { columns: columns(["price", "string"], ["day", "string"], ["note", "string"]) });
    render(tableStage(readyPhase(info, `/d/orders.${format}`), { dialect: { ...NO_DIALECT, allStrings: true } }));
    openInspect();
    expect(radios()).toEqual([]);
    expect(status()).toBe("Every column is read as text");
    expect(readings.asked).toEqual([]);
  });

  it("draws no bar over the result that was read back", () => {
    render(tableStage({ ...PHASES.done, info: typedTable(), readBack: typedTable("parquet") }));
    openInspect();
    expect(bar()).toBeNull();
    expect(readings.asked).toEqual([]);
  });

  it("keeps the choice while the file converts", async () => {
    const info = typedTable();
    render(tableStage({ ...PHASES.converting, info }));
    openInspect();
    await readings.asked[0].answer(asWritten(info));
    expect(radios()).toEqual(["As stored", "As written", "Differences"]);
  });

  it("asks for the same path, sheet and dialect with every column as text", () => {
    const dialect = { ...NO_DIALECT, delimiter: ";", noHeader: true };
    render(tableStage(readyPhase(typedTable("csv", { columns: TYPED }), "/d/sales.csv"), { dialect }));
    openInspect();
    expect(readings.asked).toHaveLength(1);
    expect(readings.asked[0].args).toEqual({
      path: "/d/sales.csv",
      sheet: undefined,
      dialect: { delimiter: ";", quote: null, escape: null, comment: null, fixedWidths: null, noHeader: true, allStrings: true },
    });
  });
});
