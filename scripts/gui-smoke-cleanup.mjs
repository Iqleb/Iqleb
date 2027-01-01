import { spawnSync } from "node:child_process";
import fs from "node:fs";

export function killChromeTree(chrome) {
  if (process.platform === "win32") {
    if (!chrome.pid || chrome.exitCode !== null || chrome.signalCode !== null) return;
    const result = spawnSync("taskkill", ["/pid", String(chrome.pid), "/t", "/f"], { stdio: "pipe" });
    if (result.error) {
      console.error(`gui-smoke: could not kill chromium tree (pid ${chrome.pid}): ${result.error.message}`);
    } else if (result.status !== 0) {
      const detail = (result.stderr ?? "").toString().trim();
      console.error(
        `gui-smoke: taskkill exited ${result.status} for chromium tree (pid ${chrome.pid})${detail ? `: ${detail}` : ""}`,
      );
    }
    return;
  }
  try {
    process.kill(-chrome.pid, "SIGKILL");
  } catch {}
}

export function removeProfileDir(dir) {
  const sync = new Int32Array(new SharedArrayBuffer(4));
  for (let attempt = 1; attempt <= 20; attempt++) {
    try {
      fs.rmSync(dir, { recursive: true, force: true });
      return;
    } catch (error) {
      if (attempt === 20) {
        console.error(`gui-smoke: could not remove temporary profile ${dir}: ${error.message}`);
        return;
      }
      Atomics.wait(sync, 0, 0, 250);
    }
  }
}
