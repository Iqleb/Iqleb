import { useState, type ComponentProps } from "react";
import { vi } from "vitest";
import { FolderPlan } from "../components/plan/FolderPlan";
import { backToChoose, chooseFile, chooseFiles, openPlan, planItems, type PlanPhase } from "../components/plan/model";
import type { BatchFileOutcome, FolderPlan as Plan } from "../ipc.generated";
import { DEFAULT_SAVING } from "../saving";
import type { SettingValues } from "../settingsRegistry";
import { defaults } from "./inspection";

export const PLAN: Plan = {
  root: "/d/shoot",
  files: [
    { path: "/d/shoot/a.csv", rel: "a.csv", bytes: 10, format: "csv", family: "tabular" },
    { path: "/d/shoot/b.csv", rel: "b.csv", bytes: 10, format: "csv", family: "tabular" },
    { path: "/d/shoot/c.csv", rel: "c.csv", bytes: 10, format: "csv", family: "tabular" },
    { path: "/d/shoot/x.jpg", rel: "x.jpg", bytes: 20, format: "jpeg", family: "image" },
    { path: "/d/shoot/y.jpg", rel: "y.jpg", bytes: 20, format: "jpeg", family: "image" },
    { path: "/d/shoot/z.heic", rel: "z.heic", bytes: 5, skip: { kind: "unsupported", name: "HEIC", reason: "patent" } },
    { path: "/d/shoot/README", rel: "README", bytes: 1, skip: { kind: "no-extension" } },
  ],
};

export const ready = (change: (phase: PlanPhase) => PlanPhase = (phase) => phase) => change(openPlan("/d/shoot", PLAN, {}));

export const ok = (input: string, verified = true): BatchFileOutcome => ({
  index: 0,
  input,
  ok: true,
  outputPath: `${input}.out`,
  outputBytes: 3,
  verification: verified ? "counts" : undefined,
});
export const cancelled = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "cancelled", message: "", fields: {} } });

export function running(phase: PlanPhase, results: BatchFileOutcome[], finished = false): PlanPhase {
  return { savedTo: null, ...phase, items: planItems(phase), started: true, finished, results, operationId: "op" };
}

export const handlers = () => ({
  onKind: vi.fn(),
  onFile: vi.fn(),
  onOpenAlone: vi.fn(),
  onConvert: vi.fn(),
  onCancel: vi.fn(),
  onConvertRest: vi.fn(),
  onRetry: vi.fn(),
  onSaveRunIn: vi.fn(),
  onChooseAnother: vi.fn(),
  onFiles: vi.fn(),
  onKeep: vi.fn(),
  onOnePdf: vi.fn(),
  onEveryFrame: vi.fn(),
  onDismissError: vi.fn(),
  onChangeAgain: vi.fn(),
  onReset: vi.fn(),
  onError: vi.fn(),
});

type Handlers = Pick<ComponentProps<typeof FolderPlan>, keyof ReturnType<typeof handlers>>;
type Extra = Partial<ComponentProps<typeof FolderPlan> & SettingValues>;

export function LivePlan({
  start,
  on = handlers(),
  seen,
  extra,
}: {
  start: PlanPhase;
  on?: Handlers;
  seen: (phase: PlanPhase) => void;
  extra?: Extra;
}) {
  const [phase, setPhase] = useState(start);
  const edit = (change: (current: PlanPhase) => PlanPhase) =>
    setPhase((current) => {
      const next = change(current);
      seen(next);
      return next;
    });
  return folderPlan(phase, {
    ...on,
    onKind: (format: string, target: string) => edit((current) => ({ ...current, kinds: { ...current.kinds, [format]: target } })),
    onFile: (path: string, target: string | null) => edit((current) => chooseFile(current, path, target)),
    onFiles: (paths: readonly string[], target: string | null) => edit((current) => chooseFiles(current, paths, target)),
    onChooseAnother: () => edit(backToChoose),
    onKeep: (keep: boolean) => edit((current) => ({ ...current, keep })),
    onOnePdf: (combine: boolean) => edit((current) => ({ ...current, combine })),
    onEveryFrame: (everyFrame: boolean) => edit((current) => ({ ...current, everyFrame })),
  }, extra);
}

export function folderPlan(phase: PlanPhase, on: Handlers = handlers(), extra: Extra = {}) {
  return (
    <FolderPlan
      phase={phase}
      values={defaults(extra)}
      setCodec={vi.fn()}
      setZstdLevel={vi.fn()}
      setRowGroupSize={vi.fn()}
      setImage={vi.fn()}
      setPdf={vi.fn()}
      setAudio={vi.fn()}
      applyDialect={vi.fn()}
      saving={DEFAULT_SAVING}
      setSaving={vi.fn()}
      {...on}
      {...extra}
    />
  );
}
