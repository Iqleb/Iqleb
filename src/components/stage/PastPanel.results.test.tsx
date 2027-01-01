import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_FILE_SIZES, COMMAND_REVEAL_OUTPUT_PATH, type HistoryEntry } from "../../ipc.generated";
import { historyEntry } from "../../testing/sessionFixtures";
import { PastPanel } from "./PastPanel";

let size: number | null;

beforeEach(() => {
  size = 5;
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, { paths }: { paths?: string[] }) => Promise.resolve(command === COMMAND_FILE_SIZES ? paths!.map(() => size) : null));
});

afterEach(cleanup);

const FOLDER = historyEntry({
  name: "shoot",
  inputs: ["/d/shoot/a.csv", "/d/shoot/b.csv", "/d/shoot/c.csv"],
  inputCount: 3,
  outputs: ["/out/a.parquet", "/out/b.parquet"],
  outputCount: 2,
  failedCount: 1,
  status: "failed",
});

const show = (entry: HistoryEntry, onError = vi.fn()) => render(<PastPanel entry={entry} now={6000} onReset={vi.fn()} onError={onError} onAgain={vi.fn()} />);
const button = (name: string) => screen.queryByRole("button", { name });
const checked = () => waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_FILE_SIZES, { paths: ["/out/a.parquet"] }));

it("marks a stored result of a beta route as the finished conversion did", async () => {
  show(historyEntry({ from: "mp3", to: "wav", outputs: ["/out/a.wav"] }));
  expect((await screen.findByText("Converted to WAV")).nextElementSibling!.textContent).toContain("Beta");
  cleanup();
  show(historyEntry({ from: "csv", to: "parquet" }));
  await screen.findByText("Converted to Parquet");
  expect(document.querySelector(".badge")).toBeNull();
});

describe("a stored folder run that did not convert every file", () => {
  it.each(["failed", "stopped"] as const)("shows what it wrote in its folder when it %s", async (status) => {
    show({ ...FOLDER, status });
    fireEvent.click(await screen.findByRole("button", { name: "Show in folder" }));
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_REVEAL_OUTPUT_PATH, { path: "/out/a.parquet" });
    expect(button("Start over")).toBeTruthy();
    expect(button("Open with")).toBeNull();
  });

  it("says why the folder could not be shown", async () => {
    const onError = vi.fn();
    const refused = { kind: "reveal-failed", message: "x", fields: {} };
    show(FOLDER, onError);
    const reveal = await screen.findByRole("button", { name: "Show in folder" });
    mocks.invoke.mockRejectedValueOnce(refused);
    fireEvent.click(reveal);
    await waitFor(() => expect(onError).toHaveBeenCalledExactlyOnceWith(refused));
  });

  it("offers no folder once the file is gone", async () => {
    size = null;
    show(FOLDER);
    await checked();
    expect(button("Show in folder")).toBeNull();
    expect(button("Start over")).toBeTruthy();
  });
});

describe("the icon of a stored run", () => {
  it.each([
    ["a folder, as while it was open", FOLDER, "folder"],
    ["a file", historyEntry({ name: "a.csv", inputs: ["/d/shoot/a.csv"] }), "file"],
    ["a file, for chosen files whose first original is gone", historyEntry({ name: "a.csv", inputs: ["/d/b.csv"], inputCount: 2 }), "file"],
  ])("is that of %s", (_, entry, icon) => {
    show(entry);
    expect(document.querySelector(".filename > .icon")?.className).toBe(`icon icon--${icon}`);
  });
});

async function summary(entry: HistoryEntry) {
  const writeText = vi.fn((_text: string) => Promise.resolve());
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  show(entry);
  const copy = await screen.findByRole("button", { name: "Copy summary" });
  await act(async () => {});
  await act(async () => void fireEvent.click(copy));
  return writeText.mock.calls[0][0].split("\n");
}

describe("the copied summary of a stored run", () => {
  const parts = (count: number, mode: string, over: Partial<HistoryEntry>) =>
    historyEntry({ inputCount: count, outputCount: count, options: { mode }, ...over });
  const CHOSEN = historyEntry({ name: "a.csv", inputs: ["/d/a.csv", "/d/b.csv"], inputCount: 2, outputs: ["/d/a.xlsx", "/d/b.xlsx"], outputCount: 2, to: "xlsx" });

  it.each([
    ["every sheet of a workbook", parts(3, "sheets", { name: "book.xlsx", inputs: ["/d/book.xlsx"], outputs: ["/d/book-Jan.csv", "/d/book-Feb.csv", "/d/book-Mar.csv"] }), "book-Jan.csv, from book.xlsx"],
    ["every page of a picture", parts(2, "frames", { name: "scan.tiff", inputs: ["/d/scan.tiff"], outputs: ["/d/scan-1.png", "/d/scan-2.png"] }), "scan-1.png, from scan.tiff"],
    ["a folder", { ...FOLDER, inputCount: 2, failedCount: 0, status: "done" }, "a.parquet, from shoot"],
    ["a folder whose first file was left out", { ...FOLDER, inputs: ["/d/shoot/done/old.csv", "/d/shoot/b.csv"], inputCount: 1, outputs: ["/d/shoot/done/b.parquet"], outputCount: 1, failedCount: 0, status: "done" }, "b.parquet, from shoot"],
    ["several chosen files", CHOSEN, "a.xlsx, from a.csv"],
    ["several chosen files whose first original is gone", { ...CHOSEN, inputs: ["/d/b.csv"] }, "a.xlsx, from a.csv"],
    ["chosen files from two folders", { ...CHOSEN, inputs: ["/d/in/a.csv", "/d/b.csv"], outputs: ["/d/in/a.xlsx", "/d/b.xlsx"] }, "a.xlsx, from a.csv"],
    ["pictures joined into one PDF", historyEntry({ name: "x.jpg", inputs: ["/d/x.jpg", "/d/y.jpg", "/d/z.jpg"], inputCount: 3, outputs: ["/d/x-combined.pdf"], to: "pdf", options: { mode: "combined" } }), "x-combined.pdf, from 3 files"],
  ] as [string, HistoryEntry, string][])("names what its first result was made from: %s", async (_, entry, first) => {
    expect((await summary(entry))[0]).toBe(first);
  });
});

