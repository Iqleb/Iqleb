import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/watch-command.mjs [options] -- <command> [args...]
       node scripts/watch-command.mjs --follow <events-file>
       node scripts/watch-command.mjs --record --name <label> --start <epoch-ms> --exit <code> -- <command>
       node scripts/watch-command.mjs --hold [--name <label>] -- <command> [args...]

Runs <command> with stdin closed in its own process tree. Output goes to
<dir>/<name>.log, the verdict to <dir>/<name>.done (EXIT=, STATUS=, REASON=),
and one JSON line per event to stdout and <dir>/<name>.events: alert, stall,
resumed, suspended, cap, finish. Exits with the command's exit code, or 124 when it
killed the tree. --follow prints an events file as it grows and exits with the
command's exit code after the finish event, or with 1 after a missing event if
the file never appears and after a died event if the launcher ended without a
finish event. Every finished command appends one JSON line
to <git-common-dir>/iqleb-runs.jsonl, or to $IQLEB_RUN_LEDGER when set; an
empty value disables it. --record appends that line for a command that ran
elsewhere and runs nothing.
--heavy waits for the host-wide build slot, the folder ~/.iqleb-heavy-lock or
$IQLEB_HEAVY_LOCK, before the command starts; the wait counts toward no timer
and prints wait and acquire events. --hold takes the same slot, runs <command>
in the foreground with stdin closed, and exits with its code. --cwd runs the
command, and resolves its relative paths, in <dir> instead of the current
directory; --dir and --follow paths stay relative to the current directory.

  --name <label>        file stem (default: command name and launcher pid)
  --dir <path>          where the files go (default: <tmp>/iqleb-watch/<worktree>-<hash>)
  --idle <seconds>      no output and no tree CPU progress for this long is a stall (default 600)
  --hard-cap <seconds>  runtime after which the command runs on borrowed time (default 7200)
  --grace <seconds>     extra time before any kill, after a stall or the cap (default 300)
  --sample <seconds>    how often to inspect the log and the process tree (default 5)
  --cpu-step <seconds>  tree CPU time that counts as progress (default 1)
  --error-pattern <re>  line pattern for the first error alert (repeatable)
  --warn-pattern <re>   line pattern for the first warning alert (repeatable)
  --keep-orphans        leave processes that outlive the command running
  --cwd <dir>           run the command in this directory
  --heavy               hold the host-wide build slot while the command runs
  --hold                take the slot and run the command in the foreground, without a log
  --follow <file>      replay and follow an events file
  --follow-wait <sec>   how long --follow waits for the file to appear (default 60)`;

const DEFAULTS = { idle: 600, "hard-cap": 7200, grace: 300, sample: 5, "cpu-step": 1 };
const SUSPEND_GAP_MS = 120000;
const ERROR_PATTERNS = [
  "^\\s*error(\\[\\w+\\])?:",
  "^\\s*fatal:",
  "^npm ERR!",
  "^thread '.*' panicked",
  "\\.\\.\\. FAILED$",
];
const WARNING_PATTERNS = ["^\\s*warning:"];
const LINE_ENDING_NOTICE = /\b(?:LF|CRLF) will be replaced by (?:LF|CRLF)\b/;
const FILETIME_EPOCH_MS = 11644473600000;
const WINDOWS_HELPER_CS = `using System;
using System.Runtime.InteropServices;
using System.Text;
class IqlebWinProc {
  [DllImport("ntdll.dll")]
  static extern int NtQuerySystemInformation(int cls, IntPtr buf, int len, out int ret);
  [DllImport("kernel32.dll")]
  static extern IntPtr CreateJobObject(IntPtr attributes, IntPtr name);
  [DllImport("kernel32.dll")]
  static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
  [DllImport("kernel32.dll")]
  static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
  [DllImport("kernel32.dll")]
  static extern bool QueryInformationJobObject(IntPtr job, int cls, IntPtr buf, int len, IntPtr ret);
  [DllImport("kernel32.dll")]
  static extern bool GetProcessTimes(IntPtr process, out long creation, out long exit, out long kernel, out long user);
  [DllImport("kernel32.dll")]
  static extern bool TerminateProcess(IntPtr process, uint exitCode);
  [DllImport("kernel32.dll")]
  static extern bool CloseHandle(IntPtr handle);
  static IntPtr job = IntPtr.Zero;
  static void Attach(int pid) {
    job = CreateJobObject(IntPtr.Zero, IntPtr.Zero);
    IntPtr process = OpenProcess(0x0101, false, pid);
    if (process == IntPtr.Zero) return;
    AssignProcessToJobObject(job, process);
    CloseHandle(process);
  }
  static bool Kill(int pid, long expectedCreate) {
    IntPtr process = OpenProcess(0x1001, false, pid);
    if (process == IntPtr.Zero) return false;
    try {
      long creation, exit, kernel, user;
      if (!GetProcessTimes(process, out creation, out exit, out kernel, out user)) return false;
      if (creation != expectedCreate) return false;
      return TerminateProcess(process, 1);
    } finally {
      CloseHandle(process);
    }
  }
  static void WriteMembers() {
    if (job == IntPtr.Zero) return;
    int size = 64 * 1024;
    IntPtr list = Marshal.AllocHGlobal(size);
    try {
      if (!QueryInformationJobObject(job, 3, list, size, IntPtr.Zero)) return;
      int count = Marshal.ReadInt32(list, 4);
      for (int i = 0; i < count; i++) Console.WriteLine("J {0}", Marshal.ReadIntPtr(list, 8 + i * IntPtr.Size).ToInt64());
    } finally {
      Marshal.FreeHGlobal(list);
    }
  }
  static void Main() {
    Console.OutputEncoding = Encoding.UTF8;
    int size = 512 * 1024;
    IntPtr buf = Marshal.AllocHGlobal(size);
    try {
      string req;
      while ((req = Console.ReadLine()) != null) {
        string reqId = req;
        try {
          if (req.StartsWith("job ")) {
            Attach(int.Parse(req.Substring(4)));
            continue;
          }
          if (req.StartsWith("kill ")) {
            string[] parts = req.Split(' ');
            if (parts.Length > 1) reqId = parts[1];
            if (parts.Length != 4) throw new FormatException("invalid kill request");
            bool killed = Kill(int.Parse(parts[2]), long.Parse(parts[3]));
            Console.WriteLine(killed ? "1" : "0");
            Console.WriteLine("__END__:" + reqId);
            Console.Out.Flush();
            continue;
          }
          int ret;
          while (NtQuerySystemInformation(5, buf, size, out ret) == unchecked((int)0xC0000004)) {
            Marshal.FreeHGlobal(buf);
            size = Math.Max(size * 2, ret + 65536);
            buf = Marshal.AllocHGlobal(size);
          }
          long off = 0;
          while (true) {
            IntPtr p = new IntPtr(buf.ToInt64() + off);
            int next = Marshal.ReadInt32(p, 0);
            long create = Marshal.ReadInt64(p, 0x20);
            long user = Marshal.ReadInt64(p, 0x28);
            long kernel = Marshal.ReadInt64(p, 0x30);
            ushort nameLen = (ushort)Marshal.ReadInt16(p, 0x38);
            IntPtr namePtr = Marshal.ReadIntPtr(p, 0x40);
            long pid = Marshal.ReadIntPtr(p, 0x50).ToInt64();
            long ppid = Marshal.ReadIntPtr(p, 0x58).ToInt64();
            string name = (nameLen > 0 && namePtr != IntPtr.Zero)
              ? Marshal.PtrToStringUni(namePtr, nameLen / 2)
              : "System Idle Process";
            Console.WriteLine("{0} {1} {2} {3} {4}", pid, ppid, user + kernel, create, name);
            if (next == 0) break;
            off += next;
          }
          WriteMembers();
          Console.WriteLine("__END__:" + reqId);
        } catch (Exception ex) {
          Console.WriteLine("__ERR__:" + reqId + ": " + ex.Message);
        }
        Console.Out.Flush();
      }
    } finally {
      Marshal.FreeHGlobal(buf);
    }
  }
}
`;
const WINDOWS_QUERY =
  "$ErrorActionPreference='SilentlyContinue'; Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,UserModeTime,KernelModeTime,CreationDate,Name | ForEach-Object { '{0} {1} {2} {3} {4}' -f $_.ProcessId,$_.ParentProcessId,($_.UserModeTime+$_.KernelModeTime),$_.CreationDate.ToFileTimeUtc(),$_.Name }";

function fail(message) {
  process.stderr.write(`${message}\n${USAGE}\n`);
  process.exit(2);
}

function parse(argv) {
  if (argv.includes("--help")) {
    process.stdout.write(`${USAGE}\n`);
    process.exit(0);
  }
  const separator = argv.indexOf("--");
  const head = separator === -1 ? argv : argv.slice(0, separator);
  let values;
  try {
    ({ values } = parseArgs({
      args: head,
      options: {
        name: { type: "string" },
        dir: { type: "string" },
        idle: { type: "string" },
        "hard-cap": { type: "string" },
        grace: { type: "string" },
        sample: { type: "string" },
        "cpu-step": { type: "string" },
        "error-pattern": { type: "string", multiple: true },
        "warn-pattern": { type: "string", multiple: true },
        "keep-orphans": { type: "boolean" },
        cwd: { type: "string" },
        heavy: { type: "boolean" },
        hold: { type: "boolean" },
        follow: { type: "string" },
        "follow-wait": { type: "string" },
        record: { type: "boolean" },
        start: { type: "string" },
        exit: { type: "string" },
      },
    }));
  } catch (error) {
    fail(error.message);
  }
  if (values.follow !== undefined) {
    if (!values.follow) fail("--follow needs an events file");
    const wait = values["follow-wait"] === undefined ? 60 : Number(values["follow-wait"]);
    if (!Number.isFinite(wait) || wait < 0) fail("--follow-wait must be a non-negative number");
    return { follow: values.follow, wait };
  }
  if (separator === -1 || separator === argv.length - 1) fail("missing `-- <command>`");
  const command = argv.slice(separator + 1);
  if (values.cwd !== undefined && !fs.statSync(values.cwd, { throwIfNoEntry: false })?.isDirectory()) fail(`--cwd ${values.cwd} is not a directory`);
  if (values.record) {
    const start = Number(values.start);
    const exit = Number(values.exit);
    if (!values.name || !Number.isFinite(start) || !Number.isInteger(exit)) {
      fail("--record needs --name, --start <epoch-ms> and --exit <code>");
    }
    return { record: { name: values.name, start, exit }, command };
  }
  if (values.hold) return { hold: values.name ?? "hold", command, cwd: values.cwd };
  const options = { ...values };
  for (const [key, fallback] of Object.entries(DEFAULTS)) {
    const value = values[key] === undefined ? fallback : Number(values[key]);
    if (!Number.isFinite(value) || value < 0.001) {
      fail(`--${key} must be a positive number`);
    }
    options[key] = value;
  }
  const base = path.basename(command[0]).replace(/\.\w+$/, "");
  options.name = (values.name ?? `${base}-${process.pid}`).replace(/[^\w.-]/g, "_");
  options.dir = values.dir === undefined ? defaultDir(values.cwd) : path.resolve(values.dir);
  options.patterns = {
    error: (values["error-pattern"] ?? ERROR_PATTERNS).map((source) => new RegExp(source)),
    warning: (values["warn-pattern"] ?? WARNING_PATTERNS).map((source) => new RegExp(source)),
  };
  return { options, command, cwd: values.cwd };
}

function defaultDir(cwd = process.cwd()) {
  const top = path.resolve(git("-C", cwd, "rev-parse", "--show-toplevel") ?? cwd);
  const hash = crypto.createHash("sha256").update(top).digest("hex").slice(0, 8);
  return path.join(os.tmpdir(), "iqleb-watch", `${path.basename(top)}-${hash}`);
}

function waitFor(promise, ms) {
  let timer;
  const timeout = new Promise((resolve) => {
    timer = setTimeout(resolve, ms, null);
  });
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer));
}

function clock() {
  const skew = process.env.IQLEB_WATCH_CLOCK_SKEW_FILE;
  if (!skew) return Date.now();
  return fs.readFileSync(skew, "utf8").split("\n").reduce((now, step) => now + Number(step), Date.now());
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

let winSampler = null;
let winSeq = 0;
let winQueue = Promise.resolve();

export function closeWindowsSampler() {
  const current = winSampler;
  winSampler = null;
  if (!current) return;
  current.rejectPending(new Error("sampler closed"));
  try {
    current.child.stdin.end();
  } catch {}
  try {
    current.child.kill();
  } catch {}
}

process.once("exit", closeWindowsSampler);

function ensureWindowsHelper() {
  if (process.arch !== "x64") return null;
  const hash = crypto.createHash("sha256").update(WINDOWS_HELPER_CS).digest("hex").slice(0, 12);
  const exe = path.join(os.tmpdir(), `iqleb-winproc-${hash}.exe`);
  if (fs.existsSync(exe)) return exe;
  const csc = path.join(
    process.env.SystemRoot || "C:\\Windows",
    "Microsoft.NET",
    "Framework64",
    "v4.0.30319",
    "csc.exe",
  );
  if (!fs.existsSync(csc)) return null;
  const tag = `${process.pid}-${Date.now()}-${Math.random().toString(16).slice(2, 8)}`;
  const tmpCs = path.join(os.tmpdir(), `iqleb-winproc-${tag}.cs`);
  const tmpExe = path.join(os.tmpdir(), `iqleb-winproc-${tag}.exe`);
  try {
    fs.writeFileSync(tmpCs, WINDOWS_HELPER_CS, "utf8");
    const built = spawnSync(csc, ["/nologo", "/optimize+", "/platform:x64", `/out:${tmpExe}`, tmpCs], {
      stdio: "ignore",
      windowsHide: true,
      timeout: 30000,
    });
    if (built.status === 0 && fs.existsSync(tmpExe)) {
      try {
        fs.renameSync(tmpExe, exe);
      } catch {}
    }
  } catch {
  } finally {
    fs.rmSync(tmpCs, { force: true });
    fs.rmSync(tmpExe, { force: true });
  }
  return fs.existsSync(exe) ? exe : null;
}

function capturePowerShell(timeoutMs) {
  return new Promise((resolve, reject) => {
    const child = spawn(
      "powershell.exe",
      ["-NoProfile", "-NonInteractive", "-Command", WINDOWS_QUERY],
      { stdio: ["ignore", "pipe", "ignore"], windowsHide: true },
    );
    let output = "";
    const timer = setTimeout(() => child.kill(), timeoutMs);
    child.stdout.on("data", (chunk) => {
      output += chunk;
    });
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      if (code === 0) resolve(output);
      else reject(new Error(`powershell.exe exited with ${code}`));
    });
  });
}

function startWindowsSampler() {
  if (winSampler) return winSampler;
  const helper = ensureWindowsHelper();
  if (!helper) return null;
  const child = spawn(helper, [], {
    stdio: ["pipe", "pipe", "ignore"],
    windowsHide: true,
  });
  let buf = "";
  let pending = null;
  const unrefChild = () => {
    child.unref();
    child.stdin.unref?.();
    child.stdout.unref?.();
  };
  const refChild = () => {
    child.ref();
    child.stdin.ref?.();
    child.stdout.ref?.();
  };
  const state = {
    child,
    attach(pid) {
      child.stdin.write(`job ${pid}\n`, (err) => err && closeWindowsSampler());
    },
    request(reqId, timeoutMs, command = String(reqId)) {
      return new Promise((resolve, reject) => {
        refChild();
        const lines = [];
        const timer = setTimeout(() => {
          pending = null;
          closeWindowsSampler();
          reject(new Error(`powershell.exe timed out after ${timeoutMs}ms`));
        }, timeoutMs);
        pending = { reqId, lines, resolve, reject, timer };
        child.stdin.write(`${command}\n`, (err) => {
          if (err && pending?.reqId === reqId) {
            clearTimeout(timer);
            pending = null;
            unrefChild();
            closeWindowsSampler();
            reject(err);
          }
        });
      });
    },
    rejectPending(error) {
      if (!pending) return;
      const active = pending;
      pending = null;
      clearTimeout(active.timer);
      unrefChild();
      active.reject(error);
    },
  };
  child.stdin.on("error", () => {});
  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk) => {
    buf += chunk;
    for (;;) {
      const nl = buf.indexOf("\n");
      if (nl < 0) break;
      const line = buf.slice(0, nl).replace(/\r$/, "");
      buf = buf.slice(nl + 1);
      if (!pending) continue;
      if (line === `__END__:${pending.reqId}`) {
        const active = pending;
        pending = null;
        clearTimeout(active.timer);
        unrefChild();
        active.resolve(active.lines.join("\n"));
      } else if (line.startsWith(`__ERR__:${pending.reqId}:`)) {
        const active = pending;
        pending = null;
        clearTimeout(active.timer);
        unrefChild();
        active.reject(new Error(line.slice(`__ERR__:${active.reqId}:`.length).trim() || "powershell.exe query failed"));
      } else if (line) {
        pending.lines.push(line);
      }
    }
  });
  child.on("error", (error) => {
    if (winSampler === state) winSampler = null;
    state.rejectPending(error);
  });
  child.on("close", (code) => {
    if (winSampler === state) winSampler = null;
    state.rejectPending(new Error(`powershell.exe exited with ${code}`));
  });
  unrefChild();
  winSampler = state;
  return state;
}

function captureWindowsProcesses(timeoutMs = 45000) {
  const run = winQueue.then(() => {
    const sampler = startWindowsSampler();
    return sampler ? sampler.request(++winSeq, timeoutMs) : capturePowerShell(timeoutMs);
  });
  winQueue = run.catch(() => {});
  return run;
}

export function killWindowsProcess(pid, created, timeoutMs = 10000) {
  if (process.platform !== "win32" || typeof created !== "string" || !/^\d+$/.test(created)) {
    return Promise.resolve(null);
  }
  const run = winQueue.then(async () => {
    const sampler = startWindowsSampler();
    if (!sampler) return null;
    const reqId = ++winSeq;
    const output = await sampler.request(reqId, timeoutMs, `kill ${reqId} ${pid} ${created}`);
    return output.trim() === "1";
  });
  winQueue = run.catch(() => {});
  return run;
}

export async function snapshot() {
  const sampleDelayMs = Number(process.env.IQLEB_WATCH_SAMPLE_DELAY_MS);
  if (sampleDelayMs > 0) await sleep(sampleDelayMs);
  if (process.platform === "win32") {
    const output = await captureWindowsProcesses(45000);
    const members = new Set([...output.matchAll(/^J (\d+)$/gm)].map((match) => Number(match[1])));
    return output.split(/\r?\n/).flatMap((line) => {
      const match = /^(\d+) (\d+) (\d+) (\d+) (.*)$/.exec(line.trim());
      if (!match) return [];
      const [, pid, ppid, cpu, created, name] = match;
      return [
        {
          pid: Number(pid),
          ppid: Number(ppid),
          pgid: -1,
          cpu: Number(cpu) / 1e7,
          born: Number(created) / 1e4 - FILETIME_EPOCH_MS,
          created,
          key: `${pid}:${created}`,
          job: members.has(Number(pid)),
          name,
        },
      ];
    });
  }
  if (process.platform === "linux") {
    const processes = [];
    for (const entry of fs.readdirSync("/proc")) {
      if (!/^\d+$/.test(entry)) continue;
      let text;
      try {
        text = fs.readFileSync(`/proc/${entry}/stat`, "utf8");
      } catch {
        continue;
      }
      const close = text.lastIndexOf(")");
      const fields = text.slice(close + 2).split(" ");
      if (fields[0] === "Z") continue;
      processes.push({
        pid: Number(entry),
        ppid: Number(fields[1]),
        pgid: Number(fields[2]),
        cpu: (Number(fields[11]) + Number(fields[12])) / 100,
        key: `${entry}:${fields[19]}`,
        name: text.slice(text.indexOf("(") + 1, close),
      });
    }
    return processes;
  }
  const listed = spawnSync("ps", ["-A", ...["pid", "ppid", "pgid", "stat", "time", "lstart", "comm"].flatMap((column) => ["-o", `${column}=`])], {
    encoding: "utf8",
    env: { ...process.env, LC_ALL: "C", TZ: "UTC" },
    maxBuffer: 1 << 26,
    timeout: 45000,
  });
  if (listed.status !== 0) throw new Error(`no process sampler for ${process.platform}: ps ${listed.error?.message ?? `exited ${listed.status}`}`);
  const processes = listed.stdout.split("\n").flatMap((line) => {
    const match = /^\s*(\d+)\s+(\d+)\s+(\d+)\s+(\S+)\s+([\d:.-]+)\s+(\S+\s+\S+\s+\d+\s+[\d:]+\s+\d+)\s+(.*)$/.exec(line);
    if (!match || match[4].startsWith("Z")) return [];
    const [, pid, ppid, pgid, , time, started, name] = match;
    return [
      {
        pid: Number(pid),
        ppid: Number(ppid),
        pgid: Number(pgid),
        cpu: cpuSeconds(time),
        key: `${pid}:${started}`,
        name: path.basename(name),
      },
    ];
  });
  if (processes.length === 0) throw new Error(`no process sampler for ${process.platform}: ps listed no process`);
  return processes;
}

function cpuSeconds(time) {
  const units = [1, 60, 3600, 86400];
  return time.split(/[-:]/).reverse().reduce((total, part, index) => total + Number(part) * units[index], 0);
}

export function treeOf(processes, root, since, { includeRoot = true, rootKey = null } = {}) {
  const children = new Map();
  for (const entry of processes) {
    if (!children.has(entry.ppid)) children.set(entry.ppid, []);
    children.get(entry.ppid).push(entry);
  }
  const found = new Map();
  for (const entry of processes) {
    const isRoot = includeRoot && entry.pid === root && (!rootKey || entry.key === rootKey);
    if (isRoot || entry.pgid === root || entry.job) found.set(entry.pid, entry);
  }
  const pending = includeRoot && (!rootKey || found.has(root)) ? [root, ...found.keys()] : [...found.keys()];
  while (pending.length > 0) {
    for (const entry of children.get(pending.pop()) ?? []) {
      const recent = entry.born === undefined || entry.born >= since;
      if (recent && !found.has(entry.pid)) {
        found.set(entry.pid, entry);
        pending.push(entry.pid);
      }
    }
  }
  return found;
}

export function selectMembers(processes, { root, since, knownKeys = [], includeRoot = true, rootKey = null, selfPid = process.pid }) {
  const found = treeOf(processes, root, since, { includeRoot, rootKey });
  const children = new Map();
  for (const entry of processes) {
    if (!children.has(entry.ppid)) children.set(entry.ppid, []);
    children.get(entry.ppid).push(entry);
  }
  const pending = [];
  const known = new Set(knownKeys);
  for (const entry of processes) {
    if (known.has(entry.key) && !found.has(entry.pid)) {
      found.set(entry.pid, entry);
      pending.push(entry.pid);
    }
  }
  while (pending.length > 0) {
    for (const entry of children.get(pending.pop()) ?? []) {
      const recent = entry.born === undefined || entry.born >= since;
      if (recent && !found.has(entry.pid)) {
        found.set(entry.pid, entry);
        pending.push(entry.pid);
      }
    }
  }
  found.delete(selfPid);
  return found;
}

function resolveCommand([command, ...args]) {
  if (process.platform !== "win32") return { file: command, args, options: {} };
  const extensions = path.extname(command) ? [""] : [".exe", ".com", ".cmd", ".bat"];
  const hasDirectory = /[\\/]/.test(command);
  const directories = hasDirectory ? [""] : (process.env.PATH ?? "").split(path.delimiter);
  for (const directory of directories) {
    for (const extension of extensions) {
      const candidate = path.join(directory, command + extension);
      if (!fs.existsSync(candidate) || !fs.statSync(candidate).isFile()) continue;
      if (!/\.(cmd|bat)$/i.test(candidate)) return { file: candidate, args, options: {} };
      const line = [candidate, ...args].map((arg) => `"${arg.replaceAll('"', '""')}"`).join(" ");
      return {
        file: process.env.ComSpec ?? "cmd.exe",
        args: ["/d", "/s", "/c", `"${line}"`],
        options: { windowsVerbatimArguments: true },
      };
    }
  }
  return { file: command, args, options: {} };
}

