import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type Phase } from "../../state";
import type { ConvertOutcome, DesktopInspection } from "../../ipc.generated";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const column = (name: string) => ({ name, type: "string", arrowType: "Utf8" }) as DesktopInspection["columns"][number];

const source = inspection({ columns: [column("city")], rowCount: 2, sample: [["Homs"], ["Aleppo"]], fileBytes: 2048 });

const result = {
  ...source,
  format: "parquet",
  columns: [column("town")],
  sample: [["Homs, read back"], ["Aleppo, read back"]],
  fileBytes: 1024,
} as DesktopInspection;

const outcome: ConvertOutcome = {
  rows: 2,
  inputBytes: 2048,
  outputBytes: 1024,
  outputPath: "/d/orders.parquet",
  verification: "counts",
  durationMs: 5000,
};

type Done = Extract<Phase, { name: "done" }>;

function show(readBack: Done["readBack"], overrides: Partial<Done> = {}) {
  const phase: Done = { name: "done", path: "/d/orders.csv", info: source, to: "parquet", outcome, elapsedMs: 5000, readBack, ...overrides };
  render(
    filePanel(phase),
  );
  return document.querySelector("section.filestage")!;
}

const caption = () => document.querySelector(".data__caption")?.textContent;
const proofParts = () => [...document.querySelectorAll(".bar__proof > span")].map((span) => span.textContent);
const summaryTitle = () => screen.getByRole("button", { name: "Copy summary" }).getAttribute("aria-description");

