import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState, type ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ copyText: vi.fn(() => Promise.resolve(true)) }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));
vi.mock("./clipboard", () => ({ copyText: mocks.copyText }));

import { SKIP, openPlan, type PlanPhase } from "./components/plan/model";
import { kindName } from "./components/plan/PlanTable";
import { FanoutRun } from "./components/stage/FanoutRun";
import { RemovedNotice } from "./components/stage/RemovedNotice";
import { makeTranslator, type Lang } from "./i18n";
import type { AppError, BatchFileOutcome, FolderPlan } from "./ipc.generated";
import type { RunRow } from "./sessions/runRows";
import { NO_DIALECT, type Phase } from "./state";
import { PLAN, cancelled, folderPlan, ok, ready, running } from "./testing/folderPlan";
import { inspection } from "./testing/inspection";
import { InspectShell } from "./testing/inspectShell";
import { historyEntry } from "./testing/sessionFixtures";
import { PHASES, filePanel, pastPanel, sheetsPhase } from "./testing/stagePanels";
import { columns, readyPhase, tableStage, typedTable } from "./testing/tableViews";

afterEach(cleanup);

type FileOpen = Extract<Phase, { name: "ready" | "converting" | "done" }>;

const said = () => document.querySelector(".frame > p[aria-live]:not([data-opened-file], [data-drag-heading])")!.textContent;
const tr = (lang: Lang) => makeTranslator(lang);
const CSV = { format: "csv", family: "tabular" } as const;
const WRITE_FAILED: AppError = { kind: "output-missing", message: "m", fields: { file: "orders.parquet", folder: "/d/out" } };
const EMPTY: FolderPlan = { root: "/d/empty", files: [] };
const ALL_SKIPPED = ready((phase) => ({ ...phase, kinds: { csv: SKIP, jpeg: SKIP } }));
const RESULTS = PLAN.files.filter((file) => file.format).map((file) => ok(file.path));
const failing = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "invalid-data", message: "", fields: {} } });

function shell(lang: Lang, phase: Phase, children?: ReactNode, error: AppError | null = null) {
  return (
    <InspectShell phase={phase} lang={lang} error={error}>
      {children}
    </InspectShell>
  );
}

const file = (lang: Lang, phase: FileOpen, error: AppError | null = null) => shell(lang, phase, filePanel(phase, { lang, error }), error);
const plan = (lang: Lang, phase: PlanPhase) => shell(lang, phase, folderPlan(phase));
const sheets = (lang: Lang, results?: BatchFileOutcome[]) => {
  const phase = sheetsPhase(results);
  return shell(lang, phase, <FanoutRun phase={phase} onCancel={() => {}} onReset={() => {}} onError={() => {}} />);
};

function walk(steps: (() => ReactNode)[]) {
  const { rerender } = render(steps[0]());
  for (const step of steps.slice(1)) rerender(step());
}

function Removable({ lang }: { lang: Lang }) {
  const [removed, setRemoved] = useState<{ name: string } | null>(null);
  return (
    <InspectShell phase={PHASES.done} lang={lang} remove={() => setRemoved({ name: "orders.csv" })}>
      {filePanel(PHASES.done, { lang })}
      <RemovedNotice removed={removed} />
    </InspectShell>
  );
}

const more = (lang: Lang) => fireEvent.click(screen.getByRole("button", { name: tr(lang)("more") }));
const pick = (lang: Lang, key: "copyFileName" | "removeFromList") => fireEvent.click(screen.getByRole("menuitem", { name: tr(lang)(key) }));
const kindSelect = (lang: Lang) => screen.getByRole("combobox", { name: tr(lang)("planWhatKind", { kind: kindName(CSV, tr(lang)) }) });
const tickCsv = (lang: Lang) => fireEvent.click(screen.getByRole("checkbox", { name: tr(lang)("planSelectKind", { kind: kindName(CSV, tr(lang)) }) }));
const bulk = (lang: Lang) => within(screen.getByRole("group", { name: tr(lang)("planSelection") }));
const typeButton = () => document.querySelector<HTMLElement>(".data__typebtn")!;
const corner = () => document.querySelector<HTMLElement>(".data__corner")!;
const radios = () => within(screen.getByRole("menu")).getAllByRole("menuitemradio");
const PRICE_AS_TEXT = typedTable("csv", { columns: columns(["price", "string"], ["day", "date"], ["note", "string"]) });

