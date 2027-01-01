import { invoke } from "@tauri-apps/api/core";
import { setPlatform, type Platform } from "./currentPlatform";
import { COMMAND_APP_INFO, type AppInfo } from "./ipc.generated";

export * from "./currentPlatform";

const PLATFORMS: readonly string[] = ["windows", "linux", "macos"];

let info: AppInfo | null = null;

export function appInfo(): AppInfo | null {
  return info;
}

export async function loadAppInfo() {
  try {
    info = (await invoke<AppInfo | null>(COMMAND_APP_INFO)) ?? null;
    if (info && PLATFORMS.includes(info.platform)) setPlatform(info.platform as Platform);
  } catch {
    info = null;
  }
}
