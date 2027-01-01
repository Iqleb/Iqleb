import {
  audioControlsFor,
  carriesCameraData,
  isAudioTarget,
  printsTable,
  supportsLossless,
  isImageTarget,
  targetsFor,
  usesQuality,
} from "../../formats";
import { GUESSED_INPUTS, allTextFor, type ColumnTypesDefault } from "../../columnTypes";
import { CAPTION_FORMATS, DIALECT_FORMATS, baseName, type AudioControl, type Phase } from "../../state";
import type { TKey } from "../../i18n";
import type { BatchFileOutcome, Family, FolderPlan, PlannedFile, PlanItem } from "../../ipc.generated";
import { AUDIO_ROWS, SETTINGS, resetSettings, type SettingId, type SettingValues } from "../../settingsRegistry";
import { proposeTarget, usualTarget, type Routes } from "../../targets";
import { RECOVERY_KINDS } from "../bar/ErrorNotice";

export const SKIP = "skip";
export const FILES_SHOWN = 200;
export const OPENS_ALONE_UP_TO = 12;
export const OTHER_FILES = "\0other";
export const ONE_PDF = "\0one-pdf";
const FRAMED = ["gif", "png", "webp", "ico", "icns"];

export type PlanPhase = Extract<Phase, { name: "plan" }>;
export type Kind = { format: string; family: Family; files: PlannedFile[]; bytes: number };
export type SkippedGroup = { id: string; name: string | null; files: PlannedFile[]; bytes: number };

const bytesOf = (files: readonly PlannedFile[]) => files.reduce((total, file) => total + file.bytes, 0);
const byCount = <T extends { files: unknown[] }>(a: T, b: T, tie: number) => b.files.length - a.files.length || tie;

export function planKinds(plan: FolderPlan): Kind[] {
  const kinds = new Map<string, Kind>();
  for (const file of plan.files) {
    if (!file.format) continue;
    const kind = kinds.get(file.format) ?? { format: file.format, family: file.family ?? "tabular", files: [], bytes: 0 };
    kind.files.push(file);
    kind.bytes += file.bytes;
    kinds.set(file.format, kind);
  }
  return [...kinds.values()].sort((a, b) => byCount(a, b, a.format.localeCompare(b.format)));
}

export function skippedGroups(plan: FolderPlan): SkippedGroup[] {
  const named = new Map<string, SkippedGroup>();
  const other: PlannedFile[] = [];
  for (const file of plan.files) {
    if (file.format) continue;
    if (file.skip?.kind !== "unsupported") {
      other.push(file);
      continue;
    }
    const group = named.get(file.skip.name) ?? { id: file.skip.name, name: file.skip.name, files: [], bytes: 0 };
    group.files.push(file);
    group.bytes += file.bytes;
    named.set(file.skip.name, group);
  }
  const groups = [...named.values()].sort((a, b) => byCount(a, b, (a.name ?? "").localeCompare(b.name ?? "")));
  return other.length === 0 ? groups : [...groups, { id: OTHER_FILES, name: null, files: other, bytes: bytesOf(other) }];
}

export const kindTargets = (format: string): string[] => targetsFor(format).filter((target) => target !== format);

export function firstTarget(format: string, routes: Routes): string {
  const offered = kindTargets(format);
  if (offered.length === 0) return SKIP;
  return proposeTarget(format, offered, routes) || (usualTarget(format)?.to ?? offered[0]);
}

export function openPlan(root: string | null, plan: FolderPlan, routes: Routes): PlanPhase {
  return {
    name: "plan",
    root,
    plan,
    keep: true,
    combine: false,
    everyFrame: false,
    together: [],
    kinds: Object.fromEntries(planKinds(plan).map((kind) => [kind.format, firstTarget(kind.format, routes)])),
    files: {},
    items: [],
    kept: [],
    written: new Map(),
    underway: [],
    started: false,
    finished: false,
    results: [],
    operationId: null,
    cancelRequested: false,
  };
}

