import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = fileURLToPath(new URL("./watch-command.mjs", import.meta.url));

function finish(cwd, temp, args = []) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [SCRIPT, "--name", "commit", ...args, "--", process.execPath, "-e", ""], {
      cwd,
      env: { ...process.env, IQLEB_RUN_LEDGER: "", TEMP: temp, TMP: temp, TMPDIR: temp },
      stdio: ["ignore", "pipe", "ignore"],
      windowsHide: true,
    });
    let stdout = "";
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.on("error", reject);
    child.on("close", () => resolve(JSON.parse(stdout.trim().split("\n").at(-1))));
  });
}

test("two worktrees that use one --name write to different files, and one worktree keeps one folder", async (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "watch-names-"));
  t.after(() => fs.promises.rm(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const [temp, first, second] = ["tmp", "first", "second"].map((name) => {
    const dir = path.join(root, name);
    fs.mkdirSync(dir);
    return dir;
  });
  for (const repo of [first, second]) assert.equal(spawnSync("git", ["init", "-q"], { cwd: repo, stdio: "ignore" }).status, 0);
  const nested = path.join(first, "nested");
  fs.mkdirSync(nested);
  const logs = [];
  for (const [cwd, args] of [[first], [second], [nested], [second, ["--cwd", first]]]) logs.push((await finish(cwd, temp, args)).log);
  assert.notEqual(logs[0], logs[1]);
  assert.equal(logs[2], logs[0]);
  assert.equal(logs[3], logs[0]);
});