function Table({ lang, allText }: { lang: Lang; allText: boolean }) {
  const [info, setInfo] = useState(typedTable());
  return tableStage(
    readyPhase(info),
    {
      dialect: { ...NO_DIALECT, allStrings: allText },
      columnTypesTouched: true,
      types: { hand: [], guessed: [{ name: "price", type: "float" }, { name: "day", type: "date" }, { name: "note", type: "string" }], onColumn: () => setInfo(PRICE_AS_TEXT), onAll: vi.fn(), onGuess: vi.fn() },
    },
    lang,
  );
}

const table = (lang: Lang, allText = false) => render(<Table lang={lang} allText={allText} />);

type Row = { action: string; run: (lang: Lang) => void | Promise<void>; en: string; ar: string };

const ROWS: Row[] = [
  {
    action: "a conversion starts",
    run: (lang) => walk([() => file(lang, PHASES.ready), () => file(lang, PHASES.converting)]),
    en: "Converting orders.csv",
    ar: "جارٍ تحويل ⁨orders.csv⁩",
  },
  {
    action: "a conversion passes a quarter",
    run: (lang) => walk([() => file(lang, PHASES.converting), () => file(lang, { ...PHASES.converting, percent: 31 })]),
    en: "25%",
    ar: "25%",
  },
  {
    action: "a conversion finishes on screen",
    run: (lang) => walk([() => file(lang, PHASES.ready), () => file(lang, PHASES.converting), () => file(lang, PHASES.done)]),
    en: "Converted orders.csv to Parquet.",
    ar: "حُوِّل ⁨orders.csv⁩ إلى ⁨Parquet⁩.",
  },
  {
    action: "a conversion is stopped",
    run: (lang) => walk([() => file(lang, PHASES.converting), () => file(lang, PHASES.stopped)]),
    en: "Stopped. No new file was saved; the original is unchanged.",
    ar: "أُوقف التحويل. لم يُحفظ أي ملف جديد؛ الأصل لم يتغيّر.",
  },
  {
    action: "a folder opens as a plan",
    run: (lang) => walk([() => shell(lang, { name: "idle" }), () => plan(lang, ready())]),
    en: "Opened shoot: 7 files, 76 B, 5 to convert, 2 skipped",
    ar: "فُتح ⁨shoot⁩: ⁨7 ملفات⁩، ⁨\u206676 B\u2069⁩، ⁨5 ملفات للتحويل⁩، ⁨ملفان متخطّيان⁩",
  },
  {
    action: "several files open as one plan",
    run: (lang) => walk([() => shell(lang, { name: "idle" }), () => plan(lang, ready((phase) => ({ ...phase, root: null })))]),
    en: "Opened a selection: 7 files, 76 B, 5 to convert, 2 skipped",
    ar: "فُتح تحديد: ⁨7 ملفات⁩، ⁨⁦76 B⁩⁩، ⁨5 ملفات للتحويل⁩، ⁨ملفان متخطّيان⁩",
  },
  {
    action: "a folder with nothing to read opens",
    run: (lang) => walk([() => shell(lang, { name: "idle" }), () => plan(lang, openPlan("/d/empty", EMPTY, {}))]),
    en: "No files to read.",
    ar: "لا ملفات للقراءة.",
  },
  {
    action: "Convert is pressed with every file skipped",
    run: (lang) => {
      render(plan(lang, ALL_SKIPPED));
      fireEvent.click(document.querySelector<HTMLElement>("button[data-plan-convert]")!);
    },
    en: "Nothing to convert: every file is skipped.",
    ar: "لا شيء للتحويل: كل الملفات متخطّاة.",
  },
  {
    action: "a kind gets a format",
    run: (lang) => {
      render(plan(lang, ready()));
      fireEvent.change(kindSelect(lang), { target: { value: "json" } });
    },
    en: "CSV tables become JSON",
    ar: "تتحوّل ⁨جداول ⁨CSV⁩⁩ إلى ⁨JSON⁩",
  },
  {
    action: "a kind is skipped",
    run: (lang) => {
      render(plan(lang, ready()));
      fireEvent.change(kindSelect(lang), { target: { value: SKIP } });
    },
    en: "CSV tables are skipped",
    ar: "تُتخطّى ⁨جداول ⁨CSV⁩⁩",
  },
  {
    action: "ticked files get a format",
    run: (lang) => {
      render(plan(lang, ready()));
      tickCsv(lang);
      fireEvent.change(bulk(lang).getByRole("combobox"), { target: { value: "json" } });
    },
    en: "3 files set to JSON",
    ar: "ضُبطت 3 ملفات على ⁨JSON⁩",
  },
  {
    action: "ticked files are skipped",
    run: (lang) => {
      render(plan(lang, ready()));
      tickCsv(lang);
      fireEvent.click(bulk(lang).getByRole("button", { name: tr(lang)("planSkip") }));
    },
    en: "3 files skipped",
    ar: "تُخطّيت 3 ملفات",
  },
  {
    action: "ticked files follow their kind again",
    run: (lang) => {
      render(plan(lang, ready()));
      tickCsv(lang);
      fireEvent.click(bulk(lang).getByRole("button", { name: tr(lang)("planBulkFollow") }));
    },
    en: "3 files follow their kind again",
    ar: "3 ملفات تتبع نوعها مجددًا",
  },
  {
    action: "a folder run starts",
    run: (lang) => walk([() => plan(lang, ready()), () => plan(lang, running(ready(), []))]),
    en: "Converting shoot",
    ar: "جارٍ تحويل ⁨shoot⁩",
  },
  {
    action: "a folder run finishes",
    run: (lang) => walk([() => plan(lang, running(ready(), [])), () => plan(lang, running(ready(), RESULTS, true))]),
    en: "Converted 5 of 5 files",
    ar: "حُوِّل ⁨5⁩ من ⁨5⁩ ملفات",
  },
  {
    action: "a folder run finishes with a failed file",
    run: (lang) => walk([() => plan(lang, running(ready(), [])), () => plan(lang, running(ready(), [failing(RESULTS[0].input), ...RESULTS.slice(1)], true))]),
    en: "Converted 4 of 5 files · 1 file failed",
    ar: "حُوِّل ⁨4⁩ من ⁨5⁩ ملفات · فشل ملف واحد",
  },
  {
    action: "a folder run is stopped",
    run: (lang) => walk([() => plan(lang, running(ready(), [])), () => plan(lang, running(ready(), RESULTS.map((result, index) => (index < 2 ? result : cancelled(result.input))), true))]),
    en: "Stopped after 2 of 5 files",
    ar: "توقّف بعد ⁨2⁩ من ⁨5⁩ ملفات",
  },
  {
    action: "a run of every sheet finishes with a failed sheet",
    run: (lang) => walk([() => sheets(lang), () => sheets(lang, [ok("S1"), { ...failing("S2"), index: 1 }])]),
    en: "1 of 2 sheets converted · 1 failed",
    ar: "تم تحويل 1 من ورقتين · حالة فشل واحدة",
  },
  {
    action: "a run of every sheet is stopped",
    run: (lang) => walk([() => sheets(lang), () => sheets(lang, [ok("S1"), { ...cancelled("S2"), index: 1 }])]),
    en: "1 of 2 sheets converted · Stopped",
    ar: "تم تحويل 1 من ورقتين · متوقف",
  },
  {
    action: "every column is read as text",
    run: (lang) => {
      table(lang);
      fireEvent.click(corner());
      fireEvent.click(radios()[0]);
    },
    en: "Every column is read as text",
    ar: "كل الأعمدة تُقرأ كنص",
  },
  {
    action: "column types are detected again",
    run: (lang) => {
      table(lang, true);
      fireEvent.click(corner());
      fireEvent.click(radios()[1]);
    },
    en: "Column types detected",
    ar: "اكتُشفت أنواع الأعمدة",
  },
  {
    action: "one column gets a type",
    run: (lang) => {
      table(lang);
      fireEvent.click(typeButton());
      fireEvent.click(radios()[0]);
    },
    en: "price is now Text",
    ar: "⁨price⁩ صار ⁨نص⁩",
  },
  {
    action: "the file name is copied",
    run: async (lang) => {
      render(file(lang, PHASES.ready));
      more(lang);
      pick(lang, "copyFileName");
      await act(async () => {});
    },
    en: "Copied the file name",
    ar: "نُسخ اسم الملف",
  },
  {
    action: "the conversion is removed from the list",
    run: (lang) => {
      render(<Removable lang={lang} />);
      more(lang);
      pick(lang, "removeFromList");
    },
    en: "Removed orders.csv",
    ar: "أُزيل ⁨orders.csv⁩",
  },
];