export const fileTarget = (phase: PlanPhase, file: PlannedFile): string =>
  file.format ? (phase.files[file.path] ?? phase.kinds[file.format] ?? SKIP) : SKIP;

const eachItem = (phase: PlanPhase): PlanItem[] =>
  phase.plan.files.flatMap((file) => {
    const to = fileTarget(phase, file);
    return to === SKIP ? [] : [{ input: file.path, to }];
  });

export function pictureInputs(phase: PlanPhase): string[] {
  const pictures = new Set(phase.plan.files.filter((file) => file.family === "image").map((file) => file.path));
  return eachItem(phase).flatMap((item) => (item.to === "pdf" && pictures.has(item.input) ? [item.input] : []));
}

export const offersOnePdf = (phase: PlanPhase): boolean => pictureInputs(phase).length >= 2;

export const combining = (phase: PlanPhase): boolean => phase.combine && offersOnePdf(phase);

export function offersEveryFrame(phase: PlanPhase): boolean {
  if (!combining(phase)) return false;
  const pictures = new Set(pictureInputs(phase));
  return phase.plan.files.some((file) => pictures.has(file.path) && FRAMED.includes(file.format ?? ""));
}

export const takesEveryFrame = (phase: PlanPhase): boolean => phase.everyFrame && offersEveryFrame(phase);

export function planItems(phase: PlanPhase): PlanItem[] {
  const items = eachItem(phase);
  if (!combining(phase)) return items;
  const together = new Set(pictureInputs(phase));
  const first = items.findIndex((item) => together.has(item.input));
  return items.flatMap((item, at) => (at === first ? [{ input: ONE_PDF, to: "pdf" }] : together.has(item.input) ? [] : [item]));
}

export function fileCount(phase: PlanPhase, items: readonly PlanItem[]): number {
  const pages = phase.started ? phase.together : pictureInputs(phase);
  return items.flatMap((item) => (item.input === ONE_PDF ? pages : [item.input])).length;
}

export const leftOut = (phase: PlanPhase, items: readonly PlanItem[]): number => phase.plan.files.length - fileCount(phase, items);

const hasSubfolders = (plan: FolderPlan): boolean => plan.files.some((file) => file.format && /[\\/]/.test(file.rel));

export const offersKeep = (phase: PlanPhase, saveTo: string | null): boolean =>
  phase.root !== null && saveTo !== null && hasSubfolders(phase.plan);

export const keepsSubfolders = (phase: PlanPhase, saveTo: string | null): boolean => phase.keep && offersKeep(phase, saveTo);

export const settingsTitle = ({ root }: PlanPhase): TKey => (root === null ? "planSettingsTitleFiles" : "planSettingsTitle");

export function sharedNames({ root, plan }: PlanPhase): ReadonlySet<string> {
  const seen = new Set<string>();
  const shared = new Set<string>();
  for (const file of root === null ? plan.files : []) {
    const name = baseName(file.path);
    if (seen.has(name)) shared.add(name);
    seen.add(name);
  }
  return shared;
}

export const MIXED = "mixed";

export function planTarget(items: readonly PlanItem[]): string {
  const targets = new Set(items.map((item) => item.to));
  return targets.size === 1 ? [...targets][0] : targets.size === 0 ? "" : MIXED;
}

export function chooseFile(phase: PlanPhase, path: string, target: string | null): PlanPhase {
  const files = { ...phase.files };
  delete files[path];
  return { ...phase, files: target === null ? files : { ...files, [path]: target } };
}

export function chooseFiles(phase: PlanPhase, paths: readonly string[], target: string | null): PlanPhase {
  const formats = new Map(phase.plan.files.map((file) => [file.path, file.format]));
  const files = { ...phase.files };
  for (const path of paths) {
    const format = formats.get(path);
    if (!format) continue;
    if (target === null || target === phase.kinds[format]) delete files[path];
    else files[path] = target;
  }
  return { ...phase, files };
}