function git(...args) {
  const result = spawnSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], timeout: 20000, windowsHide: true });
  return result.status === 0 ? result.stdout.trim() : null;
}

function runLedger() {
  const configured = process.env.IQLEB_RUN_LEDGER;
  if (configured !== undefined) return configured === "" ? null : path.resolve(configured);
  const common = git("rev-parse", "--path-format=absolute", "--git-common-dir");
  return common && path.join(common, "iqleb-runs.jsonl");
}

const iso = (ms) => new Date(ms).toISOString();
const secs = (ms) => Math.round(ms / 100) / 10;
const clip = (line) => (line.length > 160 ? `${line.slice(0, 160)}...` : line);

function ledger(name, command) {
  const file = runLedger();
  const where = file && { branch: git("rev-parse", "--abbrev-ref", "HEAD"), head: git("rev-parse", "HEAD") };
  return (times, fields) => {
    const entry = { ...times, host: os.hostname(), cwd: process.cwd(), ...where, name, command: command.join(" "), ...fields };
    try {
      fs.appendFileSync(file, `${JSON.stringify(entry)}\n`);
    } catch {}
  };
}

function startRun(name, command, start = Date.now()) {
  const note = ledger(name, command);
  return (status, exit) => {
    const end = Date.now();
    note({ start: iso(start), end: iso(end) }, { status, exit, seconds: secs(end - start) });
  };
}

