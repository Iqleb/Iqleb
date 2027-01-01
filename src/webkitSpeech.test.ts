import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { setPlatform } from "./platform";
import { currentRow, speakChanges } from "./webkitSpeech";

const invoke = vi.hoisted(() => vi.fn(async () => null));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

Object.defineProperty(HTMLElement.prototype, "innerText", { get(this: HTMLElement) { return this.textContent; } });

const add = (markup: string) => {
  document.body.insertAdjacentHTML("beforeend", markup);
  return document.body.lastElementChild as HTMLElement;
};
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const spoken = async (ms = 500) => {
  await wait(ms);
  return invoke.mock.calls.splice(0).map((call: unknown[]) => call);
};
const said = (...texts: string[]) => texts.map((text) => ["announce", { text }]);

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(async () => {
  document.body.replaceChildren();
  await spoken();
  vi.useRealTimers();
});

it("sends the screen reader nothing on Windows, where the web view tells it", async () => {
  setPlatform("windows");
  speakChanges();
  add(`<p role="status">Opened orders.csv</p>`);
  expect(await spoken()).toEqual([]);
});

describe("what the screen reader on Linux is told", () => {
  beforeAll(() => {
    setPlatform("linux");
    speakChanges();
  });

  it("is the text of a live region each time it changes", async () => {
    const region = add(`<p aria-live="polite"></p>`);
    add(`<p aria-live="off">10%</p>`);
    expect(await spoken()).toEqual([]);
    region.textContent = "Converting orders.csv";
    expect(await spoken()).toEqual(said("Converting orders.csv"));
    region.firstChild!.nodeValue = "Converted orders.csv\n to Parquet.";
    expect(await spoken()).toEqual(said("Converted orders.csv to Parquet."));
    region.append(document.createElement("i"));
    expect(await spoken()).toEqual([]);
    region.textContent = "";
    expect(await spoken()).toEqual([]);
    region.textContent = "Converted orders.csv to Parquet.";
    expect(await spoken()).toEqual(said("Converted orders.csv to Parquet."));
  });

  it.each([0, 100])("is the same sentence again when its region was empty for %i ms", async (gap) => {
    const region = add(`<p role="status">Copied</p>`);
    expect(await spoken()).toEqual(said("Copied"));
    region.textContent = "";
    await wait(gap);
    region.textContent = "Copied";
    expect(await spoken()).toEqual(said("Copied"));
  });

  it("is a sentence whose region is empty again before it was sent", async () => {
    const region = add(`<p role="status">Every column is read as text</p>`);
    await wait(20);
    region.textContent = "";
    expect(await spoken()).toEqual(said("Every column is read as text"));
  });

  it("is the last of the sentences that follow each other at once, also when it is the one said before", async () => {
    const region = add(`<p role="status">Converted orders.csv to Parquet.</p>`);
    expect(await spoken()).toEqual(said("Converted orders.csv to Parquet."));
    region.textContent = "Converting orders.csv";
    await wait(100);
    region.textContent = "Converted orders.csv to Parquet.";
    expect(await spoken(140)).toEqual([]);
    expect(await spoken()).toEqual(said("Converted orders.csv to Parquet."));
  });

  it("comes 150 ms after the sentence, so after the focus that moves with it, however often other texts change", async () => {
    const region = add(`<p role="status"></p>`);
    const figures = add(`<p>10%</p>`);
    await wait(500);
    figures.textContent = "99%";
    await wait(140);
    region.textContent = "Converted orders.csv to Parquet.";
    figures.textContent = "100%";
    expect(await spoken(140)).toEqual([]);
    expect(await spoken(10)).toEqual(said("Converted orders.csv to Parquet."));
  });

  it("is nothing from a region that is hidden or gone", async () => {
    const region = add(`<div hidden><p role="status">Counting pages…</p></div>`);
    expect(await spoken()).toEqual([]);
    region.hidden = false;
    region.firstElementChild!.textContent = "About 12 pages";
    await wait(20);
    region.remove();
    expect(await spoken()).toEqual([]);
  });

  it("is not said again when a region that was hidden comes back unchanged", async () => {
    const group = add(`<div><p role="status">About 12 pages</p></div>`);
    expect(await spoken()).toEqual(said("About 12 pages"));
    for (const hidden of [true, false]) {
      group.hidden = hidden;
      group.append(document.createElement("i"));
      expect(await spoken()).toEqual([]);
    }
  });

  it("is an error that comes with its region", async () => {
    add(`<div><div role="alert"><p>The disk is full.</p></div></div>`);
    expect(await spoken()).toEqual(said("The disk is full."));
  });

  it("is the row of a list that keeps the focus where it is: when it opens, after an arrow key and when other rows come", async () => {
    const [name] = Object.keys(currentRow("row-0"));
    const list = add(`<ul role="listbox" ${name}="row-0"><li id="row-0">CSV</li><li id="row-1">Parquet <i>beta</i></li></ul>`);
    expect(await spoken()).toEqual(said("CSV"));
    list.setAttribute(name, "row-1");
    expect(await spoken()).toEqual(said("Parquet beta"));
    list.querySelector("#row-1")!.textContent = "XLSX";
    expect(await spoken()).toEqual(said("XLSX"));
    list.removeAttribute(name);
    expect(await spoken()).toEqual([]);
  });

  it("is not a row that has gone again before it was sent", async () => {
    const [name] = Object.keys(currentRow("hit-0"));
    const search = add(`<div><input><p role="status"></p><p id="hit-0">orders.csv</p></div>`);
    search.querySelector("input")!.setAttribute(name, "hit-0");
    await wait(100);
    search.querySelector("input")!.removeAttribute(name);
    search.querySelector("[role=status]")!.textContent = "Nothing matches";
    expect(await spoken()).toEqual(said("Nothing matches"));
  });

  it("is the row the keys reach also when it says the same as the last one", async () => {
    const [name] = Object.keys(currentRow("run-0"));
    const field = add(`<div><input ${name}="run-0"><p id="run-0">orders.csv Today 15:02</p><p id="run-1">orders.csv Today 15:02</p></div>`).querySelector("input")!;
    expect(await spoken()).toEqual(said("orders.csv Today 15:02"));
    field.setAttribute(name, "run-1");
    expect(await spoken()).toEqual(said("orders.csv Today 15:02"));
    field.removeAttribute(name);
    expect(await spoken()).toEqual([]);
    field.setAttribute(name, "run-1");
    expect(await spoken()).toEqual(said("orders.csv Today 15:02"));
  });
});
