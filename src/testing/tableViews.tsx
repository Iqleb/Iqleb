import { act } from "@testing-library/react";
import { COMMAND_INSPECT_FILE, type DesktopInspection, type DialectArgs, type UiType } from "../ipc.generated";
import type { Lang } from "../i18n";
import type { Phase } from "../state";
import { InspectShell } from "./inspectShell";
import { inspection } from "./inspection";
import { filePanel } from "./stagePanels";

const STATS = { nullCount: 0, min: null, max: null, distinct: 2, distinctExact: true };

export const columns = (...types: [string, UiType][]) =>
  types.map(([name, type]) => ({ name, type, stats: STATS })) as DesktopInspection["columns"];

export const TYPED = columns(["price", "float"], ["day", "date"], ["note", "string"]);
export const STORED = [
  ["129", "2024-04-03", "north"],
  ["7.5", null, "south"],
];
export const WRITTEN = [
  ["129.00", "03/04/2024", "north"],
  ["7.5", "", "south"],
];

export const typedTable = (format = "csv", over: Partial<DesktopInspection> = {}) =>
  inspection({ format: format as DesktopInspection["format"], columns: TYPED, sample: STORED, rowCount: 40, ...over });

export const asWritten = (info: DesktopInspection, sample: (string | null)[][] = WRITTEN) =>
  inspection({ ...info, columns: columns(...info.columns.map((column): [string, UiType] => [column.name, "string"])), sample });

export type Reading = {
  args: { path: string; sheet?: string; dialect: DialectArgs };
  answer: (info: DesktopInspection | null) => Promise<void>;
  refuse: () => Promise<void>;
};

export function writtenReadings() {
  const asked: Reading[] = [];
  const pending: ((info: null) => void)[] = [];
  const invoke = (cmd: string, args: unknown): Promise<unknown> => {
    if (cmd !== COMMAND_INSPECT_FILE) return Promise.resolve(null);
    return new Promise((resolve, reject) => {
      pending.push(resolve);
      asked.push({
        args: args as Reading["args"],
        answer: (info) => act(async () => resolve(info)),
        refuse: () => act(async () => reject({ kind: "read-failed", message: "x", fields: {} })),
      });
    });
  };
  const release = () => act(async () => pending.forEach((resolve) => resolve(null)));
  return { asked, invoke, release };
}

type FileOpen = Extract<Phase, { name: "ready" | "converting" | "done" }>;

export const readyPhase = (info: DesktopInspection, path = "/d/orders.csv"): FileOpen => ({ name: "ready", path, info, sheet: null });

export function tableStage(phase: FileOpen, over: Partial<Parameters<typeof filePanel>[2]> = {}, lang: Lang = "en") {
  return (
    <InspectShell phase={phase} lang={lang}>
      {filePanel(phase, { lang }, over)}
    </InspectShell>
  );
}