const heavyLock = () => process.env.IQLEB_HEAVY_LOCK || path.join(os.homedir(), ".iqleb-heavy-lock");
const tag = (owner) => `${owner?.pid} ${owner?.start}`;
const interruption = () =>
  new Promise((resolve) => {
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.once(signal, () => resolve(signal));
  });

function readOwner(lock) {
  let text = null;
  let missing = false;
  try {
    text = fs.readFileSync(path.join(lock, "owner.txt"), "utf8");
  } catch (error) {
    missing = error.code === "ENOENT";
  }
  let record = null;
  try {
    record = JSON.parse(text);
  } catch {}
  return { text, record, missing };
}

const refused = (error) => process.platform === "win32" && ["EPERM", "EACCES", "EBUSY"].includes(error.code);

let ownerFailures = Number(process.env.IQLEB_WATCH_OWNER_FAILURES) || 0;
const tempOwner = (lock) => path.join(lock, `owner-${process.pid}.tmp`);

function writeOwner(lock, record, id) {
  const temp = tempOwner(lock);
  const owner = path.join(lock, "owner.txt");
  if (ownerFailures > 0) {
    ownerFailures--;
    fs.writeFileSync(temp, "");
    throw Object.assign(new Error(`ENOSPC: no space left on device, write '${temp}'`), { code: "ENOSPC" });
  }
  fs.writeFileSync(temp, `${JSON.stringify(record)}\n`);
  if (id && identity(lock)?.id !== id) throw new Error(`${lock} was taken over before its owner was written`);
  try {
    fs.renameSync(temp, owner);
  } catch (error) {
    if (!refused(error)) throw error;
    fs.rmSync(owner, { force: true });
    fs.renameSync(temp, owner);
  }
}

