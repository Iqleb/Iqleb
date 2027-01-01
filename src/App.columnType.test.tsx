import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { inspection } from "./testing/inspection";
import { columns, typedTable } from "./testing/tableViews";
import type { DesktopInspection, NoteDetail, UiType } from "./ipc.generated";

const mocks = vi.hoisted(() => ({ file: "", reads: [] as { args: unknown; answer: (info: unknown) => void; refuse: (error: unknown) => void }[] }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args: unknown) =>
    command === "inspect_file"
      ? new Promise((answer, refuse) => mocks.reads.push({ args, answer, refuse }))
      : Promise.resolve(command === "load_settings" ? { columnTypesDefault: "guessed" } : null),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: () => Promise.resolve([mocks.file]) }));

import App from "./App";

const table = (qty: UiType, noteDetails: NoteDetail[] = [], more: Partial<DesktopInspection> = {}) =>
  inspection({ ...typedTable("csv", { columns: columns(["qty", qty], ["day", "date"], ["note", "string"]) }), noteDetails, ...more });
const fallback = (key: string) => [{ kind: "declaredTypeFallback", key, columns: ["qty"], count: 2 }] as unknown as NoteDetail[];
const region = () => document.querySelector("p.visually-hidden[aria-atomic]:not([data-opened-file], [data-drag-heading])")!;
const TYPES = ["Text", "Whole number", "Decimal number", "True or false", "Date", "Date and time"];

let said: string[] = [];

async function answer(info: DesktopInspection) {
  await waitFor(() => expect(mocks.reads.length).toBeGreaterThan(0));
  await act(async () => mocks.reads.shift()!.answer(info));
}

function choose(type: string, column = 0) {
  said = [];
  fireEvent.click(document.querySelectorAll(".data__typebtn")[column]);
  const item = within(screen.getByRole("menu")).getAllByRole("menuitemradio")[TYPES.indexOf(type)];
  expect(item.textContent).toContain(type);
  fireEvent.click(item);
}

async function openAnother(path: string, info: DesktopInspection) {
  mocks.file = path;
  fireEvent.keyDown(document.body, { key: "o", code: "KeyO", ctrlKey: true });
  await answer(info);
}

const select = (file: string) =>
  fireEvent.click([...document.querySelectorAll('[data-region="runlist"] button')].find((row) => row.textContent!.includes(file))!);

function convertTo(target: string) {
  fireEvent.click(document.querySelector(".targetlist__button")!);
  fireEvent.click(document.querySelector(`.targetlist__list [data-value="${target}"]`)!);
}

beforeEach(async () => {
  Object.assign(mocks, { reads: [], file: "/d/orders.csv" });
  window.localStorage.clear();
  window.localStorage.setItem("iqleb.language", "en");
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Open files" }));
  await answer(table("integer"));
  await waitFor(() => expect(document.querySelector(".data__typebtn")).not.toBeNull());
  new MutationObserver(() => region().textContent && said.push(region().textContent!)).observe(region(), { childList: true, characterData: true, subtree: true });
});

afterEach(cleanup);

describe("what the page says after a type is chosen for a column", () => {
  it("waits for the file to be read before it names the new type", async () => {
    choose("Decimal number");
    await act(async () => {});
    expect(said).toEqual([]);
    await answer(table("float"));
    await waitFor(() => expect(said).toEqual(["qty is now Decimal number"]));
  });

  it("says each time that the values do not fit, and never names the type the column did not get", async () => {
    for (const [type, key] of [["True or false", "Boolean"], ["Date", "Date32"], ["Date and time", "Timestamp(us)"]]) {
      choose(type);
      await answer(table("string", fallback(key)));
      await waitFor(() => expect(said, type).toEqual(["qty is kept as text"]));
    }
  });

  it("says what stays true when the same type is chosen again and nothing is read", async () => {
    choose("Date");
    await answer(table("string", fallback("Date32")));
    await waitFor(() => expect(said).toEqual(["qty is kept as text"]));
    choose("Date");
    await waitFor(() => expect(said).toEqual(["qty is kept as text"]));
    expect(mocks.reads).toEqual([]);
  });

  it("names no type when the file cannot be read again", async () => {
    choose("Date");
    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    await act(async () => mocks.reads.shift()!.refuse({ kind: "read-failed", message: "x", fields: {} }));
    await screen.findByRole("alert");
    expect(said.filter((text) => text.startsWith("qty"))).toEqual([]);
  });

  it("does not repeat that an earlier type did not fit when the next one cannot be read", async () => {
    choose("Date");
    await answer(table("string", fallback("Date32")));
    await waitFor(() => expect(said).toEqual(["qty is kept as text"]));
    choose("Decimal number");
    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    await act(async () => mocks.reads.shift()!.refuse({ kind: "read-failed", message: "x", fields: {} }));
    await screen.findByRole("alert");
    await act(() => new Promise((resolve) => setTimeout(resolve, 150)));
    expect(said.filter((text) => text.startsWith("qty"))).toEqual([]);
  });

  it("says nothing about a file that is not on the screen any more", async () => {
    await openAnother("/d/february.csv", table("float"));
    await openAnother("/d/march.csv", table("float"));
    select("orders.csv");
    await waitFor(() => expect(document.querySelector(".data__typebtn")!.getAttribute("aria-label")).toContain("Whole number"));
    choose("Decimal number");
    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    select("february.csv");
    await waitFor(() => expect(document.querySelector(".data__typebtn")!.getAttribute("aria-label")).toContain("Decimal number"));
    await act(async () => {});
    expect(said).toEqual([]);
  });

  it("names every column whose type was chosen before the file is read again", async () => {
    choose("Date");
    choose("Text", 1);
    await waitFor(() => expect(mocks.reads).toHaveLength(2));
    mocks.reads.shift();
    await answer(inspection(typedTable("csv", { columns: columns(["qty", "date"], ["day", "string"], ["note", "string"]) })));
    await waitFor(() => expect(said).toEqual(["qty is now Date. day is now Text"]));
  });

  it("does not take notices that were said during the read for the answer", async () => {
    const long = { rowCount: 2_000_000 };
    await openAnother("/d/long.csv", table("integer", [], long));
    convertTo("parquet");
    choose("Date");
    await answer(table("string", fallback("Date32"), long));
    await waitFor(() => expect(said).toEqual(["qty is kept as text"]));
    choose("True or false");
    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    convertTo("xlsx");
    await waitFor(() => expect(said).toEqual(["Too many rows for Excel. qty is kept as text"]));
    said = [];
    await answer(table("string", fallback("Boolean"), long));
    await waitFor(() => expect(said).toEqual(["qty is kept as text"]));
    choose("Decimal number");
    await waitFor(() => expect(mocks.reads).toHaveLength(1));
    convertTo("parquet");
    convertTo("xlsx");
    await waitFor(() => expect(said.at(-1)).toBe("Too many rows for Excel. qty is kept as text"));
    said = [];
    await answer(table("float", [], long));
    await waitFor(() => expect(said).toEqual(["qty is now Decimal number. Too many rows for Excel"]));
  });

  it("says nothing about an earlier choice when the file is read again for another reason", async () => {
    choose("Text");
    await answer(table("string"));
    await waitFor(() => expect(said).toEqual(["qty is now Text"]));
    said = [];
    fireEvent.click(document.querySelector(".data__corner")!);
    fireEvent.click(within(screen.getByRole("menu")).getAllByRole("menuitemradio")[1]);
    await answer(table("string"));
    await waitFor(() => expect(said).toEqual(["Column types detected"]));
  });
});
