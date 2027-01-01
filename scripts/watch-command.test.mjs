import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import * as watchCommand from "./watch-command.mjs";

const SCRIPT = fileURLToPath(new URL("./watch-command.mjs", import.meta.url));
const FAST = ["--sample", "0.25", "--cpu-step", "0.3"];
process.env.IQLEB_RUN_LEDGER = "";
process.env.IQLEB_HEAVY_LOCK = path.join(os.tmpdir(), `iqleb-heavy-test-${process.pid}`);

function scratch(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "watch-"));
  t.after(() => fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  return dir;
}

function node(source) {
  return [process.execPath, "-e", source];
}

function launch(t, args, command, dir = scratch(t), env = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(
      process.execPath,
      [SCRIPT, "--dir", dir, "--name", "job", ...args, "--", ...command],
      { stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, ...env }, windowsHide: true },
    );
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error(`launcher still running after 300 s\n${stdout}\n${stderr}`));
    }, 300000);
    child.on("close", (code) => {
      clearTimeout(timer);
      const events = stdout.split("\n").filter(Boolean).map((line) => JSON.parse(line));
      resolve({
        code,
        events,
        stderr,
        dir,
        finish: events.find((event) => event.event === "finish"),
        names: events.map((event) => event.event),
        sentinel: fs.readFileSync(path.join(dir, "job.done"), "utf8"),
        log: fs.readFileSync(path.join(dir, "job.log"), "utf8"),
      });
    });
  });
}

function finished(command, args, options) {
  return new Promise((resolve) => {
    const child = spawn(command, args, { ...options, stdio: ["ignore", "pipe", "pipe"], windowsHide: true });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    child.on("close", (status) => resolve({ status, stdout, stderr }));
  });
}

async function gitRepo(t) {
  const repo = scratch(t);
  for (const args of [["init", "-q", "-b", "topic"], ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "init"]]) {
    assert.equal((await finished("git", args, { cwd: repo })).status, 0);
  }
  return fs.realpathSync.native(repo);
}

function runIn(cwd, ledger, args) {
  const env = { ...process.env };
  if (ledger === undefined) delete env.IQLEB_RUN_LEDGER;
  else env.IQLEB_RUN_LEDGER = ledger;
  return finished(process.execPath, [SCRIPT, ...args], { cwd, env });
}

const ledgerLines = (file) => fs.readFileSync(file, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line));

const alive = (pid) => {
  try {
    process.kill(pid, 0);
  } catch (error) {
    return error.code === "EPERM";
  }
  if (process.platform !== "linux") return true;
  try {
    return !/^\d+ \(.*\) Z/.test(fs.readFileSync(`/proc/${pid}/stat`, "utf8"));
  } catch {
    return false;
  }
};

