import { invoke } from "@tauri-apps/api/core";
import { COMMAND_TAKE_LAUNCH_PATHS } from "./ipc.generated";

export async function takeLaunchPaths(): Promise<string[]> {
  if (!("__TAURI_INTERNALS__" in window)) return [];
  try {
    const paths = await invoke<string[] | null>(COMMAND_TAKE_LAUNCH_PATHS);
    return Array.isArray(paths) ? paths : [];
  } catch {
    return [];
  }
}
