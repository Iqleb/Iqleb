import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = fileURLToPath(new URL("./watch-command.mjs", import.meta.url));

const orphaner = (pidFile) => `
const { spawn } = require("node:child_process");
const middle = [
  "const { spawn } = require('node:child_process');",
  "const orphan = spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { detached: true, stdio: 'ignore' });",
  "require('node:fs').writeFileSync(process.argv[1], String(orphan.pid));",
  "orphan.unref();",
].join("");
spawn(process.execPath, ["-e", middle, ${JSON.stringify(pidFile)}], { stdio: "ignore" });
setInterval(() => {}, 1000);
`;

const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
};

async function until(condition) {
  for (let attempt = 0; attempt < 600 && !condition(); attempt++) await new Promise((resolve) => setTimeout(resolve, 50));
  return condition();
}

test("a kill takes a descendant whose parent exited before any sample saw it", { skip: process.platform !== "win32" || process.arch !== "x64" }, async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "watch-orphan-"));
  t.after(() => fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const pidFile = path.join(dir, "orphan.pid");
  const child = spawn(
    process.execPath,
    [SCRIPT, "--dir", dir, "--name", "job", "--sample", "6", "--idle", "1", "--grace", "1", "--hard-cap", "2", "--cpu-step", "100000", "--", process.execPath, "-e", orphaner(pidFile)],
    { env: { ...process.env, IQLEB_RUN_LEDGER: "" }, stdio: "ignore", windowsHide: true },
  );
  assert.equal(await new Promise((resolve) => child.on("close", resolve)), 124);
  const pid = Number(fs.readFileSync(pidFile, "utf8"));
  t.after(() => {
    if (alive(pid)) process.kill(pid, "SIGKILL");
  });
  assert.ok(await until(() => !alive(pid)), `orphan ${pid} is still running`);
});
