import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const SCRIPT = fileURLToPath(new URL("./mutation-sweep.mjs", import.meta.url));
export const ORIGINAL = "alpha beta gamma\n";
export const SOURCE = "alpha\nbeta\n";

export function workspace(t, files = { "a.txt": ORIGINAL }) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "sweep-"));
  t.after(() => fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const root = path.join(dir, "root");
  const tmp = path.join(dir, "tmp");
  fs.mkdirSync(root);
  fs.mkdirSync(tmp);
  for (const [name, text] of Object.entries(files)) fs.writeFileSync(path.join(root, name), text);
  return { dir, root, tmp, file: path.join(root, "a.txt"), list: path.join(dir, "list.json") };
}

const spawnOptions = (ws) => ({
  env: { ...process.env, TMPDIR: ws.tmp, TEMP: ws.tmp, TMP: ws.tmp, IQLEB_RUN_LEDGER: "", CARGO_TARGET_DIR: "", CARGO_BUILD_TARGET_DIR: "" },
  stdio: ["ignore", "pipe", "pipe"],
});

export function runSweep(ws, args, onStart) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [SCRIPT, "--root", ws.root, ...args], spawnOptions(ws));
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      reject(new Error(`sweep still running after 180 s\n${stdout}\n${stderr}`));
    }, 180000);
    child.on("close", (code, signal) => {
      clearTimeout(timer);
      resolve({ code, signal, stdout, stderr });
    });
    onStart?.(child);
  });
}

export function sweep(ws, mutations, args = [], onStart) {
  fs.writeFileSync(ws.list, JSON.stringify(mutations));
  return runSweep(ws, ["--list", ws.list, ...args], onStart);
}

export function runSync(ws, args, timeout = 180000) {
  return spawnSync(process.execPath, [SCRIPT, "--root", ws.root, ...args], { ...spawnOptions(ws), encoding: "utf8", timeout });
}

export const rows = (stdout) => stdout.split("\n").filter((line) => line.startsWith("| ")).slice(2);
