import { invoke } from "@tauri-apps/api/core";
import { pathFormat } from "./formats";
import { COMMAND_TAKE_LAUNCH_RESULT, type DesktopInspection, type InputFormat, type LaunchResult } from "./ipc.generated";

export async function takeLaunchResult(): Promise<LaunchResult | null> {
  if (!("__TAURI_INTERNALS__" in window)) return null;
  const result = await invoke<LaunchResult | null>(COMMAND_TAKE_LAUNCH_RESULT).catch(() => null);
  return typeof result?.input === "string" ? result : null;
}

export function unreadSource(path: string, rows: number): DesktopInspection {
  const format = pathFormat(path) as InputFormat;
  return {
    format,
    family: "tabular",
    columns: [],
    rowCount: rows,
    sample: [],
    sheetNames: [],
    looksNonTabular: false,
    suggestedDelimiter: null,
    notes: [],
    statsScope: { source: "scan", rows: 0, complete: true },
    fileBytes: null,
    noteDetails: [],
    previewBlocks: [],
    image: null,
    document: null,
    pdf: null,
  };
}
