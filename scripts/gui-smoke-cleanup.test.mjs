import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { test } from "node:test";
import { isAlive } from "./e2e/launch.mjs";
import { killChromeTree } from "./gui-smoke-cleanup.mjs";

const WINDOWS_ONLY = process.platform !== "win32" && "taskkill tree-kill is Windows-specific";

function spawnLongRunning() {
  return spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], {
    detached: true,
    stdio: "ignore",
  });
}

test("killChromeTree terminates a live detached process tree", { skip: WINDOWS_ONLY }, async () => {
  const child = spawnLongRunning();
  await new Promise((r) => setTimeout(r, 300));
  assert.equal(isAlive(child.pid), true);

  killChromeTree(child);
  await new Promise((r) => setTimeout(r, 300));

  assert.equal(isAlive(child.pid), false);
});

test("killChromeTree leaves an already-exited process alone", { skip: WINDOWS_ONLY }, async (t) => {
  const errors = t.mock.method(console, "error", () => {});
  const child = spawnLongRunning();
  child.kill();
  await new Promise((resolve) => child.on("exit", resolve));

  killChromeTree(child);

  assert.equal(errors.mock.calls.length, 0);
});

test(
  "killChromeTree reports a kill that did not work instead of swallowing it",
  { skip: WINDOWS_ONLY },
  (t) => {
    const errors = t.mock.method(console, "error", () => {});
    const fakeChrome = { pid: -1, exitCode: null, signalCode: null };

    killChromeTree(fakeChrome);

    assert.equal(errors.mock.calls.length, 1);
    assert.match(errors.mock.calls[0].arguments[0], /taskkill/);
  },
);
