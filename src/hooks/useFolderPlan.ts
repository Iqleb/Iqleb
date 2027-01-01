import { invoke } from "@tauri-apps/api/core";
import { useCallback, useRef, type MutableRefObject } from "react";
import {
  ONE_PDF,
  SKIP,
  backToChoose,
  chooseFile,
  chooseFiles,
  combining,
  failures,
  failed as isFailed,
  keepsSubfolders,
  keptFiles,
  latestOutcomes,
  openPlan,
  pictureInputs,
  readyRun,
  restOfPlan,
  retryRun,
  sentAlone,
  settled,
  takesEveryFrame,
  toSend,
  withWritten,
  type PlanPhase,
  type PlanRun,
} from "../components/plan/model";
import type { ConvertArgs, ConvertRequest } from "../commandLine";
import { toAppError, type Translator } from "../i18n";
import {
  COMMAND_CONVERT_COMBINED_PDF,
  COMMAND_CONVERT_PLAN,
  COMMAND_PLAN_FOLDER,
  type AppError,
  type BatchFileOutcome,
  type ConvertOutcome,
  type FolderPlan,
  type PlanItem,
  type SavingArgs,
} from "../ipc.generated";
import { planChanges } from "../components/plan/planChanges";
import type { SettingValues } from "../settingsRegistry";
import type { ConversionEvent } from "./useConversion";
import type { Phase } from "../state";
import type { Routes } from "../targets";

type Scoped = {
  setPhase: (next: Phase | ((phase: Phase) => Phase)) => void;
  setError: (error: AppError | null) => void;
};