describe("done face, read-back preview", () => {
  it("says in the bar that an older file was replaced", () => {
    show(undefined, { outcome: { ...outcome, replaced: true } });
    expect(proofParts()).toContain("the older file was replaced");
  });

  it("shows the result as it was read back from the file, with the result's facts in the header", () => {
    const stage = show(result);
    expect(stage.getAttribute("data-readback")).toBe("file");
    expect(screen.getByRole("region", { name: "First rows of orders.parquet, read back from the file" })).toBeTruthy();
    expect(stage.textContent).toContain("Homs, read back");
    expect(stage.textContent).toContain("town");
    expect(caption()).toBe("First 2 rows, read back from the file");
    const header = document.querySelector(".filehead")!.textContent!;
    expect(header).toContain("Parquet");
    expect(header).toContain("1.0 KB");
    expect(header).toContain("from orders.csv, 2.0 KB");
    expect(header).not.toContain("2 rows");
  });

  it("falls back to the original, captioned in the past tense, when the result cannot be read back", () => {
    const stage = show(null);
    expect(stage.getAttribute("data-readback")).toBe("original");
    expect(screen.getByRole("region", { name: "Preview of orders.csv" })).toBeTruthy();
    expect(stage.textContent).toContain("Homs");
    expect(stage.textContent).not.toContain("read back");
    expect(caption()).toBe("The original, as it was read");
  });

  it("counts no rows for a film that cannot be read back", () => {
    show(null, { path: "/d/trip.mov", to: "mp4", outcome: { ...outcome, rows: 0, outputPath: "/d/trip.mp4" } });
    const header = document.querySelector(".filehead")!.textContent!;
    expect(header).toContain("MP4");
    expect(header).not.toContain("rows");
  });

  it("says the file is being checked, and shows no rows of the original, while the result is being read", () => {
    const stage = show(undefined);
    expect(stage.hasAttribute("data-readback")).toBe(false);
    const checking = document.querySelector("[data-checking]")!;
    expect(checking.textContent).toBe("Checking the file…");
    expect(stage.textContent).not.toContain("Homs");
    expect(stage.textContent).not.toContain("Showing all 2 rows");
    expect(screen.queryByRole("region", { name: "Preview of orders.csv" })).toBeNull();
  });

  it("captions a document that was read back", () => {
    const text = { ...result, format: "docx", family: "document", document: { textPreview: "Quarterly review", pages: 1 } };
    show(text as unknown as DesktopInspection, { to: "docx" });
    expect(screen.getByText("Quarterly review")).toBeTruthy();
    expect(caption()).toBe("Text and tables, read back from the file");
  });

  it("counts a read-back document's tables and pictures, and says the pictures are not shown", () => {
    const text = {
      ...result,
      format: "docx",
      family: "document",
      document: { textPreview: "Quarterly review", tables: 5, images: 3 },
    };
    const report = { pages: 12, fallbackPages: 0, fidelity: "reflowed-editable", diagnostics: [] };
    show(text as unknown as DesktopInspection, {
      to: "docx",
      outcome: { ...outcome, verification: "structural", document: report } as ConvertOutcome,
    });
    const header = document.querySelector(".filehead")!.textContent!;
    expect(header).toContain("5 tables");
    expect(header).toContain("3 pictures");
    expect([...document.querySelectorAll(".data__caption > span")].map((span) => span.textContent)).toEqual([
      "Text and tables, read back from the file",
      "pictures are counted, not shown",
    ]);
    expect(document.querySelector("[data-written]")!.textContent).toBe("All 12 pages written");
    expect(summaryTitle()).toBe("Copies the file, pages, size, time, checks and version");
  });

  const writtenOfScan = (to: string) => {
    const pdf = { pages: 12, positionedText: 4, tables: 0, images: 0, imageFallbackPages: 1, textPreview: "", diagnostics: [] };
    const scan = { ...source, format: "pdf", family: "document", columns: [], sample: [], pdf } as unknown as DesktopInspection;
    const report = { pages: 12, fallbackPages: 1, fidelity: "reflowed-editable", diagnostics: [] };
    show(null, { path: "/d/scan.pdf", info: scan, to, outcome: { ...outcome, rows: 0, document: report } as ConvertOutcome });
    return document.querySelector<HTMLElement>("[data-written]")!;
  };

  it.each([
    ["docx", "All 12 pages written"],
    ["pptx", "All 12 pages written"],
    ["markdown", "11 of 12 pages written"],
    ["html", "11 of 12 pages written"],
    ["epub", "11 of 12 pages written"],
    ["plain-text", "11 of 12 pages written"],
  ])("counts a scanned page as written in %s only when the file holds it", (to, written) => {
    expect(writtenOfScan(to).textContent).toBe(written);
  });

  it("states the duration of a read-back recording and lists the stream its header holds", () => {
    const sound = {
      ...result,
      format: "flac",
      family: "audio",
      columns: [],
      sample: [],
      audio: { container: "FLAC", codec: "FLAC", lossy: false, durationSeconds: 3871, sampleRate: 48000, channels: 2, bitDepth: 24, bitrateBps: null, tagCount: 6 },
    };
    show(sound as unknown as DesktopInspection, { to: "flac", outcome: { ...outcome, rows: 0, verification: null } });
    expect(proofParts()).toEqual(["All 1:04:31 written", "the original is unchanged"]);
    expect(caption()).toBe("From the new file’s header");
    expect([...document.querySelectorAll("table.grid tr")].map((row) => [...row.children].slice(1).map((cell) => cell.textContent))).toEqual([
      ["Stream", "Codec", "Sample rate", "Channels", "Length"],
      ["Audio 1", "FLAC 24-bit", "48 kHz", "Stereo", "1:04:31"],
    ]);
    expect(document.querySelector("table.grid tbody th")!.getAttribute("scope")).toBe("row");
    expect(document.querySelector(".sheet")).toBeNull();
    expect(summaryTitle()).toBe("Copies the file, duration, size, time, options and version");
  });

  it("leaves the first span out where nothing was counted", () => {
    show(null, { to: "pdf", outcome: { ...outcome, rows: 0, verification: null } });
    expect(proofParts()).toEqual(["The original is unchanged"]);
    expect(summaryTitle()).toBe("Copies the file, size, time, options and version");
  });

  it("counts a loss it stated before converting among the things to look at", () => {
    const gif = { ...source, format: "gif", family: "image", columns: [], sample: [], rowCount: null, image: { width: 8, height: 8, colorType: "RGB", frames: 3 } } as unknown as DesktopInspection;
    show(null, { info: gif, to: "png", outcome: { ...outcome, rows: 0, verification: null } });
    expect(document.querySelectorAll(".nline__title")).toHaveLength(1);
    expect(proofParts()).toEqual(["1 to look at", "the original is unchanged"]);
  });

  it("carries the proof row with the rows written and the check", () => {
    show(result);
    expect([...document.querySelectorAll(".bar__proof > span")].map((span) => span.textContent)).toEqual([
      "All 2 rows written",
      "rows and columns checked by reading the file back",
      "the original is unchanged",
    ]);
    expect(summaryTitle()).toBe("Copies the file, rows, size, time, options and version");
    expect(screen.getByRole("button", { name: "Convert again" })).toBeTruthy();
  });
});
