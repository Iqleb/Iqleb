import { cleanup, render } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => new Promise(() => {}) }));

import { FanoutRun, type FanoutPhase } from "./components/stage/FanoutRun";
import { planItems, type PlanPhase } from "./components/plan/model";
import type { Runs } from "./components/AppShell";
import { LANGS, makeTranslator, type Lang } from "./i18n";
import type { AppError, BatchFileOutcome } from "./ipc.generated";
import type { Phase } from "./state";
import { cancelled, folderPlan, ok, ready, running } from "./testing/folderPlan";
import { InspectShell } from "./testing/inspectShell";
import { heard } from "./testing/liveRegions";
import { historyEntry } from "./testing/sessionFixtures";
import { PHASES, filePanel, sheetsPhase } from "./testing/stagePanels";

afterEach(cleanup);

type FileOpen = Extract<Phase, { name: "ready" | "converting" | "done" }>;

const WRITE_FAILED: AppError = { kind: "output-missing", message: "m", fields: { file: "orders.parquet", folder: "/d/out" } };
const NO_FOLDER: AppError = { kind: "output-folder-missing", message: "", fields: { path: "/gone" } };

const file = (phase: FileOpen, error: AppError | null = null, lang: Lang = "en") => (
  <InspectShell phase={phase} lang={lang} error={error}>
    {filePanel(phase, { lang, error })}
  </InspectShell>
);
const plan = (phase: PlanPhase, error: AppError | null = null) => (
  <InspectShell phase={phase} error={error}>
    {folderPlan(phase, undefined, { error })}
  </InspectShell>
);
const fanout = (phase: FanoutPhase) => (
  <InspectShell phase={phase}>
    <FanoutRun phase={phase} onCancel={() => {}} onReset={() => {}} onError={() => {}} />
  </InspectShell>
);

function heardAt(steps: ReactNode[]): string[][] {
  const { rerender } = render(steps[0]);
  return steps.slice(1).map((step) => heard(() => rerender(step)));
}

const converting = (percent: number): FileOpen => ({ ...PHASES.converting, percent });
const { readBack: _, ...checking } = PHASES.done;

describe("one file says each event of its run through one live region", () => {
  it("its start and its end, again for a second run of the same file", () => {
    const once = [["Converting orders.csv"], ["Converted orders.csv to Parquet."], [], []];
    const run = [converting(0), checking, PHASES.done, PHASES.ready].map((phase) => file(phase));
    expect(heardAt([file(PHASES.ready), ...run, ...run])).toEqual([...once, ...once]);
  });

  it("its stop", () => {
    expect(heardAt([file(converting(10)), file(PHASES.stopped)])).toEqual([["Stopped. No new file was saved; the original is unchanged."]]);
  });

  it("its failure, as the alert on the bar", () => {
    const [said] = heardAt([file(converting(10)), file(PHASES.failed, WRITE_FAILED)]);
    expect(said).toEqual([document.querySelector(".bar [role=alert]")!.textContent]);
  });
});

describe("one file that was opened", () => {
  const start = <InspectShell phase={{ name: "idle" }} />;
  const reading = (path: string) => <InspectShell phase={{ name: "inspecting", path }} />;
  const other: FileOpen = { ...PHASES.ready, path: "/d/other.csv" };
  const prose: FileOpen = { ...PHASES.ready, info: { ...PHASES.ready.info, looksNonTabular: true } };
  const past = <InspectShell phase={{ name: "past", entry: historyEntry({ inputs: ["/d/orders.csv"] }) }} />;

  it("is said by its name once it is read", () => {
    expect(heardAt([start, reading("/d/orders.csv"), file(PHASES.ready)])).toEqual([[], ["Opened orders.csv"]]);
    cleanup();
    expect(heardAt([file(other), reading("/d/orders.csv"), file(PHASES.ready)])).toEqual([[], ["Opened orders.csv"]]);
  });

  it("is said before the titles of its notices", () => {
    const [, said] = heardAt([start, reading("/d/orders.csv"), file(prose)]);
    expect(said).toEqual(["Opened orders.csv", "This may not be a table"]);
  });

  it("stays said when the app reads it another way at once, and goes with the file", () => {
    const texts = () => [...document.querySelectorAll(".frame > p[aria-live]")].flatMap((region) => region.textContent || []);
    const { rerender } = render(start);
    for (const step of [reading("/d/orders.csv"), file(PHASES.ready), reading("/d/orders.csv"), file(prose)]) rerender(step);
    expect(texts()).toEqual(["Opened orders.csv", "This may not be a table"]);
    rerender(start);
    expect(texts()).toEqual([]);
  });

  it("is said when it was the first of several files and is opened alone", () => {
    const several = ready((phase) => ({ ...phase, root: null }));
    const first = several.plan.files[0].path;
    const run = <InspectShell phase={{ name: "past", entry: historyEntry({ inputs: [first, "/d/b.csv"] }) }} />;
    for (const before of [plan(several), run]) {
      expect(heardAt([before, reading(first), file({ ...PHASES.ready, path: first })])[1]).toHaveLength(1);
      cleanup();
    }
  });

  it("is not said when the same file is read another way, is converted again or comes from the list, also while another one is read", () => {
    expect(heardAt([file(PHASES.ready), reading("/d/orders.csv"), file({ ...PHASES.ready })])).toEqual([[], []]);
    cleanup();
    expect(heardAt([past, reading("/d/orders.csv"), file(PHASES.ready)])).toEqual([[], []]);
    cleanup();
    expect(heardAt([file(other), file(PHASES.ready)])).toEqual([[]]);
    cleanup();
    expect(heardAt([file(other), reading("/d/third.csv"), file(PHASES.ready)])).toEqual([[], []]);
  });

  it("is said when a text option made it readable", () => {
    const unread = <InspectShell phase={{ name: "unread", path: "/d/orders.csv", sheet: null }} />;
    expect(heardAt([unread, reading("/d/orders.csv"), file(PHASES.ready)])).toEqual([[], ["Opened orders.csv"]]);
  });
});