export function useFolderPlan(deps: {
  t: Translator;
  scope: (id: string) => Scoped;
  selectedId: MutableRefObject<string>;
  phaseRef: MutableRefObject<Phase>;
  whenSettingsLoaded: (start: () => void) => void;
  prepare: (root?: string) => void;
  beginPlan: () => number;
  isPlanCurrent: (token: number) => boolean;
  routes?: Routes;
  onRoute?: (from: string, to: string) => void;
  waitFor: string | null;
  operationId: () => string;
  values: SettingValues;
  convertArgs: (values: SettingValues) => ConvertArgs;
  combinedArgs: (values: SettingValues, everyFrame: boolean) => ConvertArgs;
  cancelled: (operationId: string) => boolean;
  saving?: SavingArgs;
  onRun?: (event: ConversionEvent) => void;
}) {
  const { t, scope, selectedId, phaseRef, whenSettingsLoaded, prepare, beginPlan, isPlanCurrent, routes, onRoute, waitFor, operationId, values, convertArgs, combinedArgs, cancelled, saving, onRun } =
    deps;
  const live = (phase: PlanPhase): PlanPhase => ({ ...phase, saving, values: settled(toSend(readyRun(phase)), phase.plan, values) });
  const formatsOf = (phase: PlanPhase, inputs: readonly string[]) => {
    const formats = new Map(phase.plan.files.map((file) => [file.path, file.format]));
    return inputs.map((input) => formats.get(input) ?? "");
  };
  const saved = (args: ConvertArgs, phase: PlanPhase, inputs: readonly string[]): ConvertArgs => {
    const { saving } = phase;
    return { ...args, extras: saving && { saving: saving.onExisting === "replace" ? { ...saving, keep: keptFiles(phase, inputs) } : saving } };
  };
  const planRequest = (phase: PlanPhase, items: readonly PlanItem[]): ConvertRequest => {
    const inputs = items.map((item) => item.input);
    return {
      command: "convert_plan",
      formats: formatsOf(phase, inputs),
      args: {
        items,
        ...saved(convertArgs(phase.values ?? values), phase, inputs),
        mirror: keepsSubfolders(phase, phase.saving?.folder ?? null) && phase.root ? { root: phase.root } : undefined,
      },
    };
  };
  const combinedRequest = (phase: PlanPhase): ConvertRequest => {
    const inputs = pictureInputs(phase);
    return {
      command: "convert_combined_pdf",
      formats: formatsOf(phase, inputs),
      args: { inputs, ...saved(combinedArgs(phase.values ?? values, takesEveryFrame(phase)), phase, [...inputs, ONE_PDF]) },
    };
  };
  const requestFor = (phase: PlanPhase, send: readonly PlanItem[]): ConvertRequest | null => {
    const each = send.filter((item) => item.input !== ONE_PDF);
    const one = send.some((item) => item.input === ONE_PDF);
    if (one && each.length > 0) return null;
    if (one) return combinedRequest(phase);
    return each.length > 0 ? planRequest(phase, each) : null;
  };

  const routesRef = useRef(routes);
  routesRef.current = routes;
  const openPlanFor = useCallback(
    (paths: readonly string[], otherwise?: () => void) => {
      whenSettingsLoaded(() => {
        const token = beginPlan();
        void invoke<FolderPlan>(COMMAND_PLAN_FOLDER, { paths }).then(
          (plan) => {
            if (!isPlanCurrent(token)) return;
            if (paths.length === 1 && !plan.root) return otherwise?.();
            prepare(plan.root ?? undefined);
            scope(selectedId.current).setPhase(openPlan(plan.root ?? null, plan, routesRef.current ?? {}));
          },
          (e) => {
            if (!isPlanCurrent(token)) return;
            scope(selectedId.current).setError(toAppError(e));
          },
        );
      });
    },
    [beginPlan, isPlanCurrent, whenSettingsLoaded, prepare, scope, selectedId],
  );

  const openFolder = useCallback((path: string, otherwise?: () => void) => openPlanFor([path], otherwise), [openPlanFor]);
  const openSelection = useCallback((paths: readonly string[]) => openPlanFor(paths), [openPlanFor]);

  const edit = (change: (phase: PlanPhase) => PlanPhase) =>
    scope(selectedId.current).setPhase((phase) => (phase.name === "plan" && !phase.started ? change(phase) : phase));

  const chooseKind = (format: string, target: string) => edit((phase) => ({ ...phase, kinds: { ...phase.kinds, [format]: target } }));
  const chooseOne = (path: string, target: string | null) => edit((phase) => chooseFile(phase, path, target));
  const chooseMany = (paths: readonly string[], target: string | null) => edit((phase) => chooseFiles(phase, paths, target));
  const setKeep = (keep: boolean) => edit((phase) => ({ ...phase, keep }));
  const setOnePdf = (combine: boolean) => edit((phase) => ({ ...phase, combine }));
  const setEveryFrame = (everyFrame: boolean) => edit((phase) => ({ ...phase, everyFrame }));

  const onePdf = async (phase: PlanPhase, id: string): Promise<BatchFileOutcome> => {
    const index = 0;
    try {
      const outcome = await invoke<ConvertOutcome>(COMMAND_CONVERT_COMBINED_PDF, { ...combinedRequest(phase).args, operationId: id, namedAfter: phase.root });
      return { ...outcome, index, input: ONE_PDF, ok: true };
    } catch (e) {
      return { index, input: ONE_PDF, ok: false, error: toAppError(e) };
    }
  };

  const run = async (phase: PlanPhase, { items, kept }: PlanRun) => {
    const send = toSend({ items, kept });
    if (waitFor !== null || send.length === 0) return;
    const { setPhase, setError } = scope(selectedId.current);
    const id = operationId();
    let running = id;
    const own = (current: Phase) => current.name === "plan" && current.operationId === running;
    const began = Date.now();
    setError(null);
    const together = combining(phase) ? pictureInputs(phase) : [];
    const folder = phase.saving?.folder ?? null;
    const savedTo = kept.length > 0 && phase.savedTo !== folder ? undefined : folder;
    const each = sentAlone({ items, kept });
    const combined = async (done: BatchFileOutcome[]): Promise<BatchFileOutcome[]> => {
      if (!send.some((item) => item.input === ONE_PDF)) return [];
      if (cancelled(id)) return [{ index: 0, input: ONE_PDF, ok: false, error: { kind: "cancelled", message: "", fields: {} } }];
      if (each.length > 0) {
        const next = operationId();
        setPhase((current) => (current.name === "plan" && current.operationId === id ? { ...current, operationId: next, results: done } : current));
        running = next;
      }
      return [await onePdf(withWritten(phase, done), running)];
    };
    onRun?.({ kind: "started", request: requestFor(phase, send), at: began });
    setPhase({ ...phase, items, kept, together, savedTo, underway: [], started: true, finished: false, results: [], operationId: id, cancelRequested: false });
    try {
      const plan =
        each.length === 0
          ? []
          : await invoke<BatchFileOutcome[]>(COMMAND_CONVERT_PLAN, { ...planRequest(phase, each).args, operationId: id, namedAfter: phase.root });
      const results = [...plan, ...(await combined(plan))];
      const { lossy } = planChanges({ ...phase, items, kept: [], results }, t);
      onRun?.({ kind: "ran", name: phase.root, results, lossy, durationMs: Date.now() - began });
      setPhase((current) =>
        current.name === "plan" && current.operationId === running
          ? { ...withWritten(current, results), finished: true, results, elapsedMs: Date.now() - began }
          : current,
      );
      const ok = new Set(results.filter((result) => result.ok).map((result) => result.input));
      for (const [format, target] of Object.entries(phase.kinds)) {
        if (target === SKIP) continue;
        const converted = phase.plan.files.some((file) => file.format === format && ok.has(file.path) && !(file.path in phase.files));
        if (converted) onRoute?.(format, target);
      }
    } catch (e) {
      const failure = toAppError(e);
      onRun?.({ kind: "failed", input: phase.root, error: failure });
      setError(failure);
      setPhase((current) => (own(current) ? phase : current));
    }
  };

  const current = () => {
    const phase = phaseRef.current;
    return phase.name === "plan" ? phase : null;
  };

  const convertPlan = async () => {
    const phase = current();
    if (phase && !phase.started) await run(live(phase), readyRun(phase));
  };

  const convertRest = async () => {
    const phase = current();
    if (phase?.finished) await run(phase, restOfPlan(phase));
  };

  const retryPlan = async (inputs?: readonly string[]) => {
    const phase = current();
    if (!phase?.finished) return;
    const one = latestOutcomes(phase).get(ONE_PDF);
    const failed = [...failures(phase).map((failure) => failure.file.path), ...(one && isFailed(one) ? [ONE_PDF] : [])];
    await run(phase, retryRun(phase, inputs ?? failed));
  };

  const saveRunIn = (folder: string) =>
    scope(selectedId.current).setPhase((phase) => (phase.name === "plan" && phase.finished ? { ...phase, saving: { ...phase.saving, folder } } : phase));

  const chooseAnother = () =>
    scope(selectedId.current).setPhase((phase) => (phase.name === "plan" && phase.finished ? backToChoose(phase) : phase));

  const changeAgain = () =>
    scope(selectedId.current).setPhase((phase) =>
      phase.name === "plan" && phase.finished
        ? { ...phase, items: [], kept: [], started: false, finished: false, results: [], operationId: null, cancelRequested: false }
        : phase,
    );

  const unstarted = phaseRef.current.name === "plan" && !phaseRef.current.started ? phaseRef.current : null;
  const ready = unstarted && readyRun(unstarted);
  const request = unstarted && ready ? requestFor(live(unstarted), toSend(ready)) : null;

  return { request, openFolder, openSelection, setKeep, setOnePdf, setEveryFrame, chooseKind, chooseFile: chooseOne, chooseFiles: chooseMany, convertPlan, convertRest, retryPlan, saveRunIn, chooseAnother, changeAgain };
}