async function gone(pid) {
  for (let attempt = 0; attempt < 100; attempt++) {
    if (!alive(pid)) return true;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  return false;
}

async function eventually(condition) {
  for (let attempt = 0; attempt < 4000; attempt++) {
    if (condition()) return true;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  return false;
}

const emitted = (dir, name) =>
  eventually(() => {
    const events = path.join(dir, "job.events");
    return fs.existsSync(events) && fs.readFileSync(events, "utf8").includes(`"event":"${name}"`);
  });

function heavySlot(t) {
  const dir = scratch(t);
  const lock = path.join(dir, "lock");
  const ledger = path.join(dir, "runs.jsonl");
  return { dir, lock, ledger, env: { IQLEB_HEAVY_LOCK: lock, IQLEB_RUN_LEDGER: ledger } };
}

const ownerOf = (lock) => {
  try {
    return JSON.parse(fs.readFileSync(path.join(lock, "owner.txt"), "utf8"));
  } catch {
    return null;
  }
};

const eventOf = (run, name) => run.events.find((event) => event.event === name);
const lockLines = (file) => ledgerLines(file).filter((entry) => entry.lock);
const until = (file) => node(`setInterval(() => require("fs").existsSync(${JSON.stringify(file)}) && process.exit(0), 50)`);
const pause = (ms) => {
  const from = Date.now();
  return eventually(() => Date.now() - from >= ms);
};
const age = (file) => {
  const old = new Date(Date.now() - 120000);
  fs.utimesSync(file, old, old);
};
const closed = (child) => new Promise((resolve) => child.on("close", resolve));
const heavyLauncher = (slot, dir, command) =>
  spawn(process.execPath, [SCRIPT, "--dir", dir, "--name", "job", "--heavy", ...FAST, "--", ...command], {
    stdio: "ignore",
    env: { ...process.env, ...slot.env },
    windowsHide: true,
  });

const withoutSampler = (events) => events.filter((event) => event.kind !== "sampler");

const grandchildPids = (log) => [...log.matchAll(/^grandchild (\d+)$/gm)].map((match) => Number(match[1]));

const SPAWN_GRANDCHILD = (detached) => `
const { spawn } = require("node:child_process");
const grandchild = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "inherit", detached: ${detached} });
console.log("grandchild " + grandchild.pid);
`;

async function sampledOrphan(t, args) {
  const dir = scratch(t);
  const stop = path.join(dir, "stop");
  const running = launch(
    t,
    ["--sample", "0.25", "--cpu-step", "100000", "--idle", "1", "--grace", "600", "--hard-cap", "600", ...args],
    node(`${SPAWN_GRANDCHILD(true)} const fs = require("node:fs"); setInterval(() => { if (fs.existsSync(${JSON.stringify(stop)})) process.exit(0); }, 100);`),
    dir,
  );
  const [log, events] = ["job.log", "job.events"].map((name) => path.join(dir, name));
  const seen = await eventually(() => {
    if (!fs.existsSync(log)) return false;
    const [pid] = grandchildPids(fs.readFileSync(log, "utf8"));
    const stalls = fs.readFileSync(events, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line)).filter((event) => event.event === "stall");
    return stalls.some((stall) => stall.tree.some((member) => member.pid === pid));
  });
  fs.writeFileSync(stop, "");
  const run = await running;
  assert.equal(seen, true, JSON.stringify(run.events));
  const [pid] = grandchildPids(run.log);
  t.after(() => {
    try {
      process.kill(pid, "SIGKILL");
    } catch {}
  });
  return { run, pid };
}

describe("watch-command", { concurrency: true }, () => {
  test("a slow command with steady output survives the hard cap inside the grace period", async (t) => {
    const dir = scratch(t);
    const stop = path.join(dir, "stop");
    const running = launch(
      t,
      [...FAST, "--idle", "30", "--hard-cap", "2", "--grace", "600"],
      node(`const fs = require("node:fs"); let n = 0; const timer = setInterval(() => { if (fs.existsSync(${JSON.stringify(stop)})) clearInterval(timer); else console.log("tick " + n++); }, 150);`),
      dir,
    );
    const pastCap = await emitted(dir, "cap");
    fs.writeFileSync(stop, "");
    const run = await running;
    assert.equal(pastCap, true, run.names.join());
    assert.equal(run.code, 0);
    assert.equal(run.finish.status, "exited");
    assert.equal(run.finish.exit, 0);
    assert.match(run.sentinel, /^EXIT=0$/m);
    assert.ok(run.names.includes("cap"), run.names.join());
    assert.ok(!run.names.includes("stall"), run.names.join());
    assert.equal(run.names.at(-1), "finish");
  });

  const asleep = { event: "suspended", seconds: 3600 };
  for (const { name, args, steps, reason } of [
    { name: "host sleep does not count towards the hard cap, and a real overrun after it is killed", args: ["--idle", "100000", "--hard-cap", "50", "--grace", "1"], steps: [asleep, { event: "cap", seconds: 60 }], reason: "hard-cap" },
    { name: "host sleep does not count towards the idle limit, and a real stall after it is killed", args: ["--idle", "50", "--hard-cap", "100000", "--grace", "1"], steps: [asleep, { event: "stall", seconds: 60 }], reason: "stalled" },
    { name: "host sleep does not count towards the grace period after a stall", args: ["--idle", "50", "--hard-cap", "100000", "--grace", "600"], steps: [{ event: "stall", seconds: 60 }, asleep] },
    { name: "host sleep does not count towards the grace period after the cap", args: ["--idle", "100000", "--hard-cap", "50", "--grace", "600"], steps: [{ event: "cap", seconds: 60 }, asleep] },
  ]) {
    test(name, async (t) => {
      const dir = scratch(t);
      const skew = path.join(dir, "skew");
      const stop = path.join(dir, "stop");
      const started = path.join(dir, "started");
      fs.writeFileSync(skew, "");
      const running = launch(
        t,
        ["--sample", "0.25", "--cpu-step", "100000", ...args],
        node(`const fs = require("node:fs"); fs.writeFileSync(${JSON.stringify(started)}, ""); const timer = setInterval(() => { if (fs.existsSync(${JSON.stringify(stop)})) clearInterval(timer); }, 100);`),
        dir,
        { IQLEB_WATCH_CLOCK_SKEW_FILE: skew },
      );
      assert.equal(await eventually(() => fs.existsSync(started)), true);
      for (const { event, seconds } of steps) {
        fs.appendFileSync(skew, `${seconds * 1000}\n`);
        assert.equal(await emitted(dir, event), true, event);
      }
      if (!reason) {
        await new Promise((resolve) => setTimeout(resolve, 1000));
        fs.writeFileSync(stop, "");
      }
      const run = await running;
      assert.deepEqual(run.names.filter((event) => event !== "alert"), [...steps.map((step) => step.event), "finish"]);
      assert.equal(run.finish.reason, reason);
      assert.equal(run.code, reason ? 124 : 0);
      const { gapSec } = run.events.find((event) => event.event === "suspended");
      assert.ok(gapSec >= 3600 && gapSec < 3660, String(gapSec));
      assert.equal(run.finish.suspendedSec, gapSec);
    });
  }

  test("a command that outlives the hard cap and the grace period is killed with its whole tree", async (t) => {
    const run = await launch(
      t,
      [...FAST, "--idle", "30", "--hard-cap", "1", "--grace", "1"],
      node(`${SPAWN_GRANDCHILD(false)} setInterval(() => {}, 1000);`),
    );
    assert.equal(run.code, 124);
    assert.deepEqual(run.names.filter((name) => name !== "alert"), ["cap", "finish"]);
    assert.equal(run.finish.status, "killed");
    assert.equal(run.finish.reason, "hard-cap");
    assert.equal(run.finish.exit, 124);
    assert.ok(run.finish.killedProcesses >= 2);
    assert.match(run.sentinel, /^EXIT=124$/m);
    assert.match(run.sentinel, /^STATUS=killed$/m);
    assert.match(run.sentinel, /^REASON=hard-cap$/m);
    const [, root] = /^watch: pid=(\d+) /m.exec(run.stderr);
    const [grandchild] = grandchildPids(run.log);
    assert.ok(grandchild > 0, run.log);
    assert.equal(await gone(Number(root)), true, `pid ${root} survived`);
    assert.equal(await gone(grandchild), true, `pid ${grandchild} survived`);
  });

  test("steady output for longer than the idle limit is progress and leaves no stall standing", async (t) => {
    const dir = scratch(t);
    const [started, go, stop] = ["started", "go", "stop"].map((name) => path.join(dir, name));
    const running = launch(
      t,
      ["--sample", "0.25", "--cpu-step", "100000", "--idle", "4", "--hard-cap", "6", "--grace", "600"],
      node(`
const fs = require("node:fs");
fs.writeFileSync(${JSON.stringify(started)}, "");
const timer = setInterval(() => {
  if (fs.existsSync(${JSON.stringify(stop)})) clearInterval(timer);
  else if (fs.existsSync(${JSON.stringify(go)})) console.log("tick");
}, 100);
`),
      dir,
    );
    const seenStart = await eventually(() => fs.existsSync(started));
    fs.writeFileSync(go, "");
    const log = path.join(dir, "job.log");
    const printing = await eventually(() => fs.existsSync(log) && fs.readFileSync(log, "utf8").includes("tick"));
    await new Promise((resolve) => setTimeout(resolve, 5000));
    const pastCap = await emitted(dir, "cap");
    const settled = await eventually(() => {
      const names = [...fs.readFileSync(path.join(dir, "job.events"), "utf8").matchAll(/"event":"(stall|resumed)"/g)];
      return names.at(-1)?.[1] !== "stall";
    });
    fs.writeFileSync(stop, "");
    const run = await running;
    assert.equal(seenStart, true);
    assert.equal(printing, true, run.names.join());
    assert.equal(settled, true, run.names.join());
    assert.equal(pastCap, true, run.names.join());
    assert.equal(run.code, 0);
    assert.equal(run.finish.status, "exited");
    assert.match(run.log, /^tick$/m);
    const standing = run.names.filter((name) => name === "stall" || name === "resumed").at(-1);
    assert.notEqual(standing, "stall", run.names.join());
  });

  test("a silent command that keeps a core busy is not stalled or killed", async (t) => {
    const dir = scratch(t);
    const stop = path.join(dir, "stop");
    const running = launch(
      t,
      [...FAST, "--idle", "6", "--hard-cap", "8", "--grace", "600"],
      node(`const fs = require("node:fs"); while (!fs.existsSync(${JSON.stringify(stop)})) { const end = Date.now() + 50; while (Date.now() < end) {} }`),
      dir,
    );
    const pastCap = await emitted(dir, "cap");
    fs.writeFileSync(stop, "");
    const run = await running;
    assert.equal(pastCap, true, run.names.join());
    assert.equal(run.code, 0);
    assert.equal(run.finish.status, "exited");
    assert.ok(!run.events.some((event) => event.event === "stall" && event.cpuSampling), run.names.join());
  });

  test("a Windows sampler that closed its input costs one sample and keeps the .done file", { skip: process.platform === "win32" }, async (t) => {
    const preload = path.join(scratch(t), "windows.cjs");
    fs.writeFileSync(
      preload,
      `const cp = require("node:child_process");
const fs = require("node:fs");
Object.defineProperty(process, "platform", { value: "win32" });
Object.defineProperty(process, "arch", { value: "x64" });
const { existsSync } = fs;
const { spawn } = cp;
const sampler = (file) => String(file).includes("iqleb-winproc-");
fs.existsSync = (file) => sampler(file) || existsSync(file);
cp.spawn = (file, args, options) =>
  sampler(file) ? spawn("sh", ["-c", 'read request; exec <&-; echo "__END__:$request"; exec sleep 30'], options) : spawn(file, args, options);
require("node:module").syncBuiltinESMExports();
`,
    );
    const dir = scratch(t);
    const events = path.join(dir, "job.events");
    const alerted = `const fs = require("node:fs"); setInterval(() => fs.readFileSync(${JSON.stringify(events)}, "utf8").includes('"kind":"sampler"') && process.exit(0), 50)`;
    const result = await launch(t, ["--sample", "0.25"], node(alerted), dir, { NODE_OPTIONS: `--require ${JSON.stringify(preload)}` });
    assert.equal(result.code, 0, result.stderr);
    assert.match(result.sentinel, /^EXIT=0$/m);
    assert.match(result.events.find((event) => event.kind === "sampler").line, /EPIPE/);
  });

  test("a command that ends while the process sample is taken is not reported stalled", { skip: process.platform !== "win32" }, async (t) => {
    const run = await launch(
      t,
      ["--sample", "0.05", "--idle", "0.05"],
      node(`setTimeout(() => {}, 150)`),
      scratch(t),
      { IQLEB_WATCH_SAMPLE_DELAY_MS: "3000" },
    );
    assert.equal(run.code, 0);
    assert.deepEqual(withoutSampler(run.events).map((event) => event.event), ["finish"]);
  });

  test("a silent idle command is reported stalled and its whole tree is killed", async (t) => {
    const run = await launch(
      t,
      [...FAST, "--idle", "1.2", "--grace", "1", "--hard-cap", "60"],
      node(`${SPAWN_GRANDCHILD(false)} setInterval(() => {}, 1000);`),
    );
    assert.equal(run.code, 124);
    assert.deepEqual(run.names.filter((name) => name !== "alert"), ["stall", "finish"]);
    const stall = run.events.find((event) => event.event === "stall");
    assert.ok(stall.tree.length >= 2, JSON.stringify(stall.tree));
    assert.equal(run.finish.status, "killed");
    assert.equal(run.finish.reason, "stalled");
    assert.ok(run.finish.killedProcesses >= 2);
    assert.match(run.sentinel, /^EXIT=124$/m);
    assert.match(run.sentinel, /^REASON=stalled$/m);
    for (const pid of grandchildPids(run.log)) assert.equal(await gone(pid), true, `pid ${pid} survived`);
    assert.equal(await gone(stall.tree[0].pid), true);
  });

  test("a command that goes quiet and then recovers within the grace period is not killed", async (t) => {
    const dir = scratch(t);
    const [go, stop] = ["go", "stop"].map((name) => path.join(dir, name));
    const running = launch(
      t,
      ["--sample", "0.25", "--cpu-step", "100000", "--idle", "1.5", "--grace", "600", "--hard-cap", "600"],
      node(`
const fs = require("node:fs");
const timer = setInterval(() => {
  if (fs.existsSync(${JSON.stringify(stop)})) clearInterval(timer);
  else if (fs.existsSync(${JSON.stringify(go)})) console.log("back");
}, 100);
`),
      dir,
    );
    const stalled = await emitted(dir, "stall");
    fs.writeFileSync(go, "");
    const resumed = await emitted(dir, "resumed");
    fs.writeFileSync(stop, "");
    const run = await running;
    assert.equal(stalled, true, run.names.join());
    assert.equal(resumed, true, run.names.join());
    assert.equal(run.code, 0);
    assert.deepEqual(run.names.filter((name) => name !== "alert"), ["stall", "resumed", "finish"]);
    assert.equal(run.finish.status, "exited");
  });

  test("a failing command mirrors its exit code and carries the log tail", async (t) => {
    const run = await launch(t, FAST, node(`console.log("working"); console.log("boom"); process.exit(7)`));
    assert.equal(run.code, 7);
    assert.equal(run.finish.exit, 7);
    assert.equal(run.finish.status, "exited");
    assert.deepEqual(run.finish.tail, ["working", "boom"]);
    assert.match(run.sentinel, /^EXIT=7$/m);
    assert.match(run.sentinel, /^STATUS=exited$/m);
  });

  test("the first error and warning raise one alert each and the finish event counts them", async (t) => {
    const run = await launch(
      t,
      FAST,
      node(`console.log("warning: a"); console.log("error: b"); console.log("error: c"); console.log("warning: d"); setTimeout(() => {}, 1500);`),
    );
    assert.equal(run.code, 0);
    const alerts = withoutSampler(run.events).filter((event) => event.event === "alert");
    assert.deepEqual(alerts.map((alert) => [alert.kind, alert.line]), [["warning", "warning: a"], ["error", "error: b"]]);
    assert.equal(run.finish.errors, 2);
    assert.equal(run.finish.warnings, 2);
  });

  test("a command that ends at once still raises its first warning and error alerts", async (t) => {
    const run = await launch(t, FAST, node(`console.log("warning: a"); console.log("error: b");`));
    assert.equal(run.code, 0);
    assert.deepEqual(
      withoutSampler(run.events).map((event) => [event.event, event.kind]).slice(0, 3),
      [["alert", "warning"], ["alert", "error"], ["finish", undefined]],
    );
  });

  test("a grandchild that outlives the command cannot hold completion back and is swept", async (t) => {
    const { run, pid } = await sampledOrphan(t, []);
    assert.equal(run.code, 0);
    assert.equal(run.finish.status, "exited");
    assert.ok(run.finish.killedProcesses >= 1);
    assert.equal(await gone(pid), true, `pid ${pid} survived`);
  });

  test("--keep-orphans leaves the surviving grandchild alone", async (t) => {
    const { run, pid } = await sampledOrphan(t, ["--keep-orphans"]);
    assert.equal(run.code, 0);
    assert.equal(run.finish.killedProcesses, undefined);
    assert.equal(alive(pid), true);
  });

  test("a command that cannot start reports 127", async (t) => {
    const run = await launch(t, FAST, ["iqleb-no-such-command-2216"]);
    assert.equal(run.code, 127);
    assert.equal(run.finish.status, "failed");
    assert.match(run.sentinel, /^EXIT=127$/m);
  });

  test("--follow replays an events file and stops at the finish event", async (t) => {
    const run = await launch(t, FAST, node(`console.log("hi")`));
    const { stdout } = await finished(process.execPath, [SCRIPT, "--follow", path.join(run.dir, "job.events")]);
    assert.equal(stdout, run.events.map((event) => `${JSON.stringify(event)}\n`).join(""));
  });

  test("the warning alert ignores Git line-ending notices and still fires on a real warning", async (t) => {
    const run = await launch(
      t,
      FAST,
      node(`console.log("warning: in the working copy of 'a.txt', LF will be replaced by CRLF the next time Git touches it"); console.log("warning: CRLF will be replaced by LF in b.txt."); console.log("warning: unused variable"); setTimeout(() => {}, 1500);`),
    );
    const alerts = withoutSampler(run.events).filter((event) => event.event === "alert");
    assert.deepEqual(alerts.map((alert) => [alert.kind, alert.line]), [["warning", "warning: unused variable"]]);
    assert.equal(run.finish.warnings, 1);
  });

  test("the launcher creates the events file before the command produces any event", async (t) => {
    const dir = scratch(t);
    const events = path.join(dir, "job.events");
    const existed = await new Promise((resolve) => {
      const child = spawn(
        process.execPath,
        [SCRIPT, "--dir", dir, "--name", "job", ...FAST, "--", ...node(`setTimeout(() => {}, 1000)`)],
        { stdio: ["ignore", "ignore", "pipe"], windowsHide: true },
      );
      let answer;
      child.stderr.on("data", () => {
        answer ??= fs.existsSync(events);
      });
      child.on("close", () => resolve(answer));
    });
    assert.equal(existed, true);
  });

  async function startJob(t, source) {
    const dir = scratch(t);
    const child = spawn(process.execPath, [SCRIPT, "--dir", dir, "--name", "job", ...FAST, "--", ...node(source)], { stdio: ["ignore", "ignore", "pipe"], windowsHide: true });
    const pid = await new Promise((resolve) => child.stderr.once("data", (chunk) => resolve(Number(/pid=(\d+)/.exec(chunk)[1]))));
    t.after(() => {
      child.kill("SIGKILL");
      try {
        process.kill(pid, "SIGKILL");
      } catch {}
    });
    return { dir, child };
  }

  function startFollower(t, dir) {
    const child = spawn(process.execPath, [SCRIPT, "--follow", path.join(dir, "job.events")], { stdio: ["ignore", "pipe", "ignore"], windowsHide: true });
    t.after(() => child.kill("SIGKILL"));
    let text = "";
    child.stdout.on("data", (chunk) => (text += chunk));
    const closed = new Promise((resolve) => child.on("close", (code) => resolve({ code, events: text.split("\n").filter(Boolean).map((line) => JSON.parse(line)) })));
    return { child, closed };
  }

  const within = (promise, ms) =>
    Promise.race([promise, new Promise((_, reject) => setTimeout(reject, ms, new Error(`follower still running after ${ms} ms`)).unref())]);

  for (const exit of [0, 3]) {
    test(`--follow ends with the job and exits ${exit} when the job does`, async (t) => {
      const { dir } = await startJob(t, `setTimeout(() => process.exit(${exit}), 1500)`);
      const follower = startFollower(t, dir);
      const { code, events } = await within(follower.closed, 120000);
      assert.equal(code, exit);
      assert.deepEqual([events.at(-1).event, events.at(-1).exit], ["finish", exit]);
      assert.equal(await gone(follower.child.pid), true);
    });
  }

  test("--follow reports a launcher killed while it is followed, and no follower is left", async (t) => {
    const { dir, child } = await startJob(t, "setInterval(() => {}, 1000)");
    const followers = [startFollower(t, dir), startFollower(t, dir)];
    await new Promise((resolve) => setTimeout(resolve, 1500));
    for (const follower of followers) assert.equal(follower.child.exitCode, null);
    child.kill("SIGKILL");
    for (const follower of followers) {
      const { code, events } = await within(follower.closed, 60000);
      assert.equal(code, 1);
      assert.equal(events.at(-1).event, "died");
      assert.equal(await gone(follower.child.pid), true);
    }
    assert.equal(fs.existsSync(path.join(dir, "job.done")), false);
  });

  test("--follow started after the launcher was killed reports its death", async (t) => {
    const { dir, child } = await startJob(t, "setInterval(() => {}, 1000)");
    const closed = new Promise((resolve) => child.once("exit", resolve));
    child.kill("SIGKILL");
    await closed;
    const { code, events } = await within(startFollower(t, dir).closed, 60000);
    assert.equal(code, 1);
    assert.equal(events.at(-1).event, "died");
  });

  test("--follow waits for an events file that appears later and then streams it", async (t) => {
    const file = path.join(scratch(t), "job.events");
    const lines = [{ event: "alert", name: "job" }, { event: "finish", name: "job" }].map((event) => `${JSON.stringify(event)}\n`);
    const follower = finished(process.execPath, [SCRIPT, "--follow", file, "--follow-wait", "600"]);
    await new Promise((resolve) => setTimeout(resolve, 1200));
    fs.writeFileSync(file, lines.join(""));
    const { status, stdout } = await follower;
    assert.equal(status, 0);
    assert.equal(stdout, lines.join(""));
  });

  test("--follow reports an events file that never appears and exits 1", async (t) => {
    const file = path.join(scratch(t), "missing.events");
    const result = await new Promise((resolve, reject) => {
      const follower = spawn(process.execPath, [SCRIPT, "--follow", file, "--follow-wait", "1"], {
        stdio: ["ignore", "pipe", "ignore"],
      });
      let text = "";
      follower.stdout.on("data", (chunk) => (text += chunk));
      const timer = setTimeout(() => {
        follower.kill();
        reject(new Error("--follow still running after 300 s"));
      }, 300000);
      follower.on("close", (code) => {
        clearTimeout(timer);
        resolve({ code, text });
      });
    });
    assert.equal(result.code, 1);
    assert.deepEqual(JSON.parse(result.text), { event: "missing", file, waitedSec: 1 });
  });

  test("a finished command appends one ledger line to the git common directory", async (t) => {
    const repo = await gitRepo(t);
    const head = (await finished("git", ["rev-parse", "HEAD"], { cwd: repo })).stdout.trim();
    const result = await runIn(repo, undefined, ["--dir", scratch(t), "--name", "job", "--", ...node("process.exit(3)")]);
    assert.equal(result.status, 3, result.stderr);
    const [entry, ...rest] = ledgerLines(path.join(repo, ".git", "iqleb-runs.jsonl"));
    assert.equal(rest.length, 0);
    assert.deepEqual(Object.keys(entry), ["start", "end", "host", "cwd", "branch", "head", "name", "command", "status", "exit", "seconds"]);
    assert.equal(entry.host, os.hostname());
    assert.equal(entry.cwd, repo);
    assert.equal(entry.branch, "topic");
    assert.equal(entry.head, head);
    assert.equal(entry.name, "job");
    assert.equal(entry.command, [...node("process.exit(3)")].join(" "));
    assert.equal(entry.status, "exited");
    assert.equal(entry.exit, 3);
    assert.ok(Date.parse(entry.end) >= Date.parse(entry.start));
    assert.equal(entry.seconds, Math.round((Date.parse(entry.end) - Date.parse(entry.start)) / 100) / 10);
  });

  test("IQLEB_RUN_LEDGER moves the ledger and an empty value disables it", async (t) => {
    const repo = await gitRepo(t);
    const moved = path.join(scratch(t), "runs.jsonl");
    assert.equal((await runIn(repo, moved, ["--dir", scratch(t), "--name", "one", "--", ...node("")])).status, 0);
    assert.equal((await runIn(repo, moved, ["--dir", scratch(t), "--name", "two", "--", ...node("")])).status, 0);
    assert.deepEqual(ledgerLines(moved).map((entry) => entry.name), ["one", "two"]);
    assert.equal((await runIn(repo, "", ["--dir", scratch(t), "--name", "off", "--", ...node("")])).status, 0);
    assert.equal(fs.existsSync(path.join(repo, ".git", "iqleb-runs.jsonl")), false);
    assert.equal(ledgerLines(moved).length, 2);
  });

  test("--record appends a ledger line for a command run elsewhere and runs nothing", async (t) => {
    const repo = await gitRepo(t);
    const moved = path.join(scratch(t), "runs.jsonl");
    const start = Date.now() - 2340;
    const result = await runIn(repo, moved, ["--record", "--name", "pre-commit", "--start", String(start), "--exit", "1", "--", "cargo", "xtask", "preflight"]);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, "");
    const [entry] = ledgerLines(moved);
    assert.equal(entry.start, new Date(start).toISOString());
    assert.equal(entry.name, "pre-commit");
    assert.equal(entry.command, "cargo xtask preflight");
    assert.equal(entry.branch, "topic");
    assert.equal(entry.status, "exited");
    assert.equal(entry.exit, 1);
    assert.equal(entry.seconds, Math.round((Date.parse(entry.end) - start) / 100) / 10);
    assert.ok(entry.seconds >= 2.3, String(entry.seconds));
    for (const dropped of [["--exit", "1"], ["--start", String(start)]]) {
      const args = ["--record", "--name", "pre-commit", "--start", String(start), "--exit", "1"];
      args.splice(args.indexOf(dropped[0]), 2);
      const missing = await runIn(repo, moved, [...args, "--", "cargo"]);
      assert.equal(missing.status, 2, dropped[0]);
      assert.match(missing.stderr, /--record needs --name, --start <epoch-ms> and --exit <code>/);
    }
    assert.equal(ledgerLines(moved).length, 1);
  });

  test("--cwd runs the command in that directory, and a directory that does not exist exits 2", async (t) => {
    const work = fs.realpathSync(scratch(t));
    const run = await launch(t, [...FAST, "--cwd", work], node("console.log(process.cwd())"));
    assert.equal(run.code, 0, run.stderr);
    assert.equal(path.resolve(run.log.trim()), path.resolve(work));
    const missing = await finished(process.execPath, [SCRIPT, "--cwd", path.join(work, "missing"), "--", ...node("")], {});
    assert.equal(missing.status, 2);
    assert.match(missing.stderr, /--cwd .*missing is not a directory/);
  });

  test("a relative --follow path resolves against the launcher's directory, not --cwd", async (t) => {
    const run = await launch(t, FAST, node(`console.log("hi")`));
    const followed = await finished(process.execPath, [SCRIPT, "--follow", "job.events", "--follow-wait", "2", "--cwd", scratch(t)], { cwd: run.dir });
    assert.equal(followed.status, 0, followed.stderr);
    assert.equal(followed.stdout, run.events.map((event) => `${JSON.stringify(event)}\n`).join(""));
  });

  test("an empty --follow is refused and never runs the command after --", async (t) => {
    const marker = path.join(scratch(t), "ran");
    const result = await finished(process.execPath, [SCRIPT, "--follow", "", "--", ...node(`require("fs").writeFileSync(${JSON.stringify(marker)}, "")`)], {});
    assert.equal(result.status, 2);
    assert.match(result.stderr, /--follow needs an events file/);
    assert.equal(fs.existsSync(marker), false);
  });

  test("a call without a command prints usage and exits 2", async () => {
    const result = await finished(process.execPath, [SCRIPT, "--idle", "5"]);
    assert.equal(result.status, 2);
    assert.match(result.stderr, /missing `-- <command>`/);
    assert.match(result.stderr, /usage: node scripts\/watch-command\.mjs/);
  });

  test("a second --heavy run waits for a live first one, its wait trips neither the stall nor the hard cap, and the ledger records wait, acquire and release", async (t) => {
    const slot = heavySlot(t);
    const stop = path.join(slot.dir, "stop");
    const dirA = scratch(t);
    const dirB = scratch(t);
    const first = launch(t, ["--heavy", ...FAST], until(stop), dirA, slot.env);
    assert.ok(await emitted(dirA, "acquire"));
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const holder = ownerOf(slot.lock).pid;
    const second = launch(t, ["--heavy", ...FAST, "--idle", "1", "--grace", "1", "--hard-cap", "3"], node(`console.log("b")`), dirB, slot.env);
    assert.ok(await emitted(dirB, "wait"));
    await pause(5000);
    assert.equal(ownerOf(slot.lock).pid, holder);
    assert.doesNotMatch(fs.readFileSync(path.join(dirB, "job.events"), "utf8"), /"event":"(acquire|stall|cap)"/);
    fs.writeFileSync(stop, "");
    const [a, b] = await Promise.all([first, second]);
    assert.equal(a.code, 0);
    assert.equal(b.code, 0);
    assert.deepEqual(b.names, ["wait", "acquire", "finish"]);
    assert.equal(eventOf(b, "wait").state, "alive");
    assert.equal(eventOf(b, "wait").owner.pid, holder);
    assert.ok(eventOf(b, "acquire").waitedSec >= 5);
    assert.equal(eventOf(b, "acquire").takeover, undefined);
    assert.equal(fs.existsSync(slot.lock), false);
    const lines = lockLines(slot.ledger);
    assert.deepEqual(lines.map((entry) => entry.lock), ["acquire", "release", "wait", "acquire", "release"]);
    assert.deepEqual(lines.map((entry) => entry.pid === holder), [true, true, false, false, false]);
    assert.equal(new Set(lines.slice(2).map((entry) => entry.pid)).size, 1);
    const base = ["host", "cwd", "branch", "head", "name", "command", "lock", "pid"];
    assert.deepEqual(Object.keys(lines[2]), ["start", "end", ...base, "seconds", "owner"]);
    assert.deepEqual(Object.keys(lines[3]), ["start", ...base, "key"]);
    assert.deepEqual(Object.keys(lines[4]), ["start", "end", ...base, "key", "seconds"]);
    assert.ok(lines[2].seconds >= 5);
    assert.equal(ledgerLines(slot.ledger).filter((entry) => entry.status === "exited").length, 2);
  });

  test("a lock whose launcher and command were killed is taken over at the first poll", async (t) => {
    const slot = heavySlot(t);
    const holder = heavyLauncher(slot, scratch(t), node("setInterval(() => {}, 1000)"));
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const dead = ownerOf(slot.lock);
    const childPid = Number(dead.child.split(":")[0]);
    holder.kill("SIGKILL");
    assert.ok(await gone(holder.pid));
    process.kill(childPid, "SIGKILL");
    assert.ok(await gone(childPid));
    const run = await launch(t, ["--heavy", ...FAST], node(""), scratch(t), slot.env);
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["acquire", "finish"]);
    assert.deepEqual(eventOf(run, "acquire").takeover, dead);
    assert.equal(fs.existsSync(slot.lock), false);
    assert.deepEqual(lockLines(slot.ledger).map((entry) => entry.lock), ["acquire", "acquire", "release"]);
  });

  test("the owner and command keys are written when the first process snapshots fail", async (t) => {
    const slot = heavySlot(t);
    const holder = heavyLauncher({ ...slot, env: { ...slot.env, IQLEB_WATCH_KEY_FAILURES: "2" } }, scratch(t), node("setInterval(() => {}, 1000)"));
    t.after(() => holder.kill("SIGKILL"));
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    assert.equal(typeof ownerOf(slot.lock).key, "string");
  });

  test("the command's key is retried past five failed snapshots until it is written", async (t) => {
    const slot = heavySlot(t);
    const holder = heavyLauncher({ ...slot, env: { ...slot.env, IQLEB_WATCH_KEY_FAILURES: "11" } }, scratch(t), node("setInterval(() => {}, 1000)"));
    t.after(() => holder.kill("SIGKILL"));
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    assert.equal(ownerOf(slot.lock).key, null);
  });

  test("the command's key is written while a reader holds owner.txt open", async (t) => {
    const slot = heavySlot(t);
    const hold = path.join(slot.dir, "hold");
    fs.writeFileSync(hold, "");
    const holder = heavyLauncher({ ...slot, env: { ...slot.env, IQLEB_WATCH_KEY_HOLD: hold } }, scratch(t), node("setInterval(() => {}, 1000)"));
    t.after(() => holder.kill("SIGKILL"));
    assert.ok(await eventually(() => ownerOf(slot.lock)));
    const reader = fs.openSync(path.join(slot.lock, "owner.txt"), "r");
    try {
      assert.equal(JSON.parse(fs.readFileSync(reader, "utf8")).child, null);
      fs.rmSync(hold);
      assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    } finally {
      fs.closeSync(reader);
    }
    process.kill(Number(ownerOf(slot.lock).child.split(":")[0]), "SIGKILL");
  });

  test("a release while a reader holds owner.txt open leaves no lock behind for the next waiter to take over", async (t) => {
    const slot = heavySlot(t);
    const stop = path.join(slot.dir, "stop");
    const dirA = scratch(t);
    const dirB = scratch(t);
    const holder = heavyLauncher(slot, dirA, until(stop));
    t.after(() => holder.kill("SIGKILL"));
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const waiter = launch(t, ["--heavy", ...FAST], node(""), dirB, slot.env);
    assert.ok(await emitted(dirB, "wait"));
    const reader = fs.openSync(path.join(slot.lock, "owner.txt"), "r");
    try {
      fs.writeFileSync(stop, "");
      assert.equal(await closed(holder), 0);
    } finally {
      fs.closeSync(reader);
    }
    const run = await waiter;
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["wait", "acquire", "finish"]);
    assert.equal(eventOf(run, "acquire").takeover, undefined);
    assert.equal(fs.existsSync(slot.lock), false);
    assert.deepEqual(lockLines(slot.ledger).map((entry) => entry.lock), ["acquire", "release", "wait", "acquire", "release"]);
  });

  test("a release that cannot move the lock folder keeps its record for the next waiter to take over", { skip: process.platform !== "win32" }, async (t) => {
    const slot = heavySlot(t);
    const stop = path.join(slot.dir, "stop");
    const holder = heavyLauncher(slot, scratch(t), until(stop));
    t.after(() => holder.kill("SIGKILL"));
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const record = ownerOf(slot.lock);
    const blocker = fs.openSync(path.join(slot.lock, "held"), "w");
    try {
      fs.writeFileSync(stop, "");
      assert.equal(await closed(holder), 0);
      assert.deepEqual(ownerOf(slot.lock), record);
    } finally {
      fs.closeSync(blocker);
    }
    const run = await launch(t, ["--heavy", ...FAST], node(""), scratch(t), slot.env);
    assert.equal(run.code, 0);
    assert.deepEqual(eventOf(run, "acquire").takeover, record);
    assert.equal(fs.existsSync(slot.lock), false);
  });

  test("a lock naming a live pid under another start time is taken over", async (t) => {
    const slot = heavySlot(t);
    const reused = { pid: process.pid, key: `${process.pid}:1`, child: null, host: os.hostname(), start: new Date().toISOString() };
    fs.mkdirSync(slot.lock);
    fs.writeFileSync(path.join(slot.lock, "owner.txt"), JSON.stringify(reused));
    const run = await launch(t, ["--heavy", ...FAST], node(""), scratch(t), slot.env);
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["acquire", "finish"]);
    assert.deepEqual(eventOf(run, "acquire").takeover, reused);
  });

  test("a lock made by hand or on another host is reported while waiting and never taken over", async (t) => {
    const foreign = { pid: 1, key: "1:1", child: null, host: "elsewhere" };
    for (const [text, owner] of [["held by hand\n", { text: "held by hand" }], [JSON.stringify(foreign), foreign]]) {
      const slot = heavySlot(t);
      const dir = scratch(t);
      fs.mkdirSync(slot.lock);
      fs.writeFileSync(path.join(slot.lock, "owner.txt"), text);
      const pending = launch(t, ["--heavy", ...FAST], node(""), dir, slot.env);
      assert.ok(await emitted(dir, "wait"));
      await pause(1500);
      assert.equal(fs.readFileSync(path.join(slot.lock, "owner.txt"), "utf8"), text);
      assert.doesNotMatch(fs.readFileSync(path.join(dir, "job.events"), "utf8"), /"event":"acquire"/);
      fs.rmSync(slot.lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
      const run = await pending;
      assert.equal(run.code, 0);
      assert.deepEqual(run.names, ["wait", "acquire", "finish"]);
      assert.equal(eventOf(run, "wait").state, "unknown");
      assert.deepEqual(eventOf(run, "wait").owner, owner);
      assert.equal(eventOf(run, "acquire").takeover, undefined);
    }
  });

  test("a lock folder without owner.txt is reported, and so is the owner that appears in it", async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    fs.mkdirSync(slot.lock);
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, slot.env);
    assert.ok(await emitted(dir, "wait"));
    fs.writeFileSync(path.join(slot.lock, "owner.txt"), "held by hand\n");
    assert.ok(await eventually(() => fs.readFileSync(path.join(dir, "job.events"), "utf8").includes("held by hand")));
    fs.rmSync(slot.lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
    const run = await pending;
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["wait", "wait", "acquire", "finish"]);
    assert.deepEqual(run.events.filter((event) => event.event === "wait").map((event) => event.owner), [{ text: null }, { text: "held by hand" }]);
  });

  test("a waiter reports the owner once when owner.txt goes before the lock folder", async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    fs.mkdirSync(slot.lock);
    fs.writeFileSync(path.join(slot.lock, "owner.txt"), "held by hand\n");
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, slot.env);
    assert.ok(await emitted(dir, "wait"));
    fs.rmSync(path.join(slot.lock, "owner.txt"));
    await pause(1000);
    fs.rmSync(slot.lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
    const run = await pending;
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["wait", "acquire", "finish"]);
    assert.deepEqual(lockLines(slot.ledger).find((entry) => entry.lock === "wait").owner, { text: "held by hand" });
  });

  test("a lock folder left without owner.txt past the grace period is taken over", async (t) => {
    const slot = heavySlot(t);
    fs.mkdirSync(slot.lock);
    fs.writeFileSync(path.join(slot.lock, "owner-999999999.tmp"), "");
    age(slot.lock);
    const run = await launch(t, ["--heavy", ...FAST], node(`console.log("ran")`), scratch(t), slot.env);
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["acquire", "finish"]);
    assert.deepEqual(eventOf(run, "acquire").takeover, { text: null });
    assert.equal(fs.existsSync(slot.lock), false);
  });

  const untaken = async (lock, dir) => {
    assert.ok(await emitted(dir, "wait"));
    await pause(2000);
    assert.doesNotMatch(fs.readFileSync(path.join(dir, "job.events"), "utf8"), /"event":"acquire"/);
    assert.ok(fs.existsSync(lock));
  };

  test("an old lock folder whose unfinished owner record names a running launcher is not taken over", async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    fs.mkdirSync(slot.lock);
    fs.writeFileSync(path.join(slot.lock, `owner-${process.pid}.tmp`), "");
    age(slot.lock);
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, slot.env);
    await untaken(slot.lock, dir);
    fs.rmSync(slot.lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
    assert.equal((await pending).code, 0);
  });

  test("an old lock folder whose unfinished owner record names a running command is not taken over", async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    const stop = path.join(slot.dir, "stop");
    const holder = heavyLauncher(slot, scratch(t), until(stop));
    t.after(() => holder.kill("SIGKILL"));
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const owner = path.join(slot.lock, "owner.txt");
    const unfinished = path.join(slot.lock, "owner-999999999.tmp");
    fs.renameSync(owner, unfinished);
    age(slot.lock);
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, slot.env);
    await untaken(slot.lock, dir);
    fs.renameSync(unfinished, owner);
    fs.writeFileSync(stop, "");
    assert.equal(await closed(holder), 0);
    const run = await pending;
    assert.equal(run.code, 0);
    assert.equal(eventOf(run, "acquire").takeover, undefined);
  });

  test("a launcher that stalls before it writes its owner record gives way to the one that took its folder over", async (t) => {
    const slot = heavySlot(t);
    const hold = path.join(slot.dir, "hold");
    const stop = path.join(slot.dir, "stop");
    fs.writeFileSync(hold, "");
    const dirA = scratch(t);
    const stalled = launch(t, ["--heavy", ...FAST], node(""), dirA, { ...slot.env, IQLEB_WATCH_CLAIM_HOLD: hold });
    assert.ok(await eventually(() => fs.existsSync(slot.lock)));
    age(slot.lock);
    const dirB = scratch(t);
    const taker = launch(t, ["--heavy", ...FAST], until(stop), dirB, slot.env);
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const live = ownerOf(slot.lock);
    fs.rmSync(hold);
    await untaken(slot.lock, dirA);
    assert.deepEqual(ownerOf(slot.lock), live);
    assert.deepEqual(fs.readdirSync(slot.lock), ["owner.txt"]);
    fs.writeFileSync(stop, "");
    const [first, second] = await Promise.all([taker, stalled]);
    assert.deepEqual([first.code, second.code], [0, 0]);
    assert.deepEqual(eventOf(first, "acquire").takeover, { text: null });
    assert.equal(eventOf(second, "acquire").takeover, undefined);
  });

  test("a takeover whose rename is refused keeps the record a launcher has just written", { skip: process.platform !== "win32" }, async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    const owner = path.join(slot.lock, "owner.txt");
    const refusing = path.join(slot.dir, "refusing");
    const shim = path.join(slot.dir, "shim.cjs");
    fs.writeFileSync(
      shim,
      `const fs = require("node:fs");
const rename = fs.renameSync;
fs.renameSync = (from, to) => {
  if (from !== ${JSON.stringify(slot.lock)} || !fs.existsSync(${JSON.stringify(refusing)})) return rename(from, to);
  if (fs.readFileSync(${JSON.stringify(refusing)}, "utf8") === "") {
    fs.writeFileSync(${JSON.stringify(refusing)}, "refused");
    fs.writeFileSync(${JSON.stringify(owner)}, "just written\\n");
  }
  throw Object.assign(new Error("EPERM"), { code: "EPERM" });
};`,
    );
    fs.writeFileSync(refusing, "");
    fs.mkdirSync(slot.lock);
    age(slot.lock);
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, { ...slot.env, NODE_OPTIONS: `--require "${shim.replaceAll("\\", "/")}"` });
    await untaken(slot.lock, dir);
    assert.equal(fs.readFileSync(refusing, "utf8"), "refused");
    assert.deepEqual(fs.readdirSync(slot.lock), ["owner.txt"]);
    assert.equal(fs.readFileSync(owner, "utf8"), "just written\n");
    fs.rmSync(refusing);
    fs.rmSync(slot.lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
    const run = await pending;
    assert.equal(run.code, 0);
    assert.equal(eventOf(run, "acquire").takeover, undefined);
  });

  test("a launcher whose owner record is gone after a takeover attempt queues again instead of running", async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    const hold = path.join(slot.dir, "hold");
    fs.writeFileSync(hold, "");
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, { ...slot.env, IQLEB_WATCH_CLAIM_HOLD: hold });
    assert.ok(await eventually(() => fs.existsSync(slot.lock)));
    fs.mkdirSync(path.join(slot.lock, "reap"));
    fs.rmSync(hold);
    assert.ok(await eventually(() => ownerOf(slot.lock)));
    fs.rmSync(path.join(slot.lock, "owner.txt"), { maxRetries: 10, retryDelay: 50 });
    fs.rmdirSync(path.join(slot.lock, "reap"));
    await untaken(slot.lock, dir);
    age(slot.lock);
    const run = await pending;
    assert.equal(run.code, 0);
    assert.deepEqual(eventOf(run, "acquire").takeover, { text: null });
  });

  test("an owner record that exists but cannot be read is never taken over as missing", async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    fs.mkdirSync(path.join(slot.lock, "owner.txt"), { recursive: true });
    age(slot.lock);
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, slot.env);
    await pause(2000);
    assert.ok(fs.statSync(path.join(slot.lock, "owner.txt"), { throwIfNoEntry: false })?.isDirectory());
    assert.ok(await emitted(dir, "wait"));
    assert.doesNotMatch(fs.readFileSync(path.join(dir, "job.events"), "utf8"), /"event":"acquire"/);
    fs.rmSync(slot.lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
    const run = await pending;
    assert.equal(run.code, 0);
    assert.equal(eventOf(run, "acquire").takeover, undefined);
  });

  test("an owner record that cannot be written removes the lock folder it was written into", async (t) => {
    const slot = heavySlot(t);
    const failed = await finished(process.execPath, [SCRIPT, "--dir", scratch(t), "--name", "job", "--heavy", ...FAST, "--", ...node("")], {
      env: { ...process.env, ...slot.env, IQLEB_WATCH_OWNER_FAILURES: "1" },
    });
    assert.notEqual(failed.status, 0);
    assert.match(failed.stderr, /ENOSPC/);
    assert.equal(fs.existsSync(slot.lock), false);
    const run = await launch(t, ["--heavy", ...FAST], node(""), scratch(t), slot.env);
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["acquire", "finish"]);
  });

  test("a first waiter that cannot claim a slot without a live owner raises an alert after the bound", async (t) => {
    const slot = heavySlot(t);
    const dir = scratch(t);
    fs.mkdirSync(slot.lock);
    fs.writeFileSync(path.join(slot.lock, "owner.txt"), "held by hand\n");
    const pending = launch(t, ["--heavy", ...FAST], node(""), dir, { ...slot.env, IQLEB_HEAVY_ALERT_MS: "1000" });
    assert.ok(await emitted(dir, "alert"));
    fs.rmSync(slot.lock, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
    const run = await pending;
    assert.equal(run.code, 0);
    const alert = eventOf(run, "alert");
    assert.equal(alert.kind, "heavy-slot");
    assert.equal(alert.lock, slot.lock);
    assert.deepEqual(alert.owner, { text: "held by hand" });
    assert.ok(run.names.indexOf("alert") < run.names.indexOf("acquire"));
  });

  test("two waiters that find the same dead owner take the slot one after the other", async (t) => {
    const slot = heavySlot(t);
    const trace = path.join(slot.dir, "trace");
    fs.mkdirSync(slot.lock);
    fs.writeFileSync(path.join(slot.lock, "owner.txt"), JSON.stringify({ pid: 999999999, key: "999999999:1", child: null, host: os.hostname() }));
    const work = (id) =>
      node(`const fs = require("fs"); fs.appendFileSync(${JSON.stringify(trace)}, "start ${id}\\n"); setTimeout(() => fs.appendFileSync(${JSON.stringify(trace)}, "end ${id}\\n"), 1000);`);
    const runs = await Promise.all(["b", "c"].map((id) => launch(t, ["--heavy", ...FAST], work(id), scratch(t), slot.env)));
    assert.deepEqual(runs.map((run) => run.code), [0, 0]);
    const lines = fs.readFileSync(trace, "utf8").trim().split("\n");
    assert.equal(lines.length, 4);
    assert.equal(lines[0].replace("start", "end"), lines[1]);
    assert.equal(lines[2].replace("start", "end"), lines[3]);
    assert.equal(runs.filter((run) => eventOf(run, "acquire").takeover).length, 1);
    assert.deepEqual(lockLines(slot.ledger).filter((entry) => entry.lock !== "wait").map((entry) => entry.lock), ["acquire", "release", "acquire", "release"]);
  });

  test("waiters take the slot in arrival order, a later fast poller waits its turn, and a waiter reports its queue", async (t) => {
    const slot = heavySlot(t);
    const stop = path.join(slot.dir, "stop");
    const trace = path.join(slot.dir, "trace");
    const queue = `${slot.lock}.queue`;
    const work = (id) => node(`const fs = require("fs"); fs.appendFileSync(${JSON.stringify(trace)}, "${id} " + fs.readdirSync(${JSON.stringify(queue)}).length + "\\n")`);
    const first = launch(t, ["--heavy", ...FAST], until(stop), scratch(t), slot.env);
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const dirB = scratch(t);
    const early = launch(t, ["--heavy", "--sample", "3"], work("early"), dirB, { ...slot.env, IQLEB_WATCH_WAIT_BEAT_MS: "1000" });
    assert.ok(await emitted(dirB, "wait"));
    await pause(4000);
    const dirC = scratch(t);
    const late = launch(t, ["--heavy", ...FAST], work("late"), dirC, slot.env);
    assert.ok(await emitted(dirC, "queue"));
    fs.writeFileSync(stop, "");
    const [, b, c] = await Promise.all([first, early, late]);
    assert.deepEqual([b.code, c.code], [0, 0]);
    assert.deepEqual(fs.readFileSync(trace, "utf8").trim().split("\n"), ["early 1", "late 0"], "each holder has left the queue; only the later waiter's ticket remains while the first runs");
    assert.ok(b.events.some((event) => event.event === "queue" && event.ahead === 0), "a waiter with nobody ahead still reports on each beat");
    assert.equal(eventOf(c, "queue").ahead, 1);
    assert.ok(eventOf(c, "queue").waitedSec < 30, "the change in the queue is reported at once, not at the next beat");
    assert.deepEqual(fs.readdirSync(queue), []);
  });

  test("a ticket left by a killed waiter does not hold the queue", async (t) => {
    const slot = heavySlot(t);
    const queue = `${slot.lock}.queue`;
    fs.mkdirSync(queue);
    fs.writeFileSync(path.join(queue, "000000000000001-999999999.json"), JSON.stringify({ pid: 999999999, key: "999999999:1", host: os.hostname() }));
    const corrupt = path.join(queue, "000000000000002-999999998.json");
    fs.writeFileSync(corrupt, "{");
    age(corrupt);
    const run = await launch(t, ["--heavy", ...FAST], node(`console.log("ran")`), scratch(t), slot.env);
    assert.equal(run.code, 0);
    assert.deepEqual(run.names, ["acquire", "finish"]);
    assert.deepEqual(fs.readdirSync(queue), []);
  });

  test("a recent ticket that cannot be read holds the queue, and a waiter whose ticket is deleted queues again", async (t) => {
    const slot = heavySlot(t);
    const queue = `${slot.lock}.queue`;
    const stop = path.join(slot.dir, "stop");
    const first = launch(t, ["--heavy", ...FAST], until(stop), scratch(t), slot.env);
    assert.ok(await eventually(() => ownerOf(slot.lock)?.child));
    const dir = scratch(t);
    const waiter = launch(t, ["--heavy", ...FAST], node(`console.log("ran")`), dir, slot.env);
    assert.ok(await emitted(dir, "wait"));
    const [ticket] = fs.readdirSync(queue);
    fs.rmSync(path.join(queue, ticket));
    assert.ok(await eventually(() => fs.readdirSync(queue).length === 1 && fs.readdirSync(queue)[0] !== ticket));
    fs.writeFileSync(path.join(queue, "000000000000001-999999997.json"), "{");
    fs.writeFileSync(stop, "");
    assert.equal((await first).code, 0);
    await pause(3000);
    assert.equal(fs.existsSync(path.join(dir, "job.done")), false, "the unreadable ticket ahead is still waited on");
    fs.rmSync(path.join(queue, "000000000000001-999999997.json"));
    const run = await waiter;
    assert.equal(run.code, 0);
    assert.equal(eventOf(run, "queue").ahead, 1);
  });

  test("--heavy frees the slot when the command cannot start or is killed by the stall timer", async (t) => {
    for (const [args, command, code] of [
      [[], ["iqleb-no-such-command-5440"], 127],
      [["--idle", "0.5", "--grace", "0.5"], node("setInterval(() => {}, 1000)"), 124],
    ]) {
      const slot = heavySlot(t);
      const run = await launch(t, ["--heavy", ...FAST, ...args], command, scratch(t), slot.env);
      assert.equal(run.code, code);
      assert.equal(fs.existsSync(slot.lock), false);
      assert.deepEqual(lockLines(slot.ledger).map((entry) => entry.lock), ["acquire", "release"]);
    }
  });

  test("a signal frees the slot of a running --heavy launcher and leaves it alone for a waiting one", { skip: process.platform === "win32" }, async (t) => {
    const slot = heavySlot(t);
    const dirA = scratch(t);
    const dirB = scratch(t);
    const holder = heavyLauncher(slot, dirA, node("setInterval(() => {}, 1000)"));
    assert.ok(await emitted(dirA, "acquire"));
    const waiter = heavyLauncher(slot, dirB, node(""));
    assert.ok(await emitted(dirB, "wait"));
    waiter.kill("SIGTERM");
    assert.equal(await closed(waiter), 130);
    assert.match(fs.readFileSync(path.join(dirB, "job.done"), "utf8"), /^EXIT=130$/m);
    assert.match(fs.readFileSync(path.join(dirB, "job.events"), "utf8"), /"event":"finish"/);
    assert.equal(ownerOf(slot.lock).pid, holder.pid);
    holder.kill("SIGTERM");
    assert.equal(await closed(holder), 124);
    assert.equal(fs.existsSync(slot.lock), false);
    assert.deepEqual(
      lockLines(slot.ledger).map((entry) => [entry.lock, entry.pid === holder.pid]),
      [["acquire", true], ["wait", false], ["release", true]],
    );
  });

  test("a --heavy run inside a --heavy run reuses the outer hold", async (t) => {
    const slot = heavySlot(t);
    const inner = scratch(t);
    const nested = [process.execPath, SCRIPT, "--dir", inner, "--name", "inner", "--heavy", ...FAST, "--", ...node("")];
    const run = await launch(t, ["--heavy", ...FAST], nested, scratch(t), slot.env);
    assert.equal(run.code, 0);
    assert.match(fs.readFileSync(path.join(inner, "inner.done"), "utf8"), /^EXIT=0$/m);
    assert.doesNotMatch(fs.readFileSync(path.join(inner, "inner.events"), "utf8"), /"event":"(wait|acquire)"/);
    assert.deepEqual(lockLines(slot.ledger).map((entry) => entry.lock), ["acquire", "release"]);
  });

  test("--hold runs a foreground command inside the slot and mirrors its exit code", async (t) => {
    const slot = heavySlot(t);
    const probe = `process.stdout.write(require("fs").readFileSync(require("path").join(process.env.IQLEB_HEAVY_LOCK, "owner.txt"))); process.exit(5)`;
    const result = await finished(process.execPath, [SCRIPT, "--hold", "--name", "pre-commit", "--", ...node(probe)], {
      env: { ...process.env, ...slot.env },
    });
    assert.equal(result.status, 5, result.stderr);
    assert.equal(JSON.parse(result.stdout).name, "pre-commit");
    assert.equal(fs.existsSync(slot.lock), false);
    assert.deepEqual(lockLines(slot.ledger).map((entry) => entry.lock), ["acquire", "release"]);
  });

  test("--hold still runs when the script is reached through a linked folder", { skip: process.platform === "win32" }, async (t) => {
    const slot = heavySlot(t);
    const link = path.join(slot.dir, "linked");
    fs.symlinkSync(path.dirname(SCRIPT), link);
    const result = await finished(process.execPath, [path.join(link, path.basename(SCRIPT)), "--hold", "--", ...node("process.exit(5)")], {
      env: { ...process.env, ...slot.env },
    });
    assert.equal(result.status, 5, result.stderr);
  });
});