export function sharedTargets(formats: readonly string[]): string[] {
  if (formats.length === 0) return [];
  return kindTargets(formats[0]).filter((target) => formats.every((format) => kindTargets(format).includes(target)));
}

export function latestOutcomes(phase: PlanPhase): Map<string, BatchFileOutcome> {
  return new Map([...phase.kept, ...phase.results].map((outcome) => [outcome.input, outcome]));
}

export function writingOnePdf(phase: PlanPhase): boolean {
  const outcomes = latestOutcomes(phase);
  const left = phase.items.filter((item) => !outcomes.has(item.input));
  return left.length === 1 && left[0].input === ONE_PDF;
}

export const notStarted = (outcome: BatchFileOutcome) => !outcome.ok && outcome.error?.kind === "cancelled";
export const failed = (outcome: BatchFileOutcome) => !outcome.ok && !outcome.skipped && outcome.error?.kind !== "cancelled";

export const withWritten = (phase: PlanPhase, results: readonly BatchFileOutcome[]): PlanPhase => ({
  ...phase,
  written: new Map([...phase.written, ...results.flatMap(({ input, outputPath }) => (outputPath ? [[outputPath, input] as const] : []))]),
});

export function keptFiles({ plan, written }: PlanPhase, inputs: readonly string[]): string[] {
  const sent = new Set(inputs);
  const originals = plan.files.map((file) => file.path).filter((path) => !sent.has(path));
  return [...originals, ...[...written].flatMap(([path, input]) => (sent.has(input) ? [] : [path]))];
}

export type PlanRun = { items: readonly PlanItem[]; kept: BatchFileOutcome[] };

export const toSend = ({ items, kept }: PlanRun): PlanItem[] => {
  const done = new Set(kept.map((outcome) => outcome.input));
  return items.filter((item) => !done.has(item.input));
};

export const sentAlone = (run: PlanRun): PlanItem[] => toSend(run).filter((item) => item.input !== ONE_PDF);

export function readyRun(phase: PlanPhase): PlanRun {
  const items = planItems(phase);
  const before = new Map(phase.items.map((item) => [item.input, item.to]));
  const converted = new Map(phase.kept.filter((outcome) => outcome.ok).map((outcome) => [outcome.input, outcome]));
  const kept = items.flatMap((item) => {
    const outcome = converted.get(item.input);
    return outcome && item.input !== ONE_PDF && before.get(item.input) === item.to ? [outcome] : [];
  });
  return { items, kept };
}

export function restOfPlan(phase: PlanPhase): PlanRun {
  const latest = latestOutcomes(phase);
  return { items: [...phase.items], kept: [...latest.values()].filter((outcome) => !notStarted(outcome)) };
}

export function retryRun(phase: PlanPhase, inputs: readonly string[]): PlanRun {
  const again = new Set(inputs);
  const files = new Map(phase.plan.files.map((file) => [file.path, file]));
  const items = phase.items.map((item) => {
    const file = files.get(item.input);
    const to = file && again.has(item.input) ? fileTarget(phase, file) : SKIP;
    return to === SKIP ? item : { input: item.input, to };
  });
  return { items, kept: [...latestOutcomes(phase).values()].filter((outcome) => !again.has(outcome.input)) };
}

export type Fix = "retry" | "choose" | "alone";

function fixFor(file: PlannedFile, to: string, kind: string): Fix {
  if (kind === "internal" || RECOVERY_KINDS.retry.includes(kind)) return "retry";
  if (file.format && kindTargets(file.format).some((target) => target !== to)) return "choose";
  return "alone";
}

export type Failure = { file: PlannedFile; to: string; outcome: BatchFileOutcome; fix: Fix };

export function failures(phase: PlanPhase): Failure[] {
  const latest = latestOutcomes(phase);
  const files = new Map(phase.plan.files.map((file) => [file.path, file]));
  const listed = new Set(planKinds(phase.plan).flatMap((kind) => kind.files.slice(0, FILES_SHOWN)));
  return phase.items.flatMap((item) => {
    const outcome = latest.get(item.input);
    const file = files.get(item.input);
    if (!outcome || !file || !failed(outcome)) return [];
    const fix = fixFor(file, item.to, outcome.error?.kind ?? "");
    return [{ file, to: item.to, outcome, fix: fix === "choose" && !listed.has(file) ? "alone" : fix }];
  });
}