describe("the shell's live region says each action once", () => {
  for (const row of ROWS) {
    for (const lang of ["en", "ar"] as const) {
      it(`${row.action} (${lang})`, async () => {
        await row.run(lang);
        await waitFor(() => expect(said()).toBe(row[lang]));
      });
    }
  }
});

describe("the end of a folder run in which files lost something", () => {
  const lossy = (result: BatchFileOutcome): BatchFileOutcome => ({ ...result, noteDetails: [{ kind: "integerPrecision", key: null, columns: ["id"], count: 3 }] });
  const lost = [...RESULTS.slice(0, 2).map(lossy), ...RESULTS.slice(2)];
  const oneFailed = [...lost.slice(0, 4), failing(lost[4].input)];

  it.each<[Lang, BatchFileOutcome[], string]>([
    ["en", lost, "Converted 5 of 5 files · 2 files lost something"],
    ["ar", lost, "حُوِّل ⁨5⁩ من ⁨5⁩ ملفات · فقد ملفان شيئًا"],
    ["en", oneFailed, "Converted 4 of 5 files · 1 file failed · 2 files lost something"],
    ["ar", oneFailed, "حُوِّل ⁨4⁩ من ⁨5⁩ ملفات · فشل ملف واحد · فقد ملفان شيئًا"],
  ])("says how many, after how many failed (%s)", async (lang, results, words) => {
    walk([() => plan(lang, running(ready(), [])), () => plan(lang, running(ready(), results, true))]);
    await waitFor(() => expect(said()).toBe(words));
  });
});

