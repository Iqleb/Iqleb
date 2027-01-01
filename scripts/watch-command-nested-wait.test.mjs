import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = fileURLToPath(new URL("./watch-command.mjs", import.meta.url));

function start(args, env) {
  const child = spawn(process.execPath, [SCRIPT, ...args], { env, stdio: ["ignore", "pipe", "ignore"], windowsHide: true });
  let stdout = "";
  child.stdout.on("data", (chunk) => (stdout += chunk));
  const done = new Promise((resolve) => child.on("close", (code) => resolve({ code, stdout })));
  return { child, done };
}

test("a wait for the heavy slot inside the watched tree counts toward neither the stall nor the hard cap", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "watch-nested-"));
  t.after(() => fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const lock = path.join(dir, "lock");
  const release = path.join(dir, "release");
  const env = { ...process.env, IQLEB_RUN_LEDGER: "", IQLEB_HEAVY_LOCK: lock };
  const hold = `setInterval(() => require("fs").existsSync(${JSON.stringify(release)}) && process.exit(0), 50)`;
  const holder = start(["--dir", dir, "--name", "holder", "--heavy", "--sample", "0.25", "--", process.execPath, "-e", hold], env);
  t.after(() => holder.child.kill());
  while (!fs.existsSync(path.join(lock, "owner.txt"))) await new Promise((resolve) => setTimeout(resolve, 50));
  const opened = setTimeout(() => fs.writeFileSync(release, ""), 12000);
  t.after(() => clearTimeout(opened));
  const outer = start(
    ["--dir", dir, "--name", "outer", "--sample", "0.25", "--cpu-step", "100000", "--idle", "4", "--hard-cap", "6", "--grace", "1", "--", process.execPath, SCRIPT, "--hold", "--", process.execPath, "-e", ""],
    env,
  );
  const { code, stdout } = await outer.done;
  assert.equal(code, 0, stdout);
  assert.doesNotMatch(stdout, /"event":"(stall|cap)"/);
  await holder.done;
});

test("a command that removes the folder of wait markers still ends with a verdict", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "watch-nested-"));
  t.after(() => fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const source = `require("fs").rmSync(${JSON.stringify(path.join(dir, "job.waits"))}, { recursive: true }); setTimeout(() => {}, 2000)`;
  const run = start(["--dir", dir, "--name", "job", "--sample", "0.25", "--", process.execPath, "-e", source], { ...process.env, IQLEB_RUN_LEDGER: "" });
  const { code, stdout } = await run.done;
  assert.equal(code, 0, stdout);
  assert.match(stdout, /"event":"finish"/);
});
