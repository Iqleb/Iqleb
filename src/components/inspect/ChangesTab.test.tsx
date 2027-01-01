import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { beforeConvert, whatChanged } from "../../beforeConvert";
import { BetaNoticeContext } from "../../hooks/useBetaNotice";
import { makeTranslator } from "../../i18n";
import type { DesktopInspection, NoteDetail } from "../../ipc.generated";
import { NO_DIALECT } from "../../state";
import { InspectShell } from "../../testing/inspectShell";
import { inspection } from "../../testing/inspection";
import { PHASES, filePanel, outcome } from "../../testing/stagePanels";

const t = makeTranslator("en");

afterEach(cleanup);

const detected = { delimiter: ",", delimiterSource: "default", encoding: "windows-1252", encodingSource: "detected" } as const;
const FIXTURES: Record<string, Partial<DesktopInspection>> = {
  none: {},
  one: { suggestedDelimiter: ";" },
  three: { looksNonTabular: true, textReading: detected, suggestedDelimiter: ";" },
};
const note = (kind: NoteDetail["kind"], columns: string[] = []): NoteDetail => ({ kind, key: null, columns, count: 4 });
const FOUND: Record<string, NoteDetail[]> = {
  none: [],
  one: [note("typeRecovery", ["price"])],
  three: [note("typeRecovery", ["price"]), note("emptyObjects", ["meta"]), note("colorProfileDropped")],
};

const info = (over: Partial<DesktopInspection>) => inspection({ rowCount: 2, fileBytes: 2048, ...over });
const panel = () => screen.getByRole("complementary", { name: t("inspector") });
const tab = () => within(panel()).getAllByRole("tab").find((item) => item.id.endsWith("-changes"))!;
const open = () => {
  const button = screen.getByRole("button", { name: t("inspect") });
  if (button.getAttribute("aria-pressed") !== "true") fireEvent.click(button);
  fireEvent.click(tab());
};
const titles = (root: Element) => [...root.querySelectorAll(".npop__list > li b")].map((title) => title.lastChild!.textContent);
const label = (count: number) => (count === 0 ? "Changes" : `Changes ${count}`);

describe("the Changes tab before converting", () => {
  it.each([
    ["none", 0],
    ["one", 1],
    ["three", 3],
  ] as const)("lists exactly the notices of the notice token, in its order, with its count: %s", (fixture, count) => {
    const phase = { ...PHASES.ready, info: info(FIXTURES[fixture]) };
    render(<InspectShell phase={phase}>{filePanel(phase)}</InspectShell>);
    const token = document.querySelector<HTMLElement>("button.ntoken");
    let inToken: (string | null)[] = [];
    if (token) {
      fireEvent.click(token);
      inToken = titles(screen.getByRole("dialog"));
    }
    expect(token ? Number(token.getAttribute("data-count")) : 0).toBe(count);
    open();
    expect(tab().textContent).toBe(label(count));
    expect(titles(panel())).toEqual(inToken);
    expect(titles(panel())).toEqual(beforeConvert({ info: phase.info, target: "parquet", allFrames: false }, t).map((notice) => notice.title));
    expect(within(panel()).queryByText(t("inspectNothingToNote")) !== null).toBe(count === 0);
    expect(within(panel()).queryByText(t("inspectNoChanges"))).toBeNull();
  });

  it("puts warnings first, each with its icon, a bold title and its body", () => {
    const pdf = inspection({
      format: "pdf",
      family: "document",
      textReading: null,
      pdf: { pages: 9, positionedText: 0, tables: 0, images: 0, imageFallbackPages: 0, textPreview: "", diagnostics: [] },
    });
    const phase = { ...PHASES.ready, info: pdf };
    render(<InspectShell phase={phase}>{filePanel(phase, {}, { target: "docx" })}</InspectShell>);
    open();
    const expected = beforeConvert({ info: pdf, target: "docx", allFrames: false }, t);
    expect(expected.length).toBeGreaterThan(0);
    const rows = [...panel().querySelectorAll(".npop__list > li")];
    expect(rows.map((row) => row.getAttribute("data-tone"))).toEqual(expected.map((notice) => (notice.tone === "loss" ? "loss" : "note")));
    expect(rows.map((row) => row.getAttribute("data-tone")).join().includes("note,loss")).toBe(false);
    rows.forEach((row, index) => {
      expect(row.querySelector(".icon")!.className).toContain(expected[index].tone === "loss" ? "alert-triangle" : "info-circle");
      expect(row.querySelector("b")!.lastChild!.textContent).toBe(expected[index].title);
      if (expected[index].body) expect(row.textContent).toContain(expected[index].body);
    });
  });

  it("runs the action a notice carries and keeps focus in the panel", () => {
    const applyDialect = vi.fn();
    const phase = { ...PHASES.ready, info: info(FIXTURES.one) };
    render(<InspectShell phase={phase}>{filePanel(phase, {}, { applyDialect })}</InspectShell>);
    open();
    fireEvent.click(within(panel()).getByRole("button", { name: t("noticeSeparatorAction", { name: t("separatorCommas") }) }));
    expect(applyDialect).toHaveBeenCalledWith({ ...NO_DIALECT, delimiter: "," });
    expect(document.activeElement).toBe(tab());
  });

  it("marks a beta notice as seen from its Got it action", () => {
    const markSeen = vi.fn();
    const phase = { ...PHASES.ready, info: inspection({ format: "pptx", family: "presentation", presentation: { slides: 3, hiddenSlides: [], unsupported: [] } as unknown as DesktopInspection["presentation"] }) };
    render(
      <BetaNoticeContext.Provider value={{ seen: [], markSeen }}>
        <InspectShell phase={phase}>{filePanel(phase, {}, { target: "pdf" })}</InspectShell>
      </BetaNoticeContext.Provider>,
    );
    open();
    const gotIt = within(panel()).queryByRole("button", { name: t("betaNoticeDismiss") });
    expect(gotIt).toBeTruthy();
    fireEvent.click(gotIt!);
    expect(markSeen).toHaveBeenCalledTimes(1);
  });

  it("carries no action while the conversion runs", () => {
    const phase = { ...PHASES.converting, info: info(FIXTURES.three) };
    render(<InspectShell phase={phase}>{filePanel(phase)}</InspectShell>);
    open();
    expect(tab().textContent).toBe("Changes 3");
    expect(panel().querySelectorAll("button.npop__action")).toHaveLength(0);
  });
});

describe("the Changes tab once done", () => {
  it.each([
    ["none", 0],
    ["one", 1],
    ["three", 3],
  ] as const)("lists what the conversion reported, in the order of the What changed line: %s", (fixture, count) => {
    const phase = { ...PHASES.done, outcome: { ...outcome, noteDetails: FOUND[fixture] } };
    render(<InspectShell phase={phase}>{filePanel(phase)}</InspectShell>);
    const expected = whatChanged({ info: phase.info, target: "parquet", allFrames: false }, phase.outcome, t).map((message) => message.title);
    expect(expected).toHaveLength(count);
    const line = screen.queryByRole("note", { name: t("changedTitle") });
    expect(line === null).toBe(count === 0);
    if (line) expect(line.querySelector(".nline__title")!.textContent).toBe(expected[0]);
    open();
    expect(tab().textContent).toBe(label(count));
    expect(titles(panel())).toEqual(expected);
    expect(within(panel()).queryByText(t("inspectNoChanges")) !== null).toBe(count === 0);
    expect(within(panel()).queryByText(t("inspectNothingToNote"))).toBeNull();
  });
});