function ownerState(owner, processes, mine) {
  const keys = new Set(processes?.map((entry) => entry.key));
  if (typeof owner?.key !== "string" || owner.host !== os.hostname() || !keys.has(mine)) return "unknown";
  return keys.has(owner.key) || keys.has(owner.child) ? "alive" : "dead";
}

const GRACE_MS = 30000;
const claimHeld = () => fs.existsSync(process.env.IQLEB_WATCH_CLAIM_HOLD ?? "");

async function claim(lock, record) {
  const from = Date.now();
  try {
    fs.mkdirSync(lock);
  } catch (error) {
    if (error.code === "EEXIST" || error.code === "EPERM") return false;
    throw error;
  }
  const id = identity(lock)?.id;
  if (!id || Date.now() - from >= GRACE_MS / 2) return false;
  while (claimHeld()) await sleep(20);
  try {
    writeOwner(lock, record, id);
  } catch (error) {
    fs.rmSync(tempOwner(lock), { force: true });
    if (identity(lock)?.id !== id) return false;
    try {
      fs.rmdirSync(lock);
    } catch {}
    throw error;
  }
  while (fs.existsSync(path.join(lock, "reap")) && identity(lock)?.id === id) await sleep(20);
  return identity(lock)?.id === id && !readOwner(lock).missing;
}

