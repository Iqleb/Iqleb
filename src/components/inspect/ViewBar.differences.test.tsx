import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { makeTranslator } from "../../i18n";
import { STORED, asWritten, readyPhase, tableStage, typedTable, writtenReadings } from "../../testing/tableViews";

const t = makeTranslator("en");
let readings = writtenReadings();

beforeEach(() => {
  readings = writtenReadings();
  host.invoke = readings.invoke;
});

afterEach(async () => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  await readings.release();
  cleanup();
});

const info = typedTable();
const openInspect = () => fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
const bar = () => document.querySelector<HTMLElement>(".viewbar")!;
const radio = (name: string) => within(bar()).queryByRole("radio", { name });
const checked = () => within(bar()).getAllByRole("radio").find((item) => item.getAttribute("aria-checked") === "true")!.textContent;
const status = () => bar().querySelector(".viewbar__status")!.textContent;
const cells = () => [...document.querySelectorAll(".data tbody tr")].map((row) => [...row.querySelectorAll("td")].map((cell) => cell.textContent));
const caption = () => [...document.querySelectorAll(".data__caption > span")].map((part) => part.textContent);

async function open(sample?: (string | null)[][]) {
  render(tableStage(readyPhase(info)));
  openInspect();
  await readings.asked[0].answer(asWritten(info, sample));
}

describe("the three views of a table", () => {
  it("shows the engine's sample As stored, with the caption naming the target", async () => {
    await open();
    expect(checked()).toBe("As stored");
    expect(cells()[0].slice(0, 2)).toEqual(["129", "2024-04-03"]);
    expect(caption()[0]).toBe("First 2 rows, as Parquet will hold them");
    expect(document.querySelector(".data")!.getAttribute("data-view")).toBe("stored");
  });

  it("shows the all-text reading As written, with the caption naming the file", async () => {
    await open();
    fireEvent.click(radio("As written")!);
    expect(checked()).toBe("As written");
    expect(cells()[0].slice(0, 2)).toEqual(["129.00", "03/04/2024"]);
    expect(cells()[1][1]).toBe("empty text");
    expect(caption()[0]).toBe("First 2 rows, as the file has them");
  });

  it("strikes what the file wrote and marks what the result stores in Differences", async () => {
    await open();
    fireEvent.click(radio("Differences")!);
    const price = document.querySelector(".data tbody tr td[data-diff]")!;
    expect(price.querySelector("del")!.textContent).toBe(".00");
    expect(price.querySelector("ins")).toBeNull();
    expect(price.querySelector("[aria-hidden]")!.textContent).toBe("129.00");
    expect(price.querySelector(".visually-hidden")!.textContent).toBe("Written 129.00, stored 129");
    const day = document.querySelectorAll(".data tbody tr td[data-diff]")[1];
    expect(day.querySelector("ins")!.textContent).toBe("2024-04-03");
    expect(day.querySelector("del")!.textContent).toBe("03/04/2024");
    expect(day.querySelector(".visually-hidden")!.textContent).toBe("Written 03/04/2024, stored 2024-04-03");
    const blank = document.querySelectorAll(".data tbody tr td[data-diff]")[2];
    expect(blank.querySelector(".visually-hidden")!.textContent).toBe("Written empty text, stored null value");
    expect(document.querySelectorAll(".data tbody td[data-diff]")).toHaveLength(3);
    expect(caption().slice(0, 2)).toEqual([
      "First 2 rows, as Parquet will hold them",
      "a struck character is one the file wrote and the result doesn’t store",
    ]);
  });

  it("shows a cut difference whole, written and stored, on hover and on keyboard focus", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
      return this.matches(".data__value[data-diff]") && this.textContent!.includes("129") ? 150 : 100;
    });
    await open();
    fireEvent.click(radio("Differences")!);
    const stops = [...document.querySelectorAll<HTMLElement>("tbody .data__value[tabindex]")];
    expect(stops.map((value) => [value.dataset.cell, value.tabIndex])).toEqual([["0:0", 0]]);
    vi.useFakeTimers();
    const tip = () => document.querySelector(".tooltip")?.textContent;
    fireEvent.mouseEnter(stops[0]);
    act(() => void vi.advanceTimersByTime(300));
    expect(tip()).toBe("Written 129.00, stored 129");
    fireEvent.mouseLeave(stops[0]);
    act(() => void vi.advanceTimersByTime(300));
    const matches = stops[0].matches.bind(stops[0]);
    vi.spyOn(stops[0], "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
    act(() => stops[0].focus());
    act(() => void vi.advanceTimersByTime(10));
    expect(tip()).toBe("Written 129.00, stored 129");
  });

  it("gives Orca the sentence once: as the name of the cell and as the start of its text, with the drawing as a picture without a name", async () => {
    await open();
    fireEvent.click(radio("Differences")!);
    const cell = document.querySelector(".data tbody tr td[data-diff]")!;
    const [sentence, drawing] = cell.querySelector(".data__value")!.children;
    expect(cell.getAttribute("aria-label")).toBe("Written 129.00, stored 129");
    expect(sentence.textContent).toBe("Written 129.00, stored 129");
    expect([drawing.getAttribute("role"), drawing.getAttribute("aria-hidden"), drawing.textContent]).toEqual(["img", "true", "129.00"]);
  });

  it("takes a cell's direction from its value alone, not from the sentence that is read aloud", async () => {
    await open();
    fireEvent.click(radio("Differences")!);
    const spoken = [...document.querySelectorAll(".data__value[data-diff][dir=auto] > .visually-hidden")];
    expect(spoken.map((sentence) => sentence.getAttribute("dir"))).toEqual(["auto", "auto", "auto"]);
  });

  it("counts the differences of the values shown at the end of the bar", async () => {
    await open();
    expect(status()).toBe("3 of the values shown differ");
  });

  it("says the rows shown are stored as written, and offers no Differences, when nothing differs", async () => {
    await open(STORED);
    expect(status()).toBe("The rows shown are stored exactly as written");
    expect(radio("Differences")).toBeNull();
    expect(radio("As written")).toBeTruthy();
  });

  it("falls back to As stored when the count drops to zero", async () => {
    const view = render(tableStage(readyPhase(info)));
    openInspect();
    await readings.asked[0].answer(asWritten(info));
    fireEvent.click(radio("Differences")!);
    expect(checked()).toBe("Differences");
    const same = typedTable("csv", { sample: [["1", "2024-04-03", "north"]] });
    view.rerender(tableStage(readyPhase(same)));
    await readings.asked[1].answer(asWritten(same, same.sample));
    expect(radio("Differences")).toBeNull();
    expect(checked()).toBe("As stored");
    expect(document.querySelector(".data tbody td[data-diff]")).toBeNull();
    expect(cells()[0][0]).toBe("1");
  });

  it("words one row and one difference in the singular", async () => {
    const one = typedTable("csv", { sample: [["129", "2024-04-03", "north"]], rowCount: 40 });
    render(tableStage(readyPhase(one)));
    openInspect();
    await readings.asked[0].answer(asWritten(one, [["129.00", "2024-04-03", "north"]]));
    expect(status()).toBe("1 of the values shown differs");
    expect(caption()[0]).toBe("First row, as Parquet will hold it");
  });

  it("keeps the plain caption while Inspect is closed", () => {
    render(tableStage(readyPhase(info)));
    expect(caption()[0]).toBe("First 2 rows");
    expect(document.querySelector(".data")!.hasAttribute("data-view")).toBe(false);
  });
});