describe("a POSIX system without /proc", { concurrency: true, skip: process.platform === "win32" }, () => {
  const launchAsMac = (t, args, command, ps, env = {}) => {
    const dir = scratch(t);
    const preload = path.join(dir, "mac.cjs");
    fs.writeFileSync(preload, 'if (process.argv[1]?.endsWith("watch-command.mjs")) Object.defineProperty(process, "platform", { value: "darwin" });');
    if (ps) fs.writeFileSync(path.join(dir, "ps"), `#!/bin/sh\n${ps}\n`, { mode: 0o755 });
    return launch(t, ["--sample", "0.25", ...args], command, dir, { ...env, NODE_OPTIONS: `--require ${JSON.stringify(preload)}`, PATH: `${dir}:${process.env.PATH}` });
  };
  const family = (detached) => node(`${SPAWN_GRANDCHILD(detached)} setInterval(() => {}, 1000);`);

  test("a stall kill takes a descendant that left the process group", async (t) => {
    const run = await launchAsMac(t, ["--cpu-step", "1000", "--idle", "3", "--grace", "1"], family(true));
    assert.equal(run.code, 124);
    assert.equal(run.finish.reason, "stalled");
    assert.equal(run.finish.killedProcesses, 2);
    assert.equal(run.events.some((event) => event.kind === "sampler"), false);
    assert.equal(await gone(grandchildPids(run.log)[0]), true);
  });

  for (const [time, seconds] of [["0:01.50", 1.5], ["2:03.25", 123.25], ["01:02:03", 3723], ["1-02:03:04", 93784]]) {
    test(`the ps time ${time} is ${seconds} CPU seconds`, async (t) => {
      const ps = `/bin/ps "$@" | sed -E 's/^( *[0-9]+ +[0-9]+ +[0-9]+ +[^ ]+ +)[0-9:.-]+/\\1${time}/'`;
      const run = await launchAsMac(t, ["--cpu-step", "100000", "--idle", "1", "--grace", "600", "--hard-cap", "3"], node("setTimeout(() => {}, 3000)"), ps);
      const [member] = eventOf(run, "stall").tree;
      assert.equal(member.cpuSec, seconds);
      assert.equal(member.name, path.basename(process.execPath));
    });
  }

  for (const [what, ps, reason] of [["fails", "exit 1", /no process sampler for darwin: ps exited 1/], ["prints no usable line", "echo 1", /no process sampler for darwin: ps listed no process/]]) {
    test(`where ps ${what} a stall is only reported and the hard cap still kills the process group`, async (t) => {
      const run = await launchAsMac(t, ["--idle", "1", "--grace", "1", "--hard-cap", "4"], family(false), ps);
      assert.equal(run.code, 124);
      assert.equal(run.finish.reason, "hard-cap");
      assert.match(run.events.find((event) => event.kind === "sampler").line, reason);
      assert.equal(await gone(grandchildPids(run.log)[0]), true);
    });
  }

  test("ps gets one -o for each column, because FreeBSD reads a list with = as one column", async (t) => {
    const run = await launchAsMac(t, ["--cpu-step", "1000", "--idle", "2", "--grace", "1"], family(false), 'case "$*" in *,*) exec /bin/ps -A -o pid=;; esac\nexec /bin/ps "$@"');
    assert.equal(run.finish.reason, "stalled");
    assert.equal(run.finish.killedProcesses, 2);
  });

  test("a zombie is no member of the tree", async (t) => {
    const run = await launchAsMac(t, ["--cpu-step", "1000", "--idle", "2", "--grace", "1"], ["sh", "-c", "sleep 0.1 & exec sleep 60"]);
    assert.deepEqual(eventOf(run, "stall").tree.map((member) => member.name), ["sleep"]);
    assert.equal(run.finish.killedProcesses, 1);
  });

  test("a launcher in another time zone sees the owner of the heavy slot alive", async (t) => {
    const slot = heavySlot(t);
    const stop = path.join(slot.dir, "stop");
    const holder = launchAsMac(t, ["--heavy"], until(stop), undefined, { ...slot.env, TZ: "UTC" });
    assert.equal(await eventually(() => ownerOf(slot.lock)?.child), true);
    const waiting = launchAsMac(t, ["--heavy"], node(""), undefined, { ...slot.env, TZ: "Asia/Tokyo" });
    await pause(2000);
    fs.writeFileSync(stop, "");
    const [first, second] = await Promise.all([holder, waiting]);
    assert.deepEqual([first.code, second.code], [0, 0]);
    assert.equal(eventOf(second, "wait")?.state, "alive");
  });
});