type Stop = Pick<RunRow, "name" | "to" | "status"> & { phase: FileOpen | PlanPhase | Extract<Phase, { name: "past" }> };

const PAST = historyEntry({ id: "past", name: "stock.csv", to: "parquet" });
const NOTED = { ...PHASES.ready, path: "/d/clients.csv", info: inspection({ rowCount: 2, suggestedDelimiter: ";" }) };
const STOPS: Record<"done" | "file" | "plan" | "past", Stop> = {
  done: { name: "orders.csv", to: "parquet", status: "done", phase: PHASES.done },
  file: { name: "clients.csv", to: "json", status: "waiting", phase: NOTED },
  plan: { name: "shoot", to: "mixed", status: "waiting", phase: ready() },
  past: { name: "stock.csv", to: "parquet", status: "done", phase: { name: "past", entry: PAST } },
};

function Stepper({ lang, stops }: { lang: Lang; stops: Stop[] }) {
  const [at, setAt] = useState(0);
  const { phase } = stops[at];
  const rows = stops.map(({ name, to, status }, index) => ({
    id: String(index), name, to, status, failures: false, at: 0, selected: index === at, conversionId: String(index), entry: null,
  }));
  return (
    <InspectShell
      phase={phase}
      lang={lang}
      runs={{ rows, openId: String(at), now: 0, open: false, onToggle: () => {}, onSelect: (row) => setAt(Number(row.id)), onClear: () => Promise.resolve(null) }}
    >
      {phase.name === "plan" ? folderPlan(phase) : phase.name === "past" ? pastPanel(phase.entry, { lang }) : filePanel(phase, { lang })}
    </InspectShell>
  );
}

