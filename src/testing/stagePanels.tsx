import type { ReactNode } from "react";
import { FanoutRun, type FanoutPhase } from "../components/stage/FanoutRun";
import { FilePanel } from "../components/stage/FilePanel";
import { PastPanel } from "../components/stage/PastPanel";
import { AnnounceContext } from "../hooks/useAnnounce";
import { I18nContext } from "../hooks/useI18n";
import { RemoveShownContext } from "../hooks/useStageActions";
import { makeTranslator, type Lang } from "../i18n";
import type { AppError, BatchFileOutcome, ConvertOutcome, HistoryEntry } from "../ipc.generated";
import { DEFAULT_PDF_OPTIONS, NO_DIALECT, type Phase } from "../state";
import { inspection } from "./inspection";

const noop = () => {};

export type StageHost = {
  lang?: Lang;
  remove?: (() => void) | null;
  announce?: (text: string) => void;
  onError?: (e: unknown) => void;
  error?: AppError | null;
};

export function Stage({ lang = "en", remove = noop, announce = noop, children }: StageHost & { children: ReactNode }) {
  return (
    <I18nContext.Provider value={makeTranslator(lang)}>
      <AnnounceContext.Provider value={announce}>
        <RemoveShownContext.Provider value={remove}>{children}</RemoveShownContext.Provider>
      </AnnounceContext.Provider>
    </I18nContext.Provider>
  );
}

export const SOURCE = "/d/orders.csv";
export const RESULT = "/d/out/orders.parquet";

export const outcome: ConvertOutcome = { rows: 2, inputBytes: 2048, outputBytes: 1024, outputPath: RESULT, verification: "counts", durationMs: 5000 };

const info = inspection({ rowCount: 2, fileBytes: 2048 });

export const PHASES = {
  ready: { name: "ready", path: SOURCE, info, sheet: null },
  stopped: { name: "ready", path: SOURCE, info, sheet: null, lastOutcome: "stopped" },
  failed: { name: "ready", path: SOURCE, info, sheet: null, lastOutcome: "failed" },
  converting: {
    name: "converting",
    path: SOURCE,
    info,
    to: "parquet",
    rows: 0,
    percent: 10,
    operationId: "gui-1",
    stage: null,
    completedPages: null,
    totalPages: null,
    cancelRequested: false,
  },
  done: { name: "done", path: SOURCE, info, to: "parquet", outcome, elapsedMs: 5000, readBack: null },
} satisfies Record<string, Extract<Phase, { name: "ready" | "converting" | "done" }>>;

export function filePanel(
  phase: Extract<Phase, { name: "ready" | "converting" | "done" }>,
  host: StageHost = {},
  over: Partial<Parameters<typeof FilePanel>[0]> = {},
) {
  return (
    <FilePanel
      phase={phase}
      target="parquet"
      setTarget={noop}
      codec="snappy"
      setCodec={noop}
      zstdLevel="22"
      setZstdLevel={noop}
      rowGroupSize="122880"
      setRowGroupSize={noop}
      image={{ quality: 85, lossless: false, stripMetadata: false }}
      setImage={noop}
      pdf={DEFAULT_PDF_OPTIONS}
      setPdf={noop}
      textOptionsOpen={null}
      dialect={NO_DIALECT}
      applyDialect={noop}
      allSheets={false}
      setAllSheets={noop}
      allFrames={false}
      setAllFrames={noop}
      onSheetChange={noop}
      onConvert={noop}
      onAgain={noop}
      onCancel={noop}
      onReset={noop}
      error={host.error ?? null}
      onDismissError={noop}
      onError={host.onError ?? noop}
      {...over}
    />
  );
}

export function pastPanel(entry: HistoryEntry, host: StageHost = {}) {
  return <PastPanel entry={entry} now={0} onReset={noop} onError={host.onError ?? noop} />;
}

const SHEET_RESULTS = [
  { index: 0, input: "S1", ok: true, outputPath: "/d/book-S1.parquet" },
  { index: 1, input: "S2", ok: true, outputPath: "/d/book-S2.parquet" },
];

export const sheetsPhase = (results: BatchFileOutcome[] = []): FanoutPhase => ({
  name: "sheets",
  path: "/d/book.xlsx",
  info: inspection({ format: "xlsx", sheetNames: ["S1", "S2"] }),
  to: "csv",
  sheets: ["S1", "S2"],
  finished: results.length > 0,
  results,
  saveTo: null,
  operationId: "gui-3",
  cancelRequested: false,
});

export function sheetsPanel(finished: boolean) {
  return (
    <FanoutRun
      phase={sheetsPhase(finished ? SHEET_RESULTS : [])}
      onCancel={noop}
      onReset={noop}
      onError={noop}
    />
  );
}

export function framesPanel(finished: boolean) {
  return (
    <FanoutRun
      phase={{
        name: "frames",
        path: "/d/clip.gif",
        info: inspection({ format: "gif", family: "image" }),
        to: "png",
        frames: ["1", "2"],
        finished,
        results: finished ? SHEET_RESULTS.map((result, index) => ({ ...result, input: String(index + 1) })) : [],
        saveTo: null,
        operationId: "gui-4",
        cancelRequested: false,
      }}
      onCancel={noop}
      onReset={noop}
      onError={noop}
    />
  );
}