describe("root PID reuse protection", { concurrency: true }, () => {
  const since = 1_700_000_000_000;
  const rows = () => [
    { pid: 4711, ppid: 1, pgid: -1, cpu: 0.1, born: since + 60_000, key: "4711:200", job: false, name: "another-program.exe" },
    { pid: 4712, ppid: 4711, pgid: -1, cpu: 0.1, born: since + 60_001, key: "4712:201", job: false, name: "its-child.exe" },
    { pid: 900, ppid: 1, pgid: -1, cpu: 1.0, born: since - 3_600_000, key: "900:10", job: false, name: "explorer.exe" },
  ];

  test("post-exit treeOf excludes a reused root PID and its children", () => {
    const found = watchCommand.treeOf(rows(), 4711, since, { includeRoot: false });
    assert.deepEqual([...found.keys()], []);
  });

  test("treeOf with includeRoot true selects a live root and its children, and rejects a mismatched rootKey", () => {
    const matched = watchCommand.treeOf(rows(), 4711, since, { includeRoot: true });
    assert.deepEqual([...matched.keys()].sort((a, b) => a - b), [4711, 4712]);
    const mismatched = watchCommand.treeOf(rows(), 4711, since, { includeRoot: true, rootKey: "4711:100" });
    assert.deepEqual([...mismatched.keys()], []);
    const posixRows = [
      { pid: 5100, ppid: 1, pgid: 4711, cpu: 0.1, born: undefined, key: "5100:50", name: "worker" },
      { pid: 5101, ppid: 5100, pgid: 5101, cpu: 0.1, born: undefined, key: "5101:51", name: "detached" },
    ];
    const groupFound = watchCommand.treeOf(posixRows, 4711, since, { includeRoot: false });
    assert.deepEqual([...groupFound.keys()].sort((a, b) => a - b), [5100, 5101]);
  });

  test("selectMembers sweeps known orphans, job members, and their new children while skipping reused PIDs and selfPid", () => {
    assert.equal(typeof watchCommand.selectMembers, "function");
    const processes = [
      ...rows(),
      { pid: 6001, ppid: 1, pgid: -1, cpu: 0.2, born: since + 500, key: "6001:300", job: false, name: "orphan.exe" },
      { pid: 6002, ppid: 6001, pgid: -1, cpu: 0.1, born: since + 20_000, key: "6002:301", job: false, name: "orphan-child.exe" },
      { pid: 6003, ppid: 1, pgid: -1, cpu: 0.1, born: since + 50_000, key: "6003:999", job: false, name: "reused-known.exe" },
      { pid: 7001, ppid: 1, pgid: -1, cpu: 0.1, born: since + 600, key: "7001:400", job: true, name: "job-member.exe" },
      { pid: 7002, ppid: 7001, pgid: -1, cpu: 0.1, born: since + 25_000, key: "7002:401", job: false, name: "job-child.exe" },
      { pid: 8888, ppid: 7001, pgid: -1, cpu: 0.1, born: since + 25_001, key: "8888:500", job: false, name: "self.exe" },
    ];
    const found = watchCommand.selectMembers(processes, {
      root: 4711,
      since,
      knownKeys: ["6001:300", "6003:302"],
      includeRoot: false,
      selfPid: 8888,
    });
    assert.deepEqual([...found.keys()].sort((a, b) => a - b), [6001, 6002, 7001, 7002]);
  });

  test("killWindowsProcess refuses a wrong creation time and kills only on an exact match", { skip: process.platform !== "win32" || process.arch !== "x64" }, async (t) => {
    assert.equal(typeof watchCommand.killWindowsProcess, "function");
    const decoy = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore", windowsHide: true });
    t.after(() => {
      try {
        process.kill(decoy.pid, "SIGKILL");
      } catch {}
      watchCommand.closeWindowsSampler?.();
    });
    const list = await watchCommand.snapshot();
    const entry = list.find((item) => item.pid === decoy.pid);
    assert.ok(entry, `decoy pid ${decoy.pid} missing from snapshot`);
    assert.equal(typeof entry.created, "string");
    assert.match(entry.created, /^\d+$/);
    const wrongCreated = (BigInt(entry.created) + 1n).toString();
    assert.equal(await watchCommand.killWindowsProcess(decoy.pid, wrongCreated), false);
    assert.equal(alive(decoy.pid), true);
    assert.equal(await watchCommand.killWindowsProcess(decoy.pid, entry.created), true);
    assert.equal(await gone(decoy.pid), true);
  });

  test("a fast Windows command that spawns a detached orphan sweeps it without touching an unrelated process", { skip: process.platform !== "win32" || process.arch !== "x64" }, async (t) => {
    const dir = scratch(t);
    const pidFile = path.join(dir, "orphan.pid");
    const unrelated = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore", windowsHide: true });
    t.after(() => {
      try {
        process.kill(unrelated.pid, "SIGKILL");
      } catch {}
    });
    const source = `
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const orphan = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { detached: true, stdio: "ignore", windowsHide: true });
fs.writeFileSync(${JSON.stringify(pidFile)}, String(orphan.pid));
orphan.unref();
`;
    const run = await launch(t, ["--sample", "6"], node(source), dir);
    assert.equal(run.code, 0, run.stderr);
    const orphanPid = Number(fs.readFileSync(pidFile, "utf8"));
    t.after(() => {
      try {
        process.kill(orphanPid, "SIGKILL");
      } catch {}
    });
    assert.equal(await gone(orphanPid), true, `orphan ${orphanPid} survived`);
    assert.equal(alive(unrelated.pid), true, `unrelated process ${unrelated.pid} was killed`);
  });
});