function heard(key: "ArrowUp" | "ArrowDown"): string[] {
  const region = document.querySelector(".frame > p[aria-live]:not([data-opened-file], [data-drag-heading])")!;
  const changes = new MutationObserver(() => {});
  changes.observe(region, { childList: true, characterData: true, subtree: true });
  fireEvent.keyDown(document.body, { key, code: key, altKey: true });
  return changes
    .takeRecords()
    .flatMap((change) => (change.type === "characterData" ? [change.target] : [...change.addedNodes]))
    .map((node) => node.textContent ?? "");
}

describe("a step through the conversions says the one now shown, once", () => {
  const words = {
    done: { en: "orders.csv · Parquet · Done", ar: "⁨orders.csv⁩ · ⁨Parquet⁩ · تم" },
    file: { en: "clients.csv · JSON · Waiting", ar: "⁨clients.csv⁩ · ⁨JSON⁩ · في الانتظار" },
    plan: { en: "shoot · mixed · Waiting", ar: "⁨shoot⁩ · ⁨مختلط⁩ · في الانتظار" },
    past: { en: "stock.csv · Parquet · Done", ar: "⁨stock.csv⁩ · ⁨Parquet⁩ · تم" },
  };

  for (const stop of ["file", "plan", "past"] as const) {
    for (const lang of ["en", "ar"] as const) {
      it(`to a ${stop} and back (${lang})`, () => {
        render(<Stepper lang={lang} stops={[STOPS.done, STOPS[stop]]} />);
        expect(heard("ArrowDown")).toEqual([words[stop][lang]]);
        expect(heard("ArrowUp")).toEqual([words.done[lang]]);
      });
    }
  }

  it("two in a row with the same words, each time", () => {
    const again = { ...STOPS.past, phase: { name: "past" as const, entry: { ...PAST, id: "again" } } };
    vi.useFakeTimers();
    render(<Stepper lang="en" stops={[STOPS.done, STOPS.past, again]} />);
    expect(heard("ArrowDown")).toEqual(["stock.csv · Parquet · Done"]);
    expect(heard("ArrowDown")).toEqual([]);
    expect(said()).toBe("");
    act(() => void vi.runAllTimers());
    expect(said()).toBe("stock.csv · Parquet · Done");
    expect(heard("ArrowDown")).toEqual([]);
    vi.useRealTimers();
  });

  it("nothing about a format that is not chosen yet", () => {
    render(<Stepper lang="ar" stops={[STOPS.done, { ...STOPS.file, to: "" }]} />);
    expect(heard("ArrowDown")).toEqual(["⁨clients.csv⁩ · في الانتظار"]);
  });
});

describe("what the shell's live region leaves unsaid", () => {
  it("leaves a failure to the alert on the bar and keeps no old start", () => {
    walk([() => file("en", PHASES.ready), () => file("en", PHASES.converting), () => file("en", PHASES.failed, WRITE_FAILED)]);
    expect(said()).toBe("");
    expect(screen.getByRole("alert").textContent).toContain("That output is no longer there");
  });
});