function bury(lock, text) {
  const grave = `${lock}.gone-${process.pid}-${Date.now()}`;
  const owner = path.join(lock, "owner.txt");
  try {
    fs.renameSync(lock, grave);
  } catch (error) {
    if (!refused(error) || text === null) return false;
    try {
      fs.rmSync(owner, { force: true });
      fs.renameSync(lock, grave);
    } catch {
      try {
        fs.writeFileSync(owner, text, { flag: "wx" });
      } catch {}
      return false;
    }
  }
  try {
    fs.rmSync(grave, { recursive: true, force: true });
  } catch {}
  return true;
}

const identity = (lock) => {
  const stat = fs.statSync(lock, { bigint: true, throwIfNoEntry: false });
  return stat && { id: `${stat.dev}:${stat.ino}:${stat.birthtimeNs}`, age: Date.now() - Number(stat.mtimeMs) };
};

function pendingOwner(lock, processes, mine) {
  return fs.readdirSync(lock).some((name) => {
    const pid = /^owner-(\d+)\.tmp$/.exec(name)?.[1];
    if (!pid) return false;
    if (running(Number(pid))) return true;
    try {
      return ownerState(JSON.parse(fs.readFileSync(path.join(lock, name), "utf8")), processes, mine) !== "dead";
    } catch (error) {
      return !(error instanceof SyntaxError);
    }
  });
}

function orphan(lock, processes, mine) {
  const found = identity(lock);
  if (!found || found.age < GRACE_MS) return null;
  try {
    return pendingOwner(lock, processes, mine) ? null : found.id;
  } catch {
    return null;
  }
}

function reap(lock, text, id) {
  const marker = path.join(lock, "reap");
  try {
    fs.mkdirSync(marker);
  } catch {
    return false;
  }
  const same = id === null || identity(lock)?.id === id;
  const now = readOwner(lock);
  if (same && now.text === text && (id === null || now.missing) && bury(lock, text)) return true;
  try {
    fs.rmdirSync(marker);
  } catch {}
  return false;
}

function running(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}

const waitMarkers = () =>
  (process.env.IQLEB_WATCH_WAITS ?? "").split(path.delimiter).filter(Boolean).map((dir) => path.join(dir, `${process.pid}`));

function markWait(waiting) {
  for (const marker of waitMarkers()) {
    try {
      if (waiting) fs.writeFileSync(marker, "");
      else fs.rmSync(marker, { force: true });
    } catch {}
  }
}

function anyWaiting(dir) {
  try {
    return fs.readdirSync(dir).filter((pid) => running(Number(pid)) || fs.rmSync(path.join(dir, pid), { force: true })).length > 0;
  } catch {
    return false;
  }
}

function enlist(queue, me) {
  fs.mkdirSync(queue, { recursive: true });
  const ticket = path.join(queue, `${String(Date.now()).padStart(15, "0")}-${me.pid}.json`);
  fs.writeFileSync(`${ticket}.tmp`, JSON.stringify(me));
  fs.renameSync(`${ticket}.tmp`, ticket);
  return ticket;
}

async function ahead(queue, ticket, mine) {
  let names;
  try {
    names = fs.readdirSync(queue).filter((name) => name.endsWith(".json")).sort();
  } catch {
    return 0;
  }
  const before = ticket ? names.slice(0, names.indexOf(path.basename(ticket))) : names;
  if (before.length === 0) return 0;
  const processes = await snapshot().catch(() => null);
  let count = 0;
  for (const name of before) {
    const file = path.join(queue, name);
    let record = null;
    try {
      record = JSON.parse(fs.readFileSync(file, "utf8"));
    } catch (error) {
      if (error.code === "ENOENT") continue;
      if (Date.now() - (fs.statSync(file, { throwIfNoEntry: false })?.mtimeMs ?? 0) < 60000) {
        count++;
        continue;
      }
    }
    const state = ownerState(record, processes, mine);
    if (state === "alive" || (state === "unknown" && running(record?.pid))) count++;
    else fs.rmSync(file, { force: true });
  }
  return count;
}