export function backToChoose(phase: PlanPhase): PlanPhase {
  const converted = [...latestOutcomes(phase).values()].filter((outcome) => outcome.ok);
  return { ...phase, kept: converted, started: false, finished: false, results: [], operationId: null, cancelRequested: false };
}

type Tally = { total: number; processed: number; written: number; replaced: number; failed: number; notStarted: number; skipped: number; verified: boolean };

export function tally(phase: PlanPhase): Tally {
  const outcomes = [...latestOutcomes(phase).values()];
  const written = outcomes.filter((outcome) => outcome.ok);
  const skipped = outcomes.filter((outcome) => outcome.skipped).length;
  return {
    total: phase.items.length - skipped,
    processed: outcomes.filter((outcome) => !notStarted(outcome) && !outcome.skipped).length,
    written: written.length,
    replaced: outcomes.filter((outcome) => outcome.replaced).length,
    failed: outcomes.filter(failed).length,
    notStarted: outcomes.filter(notStarted).length,
    skipped,
    verified: written.length > 0 && written.every((outcome) => outcome.verification != null),
  };
}

export function audioControlsIn(targets: readonly string[]): AudioControl[] {
  const audio = [...new Set(targets.filter(isAudioTarget))];
  if (audio.length === 0) return [];
  return audioControlsFor(audio[0]).filter((control) => audio.every((target) => audioControlsFor(target).includes(control)));
}

export function planSettingIds(items: readonly PlanItem[], plan: FolderPlan, codec = ""): SettingId[] {
  const on = new Set<SettingId>();
  const add = (when: boolean, ...ids: SettingId[]) => when && ids.forEach((id) => on.add(id));
  const formats = new Map(plan.files.map((file) => [file.path, file]));
  const pictures: string[] = [];
  for (const { input, to } of items) {
    const file = formats.get(input);
    const format = file?.format ?? "";
    const dialect = DIALECT_FORMATS.includes(format);
    const picture = input === ONE_PDF || file?.family === "image";
    const table = to === "pdf" && printsTable(format);
    add(dialect || CAPTION_FORMATS.includes(format), "encoding");
    add(dialect, "separator", "firstLine", "columnTypes");
    add(table || (to === "pdf" && picture), "pageSize", "margin");
    add(table, "orientation", "repeatHeader");
    add(to === "parquet", "codec", "rowGroupSize");
    add(to === "parquet" && codec === "zstd", "zstdLevel");
    add(usesQuality(to), "quality");
    add(to === "png", "pngPreset");
    add(carriesCameraData(format, to), "stripMetadata");
    if (isImageTarget(to) || (to === "pdf" && picture)) pictures.push(to);
  }
  add(pictures.length > 0 && pictures.every(supportsLossless), "lossless");
  for (const control of audioControlsIn(items.map((item) => item.to))) on.add(AUDIO_ROWS[control]);
  return SETTINGS.filter((setting) => on.has(setting.id)).map((setting) => setting.id);
}

export function settled(items: readonly PlanItem[], plan: FolderPlan, values: SettingValues): SettingValues {
  const shown = planSettingIds(items, plan, values.codec);
  return resetSettings(SETTINGS.map((setting) => setting.id).filter((id) => !shown.includes(id)), values);
}

export function readsEveryText(items: readonly PlanItem[], plan: FolderPlan, setting: ColumnTypesDefault): boolean {
  const guessed = new Set(plan.files.filter((file) => file.format && GUESSED_INPUTS.includes(file.format)).map((file) => file.path));
  const tables = items.filter((item) => guessed.has(item.input));
  return tables.length > 0 && tables.every((item) => allTextFor(setting, item.to));
}
