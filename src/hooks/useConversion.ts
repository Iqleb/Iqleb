import { membersNeedOption, slidesNeedOption } from "../messages";
import { displayName } from "../names";
import { GUESSED_INPUTS, allTextFor, allTextForPath, type ColumnTypesDefault } from "../columnTypes";
import { NO_TYPES, chooseType, declaredRequest, modeReadAs, pruneTypes } from "../components/table/readAs";
import { DEFAULT_VIDEO_SELECTION, type VideoSelection } from "../video";
import { readsEveryText, readyRun, sentAlone, toSend } from "../components/plan/model";
import { useFolderPlan } from "./useFolderPlan";
import { useRowQuestion } from "./useRowQuestion";
import { useSplitPlan } from "./useSplitPlan";
import { canSplit, mayOutgrowSheet, splitArg, splitOver, type Split, type SplitRequest } from "../split";
import { whatChanged } from "../beforeConvert";
import type { ConvertRequest } from "../commandLine";
import type { RunEvent } from "../terminalLog";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  closeConversion,
  conversionForRun,
  mapPhases,
  newConversion,
  openConversion,
  pastConversion,
  patchConversion,
  phaseName,
  phasePath,
  removeConversion,
  returnToConversion,
  runningConversion,
  selectConversion,
  selectedConversion,
  startSessions,
  type Conversion,
  type ConversionPatch,
  type Sessions,
} from "../sessions/conversions";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { errorBody, toAppError, type Translator } from "../i18n";
import type { ColumnTypeArg, DelimitedOutputArgs, LaunchResult, ReadAs } from "../ipc.generated";
import { takeLaunchPaths } from "../launchPaths";
import { takeLaunchResult, unreadSource } from "../launchResult";
import { dropRefusal, openChoice } from "../onDrop";
import type { SettingValues } from "../settingsRegistry";
import { proposable, type Routes } from "../targets";
import {
  audioControlsFor,
  clampRowGroupSize,
  clampZstdLevel,
  compressionWrapperRefused,
  familyOf,
  hasSupportedExtension,
  isAudioTarget,
  knownUnsupported,
  printsTable,
  isBetaRoute,
  needsFixedWidths,
  pathFormat,
  preferStable,
  supportsLossless,
  targetsFor,
  textOptionCanFix,
} from "../formats";
import {
  DEFAULT_AUDIO_OPTIONS,
  audioArgs,
  baseName,
  dialectArgs,
  HTML_TABLES,
  NO_DIALECT,
  dialectWithDefault,
  holdsTables,
  imageFor,
  isBusy,
  pdfArgs,
  slideLabels,
  type AudioOptions,
  type Dialect,
  type ImageOptions,
  type PdfOptions,
  type Phase,
} from "../state";
import {
  COMMAND_CANCEL_CONVERSION,
  COMMAND_INSPECT_FILE,
  COMMAND_PATH_KINDS,
  EVENT_BATCH_FILE_DONE,
  EVENT_CONVERT_PROGRESS,
  EVENT_LAUNCH_PATHS_CHANGED,
  EVENT_PLAN_FILE_STARTED,
  MAX_FANOUT_OUTPUTS,
  type AppError,
  type BatchFileOutcome,
  type ConvertOutcome,
  type DesktopInspection,
  type HistoryEntry,
  type PathKind,
  type PlanFileStarted,
  type ProgressPayload,
  type SavingArgs,
} from "../ipc.generated";

function fanoutRefusal(
  t: Translator,
  path: string,
  count: number,
  unit: string,
): AppError | null {
  if (count <= MAX_FANOUT_OUTPUTS) return null;
  const error = {
    kind: "fanout-over-ceiling",
    message: "",
    fields: {
      path: baseName(path),
      count: String(count),
      ceiling: String(MAX_FANOUT_OUTPUTS),
      unit,
    },
  };
  return { ...error, message: errorBody(t, error) };
}

function openRefusal(t: Translator, path: string): AppError | null {
  const name = baseName(path);
  if (compressionWrapperRefused(path)) {
    return {
      kind: "unsupported-compressed-input",
      message: t("errorBodyUnsupportedCompressedInput", { path: displayName(name) }),
      fields: { path: name },
    };
  }
  const unsupported = knownUnsupported(name);
  if (unsupported?.addon) {
    const error = { kind: "missing-addon" as const, message: "", fields: { name, path, format: unsupported.name } };
    return { ...error, message: errorBody(t, error) };
  }
  if (!hasSupportedExtension(path)) {
    return { kind: "unsupported-input", message: t("unsupportedInput", { name: displayName(name) }), fields: { name, path } };
  }
  return null;
}

const staysOpen = (phase: Phase) =>
  phase.name === "ready" || phase.name === "unread" || (phase.name === "plan" && !phase.started);

const sourceOf = (phase: Phase) => (phase.name === "plan" ? phase.root : phasePath(phase));

const codecArg = ({ codec, zstdLevel }: Pick<SettingValues, "codec" | "zstdLevel">) =>
  codec === "zstd" ? `zstd:${clampZstdLevel(zstdLevel)}` : codec;

let operationSequence = 0;

function nextOperationId(): string {
  operationSequence += 1;
  return `gui-${Date.now()}-${operationSequence}`;
}

let conversionSequence = 0;

function nextConversionId(): string {
  conversionSequence += 1;
  return `conversion-${conversionSequence}`;
}

const BATCH_FLUSH_MS = 250;

const optionDefaults = (): ConversionPatch => ({
  columnTypesTouched: false,
  columnTypes: NO_TYPES,
  guessedTypes: null,
  textOptionsOpen: null,
  allSheets: false,
  allFrames: false,
  keepPartial: false,
  videoSelection: DEFAULT_VIDEO_SELECTION,
  split: null,
});

export type ConversionEvent =
  | Exclude<RunEvent, { kind: "started" }>
  | { kind: "started"; request: ConvertRequest | null; at: number };

const lastOutcome = (failure: AppError) => (failure.kind === "cancelled" ? "stopped" : "failed");