let keyFailures = Number(process.env.IQLEB_WATCH_KEY_FAILURES) || 0;
const keyHeld = () => fs.existsSync(process.env.IQLEB_WATCH_KEY_HOLD ?? "");

async function keyOf(pid, interrupted = new Promise(() => {}), tries = 5) {
  for (let attempt = 1; ; attempt++) {
    const processes = keyHeld() ? [] : keyFailures > 0 ? (keyFailures--, []) : await snapshot().catch(() => []);
    const key = processes.find((entry) => entry.pid === pid)?.key;
    if (key || attempt >= tries || !running(pid) || (await waitFor(interrupted, 1000))) return key ?? null;
  }
}

async function acquireSlot(name, command, interrupted, pollMs, say) {
  const lock = heavyLock();
  const held = process.env.IQLEB_HEAVY_HELD;
  if (held && held === tag(readOwner(lock).record)) return { held, release() {}, adopt() {} };
  const note = ledger(name, command);
  const pid = process.pid;
  const mine = await keyOf(pid, interrupted);
  const me = { pid, key: mine, child: null, host: os.hostname(), cwd: process.cwd(), name, command: command.join(" "), start: iso(Date.now()) };
  const since = Date.now();
  const queue = `${lock}.queue`;
  const beat = Number(process.env.IQLEB_WATCH_WAIT_BEAT_MS) || 60000;
  const bound = Number(process.env.IQLEB_HEAVY_ALERT_MS) || 300000;
  let stuck = since;
  let ticket = null;
  let told = { ahead: 0, at: since };
  const leave = () => {
    markWait(false);
    if (ticket) fs.rmSync(ticket, { force: true });
  };
  process.once("exit", leave);
  let owner;
  let shown;
  let takeover;
  for (;;) {
    if (ticket && !fs.existsSync(ticket)) ticket = null;
    const queued = await ahead(queue, ticket, mine);
    if (queued === 0 && (await claim(lock, me))) {
      leave();
      break;
    }
    ticket ??= enlist(queue, me);
    markWait(true);
    if (queued !== told.ahead || Date.now() - told.at >= beat) {
      told = { ahead: queued, at: Date.now() };
      say("queue", { lock, ahead: queued, waitedSec: secs(Date.now() - since) });
    }
    const { text, record, missing } = readOwner(lock);
    const processes = await snapshot().catch(() => null);
    const state = ownerState(record, processes, mine);
    const id = queued === 0 && missing ? orphan(lock, processes, mine) : null;
    if (queued === 0 && (state === "dead" || id !== null) && reap(lock, text, id)) {
      takeover = record ?? { text };
      continue;
    }
    if (text !== null || (!owner && queued === 0)) {
      owner = typeof record?.key === "string" ? record : { text: text && clip(text.trim()) };
      if (text !== shown) {
        shown = text;
        say("wait", { lock, state, owner });
      }
    }
    if (queued > 0 || state === "alive") stuck = Date.now();
    else if (Date.now() - stuck >= bound) {
      const line = `first in the queue for ${secs(Date.now() - stuck)} s and cannot claim ${lock}`;
      stuck = Date.now();
      say("alert", { kind: "heavy-slot", line, lock, waitedSec: secs(Date.now() - since), owner });
    }
    if (await waitFor(interrupted, pollMs)) {
      leave();
      note({ start: iso(since), end: iso(Date.now()) }, { lock: "wait", pid, seconds: secs(Date.now() - since), owner });
      return null;
    }
  }
  const at = Date.now();
  if (owner) note({ start: iso(since), end: iso(at) }, { lock: "wait", pid, seconds: secs(at - since), owner });
  note({ start: iso(at) }, { lock: "acquire", pid, key: mine, takeover });
  say("acquire", { lock, waitedSec: secs(at - since), takeover });
  let released = false;
  const release = () => {
    if (released) return;
    released = true;
    note({ start: iso(at), end: iso(Date.now()) }, { lock: "release", pid, key: mine, seconds: secs(Date.now() - at) });
    const { text, record } = readOwner(lock);
    if (tag(record) === tag(me)) bury(lock, text);
  };
  process.once("exit", release);
  const adopt = async (child) => {
    const key = await keyOf(child, undefined, Infinity);
    if (!key || released || tag(readOwner(lock).record) !== tag(me)) return;
    try {
      writeOwner(lock, { ...me, child: key });
    } catch {}
  };
  return { held: tag(me), release, adopt };
}

function readTail(file, count) {
  const size = fs.statSync(file).size;
  const length = Math.min(size, 16384);
  const buffer = Buffer.alloc(length);
  const fd = fs.openSync(file, "r");
  try {
    fs.readSync(fd, buffer, 0, length, size - length);
  } finally {
    fs.closeSync(fd);
  }
  return buffer
    .toString("utf8")
    .split(/\r\n|\r|\n/)
    .filter((line) => line.trim() !== "")
    .slice(-count)
    .map(clip);
}

function createScanner(file, patterns) {
  let offset = 0;
  let carry = "";
  const counts = { error: 0, warning: 0 };
  return {
    counts,
    scan() {
      const alerts = [];
      const fd = fs.openSync(file, "r");
      try {
        const size = fs.fstatSync(fd).size;
        while (offset < size) {
          const buffer = Buffer.alloc(Math.min(size - offset, 1 << 20));
          const read = fs.readSync(fd, buffer, 0, buffer.length, offset);
          if (read === 0) break;
          offset += read;
          const lines = (carry + buffer.toString("utf8", 0, read)).split(/\r\n|\r|\n/);
          carry = lines.pop().slice(-4096);
          for (const line of lines) {
            if (LINE_ENDING_NOTICE.test(line)) continue;
            for (const kind of ["error", "warning"]) {
              if (!patterns[kind].some((pattern) => pattern.test(line))) continue;
              counts[kind] += 1;
              if (counts[kind] === 1) alerts.push({ kind, line: clip(line.trim()) });
              break;
            }
          }
        }
      } finally {
        fs.closeSync(fd);
      }
      return alerts;
    },
  };
}

const liveFile = (events) => `${events.replace(/\.events$/, "")}.live`;

