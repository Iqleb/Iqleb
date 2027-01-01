import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve([1024]) }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("0.6.2") }));

import { errorBody, errorTitle, makeTranslator, type Lang } from "../../i18n";
import type { HistoryEntry } from "../../ipc.generated";
import { Stage } from "../../testing/stagePanels";
import { PastPanel } from "./PastPanel";
import { historyEntry } from "../../testing/sessionFixtures";

afterEach(cleanup);

const entry: HistoryEntry = historyEntry({
  inputs: ["C:\\Users\\Lina\\Desktop\\orders.csv"],
  outputs: ["C:\\Users\\Lina\\Documents\\orders.parquet"],
  finishedAt: 5000,
  durationMs: 5000,
  options: { codec: "zstd" },
  verification: "counts",
});

const againButton = () => screen.queryByRole("button", { name: "Convert again" });
const show = async (row: Partial<HistoryEntry>) => {
  render(<PastPanel entry={{ ...entry, ...row }} now={6000} onReset={vi.fn()} onError={vi.fn()} onAgain={vi.fn()} />);
  await screen.findByRole("button", { name: "Copy summary" });
};

it("offers Convert again for one file with one result and says that the current settings count", async () => {
  await show({});
  fireEvent.mouseOver(againButton()!);
  expect(await screen.findByText("Converts this file again with your current settings")).toBeTruthy();
});

it.each<[string, Partial<HistoryEntry>]>([
  ["one file with several results", { outputs: ["C:\\a.pdf", "C:\\b.pdf"], outputCount: 2, options: { mode: "sheets" } }],
  ["every sheet or page in one PDF", { to: "pdf", options: { mode: "combined" } }],
])("offers no Convert again for %s", async (_, row) => {
  await show(row);
  expect(againButton()).toBeNull();
});

it("says why a stored run in which every file was left out holds no result", () => {
  render(
    <PastPanel entry={{ ...entry, name: "shoot", inputs: ["C:\\shoot\\a.csv"], inputCount: 3, outputs: [], outputCount: 0, verification: null }} now={6000} onReset={vi.fn()} onError={vi.fn()} />,
  );
  expect(screen.getByRole("status").textContent).toBe("Nothing to convert: every file is skipped.");
  expect(screen.getByRole("button", { name: "Start over" })).toBeTruthy();
});

it("explains when output paths are unavailable for a done run with outputs, without claiming files were skipped", () => {
  render(
    <PastPanel
      entry={{ ...entry, outputs: [], outputCount: 1, verification: null }}
      now={6000}
      onReset={vi.fn()}
      onError={vi.fn()}
      onAgain={vi.fn()}
    />,
  );
  const status = screen.getByRole("status").textContent;
  expect(status).not.toBe("Nothing to convert: every file is skipped.");
  expect(status).toContain("unavailable");
  expect(screen.getByRole("button", { name: "Convert again" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Start over" })).toBeTruthy();
});

it("renders source, output, and verification provenance cards without duplicating bar action buttons", async () => {
  const { container } = render(
    <PastPanel entry={entry} now={6000} onReset={vi.fn()} onError={vi.fn()} onAgain={vi.fn()} />,
  );
  const headings = [...container.querySelectorAll(".past__heading")].map((node) => node.textContent);
  expect(headings).toEqual(["Source", "Output", "Verification"]);
  const grid = container.querySelector(".past__grid")!;
  expect(grid.textContent).toContain("orders.csv");
  expect(grid.textContent).toContain("orders.parquet");
  expect(grid.textContent).toContain("CSV");
  expect(grid.textContent).toContain("Parquet");
  expect(grid.querySelectorAll("button")).toHaveLength(0);
  await screen.findByRole("button", { name: "Copy summary" });
  expect(screen.getAllByRole("button", { name: "Copy summary" })).toHaveLength(1);
  expect(screen.getAllByRole("button", { name: "Convert again" })).toHaveLength(1);
});

const failedRun = (error: object) => ({ ...entry, status: "failed", outputs: [], outputCount: 0, verification: null, error }) as HistoryEntry;

function failure(error: object, lang: Lang) {
  render(
    <Stage lang={lang}>
      <PastPanel entry={failedRun(error)} now={6000} onReset={vi.fn()} onError={vi.fn()} />
    </Stage>,
  );
  return screen.getByRole("status").textContent;
}

it("says why a past conversion failed in the user's language", () => {
  const error = {
    kind: "write-failed",
    message: "Failed while writing 'C:\\data\\orders.parquet': There is not enough space on the disk. (os error 112)",
    fields: { path: "C:\\data\\orders.parquet", detail: "There is not enough space on the disk. (os error 112)", detailTag: "foreign" },
  };
  const said = failure(error, "ar");
  expect(said).toBe(errorBody(makeTranslator("ar"), error));
  expect(said).not.toBe(error.message);
});

it.each([
  ["write-failed", "en"],
  ["write-failed", "ar"],
  ["excel-row-limit", "en"],
  ["verify-mismatch", "en"],
] as const)("names a %s an earlier version stored without its parts, not in the engine's words, in %s", (kind, lang) => {
  const said = failure({ kind, message: "Failed while writing 'C:\\data\\orders.parquet': os error 112" }, lang);
  expect(said).toBe(errorTitle(makeTranslator(lang), kind));
});

it("copies a past conversion without its folder", async () => {
  const writeText = vi.fn((_text: string) => Promise.resolve());
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  render(<PastPanel entry={entry} now={6000} onReset={vi.fn()} onError={vi.fn()} />);
  const button = await screen.findByRole("button", { name: "Copy summary" });
  await act(async () => {});
  await act(async () => {
    fireEvent.click(button);
  });
  expect(writeText.mock.calls[0][0].split("\n")).toEqual([
    "orders.parquet, from orders.csv",
    "2.0 KB → 1.0 KB · 5 seconds",
    "Check: rows and columns checked by reading the file back",
    "Options: codec: zstd",
    "Iqleb 0.6.2",
  ]);
});

it("says how many files of a run were converted when some failed, before the first failure", () => {
  const failed = { ...entry, status: "failed" as const, inputCount: 42, outputCount: 41, failedCount: 1, error: { kind: "source-missing", message: "", fields: { file: "a.csv", folder: "D:\\shoot" } } };
  const reason = "a.csv is no longer in D:\\shoot. It may have been moved, renamed or deleted.";
  const { rerender } = render(<PastPanel entry={failed} now={6000} onReset={vi.fn()} onError={vi.fn()} />);
  expect(screen.getByRole("status").textContent).toBe(`41 of 42 converted · ${reason}`);
  rerender(<PastPanel entry={{ ...failed, outputCount: 0, failedCount: 42 }} now={6000} onReset={vi.fn()} onError={vi.fn()} />);
  expect(screen.getByRole("status").textContent).toBe(reason);
});