export function useConversion(args: {
  t: Translator;
  target: string;
  setTarget: (t: string) => void;
  codec: string;
  image: ImageOptions;
  pdf: PdfOptions;
  audio?: AudioOptions;
  delimited?: DelimitedOutputArgs;
  zstdLevel: string;
  rowGroupSize: string;
  columnTypesDefault?: ColumnTypesDefault;
  settingsLoaded?: boolean;
  propose?: (format: string, offered: string[], rows: number | null) => string;
  onRoute?: (from: string, to: string) => void;
  routes?: Routes;
  saving?: SavingArgs;
  onRun?: (event: ConversionEvent) => void;
}) {
  const { t, target, setTarget, codec, zstdLevel, rowGroupSize, pdf, delimited } = args;
  const targetImage = supportsLossless(target) ? args.image : { ...args.image, lossless: false };
  const audio = audioArgs(args.audio ?? DEFAULT_AUDIO_OPTIONS, audioControlsFor(target));
  const { columnTypesDefault = "guessed", settingsLoaded = true } = args;
  const [sessions, setSessions] = useState<Sessions>(() =>
    startSessions(newConversion(nextConversionId(), Date.now())),
  );
  const sessionsRef = useRef(sessions);
  const selectedId = useRef(sessions.selectedId);
  const selected = selectedConversion(sessions);
  const { phase, error, notOpened, columnTypesTouched, columnTypes, guessedTypes, textOptionsOpen, allSheets, allFrames, keepPartial, videoSelection } =
    selected;
  const split = phase.name === "ready" ? splitOver(selected.split, phase.info.columns) : selected.split;
  const everyText = phase.name === "plan" && readsEveryText(toSend(readyRun(phase)), phase.plan, columnTypesDefault);
  const dialect = phase.name === "plan" && !columnTypesTouched ? { ...selected.dialect, allStrings: everyText } : selected.dialect;
  const planValues: SettingValues = {
    codec,
    zstdLevel,
    rowGroupSize,
    image: args.image,
    pdf,
    audio: args.audio ?? DEFAULT_AUDIO_OPTIONS,
    dialect,
    textByDefault: everyText,
    columnTypes: NO_TYPES,
    video: DEFAULT_VIDEO_SELECTION,
    htmlTables: false,
    sheet: "",
    parts: false,
    keepPartial: false,
    split: null,
  };
  const [dragPaths, setDragPaths] = useState<string[] | null>(null);
  const phaseRef = useRef(phase);
  const tRef = useRef(t);
  tRef.current = t;
  const targetRef = useRef(target);
  targetRef.current = target;
  const setSettingsTarget = useRef(setTarget);
  setSettingsTarget.current = setTarget;
  const proposeRef = useRef(args.propose);
  proposeRef.current = args.propose;
  const onRunRef = useRef(args.onRun);
  onRunRef.current = args.onRun;
  const keepTarget = useRef(false);
  const dropped = useRef<string | null>(null);

  const commitSessions = useCallback((change: (current: Sessions) => Sessions): Sessions => {
    const next = change(sessionsRef.current);
    sessionsRef.current = next;
    selectedId.current = next.selectedId;
    phaseRef.current = selectedConversion(next).phase;
    setSessions(next);
    return next;
  }, []);

  const scope = useCallback((id: string) => {
    const set = (change: ConversionPatch | ((phase: Phase) => Phase)) =>
      commitSessions((current) =>
        patchConversion(
          current,
          id,
          typeof change === "function" ? (conversion) => ({ phase: change(conversion.phase) }) : change,
        ),
      );
    return {
      set,
      setPhase: (next: Phase | ((phase: Phase) => Phase)) => set(typeof next === "function" ? next : { phase: next }),
      setError: (error: AppError | null) => set({ error, notOpened: null }),
      setTarget: (target: string) => {
        set({ target });
        if (selectedId.current === id) {
          targetRef.current = target;
          setSettingsTarget.current(target);
        }
      },
    };
  }, [commitSessions]);

  const patchSelected = useCallback((patch: ConversionPatch) => scope(selectedId.current).set(patch), [scope]);
  const setError = useCallback((error: AppError | null) => patchSelected({ error }), [patchSelected]);
  const dismissNotOpened = useCallback(() => patchSelected({ notOpened: null }), [patchSelected]);
  const setAllSheets = useCallback((allSheets: boolean) => patchSelected({ allSheets }), [patchSelected]);
  const setAllFrames = useCallback((allFrames: boolean) => patchSelected({ allFrames }), [patchSelected]);
  const setKeepPartial = useCallback((keepPartial: boolean) => patchSelected({ keepPartial }), [patchSelected]);
  const setVideoSelection = useCallback(
    (videoSelection: VideoSelection) => patchSelected({ videoSelection }),
    [patchSelected],
  );
  const setSplit = useCallback((split: Split | null) => patchSelected({ split }), [patchSelected]);
  const running = runningConversion(sessions);
  const waitFor = running !== null && running.id !== selected.id ? phasePath(running.phase) : null;
  const dialectRef = useRef(dialect);
  dialectRef.current = dialect;
  const typesRef = useRef(columnTypes);
  typesRef.current = columnTypes;
  const guessedRef = useRef(guessedTypes);
  guessedRef.current = guessedTypes;
  const columnTypesDefaultRef = useRef(columnTypesDefault);
  columnTypesDefaultRef.current = columnTypesDefault;
  const settingsLoadedRef = useRef(settingsLoaded);
  settingsLoadedRef.current = settingsLoaded;
  const deferredStart = useRef<(() => void) | null>(null);

  const whenSettingsLoaded = useCallback((start: () => void) => {
    if (settingsLoadedRef.current) {
      start();
    } else {
      deferredStart.current = start;
    }
  }, []);

  useEffect(() => {
    if (!settingsLoaded) return;
    const start = deferredStart.current;
    deferredStart.current = null;
    start?.();
  }, [settingsLoaded]);

  const resetDialect = useCallback((path?: string, to = targetRef.current) => {
    const setting = columnTypesDefaultRef.current;
    const next = dialectWithDefault(path === undefined ? allTextFor(setting, to) : allTextForPath(setting, to, path));
    dialectRef.current = next;
    typesRef.current = NO_TYPES;
    guessedRef.current = null;
    return next;
  }, []);

  const lastRead = useRef<Pick<Conversion, "dialect" | "columnTypes">>({ dialect, columnTypes });

  const inspection = useRef<{ id: number; sheet: string | null; tables: boolean; fallback: Phase }>({
    id: 0,
    sheet: null,
    tables: false,
    fallback: { name: "idle" },
  });

  const over = useRef<Conversion | null>(null);
  const planToken = useRef(0);

  const invalidateInspection = useCallback(() => {
    inspection.current = { ...inspection.current, id: inspection.current.id + 1 };
    planToken.current += 1;
  }, []);

  const beginPlan = useCallback(() => {
    planToken.current += 1;
    return planToken.current;
  }, []);

  const isPlanCurrent = useCallback((token: number) => planToken.current === token, []);

  const asLastRead = useCallback((conversion: Conversion): Conversion => {
    if (conversion.phase.name !== "inspecting") return conversion;
    const { fallback } = inspection.current;
    if (fallback.name === "idle" && over.current?.id === conversion.id) return over.current;
    return { ...conversion, phase: fallback, ...(fallback.name === "ready" ? lastRead.current : {}) };
  }, []);

  const leave = useCallback(() => {
    const leaving = selectedConversion(sessionsRef.current);
    if (leaving.phase.name === "inspecting") {
      const { id, createdAt, runIds, ...asItWas } = asLastRead(leaving);
      scope(id).set(asItWas);
    }
    invalidateInspection();
  }, [asLastRead, invalidateInspection, scope]);

  const enter = useCallback(
    (change: (sessions: Sessions, leavingTarget: string) => Sessions) => {
      leave();
      dropped.current = null;
      const leavingTarget = targetRef.current;
      commitSessions((current) => change(current, leavingTarget));
    },
    [commitSessions, leave],
  );

  const show = useCallback((conversion: Conversion) => {
    dialectRef.current = conversion.dialect;
    typesRef.current = conversion.columnTypes;
    guessedRef.current = conversion.guessedTypes;
    lastRead.current = { dialect: conversion.dialect, columnTypes: conversion.columnTypes };
    if (conversion.target !== null) {
      targetRef.current = conversion.target;
      setSettingsTarget.current(conversion.target);
    }
  }, []);

  const goBack = useCallback(
    (notOpened: Conversion["notOpened"]) => {
      const back = over.current;
      if (back === null) return false;
      over.current = null;
      enter((current) => returnToConversion(current, { ...back, notOpened }));
      show(back);
      return true;
    },
    [enter, show],
  );

  const readsTables = (path: string): boolean => {
    const current = phaseRef.current;
    if (!("path" in current) || current.path !== path) return false;
    return current.name === "inspecting" ? inspection.current.tables : "info" in current && current.info.format === HTML_TABLES;
  };

  const loadFile = useCallback(async (
    path: string,
    sheet: string | null,
    fallback?: Phase,
    onFolder?: (path: string) => void,
    tables = readsTables(path),
  ) => {
    const { set, setPhase, setError, setTarget } = scope(selectedId.current);
    planToken.current += 1;
    setError(null);
    const refused = openRefusal(tRef.current, path);
    if (refused) {
      setError(refused);
      return;
    }
    const before = phaseRef.current;
    const restore = fallback ?? (before.name === "inspecting" ? inspection.current.fallback : before);
    const opening = restore.name === "idle";
    const firstRead = opening ? (keepTarget.current ? "keeps" : "proposes") : restore.name === "unread" ? restore.firstRead : undefined;
    const id = inspection.current.id + 1;
    const openAsFolder = () => {
      if (!opening || !goBack(null)) setPhase(restore);
      onFolder?.(path);
    };
    if (needsFixedWidths(path) && dialectRef.current.fixedWidths.trim() === "") {
      inspection.current = { ...inspection.current, id };
      set({ textOptionsOpen: true });
      setPhase({ name: "unread", path, sheet, firstRead });
      if (!onFolder) return;
      const [kind] = await invoke<(PathKind | null)[]>(COMMAND_PATH_KINDS, { paths: [path] }).catch(() => []);
      if (kind === "folder" && inspection.current.id === id) openAsFolder();
      return;
    }
    const sameTable =
      "path" in before &&
      before.path === path &&
      readsTables(path) === tables &&
      (before.name === "inspecting" ? inspection.current.sheet : "sheet" in before ? (before.sheet ?? null) : sheet) === sheet;
    inspection.current = { id, sheet, tables, fallback: restore };
    if (!sameTable) {
      typesRef.current = NO_TYPES;
      guessedRef.current = null;
      set({ columnTypes: NO_TYPES, guessedTypes: null });
    }
    setPhase({ name: "inspecting", path });
    const requested = dialectRef.current;
    const hand = typesRef.current;
    const names = restore.name === "ready" && restore.path === path ? restore.info.columns.map((column) => column.name) : [];
    const declared = declaredRequest(requested.allStrings, hand, names);
    try {
      const info = await invoke<DesktopInspection>(COMMAND_INSPECT_FILE, {
        path,
        sheet: sheet ?? undefined,
        dialect: dialectArgs({ ...requested, allStrings: declared.allStrings }),
        ...(declared.columnTypes.length > 0 ? { columnTypes: declared.columnTypes } : {}),
        ...(tables ? { htmlTables: true } : {}),
      });
      if (inspection.current.id !== id) return;
      const kept = pruneTypes(hand, info.columns.map((column) => column.name));
      const guessed =
        hand.length === 0 && !requested.allStrings && GUESSED_INPUTS.includes(info.format)
          ? info.columns.map(({ name, type }) => ({ name, type }))
          : guessedRef.current;
      typesRef.current = kept;
      guessedRef.current = guessed;
      const read = info.format === "plaintext" ? { ...requested, quote: "", escape: "", comment: "", noHeader: false } : requested;
      dialectRef.current = read;
      set({ dialect: read, columnTypes: kept, guessedTypes: guessed });
      const allowed = targetsFor(info.format);
      const convertsAway = (target: string) => target !== info.format || !isAudioTarget(target);
      if (allowed.length > 0) {
        const propose = proposeRef.current;
        const fresh = firstRead === "proposes";
        const current = targetRef.current;
        const untouched =
          !keepTarget.current &&
          restore.name === "ready" &&
          restore.path === path &&
          current === propose?.(info.format, proposable(restore.info, allowed), restore.info.rowCount);
        setTarget(
          allowed.includes(current) && convertsAway(current) && !((fresh || untouched) && propose)
            ? current
            : propose
              ? fresh || current !== ""
                ? propose(info.format, proposable(info, allowed), info.rowCount)
                : ""
              : preferStable(
                  allowed.some(convertsAway) ? allowed.filter(convertsAway) : allowed,
                  (candidate) => isBetaRoute(info.format, candidate),
                ),
        );
      }
      lastRead.current = { dialect: read, columnTypes: kept };
      if (!sameTable || firstRead) onRunRef.current?.({ kind: "opened", path, info });
      setPhase({
        name: "ready",
        path,
        info,
        sheet: info.skippedEmptySheet ? (info.inspectedSheet ?? sheet) : sheet,
      });
    } catch (e) {
      if (inspection.current.id !== id) return;
      const refusal = toAppError(e);
      const unknown = refusal.kind === "read-failed" ? refusal.fields.column : undefined;
      if (hand.some((column) => column.name === unknown)) {
        const kept = pruneTypes(hand, hand.flatMap((column) => (column.name === unknown ? [] : [column.name])));
        typesRef.current = kept;
        set({ columnTypes: kept });
        void loadFile(path, sheet);
        return;
      }
      if (refusal.kind === "input-is-folder" && onFolder) return openAsFolder();
      const reopened = over.current !== null && sourceOf(over.current.phase) === path;
      const fixable = opening && !reopened && textOptionCanFix(path, refusal);
      if (opening && !fixable && goBack({ path, error: refusal, keep: keepTarget.current })) return;
      setError(refusal);
      const previewIsStale = restore.name === "ready" && requested !== lastRead.current.dialect;
      if (previewIsStale || fixable) {
        typesRef.current = NO_TYPES;
        set({ columnTypes: NO_TYPES });
        set({ textOptionsOpen: true });
        setPhase({ name: "unread", path, sheet, firstRead });
      } else {
        setPhase(restore);
      }
    }
  }, []);

  const freshConversion = useCallback(
    () => newConversion(nextConversionId(), Date.now(), resetDialect()),
    [resetDialect],
  );

  const reset = useCallback(() => {
    if (phaseRef.current.name === "inspecting" && inspection.current.fallback.name === "idle" && goBack(null)) return;
    const fresh = freshConversion();
    enter((current) => closeConversion(current, fresh));
  }, [enter, freshConversion, goBack]);

  const remove = useCallback(() => {
    const leaving = selectedConversion(sessionsRef.current);
    if (isBusy(leaving.phase)) return null;
    const fresh = freshConversion();
    const next = selectedConversion(removeConversion(sessionsRef.current, leaving.id, fresh));
    enter((current) => removeConversion(current, leaving.id, fresh));
    if (next.id !== fresh.id) show(next);
    return {
      ids: leaving.phase.name === "past" ? [leaving.phase.entry.id] : leaving.runIds,
      name: phaseName(leaving.phase),
    };
  }, [enter, freshConversion, show]);

  const keepShown = useCallback((opening?: string) => {
    const shown = asLastRead(selectedConversion(sessionsRef.current));
    if (shown.phase.name !== "idle") over.current = staysOpen(shown.phase) ? { ...shown, target: targetRef.current } : null;
    else if (phaseRef.current.name === "idle") over.current = null;
    if (shown.runIds.length === 0 && (shown.phase.name === "idle" || sourceOf(shown.phase) === opening)) {
      if (shown.phase.name === "idle") {
        commitSessions((all) => ({
          ...all,
          conversions: all.conversions.map((conversion) => (conversion.id === shown.id ? { ...conversion, createdAt: Date.now() } : conversion)),
        }));
      }
      return;
    }
    const fresh = freshConversion();
    enter((current, leavingTarget) => openConversion(current, fresh, leavingTarget));
  }, [asLastRead, commitSessions, enter, freshConversion]);

  const startNew = useCallback(() => {
    if (phaseRef.current.name === "idle") return;
    const fresh = freshConversion();
    enter((current, leavingTarget) => openConversion(current, fresh, leavingTarget));
  }, [enter, freshConversion]);

  const openPath = useCallback(
    (path: string, onFolder?: (path: string) => void, keep = false, drop = false) => {
      whenSettingsLoaded(() => {
        const refused = openRefusal(tRef.current, path);
        const { phase } = selectedConversion(sessionsRef.current);
        if (refused && (staysOpen(phase) || phase.name === "inspecting")) {
          patchSelected({ notOpened: { path, error: refused, keep } });
          return;
        }
        keepTarget.current = keep;
        keepShown(path);
        dropped.current = drop ? path : null;
        patchSelected({ ...optionDefaults(), dialect: resetDialect(path) });
        void loadFile(path, null, { name: "idle" }, onFolder, false);
      });
    },
    [keepShown, loadFile, patchSelected, resetDialect, whenSettingsLoaded],
  );

  const readAgain = useCallback(() => {
    const p = phaseRef.current;
    if (p.name === "ready" || p.name === "unread") {
      void loadFile(p.path, p.sheet);
    }
    else if (p.name === "inspecting") {
      void loadFile(p.path, inspection.current.sheet);
    }
  }, [loadFile]);

  const readHtmlTables = useCallback(
    (tables: boolean) => {
      const p = phaseRef.current;
      if (p.name !== "ready") return;
      setAllSheets(false);
      void loadFile(p.path, null, undefined, undefined, tables);
    },
    [loadFile, setAllSheets],
  );

  const reread = useCallback(
    (next: Dialect) => {
      const before = dialectRef.current;
      const reshaped =
        next.delimiter !== before.delimiter || next.noHeader !== before.noHeader || next.fixedWidths !== before.fixedWidths;
      const reads = (Object.keys(next) as (keyof Dialect)[]).some((key) => key !== "allStrings" && next[key] !== before[key]);
      dialectRef.current = next;
      if (reshaped) typesRef.current = NO_TYPES;
      if (reads) guessedRef.current = null;
      patchSelected({ dialect: next, columnTypes: typesRef.current, guessedTypes: guessedRef.current });
      readAgain();
    },
    [patchSelected, readAgain],
  );

  const setAllTypes = useCallback(
    (allStrings: boolean) => {
      if (typesRef.current.length === 0 && dialectRef.current.allStrings === allStrings) return;
      typesRef.current = NO_TYPES;
      patchSelected({ columnTypesTouched: true, columnTypes: NO_TYPES });
      reread({ ...dialectRef.current, allStrings });
    },
    [patchSelected, reread],
  );

  const applyDialect = useCallback(
    (next: Dialect) => {
      if (next.allStrings !== dialectRef.current.allStrings) {
        typesRef.current = NO_TYPES;
        patchSelected({ columnTypesTouched: true });
      }
      reread(next);
    },
    [patchSelected, reread],
  );

  const setColumnType = useCallback(
    (name: string, readAs: ReadAs) => {
      const p = phaseRef.current;
      const shown = p.name === "inspecting" ? inspection.current.fallback : p;
      if (shown.name !== "ready" || !shown.info.columns.some((column) => column.name === name)) return;
      const next = chooseType(typesRef.current, name, readAs, modeReadAs(dialectRef.current.allStrings, guessedRef.current, name));
      if (next === typesRef.current) return;
      typesRef.current = next;
      patchSelected({ columnTypesTouched: true, columnTypes: next });
      readAgain();
    },
    [patchSelected, readAgain],
  );

  const applyColumnSchema = useCallback(
    (next: readonly ColumnTypeArg[], allStrings?: boolean) => {
      const p = phaseRef.current;
      const shown = p.name === "inspecting" ? inspection.current.fallback : p;
      if (shown.name !== "ready" || !GUESSED_INPUTS.includes(shown.info.format)) return;
      const names = shown.info.columns.map((column) => column.name);
      const kept = pruneTypes(next, names);
      const nextDialect =
        allStrings === undefined || dialectRef.current.allStrings === allStrings
          ? dialectRef.current
          : { ...dialectRef.current, allStrings };
      dialectRef.current = nextDialect;
      typesRef.current = kept;
      patchSelected({ columnTypesTouched: true, columnTypes: kept, dialect: nextDialect });
      readAgain();
    },
    [patchSelected, readAgain],
  );

  const guesses = useRef("");
  const guessTypes = useCallback(async () => {
    const p = phaseRef.current;
    const key = `${selectedId.current}\n${p.name === "ready" ? p.path : ""}\n${JSON.stringify(dialectRef.current)}`;
    if (p.name !== "ready" || guessedRef.current !== null || !GUESSED_INPUTS.includes(p.info.format) || guesses.current === key) return;
    guesses.current = key;
    const { set } = scope(selectedId.current);
    const id = inspection.current.id;
    const read = await invoke<DesktopInspection>(COMMAND_INSPECT_FILE, {
      path: p.path,
      sheet: p.sheet ?? undefined,
      dialect: dialectArgs({ ...dialectRef.current, allStrings: false }),
    }).catch(() => null);
    guesses.current = "";
    if (read === null || inspection.current.id !== id || guessedRef.current !== null) return;
    const guessed = read.columns.map(({ name, type }) => ({ name, type }));
    guessedRef.current = guessed;
    set({ guessedTypes: guessed });
  }, [scope]);

  const guessesLost = phase.name === "ready" && guessedTypes === null && columnTypes.length > 0;
  useEffect(() => {
    if (guessesLost) void guessTypes();
  }, [guessesLost, guessTypes, phase]);

  const defaultAllText = allTextFor(columnTypesDefault, target);
  const guessedInput =
    phase.name === "ready" ? GUESSED_INPUTS.includes(phase.info.format) : undefined;
  useEffect(() => {
    if (columnTypesTouched || guessedInput === undefined) return;
    const allStrings = guessedInput !== false && defaultAllText;
    if (dialect.allStrings !== allStrings) reread({ ...dialectRef.current, allStrings });
  }, [columnTypesTouched, guessedInput, defaultAllText, reread, selected.id]);
  const typesSettled = columnTypesTouched || dialect.allStrings === (guessedInput !== false && defaultAllText);

  const keepingBoth = () => args.saving && { saving: { ...args.saving, onExisting: "number" as const } };

  const preparePlan = useCallback((root?: string) => {
    dropped.current = null;
    keepShown(root);
    invalidateInspection();
    patchSelected({ error: null, notOpened: null, dialect: resetDialect(), columnTypesTouched: false, columnTypes: NO_TYPES, guessedTypes: null, textOptionsOpen: null });
  }, [invalidateInspection, keepShown, patchSelected, resetDialect]);

  const applyPlanDialect = (next: Dialect) =>
    patchSelected({ dialect: next, columnTypesTouched: next.allStrings === dialect.allStrings ? columnTypesTouched : next.allStrings !== everyText });

  const folderPlan = useFolderPlan({
    t,
    scope,
    selectedId,
    phaseRef,
    whenSettingsLoaded,
    prepare: preparePlan,
    beginPlan,
    isPlanCurrent,
    routes: args.routes,
    onRoute: args.onRoute,
    waitFor,
    operationId: nextOperationId,
    onRun: (event) => onRunRef.current?.(event),
    values: planValues,
    convertArgs: (values: SettingValues) => ({
      codec: codecArg(values),
      rowGroupSize: clampRowGroupSize(values.rowGroupSize),
      dialect: dialectArgs(values.dialect),
      image: values.image,
      pdf: pdfArgs(values.pdf),
      audio: values.audio,
      delimited,
    }),
    combinedArgs: ({ image, pdf }: SettingValues, everyFrame: boolean) => ({ image, pdf: pdfArgs(pdf, everyFrame) }),
    cancelled: (id: string) =>
      sessionsRef.current.conversions.some(
        (conversion) => conversion.phase.name === "plan" && conversion.phase.operationId === id && conversion.phase.cancelRequested,
      ),
    saving: args.saving,
  });
  const { openFolder, openSelection } = folderPlan;

  const openPaths = useCallback(
    (paths: string[], drop = false) => {
      if (paths.length === 1 && hasSupportedExtension(paths[0])) {
        openPath(paths[0], (folder) => openFolder(folder), false, drop);
      } else if (paths.length === 1) {
        openFolder(paths[0], () => openPath(paths[0], undefined, false, drop));
      } else {
        openSelection(paths);
      }
    },
    [openFolder, openPath, openSelection],
  );

  const showLaunchResult = useCallback(
    ({ input, outcome, error }: LaunchResult) =>
      whenSettingsLoaded(() => {
        keepShown(input);
        const { set, setTarget } = scope(selectedId.current);
        setTarget("xlsx");
        if (!outcome) {
          openPath(input, undefined, true);
          set({ error });
          return;
        }
        set({ phase: { name: "inspecting", path: input } });
        void invoke<DesktopInspection>(COMMAND_INSPECT_FILE, { path: input, dialect: dialectArgs(NO_DIALECT) })
          .catch(() => unreadSource(input, outcome.rows))
          .then((info) => {
            const { phase } = selectedConversion(sessionsRef.current);
            if (phase.name !== "inspecting" || phase.path !== input) return;
            set({
              phase: { name: "done", path: input, info, to: "xlsx", outcome, elapsedMs: outcome.durationMs, readBack: null },
              error,
            });
          });
      }),
    [keepShown, openPath, scope, whenSettingsLoaded],
  );

  const launchPathsTaken = useRef(false);
  const [launchedEmpty, setLaunchedEmpty] = useState(false);
  useEffect(() => {
    const unlisten = listen(EVENT_LAUNCH_PATHS_CHANGED, () => {
      void takeLaunchPaths().then((paths) => {
        if (paths.length === 0) return;
        if (isBusy(phaseRef.current)) startNew();
        openPaths(paths);
      });
    });
    unlisten.catch((e) => setError(toAppError(e)));
    if (!launchPathsTaken.current) {
      launchPathsTaken.current = true;
      void unlisten
        .catch(() => {})
        .then(() => Promise.all([takeLaunchPaths(), takeLaunchResult()]))
        .then(([paths, result]) => {
          if (result) showLaunchResult(result);
          else if (paths.length > 0) openPaths(paths);
          else setLaunchedEmpty(true);
        });
    }
    return () => {
      void unlisten.then((fn) => fn(), () => {});
    };
  }, [openPaths, showLaunchResult, startNew]);

  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "leave") {
        setDragPaths(null);
      } else if (document.querySelector("dialog[open]")) {
        return;
      } else if (event.payload.type === "enter") {
        window.dispatchEvent(new Event("blur"));
        setDragPaths(event.payload.paths);
      } else if (event.payload.type === "over") {
        setDragPaths((current) => current ?? []);
      } else if (event.payload.type === "drop") {
        setDragPaths(null);
        const paths = event.payload.paths;
        const p = phaseRef.current;
        if (isBusy(p) || paths.length === 0) return;
        openPaths(paths, true);
      }
    });
    unlisten.catch((e) => setError(toAppError(e)));
    return () => {
      void unlisten.then((fn) => fn(), () => {});
    };
  }, [openPaths]);

  useEffect(() => {
    const unlisten = listen<ProgressPayload>(
      EVENT_CONVERT_PROGRESS,
      (event) => {
        commitSessions((all) => mapPhases(all, (current) => {
          return current.name === "converting" &&
            current.operationId === event.payload.operationId
            ? {
                ...current,
                rows: event.payload.rows,
                percent: event.payload.percent,
                stage: event.payload.stage ?? null,
                completedPages: event.payload.completedPages ?? null,
                totalPages: event.payload.totalPages ?? null,
              }
            : current;
        }));
      },
    );
    unlisten.catch((e) => setError(toAppError(e)));
    return () => {
      void unlisten.then((fn) => fn(), () => {});
    };
  }, [commitSessions]);

  useEffect(() => {
    type Tagged = { operationId: string | null; outcome: BatchFileOutcome } | PlanFileStarted;
    let queued: Tagged[] = [];
    let timer: number | undefined;
    const append = (tagged: Tagged[]) =>
      commitSessions((all) => mapPhases(all, (current) => {
        if (
          !(
            (current.name === "plan" && current.started && !current.finished) ||
            ((current.name === "sheets" || current.name === "frames") && !current.finished)
          )
        ) {
          return current;
        }
        const own = tagged.filter((t) => t.operationId === current.operationId);
        if (own.length === 0) return current;
        const results = [...current.results, ...own.flatMap((t) => ("outcome" in t ? [t.outcome] : []))];
        if (current.name !== "plan") return { ...current, results };
        const sent = sentAlone(current);
        const begun = own.flatMap((t) => ("index" in t ? [sent[t.index].input] : []));
        return { ...current, results, underway: [...current.underway, ...begun] };
      }));
    const flush = () => {
      timer = undefined;
      if (queued.length === 0) return;
      append(queued);
      queued = [];
      timer = window.setTimeout(flush, BATCH_FLUSH_MS);
    };
    const receive = (tagged: Tagged) => {
      if (timer === undefined) {
        append([tagged]);
        timer = window.setTimeout(flush, BATCH_FLUSH_MS);
      } else {
        queued.push(tagged);
      }
    };
    const started = listen<PlanFileStarted>(EVENT_PLAN_FILE_STARTED, (event) => receive(event.payload));
    const done = listen<BatchFileOutcome>(EVENT_BATCH_FILE_DONE, (event) => {
      const current = runningConversion(sessionsRef.current)?.phase ?? phaseRef.current;
      receive({ operationId: "operationId" in current ? current.operationId : null, outcome: event.payload });
    });
    const listeners = [started, done];
    listeners.forEach((unlisten) => void unlisten.catch((e) => setError(toAppError(e))));
    return () => {
      window.clearTimeout(timer);
      listeners.forEach((unlisten) => void unlisten.then((fn) => fn(), () => {}));
    };
  }, [commitSessions]);

  const singleRequest = (unattended = false): ConvertRequest | null => {
    if (phase.name !== "ready") return null;
    const { path, info, sheet } = phase;
    const image = imageFor(targetImage, [path]);
    if (!targetsFor(info.format).includes(target)) return null;
    const extras = unattended ? keepingBoth() : args.saving && { saving: args.saving };
    const formats = [info.format];
    const framesInPdf = target === "pdf" && allFrames && Boolean(info.image);
    const sheetsInPdf = allSheets && target === "pdf" && printsTable(info.format) && pdf.sheets === "combined";
    const parquet = { codec: codecArg(args), rowGroupSize: clampRowGroupSize(rowGroupSize) };
    if (allSheets && !sheetsInPdf) {
      return { command: "convert_sheets", formats, args: { input: path, to: target, ...parquet, image, delimited, pdf: pdfArgs(pdf), extras } };
    }
    if (allFrames && membersNeedOption(info, target) && (info.font?.members ?? 0) > 0) {
      return { command: "convert_members", formats, args: { input: path, to: target, keepPartial, extras } };
    }
    if (allFrames && slidesNeedOption(info, target) && (info.presentation?.slides ?? 0) > 0) {
      return { command: "convert_slides", formats, args: { input: path, to: target, image, keepPartial, extras } };
    }
    if (allFrames && info.image && !framesInPdf) {
      return { command: "convert_frames", formats, args: { input: path, to: target, ...parquet, image, extras } };
    }
    const declared = declaredRequest(
      dialect.allStrings,
      columnTypes,
      info.columns.map((column) => column.name),
    );
    const splits = canSplit(info, target, allSheets) && split !== null;
    if (splits && !splitArg(split)) return null;
    return {
      command: "convert_file",
      formats,
      args: {
        input: path,
        to: target,
        ...parquet,
        sheet: sheet ?? undefined,
        dialect: dialectArgs({ ...dialect, allStrings: declared.allStrings }),
        image,
        pdf: pdfArgs(pdf, framesInPdf, sheetsInPdf),
        audio,
        video: info.video ? videoSelection : undefined,
        delimited,
        extras:
          declared.columnTypes.length > 0 || splits
            ? { ...extras, ...(declared.columnTypes.length > 0 && { columnTypes: declared.columnTypes }), ...(splits && { split: splitArg(split) }) }
            : extras,
      },
    };
  };

  const sheetsRequest = (by: SplitRequest["split"] | undefined): SplitRequest | null => {
    const request = singleRequest();
    if (phase.name !== "ready" || !by || request?.command !== "convert_file" || !canSplit(phase.info, target, allSheets)) return null;
    const { input = phase.path, sheet, dialect, extras } = request.args;
    return { input, sheet, dialect, columnTypes: extras?.columnTypes, split: by };
  };
  const splitPlan = useSplitPlan(sheetsRequest(splitArg(split)));
  const rowQuestion = useRowQuestion(selected.id, split === null ? sheetsRequest({ by: "rows" }) : null, (unattended) => void startConvert(unattended, true));

  const startConvert = async (unattended = false, fits = false) => {
    const request = singleRequest(unattended);
    if (phase.name !== "ready" || waitFor !== null || request === null) return;
    const { setPhase, setError } = scope(selected.id);
    const { path, info, sheet } = phase;
    setError(null);
    if (!fits && split === null && canSplit(info, target, allSheets) && mayOutgrowSheet(path, info)) {
      rowQuestion.ask(info.rowCount, unattended);
      return;
    }
    const refusal =
      request.command === "convert_sheets"
        ? fanoutRefusal(tRef.current, path, info.sheetNames.length, holdsTables(info.format) ? "table" : "sheet")
        : request.command === "convert_frames" && info.image
          ? fanoutRefusal(tRef.current, path, info.image.frames, info.format === "tiff" ? "page" : "frame")
          : null;
    if (refusal) {
      setError(refusal);
      return;
    }
    const send = <T,>(operationId: string) => {
      onRunRef.current?.({ kind: "started", request, at: Date.now() });
      return invoke<T>(request.command, { ...request.args, operationId });
    };
    const failed = (e: unknown) => {
      const failure = toAppError(e);
      onRunRef.current?.({ kind: "failed", input: path, error: failure });
      setError(failure);
      setPhase({ name: "ready", path, info, sheet, lastOutcome: lastOutcome(failure) });
    };
    if (request.command !== "convert_file") {
      const operationId = nextOperationId();
      const began = Date.now();
      const slides = request.command === "convert_slides";
      const members = request.command === "convert_members";
      const count = slides ? (info.presentation?.slides ?? 0) : members ? (info.font?.members ?? 0) : 0;
      const fanout = request.command === "convert_sheets"
        ? ({ name: "sheets", sheets: info.sheetNames } as const)
        : ({
            name: "frames",
            slides: slides || undefined,
            members: members || undefined,
            keepPartial,
            frames: count > 0 ? slideLabels(count) : Array.from({ length: info.image?.frames ?? 0 }, (_, i) => String(i + 1)),
          } as const);
      setPhase({ ...fanout, path, info, to: target, saveTo: request.args.extras?.saving?.folder ?? null, finished: false, results: [], operationId, cancelRequested: false });
      try {
        const results = await send<BatchFileOutcome[]>(operationId);
        if (results.some((result) => result.ok)) args.onRoute?.(info.format, target);
        onRunRef.current?.({ kind: "ran", name: path, results, durationMs: Date.now() - began });
        setPhase((current) =>
          current.name === fanout.name
            ? { ...current, finished: true, results }
            : current,
        );
      } catch (e) {
        failed(e);
      }
      return;
    }
    const operationId = nextOperationId();
    setPhase({
      name: "converting",
      path,
      info,
      to: target,
      rows: 0,
      percent: info.pdf ? null : 0,
      operationId,
      stage: info.pdf ? "reading" : null,
      completedPages: info.pdf ? 0 : null,
      totalPages: null,
      cancelRequested: false,
    });
    try {
      const outcome = await send<ConvertOutcome>(operationId);
      const kept = args.routes?.[info.format]?.to;
      if (kept === undefined || proposable(info, [kept]).length > 0) args.onRoute?.(info.format, target);
      onRunRef.current?.({
        kind: "converted",
        input: path,
        outcome,
        notices: whatChanged({ info, target, allFrames }, outcome, tRef.current).map((message) => message.title),
      });
      setError(null);
      setPhase({
        name: "done",
        path,
        info,
        to: target,
        outcome,
        elapsedMs: outcome.durationMs,
        sheet,
        options: target === "parquet" ? { codec: codecArg(args) } : {},
      });
      const readBack = await invoke<DesktopInspection | null>(COMMAND_INSPECT_FILE, {
        path: outcome.outputPath,
        dialect: dialectArgs(NO_DIALECT),
      }).then(
        (read) => (typeof read?.format === "string" ? read : null),
        () => null,
      );
      setPhase((current) => (current.name === "done" && current.outcome === outcome ? { ...current, readBack } : current));
    } catch (e) {
      failed(e);
    }
  };

  const opened = ({ path, info }: Extract<Phase, { name: "ready" }>) => ({ path, info, audio: args.audio ?? DEFAULT_AUDIO_OPTIONS });
  const again = useRef<{ id: string; to: string; past?: boolean; unattended?: boolean } | null>(null);
  useEffect(() => {
    const pending = again.current;
    if (pending === null || selected.id !== selectedId.current || dialect !== dialectRef.current) return;
    if (pending.id !== selected.id || (phase.name !== "ready" && phase.name !== "inspecting")) again.current = null;
    else if (phase.name === "ready" && typesSettled) {
      again.current = null;
      const undecided = pending.past && (phase.info.sheetNames.length > 1 || openChoice(opened(phase), target) !== null);
      if (target === pending.to && !undecided) void startConvert(pending.unattended);
    }
  });

  useEffect(() => {
    const path = dropped.current;
    if (path === null) return;
    const waiting = phase.name === "idle" || ((phase.name === "inspecting" || phase.name === "ready") && phase.path === path);
    if (error !== null || !waiting) dropped.current = null;
    else if (phase.name === "ready" && typesSettled) {
      dropped.current = null;
      if (dropRefusal(opened(phase), target, args.routes ?? {}, t) === null) void startConvert(true);
    }
  });

  const convertAgain = () => {
    const finished = phaseRef.current;
    if (waitFor !== null || finished.name !== "done") return;
    const fresh: Conversion = {
      ...selectedConversion(sessionsRef.current),
      id: nextConversionId(),
      createdAt: Date.now(),
      runIds: [],
      error: null,
      target: finished.to,
      phase: { name: "ready", path: finished.path, info: finished.info, sheet: finished.sheet ?? null },
    };
    again.current = { id: fresh.id, to: finished.to };
    enter((current, leavingTarget) => openConversion(current, fresh, leavingTarget));
    targetRef.current = finished.to;
    setSettingsTarget.current(finished.to);
  };

  const convertPastAgain = () => {
    const past = phaseRef.current;
    const source = past.name === "past" ? past.entry.inputs[0] : undefined;
    if (waitFor !== null || past.name !== "past" || source === undefined) return;
    const fresh: Conversion = { ...newConversion(nextConversionId(), Date.now(), resetDialect(source, past.entry.to)), target: past.entry.to };
    again.current = { id: fresh.id, to: past.entry.to, past: true };
    keepTarget.current = true;
    dropped.current = null;
    over.current = null;
    enter((current, leavingTarget) => openConversion(current, fresh, leavingTarget));
    targetRef.current = past.entry.to;
    setSettingsTarget.current(past.entry.to);
    void loadFile(source, null, { name: "idle" }, undefined, pathFormat(source) === "html" && familyOf(past.entry.to) === "tabular");
  };

  const continueOnSheets = () => {
    again.current = { id: selected.id, to: target, unattended: rowQuestion.unattended };
    setSplit({ by: "rows" });
  };

  const convertAsText = () => {
    if (waitFor !== null || phaseRef.current.name !== "ready") return;
    again.current = { id: selected.id, to: target };
    applyDialect({ ...dialectRef.current, allStrings: true });
  };

  const requestCancel = async (operationId: string) => {
    const { setPhase, setError } = scope(selectedId.current);
    const mark = (cancelRequested: boolean) =>
      setPhase((phase) =>
        "cancelRequested" in phase && phase.operationId === operationId ? { ...phase, cancelRequested } : phase,
      );
    mark(true);
    try {
      await invoke<boolean>(COMMAND_CANCEL_CONVERSION, { operationId });
    } catch (e) {
      setError(toAppError(e));
      mark(false);
    }
  };

  const cancelConversion = async () => {
    const current = phaseRef.current;
    if (current.name !== "converting" || current.stage === "checking") return;
    await requestCancel(current.operationId);
  };

  const cancelQueue = async () => {
    const current = phaseRef.current;
    if (
      (current.name !== "plan" && current.name !== "sheets" && current.name !== "frames") ||
      current.operationId === null ||
      current.finished ||
      current.cancelRequested
    ) {
      return;
    }
    await requestCancel(current.operationId);
  };

  const dismissError = useCallback(() => setError(null), [setError]);
  const showError = useCallback((e: unknown) => setError(toAppError(e)), [setError]);

  const select = useCallback(
    (id: string) => {
      const entering = sessionsRef.current.conversions.find((conversion) => conversion.id === id);
      if (!entering || id === selectedId.current) return;
      enter((current, leavingTarget) => selectConversion(current, id, leavingTarget));
      show(entering);
    },
    [enter, show],
  );

  const openPast = useCallback(
    (entry: HistoryEntry) => {
      const current = phaseRef.current;
      if (current.name === "past" && current.entry.id === entry.id) return;
      const live = conversionForRun(sessionsRef.current, entry.id);
      if (live) {
        select(live.id);
        return;
      }
      const past = pastConversion(nextConversionId(), Date.now(), entry);
      enter((all, leavingTarget) => openConversion(all, past, leavingTarget));
    },
    [enter, select],
  );

  return {
    conversions: sessions.conversions,
    selectedId: sessions.selectedId,
    select,
    openPast,
    startNew,
    waitFor,
    phase,
    error,
    notOpened,
    dismissNotOpened,
    dismissError,
    showError,
    dragging: dragPaths !== null,
    launchedEmpty,
    dragPaths: dragPaths ?? [],
    dialect,
    planValues,
    columnTypesTouched,
    columnTypes,
    guessedTypes,
    setColumnType,
    applyColumnSchema,
    setAllTypes,
    guessTypes,
    textOptionsOpen,
    allSheets,
    setAllSheets,
    allFrames,
    setAllFrames,
    keepPartial,
    setKeepPartial,
    videoSelection,
    setVideoSelection,
    split,
    setSplit,
    splitPlan,
    rowQuestion: rowQuestion.question,
    rowAnswers: {
      onContinue: continueOnSheets,
      onColumn: () => setSplit({ by: "column", column: null }),
      onCancel: rowQuestion.dismiss,
    },
    loadFile,
    readHtmlTables,
    openPath,
    applyDialect: phase.name === "plan" ? applyPlanDialect : applyDialect,
    ...folderPlan,
    request: folderPlan.request ?? singleRequest(),
    startConvert,
    convertAgain,
    convertPastAgain,
    convertAsText,
    cancelConversion,
    cancelQueue,
    reset,
    remove,
  };
}