describe("progress", () => {
  it.each(LANGS.map(({ code }) => code))("is said at 25, 50 and 75 percent and shown at every percent (%s)", (lang) => {
    const t = makeTranslator(lang);
    const percents = Array.from({ length: 101 }, (_, percent) => percent);
    const clock = vi.spyOn(Date, "now").mockReturnValue(0);
    const { rerender } = render(file(converting(0), null, lang));
    const shown = new Set<string>();
    const said = percents.flatMap((percent) => {
      const now = heard(() => rerender(file(converting(percent), null, lang)));
      shown.add(document.querySelector(".bar__figures")!.textContent!);
      return now;
    });
    expect(said).toEqual([25, 50, 75].map((percent) => t("percentShown", { percent })));
    expect([...shown]).toEqual(percents.map((percent) => t("percentShown", { percent })));
    clock.mockRestore();
  });

  it("is not said again when the running conversion comes back on screen", () => {
    const other = { ...PHASES.ready, path: "/d/other.csv" };
    expect(heardAt([file(converting(60)), file(other), file(converting(60)), file(converting(70)), file(converting(80))])).toEqual([[], [], [], ["75%"]]);
  });
});

describe("a folder run says each event through one live region", () => {
  const inputs = planItems(ready()).map((item) => item.input);
  const failing = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "invalid-data", message: "", fields: {} } });
  const start = running(ready(), []);

  it.each([
    ["its end", inputs.map((input) => ok(input)), "Converted 5 of 5 files"],
    ["its stop", [ok(inputs[0]), ok(inputs[1]), ...inputs.slice(2).map(cancelled)], "Stopped after 2 of 5 files"],
    ["the files that failed", [failing(inputs[0]), failing(inputs[1]), ...inputs.slice(2).map((input) => ok(input))], "Converted 3 of 5 files · 2 files failed"],
    ["a stop after a failure", [failing(inputs[0]), ok(inputs[1]), ...inputs.slice(2).map(cancelled)], "Stopped after 2 of 5 files · 1 file failed"],
  ])("%s", (_, results, said) => {
    expect(heardAt([plan(ready()), plan(start), plan({ ...start, finished: true, results })])).toEqual([["Converting shoot"], [said]]);
  });

  it("the files done at 25, 50 and 75 percent at most", () => {
    const steps = inputs.map((_, count) => plan({ ...start, results: inputs.slice(0, count + 1).map((input) => ok(input)) }));
    expect(heardAt([plan(start), ...steps])).toEqual([[], ["25%"], ["50%"], ["75%"], []]);
  });

  it("a refusal before any file, as the alert on the bar, and not the end of the run before it", () => {
    const before = { ...start, finished: true, results: [failing(inputs[0]), ...inputs.slice(1).map((input) => ok(input))] };
    const again = { ...before, finished: false, results: [], kept: before.results.slice(1), operationId: "op-2" };
    const said = heardAt([plan(before), plan(again), plan(before, NO_FOLDER)]);
    expect(said).toEqual([["Converting shoot"], [document.querySelector(".bar [role=alert]")!.textContent]]);
  });
});

describe("a run of every sheet or frame says each event through one live region", () => {
  const failing = (input: string): BatchFileOutcome => ({ index: 1, input, ok: false, error: { kind: "invalid-data", message: "", fields: {} } });

  it.each([
    ["its end", [ok("S1"), { ...ok("S2"), index: 1 }], "2 of 2 sheets converted"],
    ["its stop", [ok("S1"), { ...cancelled("S2"), index: 1 }], "1 of 2 sheets converted · Stopped"],
    ["the sheets that failed", [ok("S1"), failing("S2")], "1 of 2 sheets converted · 1 failed"],
  ])("%s", (_, results, said) => {
    expect(heardAt([fanout(sheetsPhase()), fanout(sheetsPhase(results))])).toEqual([[said]]);
  });

  it("its start", () => {
    const opened: Phase = { ...PHASES.ready, path: "/d/book.xlsx" };
    expect(heardAt([<InspectShell phase={opened} />, fanout(sheetsPhase())])).toEqual([["Converting book.xlsx"]]);
  });
});

describe("another conversion on screen", () => {
  it("does not say an end that belongs to a second conversion of the same file", () => {
    const runs = (selected: string): Runs => ({
      rows: ["a", "b"].map((id) => ({ id, name: "orders.csv", to: "parquet", status: id === "a" ? "converting" : "done", failures: false, at: 1, selected: id === selected, conversionId: id, entry: null })),
      openId: selected,
      now: 1,
      open: false,
      onToggle: () => {},
      onSelect: () => {},
      onClear: () => Promise.resolve(true),
    });
    const show = (selected: string, phase: FileOpen) => (
      <InspectShell phase={phase} runs={runs(selected)}>
        {filePanel(phase)}
      </InspectShell>
    );
    expect(heardAt([show("a", converting(10)), show("b", PHASES.done), show("a", converting(10))])).toEqual([[], []]);
  });

  it("does not open a folder again when a file read over it fails", () => {
    const open = ready();
    const reading = <InspectShell phase={{ name: "inspecting", path: "/d/broken.csv" }} />;
    expect(heardAt([plan(open), reading, plan(open)])).toEqual([[], []]);
  });
});