async function announce(events) {
  const id = `iqleb-watch-${crypto.randomBytes(8).toString("hex")}`;
  const address = process.platform === "win32" ? `\\\\.\\pipe\\${id}` : path.join(os.tmpdir(), `${id}.sock`);
  const live = liveFile(events);
  fs.rmSync(live, { force: true });
  const server = net.createServer((socket) => socket.on("error", () => {}).resume().unref());
  const listening = await new Promise((resolve) => {
    server.on("error", () => resolve(false));
    server.listen(address, () => resolve(true));
  });
  if (!listening) return;
  server.unref();
  process.once("exit", () => server.close());
  fs.writeFileSync(live, address);
}

function launcherDeath(events) {
  return new Promise((resolve) => {
    let address;
    try {
      address = fs.readFileSync(liveFile(events), "utf8");
    } catch {}
    if (!address) return resolve(false);
    let connected = false;
    let code;
    const socket = net.connect(address, () => (connected = true));
    socket.on("error", (error) => (code = error.code));
    socket.on("close", () => resolve(connected || code === "ENOENT" || code === "ECONNREFUSED"));
    socket.resume().unref();
  });
}

async function follow(file, waitSec) {
  let offset = 0;
  let seen = false;
  let dead = false;
  let death = null;
  const deadline = Date.now() + waitSec * 1000;
  for (;;) {
    let text = "";
    try {
      const size = fs.statSync(file).size;
      seen = true;
      if (size > offset) {
        const buffer = Buffer.alloc(size - offset);
        const fd = fs.openSync(file, "r");
        try {
          fs.readSync(fd, buffer, 0, buffer.length, offset);
        } finally {
          fs.closeSync(fd);
        }
        text = buffer.toString("utf8");
      }
    } catch {}
    const end = text.lastIndexOf("\n") + 1;
    offset += Buffer.byteLength(text.slice(0, end));
    for (const line of text.slice(0, end).split("\n").filter(Boolean)) {
      process.stdout.write(`${line}\n`);
      if (line.startsWith('{"event":"finish"')) return JSON.parse(line).exit ?? 0;
    }
    if (dead) {
      process.stdout.write(`${JSON.stringify({ event: "died", file, reason: "the launcher ended without a finish event" })}\n`);
      return 1;
    }
    if (!seen && Date.now() >= deadline) {
      process.stdout.write(`${JSON.stringify({ event: "missing", file, waitedSec: waitSec })}\n`);
      return 1;
    }
    if (seen) death ??= launcherDeath(file);
    const ended = await waitFor(death ?? sleep(500), 500);
    if (ended === false) {
      death = null;
      await sleep(500);
    }
    dead = ended === true;
  }
}

