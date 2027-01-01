import { act, cleanup, fireEvent, render } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { LANGS, type Lang } from "../../i18n";
import { folderPlan, ok, ready, running } from "../../testing/folderPlan";
import { inspection } from "../../testing/inspection";
import { PHASES, Stage, filePanel } from "../../testing/stagePanels";
import { pictureInputs, type PlanPhase } from "../plan/model";
import { FanoutRun, type FanoutPhase } from "../stage/FanoutRun";

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const ONE_FILE = "Stops and removes the unfinished file. The original is untouched.";
const KEPT = "Files already converting finish and are kept. The rest are not started.";
const REMOVED = "Stops and removes the files this run added. The original is untouched.";

const RUN = { saveTo: null, finished: false, results: [], operationId: "op", cancelRequested: false };
const sheets: FanoutPhase = { ...RUN, name: "sheets", to: "csv", path: "/d/book.xlsx", info: inspection({ format: "xlsx" }), sheets: ["S1", "S2"] };
const frames = (over: object = {}): FanoutPhase => ({ ...RUN, name: "frames", to: "png", path: "/d/clip.gif", info: inspection({ format: "gif", family: "image" }), frames: ["1", "2"], ...over });
const fanout = (phase: FanoutPhase) => <FanoutRun phase={phase} onCancel={() => {}} onReset={() => {}} onError={() => {}} />;

const toPdf = (): PlanPhase => {
  const phase = ready((each) => ({ ...each, kinds: { ...each.kinds, jpeg: "pdf" }, combine: true }));
  return { ...phase, together: pictureInputs(phase) };
};
const tables = ["/d/shoot/a.csv", "/d/shoot/b.csv", "/d/shoot/c.csv"];

function cancelSays(node: ReactNode, lang: Lang = "en") {
  render(<Stage lang={lang}>{node}</Stage>);
  const button = document.querySelector<HTMLElement>('.bar [data-focus="progress"]')!;
  fireEvent.mouseEnter(button.parentElement!);
  act(() => void vi.advanceTimersByTime(1000));
  const said = button.getAttribute("aria-description");
  expect(document.querySelector(".tooltip")!.textContent).toBe(said);
  return said;
}

describe("what Cancel says it does", () => {
  it.each([
    ["one file", filePanel(PHASES.converting), ONE_FILE],
    ["a folder plan", folderPlan(running(ready(), [ok(tables[0])])), KEPT],
    ["a folder plan whose pictures become one PDF, before the PDF starts", folderPlan(running(toPdf(), [ok(tables[0])])), KEPT],
    ["a folder plan that only has its one PDF left to write", folderPlan(running(toPdf(), tables.map((path) => ok(path)))), ONE_FILE],
    ["a second try of only the one PDF", folderPlan({ ...running(toPdf(), []), kept: tables.map((path) => ok(path)) }), ONE_FILE],
    ["every sheet of a workbook", fanout(sheets), KEPT],
    ["every frame of a picture", fanout(frames()), KEPT],
    ["every slide of a deck", fanout(frames({ slides: true })), REMOVED],
    ["every slide of a deck, keeping what was written", fanout(frames({ slides: true, keepPartial: true })), KEPT],
    ["every font of a collection", fanout(frames({ members: true })), REMOVED],
    ["every font of a collection, keeping what was written", fanout(frames({ members: true, keepPartial: true })), KEPT],
  ])("%s", (_, node, text) => {
    expect(cancelSays(node)).toBe(text);
  });

  it.each([
    ["en", "added"],
    ["ar", "أضافها"],
    ["es", "añadió"],
    ["fr", "ajoutés"],
  ] as [Lang, string][])("promises in %s to remove only the files it added, because one that replaced an older file stays", (lang, added) => {
    expect(cancelSays(fanout(frames({ slides: true })), lang)).toContain(added);
  });

  it("differs between the three kinds of run in every language", () => {
    for (const { code } of LANGS) {
      const texts = [filePanel(PHASES.converting, { lang: code }), fanout(sheets), fanout(frames({ slides: true }))].map((node) => {
        const text = cancelSays(node, code);
        cleanup();
        return text;
      });
      expect(new Set(texts).size, code).toBe(3);
    }
  });
});
