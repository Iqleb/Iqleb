import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";

const HARNESS_PROCESSES = ["iqleb-app.exe", "msedgewebview2.exe"];

export function freePort() {
  return new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.on("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

const fetchJson = async (url) => (await fetch(url)).json();

export async function waitForPage(port, { alive = () => true, timeoutMs = 30000, intervalMs = 200, get = fetchJson } = {}) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const state = alive();
    if (state !== true) throw new Error(`the app exited before DevTools came up (${state})`);
    try {
      const page = (await get(`http://127.0.0.1:${port}/json/list`)).find(
        (target) => target.type === "page" && target.url && target.url !== "about:blank",
      );
      if (page) return page;
    } catch {}
    if (Date.now() > deadline) throw new Error(`no DevTools page on port ${port} after ${timeoutMs}ms`);
    await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
}

export function launchEnv(base, { port, userDataDir, configDir }) {
  return {
    ...base,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    WEBVIEW2_USER_DATA_FOLDER: userDataDir,
    IQLEB_CONFIG_DIR: configDir,
  };
}

export function spawnApp(exe, files, env) {
  const child = spawn(exe, files, { env, stdio: "ignore", windowsHide: false });
  const exit = new Promise((resolve) => {
    child.on("exit", (code, signal) => resolve(signal ?? code));
    child.on("error", (error) => resolve(`spawn failed: ${error.message}`));
  });
  return { child, exit };
}

export function ownedPids(apps, platform = process.platform) {
  return apps.filter((app) => platform !== "win32" || app.exitCode === undefined).map((app) => app.pid);
}

export function isAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

export function killTree(pid) {
  if (!pid || !isAlive(pid)) return;
  if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(pid), "/t", "/f"], { stdio: "ignore" });
  else {
    for (const target of [-pid, pid]) {
      try {
        process.kill(target, "SIGKILL");
      } catch {}
    }
  }
}

export function ownedLeftovers(processes, { roots, pids }) {
  const needles = roots.map((root) => root.toLowerCase());
  const started = pids.filter(Boolean);
  return processes.filter(
    (proc) =>
      started.includes(proc.Group) ||
      (HARNESS_PROCESSES.includes(String(proc.Name).toLowerCase()) &&
        (started.includes(proc.ProcessId) || needles.some((root) => String(proc.CommandLine ?? "").toLowerCase().includes(root)))),
  );
}

export function procEntry(pid, stat, cmdline) {
  const close = stat.lastIndexOf(")");
  const fields = stat.slice(close + 2).split(" ");
  return {
    ProcessId: pid,
    Name: stat.slice(stat.indexOf("(") + 1, close),
    Group: Number(fields[2]),
    CommandLine: cmdline.split("\0").filter(Boolean).join(" "),
  };
}

function listLinuxProcesses() {
  const entries = [];
  for (const name of fs.readdirSync("/proc").filter((entry) => /^\d+$/.test(entry))) {
    try {
      const stat = fs.readFileSync(`/proc/${name}/stat`, "utf8");
      if (stat.slice(stat.lastIndexOf(")") + 2).startsWith("Z")) continue;
      entries.push(procEntry(Number(name), stat, fs.readFileSync(`/proc/${name}/cmdline`, "utf8")));
    } catch {}
  }
  return entries;
}

export function listProcesses() {
  if (process.platform !== "win32") return listLinuxProcesses();
  const filter = HARNESS_PROCESSES.map((name) => `Name='${name}'`).join(" or ");
  const parsed = JSON.parse(powershell(`@(Get-CimInstance Win32_Process -Filter "${filter}" | Select-Object ProcessId,Name,CommandLine) | ConvertTo-Json -Compress`) || "[]");
  return Array.isArray(parsed) ? parsed : [parsed];
}

function powershell(script) {
  const result = spawnSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script], {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
  if (result.status !== 0) throw new Error(`powershell exit ${result.status}: ${result.stderr.trim()}`);
  return result.stdout.trim();
}

const DIALOG_SCRIPT = (pid) => `
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$process = Get-Process -Id ${pid} -ErrorAction SilentlyContinue
if ($process -and $process.MainWindowTitle) {
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  $window = [Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
  $parts = $window.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }
  @{ title = $window.Current.Name; text = ($parts -join " ") } | ConvertTo-Json -Compress
}`;

export async function readDialog(app, { timeoutMs = 20000, read = (pid) => powershell(DIALOG_SCRIPT(pid)) } = {}) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    if (app.exitCode !== undefined) throw new Error(`the app exited with ${app.exitCode} and showed no message`);
    const found = read(app.pid);
    if (found) return JSON.parse(found);
    if (Date.now() > deadline) throw new Error(`the app showed no message after ${timeoutMs}ms`);
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

export function closeDialog(pid) {
  powershell(`[void](Get-Process -Id ${pid}).CloseMainWindow()`);
}

export function removeDir(dir, { attempts = 40, waitMs = 250 } = {}) {
  const sync = new Int32Array(new SharedArrayBuffer(4));
  for (let attempt = 1; ; attempt++) {
    try {
      fs.rmSync(dir, { recursive: true, force: true });
      return !fs.existsSync(dir);
    } catch {
      if (attempt >= attempts) return false;
      Atomics.wait(sync, 0, 0, waitMs);
    }
  }
}
