import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { FilePanel } from "./FilePanel";
import { BetaNoticeContext } from "../../hooks/useBetaNotice";
import { BETA_TARGETS } from "../../formats";
import type { ConvertOutcome, DesktopInspection } from "../../ipc.generated";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

const originalCsv = BETA_TARGETS.csv;

afterEach(() => {
  cleanup();
  BETA_TARGETS.csv = originalCsv;
});

const noop = () => {};

const info: DesktopInspection = inspection({ rowCount: 2, statsScope: { source: "scan", rows: 2, complete: true } });

const outcome: ConvertOutcome = {
  rows: 2,
  inputBytes: 10,
  outputBytes: 5,
  outputPath: "out/report.parquet",
  durationMs: 1,
  document: null,
};

function renderPanel(
  phase: Parameters<typeof FilePanel>[0]["phase"],
  seen: string[] = [],
  markSeen: (routes: string[]) => void = noop,
  onConvert: () => void = noop,
  error: Parameters<typeof FilePanel>[0]["error"] = null,
) {
  return render(
    <BetaNoticeContext.Provider value={{ seen, markSeen }}>
      {filePanel(phase, {}, { onConvert, error, onAgain: undefined })}
    </BetaNoticeContext.Provider>,
  );
}

const ready = { name: "ready", path: "report.csv", info, sheet: null } as const;

describe("FilePanel beta routes", () => {
  it("shows no badge, label or notice for a stable route", () => {
    BETA_TARGETS.csv = [];
    renderPanel(ready);
    fireEvent.click(screen.getByRole("button", { name: /^Convert to: / }));
    expect(screen.getAllByRole("option").length).toBeGreaterThan(0);
    expect(screen.queryByRole("option", { name: /beta/i })).toBeNull();
    expect(screen.queryByText(/beta route/i)).toBeNull();
  });

  it("labels only the beta entry in the target picker", () => {
    BETA_TARGETS.csv = ["parquet"];
    renderPanel(ready);
    fireEvent.click(screen.getByRole("button", { name: /^Convert to: / }));
    expect(screen.getByRole("option", { name: "Parquet (beta)" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "JSON" })).toBeTruthy();
  });

  it("raises the one-time notice for an unseen route and hides it once seen", () => {
    BETA_TARGETS.csv = ["parquet"];
    const first = renderPanel(ready);
    expect(screen.getByText("Beta route: check the result")).toBeTruthy();
    first.unmount();
    renderPanel(ready, ["csv>parquet"]);
    expect(screen.queryByText("Beta route", { exact: false })).toBeNull();
  });

  it("records the route as seen when Convert is pressed", () => {
    BETA_TARGETS.csv = ["parquet"];
    const markSeen = vi.fn();
    const onConvert = vi.fn();
    renderPanel(ready, [], markSeen, onConvert);
    fireEvent.click(screen.getByRole("button", { name: "Convert" }));
    expect(markSeen).toHaveBeenCalledWith(["csv>parquet"]);
    expect(onConvert).toHaveBeenCalledTimes(1);
  });

  it("records only the route whose Got it is pressed, without converting", () => {
    BETA_TARGETS.csv = ["parquet"];
    const markSeen = vi.fn();
    const onConvert = vi.fn();
    renderPanel(ready, [], markSeen, onConvert);
    fireEvent.click(screen.getByRole("button", { name: /^Before you convert/ }));
    fireEvent.click(screen.getByRole("button", { name: "Got it" }));
    expect(markSeen).toHaveBeenCalledTimes(1);
    expect(markSeen).toHaveBeenCalledWith(["csv>parquet"]);
    expect(onConvert).not.toHaveBeenCalled();
  });

  it("keeps the beta note for next time when Convert is pressed before it was shown", () => {
    BETA_TARGETS.csv = ["parquet"];
    const markSeen = vi.fn();
    const onConvert = vi.fn();
    renderPanel({ ...ready, info: { ...info, suggestedDelimiter: ";" } }, [], markSeen, onConvert);
    fireEvent.click(screen.getByRole("button", { name: "Convert" }));
    expect(onConvert).toHaveBeenCalledTimes(1);
    expect(markSeen).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /^Before you convert: .+, 1 more$/ }));
    expect(screen.getByText("Beta route: check the result")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Convert" }));
    expect(markSeen).toHaveBeenCalledWith(["csv>parquet"]);
  });

  it("records the route on Try again only once the beta note was shown", () => {
    BETA_TARGETS.csv = ["parquet"];
    const markSeen = vi.fn();
    renderPanel(ready, [], markSeen, noop, { kind: "write-failed", message: "disk full", fields: {} });
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(markSeen).toHaveBeenCalledWith(["csv>parquet"]);
  });

  it("marks a finished beta route once, after what the bar says was written", () => {
    const done = { name: "done", path: "report.csv", info, to: "parquet", outcome } as const;
    const stable = renderPanel(done);
    expect(document.querySelector(".badge")).toBeNull();
    stable.unmount();
    BETA_TARGETS.csv = ["parquet"];
    renderPanel(done);
    expect(document.querySelectorAll(".badge")).toHaveLength(1);
    expect(document.querySelector(".badge")!.textContent).toContain("Beta");
    expect(document.querySelector(".badge")!.previousElementSibling!.textContent).toBe("Converted to Parquet");
  });
});
