import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { makeTranslator } from "../i18n";
import { NO_DIALECT } from "../state";
import { STORED, WRITTEN, asWritten, columns, readyPhase, tableStage, typedTable, writtenReadings } from "../testing/tableViews";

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

const info = typedTable();
const inspect = () => screen.getByRole("button", { name: t("inspect") });
const bar = () => document.querySelector<HTMLElement>(".viewbar")!;
const radio = (name: string) => within(bar()).queryByRole("radio", { name });
const checked = () => within(bar()).getAllByRole("radio").find((item) => item.getAttribute("aria-checked") === "true")!.textContent;
const status = () => bar().querySelector(".viewbar__status")!.textContent;
const firstCell = () => document.querySelector(".data tbody td")!.textContent;

describe("the second reading of the file, with every column as text", () => {
  it("is not asked for while Inspect is closed", () => {
    render(tableStage(readyPhase(info)));
    expect(readings.asked).toEqual([]);
  });

  it("keeps As written unavailable, with the reason, until it arrives", async () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    const written = radio("As written")!;
    expect(written.getAttribute("aria-disabled")).toBe("true");
    expect(written.getAttribute("aria-description")).toBe("Reading the file as written");
    expect(status()).toBe("Reading the file as written");
    expect(radio("Differences")).toBeNull();
    fireEvent.click(written);
    expect(checked()).toBe("As stored");
    expect(firstCell()).toBe("129");
    await readings.asked[0].answer(asWritten(info));
    expect(radio("As written")!.hasAttribute("aria-disabled")).toBe(false);
    expect(radio("As written")!.hasAttribute("aria-description")).toBe(false);
    fireEvent.click(radio("As written")!);
    expect(firstCell()).toBe("129.00");
  });

  it("never blocks Convert while it loads", () => {
    const onConvert = vi.fn();
    render(tableStage(readyPhase(info), { onConvert }));
    fireEvent.click(inspect());
    expect(readings.asked).toHaveLength(1);
    const convert = screen.getByRole("button", { name: t("convert") });
    expect(convert.hasAttribute("disabled")).toBe(false);
    expect(convert.getAttribute("aria-disabled")).not.toBe("true");
    fireEvent.click(convert);
    expect(onConvert).toHaveBeenCalledTimes(1);
  });

  it("does not offer As written when the reading fails", async () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    await readings.asked[0].refuse();
    expect(within(bar()).queryAllByRole("radio")).toEqual([]);
    expect(status()).toBe("Couldn’t read the file as written");
    expect(firstCell()).toBe("129");
  });

  it.each([
    ["another number of rows", asWritten(info, [WRITTEN[0]])],
    ["another number of columns", asWritten(info, WRITTEN.map((row) => row.slice(0, 2)))],
    ["other column names", { ...asWritten(info), columns: columns(["cost", "string"], ["day", "string"], ["note", "string"]) }],
    ["no sample", null],
  ])("does not offer As written when the reading has %s", async (_name, answer) => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    await readings.asked[0].answer(answer);
    expect(radio("As written")).toBeNull();
    expect(status()).toBe("Couldn’t read the file as written");
  });

  it("ignores a late reading of the file that was shown before", async () => {
    const view = render(tableStage(readyPhase(info, "/d/first.csv")));
    fireEvent.click(inspect());
    const next = typedTable("csv", { sample: [["5", "2024-01-01", "east"]] });
    view.rerender(tableStage(readyPhase(next, "/d/second.csv")));
    fireEvent.click(inspect());
    await readings.asked[0].answer(asWritten(info));
    expect(status()).toBe("Reading the file as written");
    expect(radio("As written")!.getAttribute("aria-disabled")).toBe("true");
    expect(readings.asked[1].args.path).toBe("/d/second.csv");
    await readings.asked[1].answer(asWritten(next, [["5.0", "2024-01-01", "east"]]));
    expect(status()).toBe("1 of the values shown differs");
  });

  it("drops the reading when the dialect changes, and asks again with the new one", async () => {
    const view = render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    view.rerender(tableStage(readyPhase(info), { dialect: { ...NO_DIALECT, delimiter: ";" } }));
    await readings.asked[0].answer(asWritten(info));
    expect(status()).toBe("Reading the file as written");
    expect(readings.asked[1].args.dialect.delimiter).toBe(";");
    await readings.asked[1].answer(asWritten(info, STORED));
    expect(status()).toBe("The rows shown are stored exactly as written");
  });

  it("shows nothing of the earlier reading while the file is read again with a new dialect", async () => {
    const view = render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    await readings.asked[0].answer(asWritten(info));
    expect(status()).toBe("3 of the values shown differ");
    view.rerender(tableStage(readyPhase(info), { dialect: { ...NO_DIALECT, delimiter: ";" } }));
    expect(status()).toBe("Reading the file as written");
    expect(radio("Differences")).toBeNull();
    expect(radio("As written")!.getAttribute("aria-disabled")).toBe("true");
  });

  it("drops the reading when the sheet changes", async () => {
    const view = render(tableStage(readyPhase(typedTable("csv", { inspectedSheet: "One" }))));
    fireEvent.click(inspect());
    view.rerender(tableStage(readyPhase(typedTable("csv", { inspectedSheet: "Two" }))));
    await readings.asked[0].answer(asWritten(info));
    expect(status()).toBe("Reading the file as written");
    expect(readings.asked.map((reading) => reading.args.sheet)).toEqual(["One", "Two"]);
  });

  it("drops the reading when the target changes", async () => {
    const view = render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    view.rerender(tableStage(readyPhase(info), { target: "xlsx" }));
    await readings.asked[0].answer(asWritten(info));
    expect(status()).toBe("Reading the file as written");
    expect(readings.asked).toHaveLength(2);
  });

  it("cancels a waiting request when Inspect closes, and draws nothing from one already sent", async () => {
    const view = render(tableStage(readyPhase(info, "/d/first.csv")));
    fireEvent.click(inspect());
    view.rerender(tableStage(readyPhase(info, "/d/second.csv")));
    fireEvent.click(inspect());
    expect(readings.asked.map((reading) => reading.args.path)).toEqual(["/d/first.csv"]);
    fireEvent.click(inspect());
    expect(document.querySelector(".viewbar")).toBeNull();
    await readings.asked[0].answer(asWritten(info));
    expect(readings.asked).toHaveLength(1);
    expect(document.querySelector(".viewbar")).toBeNull();
    expect(firstCell()).toBe("129");
  });

  it("asks again when Inspect opens again", async () => {
    render(tableStage(readyPhase(info)));
    fireEvent.click(inspect());
    await readings.asked[0].answer(asWritten(info));
    fireEvent.click(inspect());
    fireEvent.click(inspect());
    expect(readings.asked).toHaveLength(2);
  });
});