async function watch(options, command) {
  fs.mkdirSync(options.dir, { recursive: true });
  const log = path.join(options.dir, `${options.name}.log`);
  const done = path.join(options.dir, `${options.name}.done`);
  const events = path.join(options.dir, `${options.name}.events`);
  fs.rmSync(done, { force: true });
  await announce(events);
  fs.writeFileSync(events, "");
  const emit = (event, fields) => {
    const line = `${JSON.stringify({ event, name: options.name, ...fields })}\n`;
    fs.appendFileSync(events, line);
    process.stdout.write(line);
  };
  const interrupted = interruption();
  const slot = options.heavy ? await acquireSlot(options.name, command, interrupted, options.sample * 1000, emit) : {};
  if (!slot) {
    const reason = "signal while waiting for the heavy slot";
    fs.writeFileSync(done, ["EXIT=130", "STATUS=failed", `REASON=${reason}`, "DURATION=0", ""].join("\n"));
    emit("finish", { status: "failed", exit: 130, reason, durationSec: 0, done });
    return 130;
  }
  const waits = path.join(options.dir, `${options.name}.waits`);
  fs.rmSync(waits, { recursive: true, force: true });
  fs.mkdirSync(waits);
  const fd = fs.openSync(log, "w");
  const finishRun = startRun(options.name, command);
  const resolved = resolveCommand(command);
  const job = process.platform === "win32" && !options["keep-orphans"] ? startWindowsSampler() : null;
  if (job) await captureWindowsProcesses().catch(() => {});
  const startedAt = Date.now();
  const child = spawn(resolved.file, resolved.args, {
    ...resolved.options,
    env: {
      ...process.env,
      ...(slot.held && { IQLEB_HEAVY_HELD: slot.held }),
      IQLEB_WATCH_WAITS: [process.env.IQLEB_WATCH_WAITS, waits].filter(Boolean).join(path.delimiter),
    },
    stdio: ["ignore", fd, fd],
    detached: process.platform !== "win32",
    windowsHide: true,
  });
  fs.closeSync(fd);
  if (child.pid) {
    job?.attach(child.pid);
    slot.adopt?.(child.pid);
  }
  process.stderr.write(`watch: pid=${child.pid} log=${log} done=${done} events=${events}\n`);

  let exit = null;
  const exited = new Promise((resolve) => {
    child.once("error", (error) => resolve({ code: 127, signal: null, error }));
    child.once("exit", (code, signal) => resolve({ code, signal }));
  });
  exited.then((result) => {
    exit = result;
  });
  const scanner = createScanner(log, options.patterns);
  const known = new Map();
  const cpuSeen = new Map();
  let samplerOk = true;
  let samplerWarned = false;
  let rootKey = null;
  let lastSize = 0;
  let cpuSinceProgress = 0;
  let runningSince = clock();
  let lastProgress = runningSince;
  let lastTick = runningSince;
  let suspendedMs = 0;
  let lastTree = [];
  let stallReported = false;
  let capReported = false;
  const idleMs = options.idle * 1000;
  const graceMs = options.grace * 1000;
  const capMs = options["hard-cap"] * 1000;

  async function living() {
    const processes = await snapshot();
    return selectMembers(processes, {
      root: child.pid,
      since: startedAt - 2000,
      knownKeys: known.keys(),
      includeRoot: process.platform !== "win32" || !exit,
      rootKey,
      selfPid: process.pid,
    });
  }

  async function terminateProcess(entry) {
    if (process.platform === "win32" && entry.created) {
      let terminated = false;
      try {
        terminated = await killWindowsProcess(entry.pid, entry.created);
      } catch {
        return false;
      }
      if (terminated !== null) return terminated;
    }
    try {
      process.kill(entry.pid, "SIGKILL");
      return true;
    } catch {
      return false;
    }
  }

  async function killTree() {
    const killed = new Set();
    for (let attempt = 0; ; attempt++) {
      const members = await living();
      if (members.size === 0) return { killed, survivors: 0 };
      if (attempt === 4) return { killed, survivors: members.size };
      for (const [pid, entry] of members.entries()) {
        if (await terminateProcess(entry)) killed.add(pid);
      }
      await sleep(150);
    }
  }

  async function killTreeOrRoot() {
    try {
      return await killTree();
    } catch {
      if (process.platform === "win32") {
        if (!exit) {
          spawnSync("taskkill", ["/pid", String(child.pid), "/t", "/f"], { stdio: "ignore" });
          try {
            process.kill(child.pid, "SIGKILL");
          } catch {}
        }
      } else {
        try {
          process.kill(-child.pid, "SIGKILL");
        } catch {}
      }
      return { killed: new Set(), survivors: 0 };
    }
  }

  async function tick() {
    for (const alert of scanner.scan()) emit("alert", alert);
    let progressed = false;
    try {
      const members = treeOf(await snapshot(), child.pid, startedAt - 2000, { includeRoot: true, rootKey });
      samplerOk = true;
      if (exit) return null;
      rootKey ??= members.get(child.pid)?.key ?? null;
      for (const member of members.values()) {
        known.set(member.key, member);
        cpuSinceProgress += Math.max(0, member.cpu - (cpuSeen.get(member.key) ?? 0));
        cpuSeen.set(member.key, member.cpu);
      }
      lastTree = [...members.values()];
      if (cpuSinceProgress >= options["cpu-step"]) {
        cpuSinceProgress = 0;
        progressed = true;
      }
    } catch (error) {
      samplerOk = false;
      if (!samplerWarned) {
        samplerWarned = true;
        emit("alert", { kind: "sampler", line: clip(error.message) });
      }
    }
    if (exit) return null;
    const size = fs.statSync(log).size;
    if (size > lastSize) progressed = true;
    lastSize = size;
    const now = clock();
    const gap = now - lastTick;
    lastTick = now;
    const suspended = gap >= SUSPEND_GAP_MS + options.sample * 1000;
    if (suspended) {
      suspendedMs += gap;
      emit("suspended", { gapSec: Math.round(gap / 1000) });
    }
    if (suspended || anyWaiting(waits)) {
      runningSince += gap;
      lastProgress += gap;
    }
    if (progressed) lastProgress = now;
    const idleFor = now - lastProgress;
    if (idleFor >= idleMs && !stallReported) {
      stallReported = true;
      emit("stall", {
        idleSec: Math.round(idleFor / 1000),
        killInSec: samplerOk ? Math.round(options.grace) : null,
        cpuSampling: samplerOk,
        log,
        tree: lastTree
          .sort((a, b) => b.cpu - a.cpu)
          .slice(0, 8)
          .map((member) => ({ pid: member.pid, name: member.name, cpuSec: Math.round(member.cpu * 100) / 100 })),
        tail: readTail(log, 3),
      });
    } else if (idleFor < idleMs && stallReported) {
      stallReported = false;
      emit("resumed", {});
    }
    if (stallReported && samplerOk && idleFor >= idleMs + graceMs) return "stalled";
    const elapsed = now - runningSince;
    if (elapsed >= capMs && !capReported && !(stallReported && samplerOk)) {
      capReported = true;
      emit("cap", { elapsedSec: Math.round(elapsed / 1000), killInSec: Math.round(options.grace), log });
    }
    if (elapsed >= capMs + graceMs) return "hard-cap";
    return null;
  }

  let verdict = null;
  while (!exit && !verdict) {
    const woke = await waitFor(Promise.race([exited, interrupted]), options.sample * 1000);
    if (exit) break;
    if (typeof woke === "string") verdict = `signal:${woke}`;
    else if (woke === null) verdict = await tick();
  }

  let killedProcesses = 0;
  let survivors = 0;
  if (verdict) {
    ({ survivors, killed: { size: killedProcesses } } = await killTreeOrRoot());
    exit = (await waitFor(exited, 5000)) ?? { code: null, signal: "SIGKILL" };
  } else if (!options["keep-orphans"] && child.pid && !exit.error) {
    try {
      ({ survivors, killed: { size: killedProcesses } } = await killTree());
    } catch {}
  }
  for (const alert of scanner.scan()) emit("alert", alert);

  const reason = verdict ?? (exit.error ? `spawn-failed: ${exit.error.message}` : undefined);
  const status = verdict ? "killed" : exit.error ? "failed" : "exited";
  const code = verdict
    ? 124
    : (exit.code ?? 128 + (os.constants.signals[exit.signal] ?? 0));
  const durationSec = Math.round((Date.now() - startedAt) / 100) / 10;
  fs.writeFileSync(
    done,
    [`EXIT=${code}`, `STATUS=${status}`, `REASON=${reason ?? ""}`, `DURATION=${durationSec}`, ""].join("\n"),
  );
  emit("finish", {
    status,
    exit: code,
    reason,
    durationSec,
    suspendedSec: Math.round(suspendedMs / 1000) || undefined,
    errors: scanner.counts.error,
    warnings: scanner.counts.warning,
    killedProcesses: killedProcesses || undefined,
    survivors: survivors || undefined,
    log,
    done,
    tail: readTail(log, 8),
  });
  finishRun(status, code);
  slot.release?.();
  closeWindowsSampler();
  return code;
}

async function hold(name, command) {
  const interrupted = interruption();
  const say = (event, fields) => process.stderr.write(`${JSON.stringify({ event, name, ...fields })}\n`);
  const slot = await acquireSlot(name, command, interrupted, DEFAULTS.sample * 1000, say);
  closeWindowsSampler();
  if (!slot) return 130;
  const resolved = resolveCommand(command);
  const child = spawn(resolved.file, resolved.args, {
    ...resolved.options,
    stdio: ["ignore", "inherit", "inherit"],
    env: { ...process.env, IQLEB_HEAVY_HELD: slot.held },
    windowsHide: true,
  });
  if (child.pid) slot.adopt(child.pid);
  interrupted.then(() => child.kill());
  const code = await new Promise((resolve) => {
    child.once("error", () => resolve(127));
    child.once("exit", (exit, signal) => resolve(exit ?? 128 + (os.constants.signals[signal] ?? 0)));
  });
  slot.release();
  return code;
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) {
  process.stdout.on("error", () => {});
  const parsed = parse(process.argv.slice(2));
  if (parsed.cwd !== undefined) process.chdir(parsed.cwd);
  if (parsed.follow) {
    process.exitCode = await follow(parsed.follow, parsed.wait);
  } else if (parsed.record) {
    startRun(parsed.record.name, parsed.command, parsed.record.start)("exited", parsed.record.exit);
  } else if (parsed.hold) {
    process.exitCode = await hold(parsed.hold, parsed.command);
  } else {
    process.exitCode = await watch(parsed.options, parsed.command);
  }
}
