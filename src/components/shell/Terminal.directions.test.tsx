import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { errorTitle, makeTranslator, type Lang } from "../../i18n";
import { metaItems } from "../../stageFacts";
import { durationText, formatBytes } from "../../state";
import type { LogLine } from "../../terminalLog";
import { inspection } from "../../testing/inspection";
import { Terminal } from "./Terminal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve() }));

const error = { kind: "io", message: "", fields: {} };
const NAME = "تقرير (1).csv";
const OUTPUT = "تقرير (1).parquet";
const COMMAND = 'iqleb convert "/data/تقرير (1).csv" --to parquet';
const SENTENCE = "Parquet · بجانب الأصل";
const NOTICE = "تُركت 3 أعمدة.";
const INFO = inspection({ rowCount: 2, fileBytes: 2048 });

const LINES: LogLine[] = [
  { id: 1, kind: "opened", name: NAME, info: INFO },
  { id: 2, kind: "command", at: 0, text: COMMAND, sentence: SENTENCE },
  { id: 3, kind: "result", input: NAME, output: OUTPUT, outputPath: `/data/${OUTPUT}`, bytes: 40, durationMs: 5000, verified: true },
  { id: 4, kind: "command", at: 0, text: null, sentence: SENTENCE },
  { id: 5, kind: "notice", text: NOTICE },
  { id: 6, kind: "summary", name: NAME, ok: 1, total: 1, skipped: 0, notStarted: 0, durationMs: 5000 },
  { id: 7, kind: "failed", name: NAME, error },
  { id: 8, kind: "stopped", name: NAME },
];

function show(lang: Lang, lines: readonly LogLine[] = LINES) {
  const props = { onHide: vi.fn(), onError: vi.fn() };
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <Terminal lines={lines} {...props} />
    </I18nContext.Provider>,
  );
  return [...document.querySelectorAll(".term .ln")];
}

afterEach(cleanup);

describe("the direction of the parts of a terminal line", () => {
  it.each<[Lang, "ltr" | "rtl"]>([
    ["en", "ltr"],
    ["ar", "rtl"],
  ])("in %s a name takes its own direction, a command reads left to right and every fact and phrase reads %s", (lang, dir) => {
    const t = makeTranslator(lang);
    const seconds = durationText(5000, t);
    const parts = show(lang).map((line) => [...line.querySelectorAll("bdi")].map((part) => [part.textContent, part.getAttribute("dir")]));
    expect(parts).toEqual([
      [[t("terminalOpened"), dir], [NAME, null], ...metaItems(INFO, t).map((fact) => [fact, dir])],
      [[COMMAND, "ltr"]],
      [[NAME, null], [OUTPUT, null], [formatBytes(40, lang), dir], [seconds, dir]],
      [[SENTENCE, dir]],
      [[NOTICE, dir]],
      [[NAME, null], [t("terminalSummary", { done: 1, count: 1 }), dir], [seconds, dir]],
      [[NAME, null], [errorTitle(t, error.kind), dir]],
      [[NAME, null], [t("terminalStopped"), dir]],
    ]);
  });

  it("draws the empty log's sentence in the language's direction", () => {
    const [line] = show("ar", []);
    expect(line.querySelector("bdi[dir=rtl]")!.textContent).toBe(makeTranslator("ar")("terminalEmpty"));
  });

  it("leaves nothing but separators, the time and Copy outside a part", () => {
    for (const line of show("ar")) {
      line.querySelectorAll("bdi, .term__time, .cmd > button").forEach((part) => part.remove());
      expect(line.textContent).toMatch(/^[ ·→:›✓]*$/);
    }
  });
});