describe("a stored run of several files with one target", () => {
  const TREE: HistoryEntry = { ...FOLDER, inputs: ["/d/shoot/in/a.csv", "/d/shoot/b.csv"], inputCount: 2, outputs: ["/out/in/a.parquet", "/out/b.parquet"], failedCount: 0, status: "done", verification: "counts" };

  it("counts its files, names their common folder and shows the result that lies there", async () => {
    show(TREE);
    const reveal = await screen.findByRole("button", { name: "Show in folder" });
    expect(document.querySelector(".bar__state")?.textContent).toBe("Converted 2 of 2 files");
    expect(document.querySelector(".bar__res > span")?.textContent).toBe("Saved in /out");
    expect(document.querySelector(".bar__proof")?.textContent).toBe("Every result checked by reading it backthe originals are unchanged");
    fireEvent.click(reveal);
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_REVEAL_OUTPUT_PATH, { path: "/out/b.parquet" });
  });

  it("names the folder above its results when none lies in it, and shows the first one", async () => {
    show({ ...TREE, outputs: ["/out/in/a.parquet", "/out/in2/b.parquet"] });
    fireEvent.click(await screen.findByRole("button", { name: "Show in folder" }));
    expect(document.querySelector(".bar__res > span")?.textContent).toBe("Saved in /out");
    expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_REVEAL_OUTPUT_PATH, { path: "/out/in/a.parquet" });
  });

  it("speaks of several originals also when some of them are gone", async () => {
    show({ ...TREE, inputs: ["/d/shoot/b.csv"] });
    await screen.findByRole("button", { name: "Show in folder" });
    expect(document.querySelector(".bar__proof")?.textContent).toContain("the originals are unchanged");
  });

  it("offers to open a result only when there is one", async () => {
    show(TREE);
    await screen.findByRole("button", { name: "Show in folder" });
    expect(button("Open")).toBeNull();
    cleanup();
    show(historyEntry({ name: "x.jpg", inputs: ["/d/x.jpg", "/d/y.jpg"], inputCount: 2, outputs: ["/d/x-combined.pdf"], to: "pdf", options: { mode: "combined" } }));
    expect(await screen.findByRole("button", { name: "Open" })).toBeTruthy();
    expect(document.querySelector(".bar__state")?.textContent).toBe("Converted to PDF");
    expect(document.querySelector(".bar__proof")?.textContent).toBe("The originals are unchanged");
  });
});

it("names the format and the one original of a stored run of every sheet", async () => {
  show(historyEntry({ name: "book.xlsx", inputs: ["/d/book.xlsx"], inputCount: 2, outputs: ["/d/book-Jan.csv", "/d/book-Feb.csv"], outputCount: 2, to: "csv", options: { mode: "sheets" } }));
  expect(await screen.findByText("Converted to CSV")).toBeTruthy();
  expect(document.querySelector(".bar__proof")?.textContent).toBe("The original is unchanged");
});

describe("a stored folder run with several targets", () => {
  const MIXED: HistoryEntry = { ...FOLDER, inputCount: 3, outputs: ["/out/a.parquet", "/out/b.json", "/out/x.png"], outputCount: 3, failedCount: 0, status: "done", to: "mixed", verification: "structural" };

  it("counts its files, because no one format names the result", async () => {
    show(MIXED);
    await screen.findByRole("button", { name: "Copy summary" });
    expect(document.querySelector(".bar__state")?.textContent).toBe("Converted 3 of 3 files");
    cleanup();
    show({ ...MIXED, inputCount: 1, outputs: ["/out/a.parquet"], outputCount: 1 });
    expect(await screen.findByText("Converted 1 of 1 file")).toBeTruthy();
  });

  it("claims no more than that every result was read back", async () => {
    const lines = await summary(MIXED);
    expect(lines).toContain("Check: every result checked by reading it back");
    expect(document.querySelector(".bar__proof")?.textContent).toContain("Every result checked by reading it back");
    expect(document.querySelector(".bar__claim")).toBeNull();
  });
});

describe("a stored folder run of one file", () => {
  const ONE: HistoryEntry = { ...FOLDER, inputs: ["/d/shoot/a.csv"], inputCount: 1, outputs: ["/out/a.parquet"], outputCount: 1, failedCount: 0, status: "done" };

  it("offers no Convert again, which would open that file and not the folder", async () => {
    show(ONE);
    await screen.findByRole("button", { name: "Copy summary" });
    expect(button("Convert again")).toBeNull();
  });

  it("offers its result, and not the file, under Open with", async () => {
    show(ONE);
    await screen.findByRole("button", { name: "Open with" });
    cleanup();
    show({ ...ONE, outputs: [], outputCount: 0, failedCount: 1, status: "failed" });
    expect(button("Open with")).toBeNull();
  });
});
