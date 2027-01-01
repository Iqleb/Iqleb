import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { findChrome } from "./gui-smoke-chrome.mjs";

function sandbox() {
  return fs.mkdtempSync(path.join(os.tmpdir(), "gui-smoke-chrome-"));
}

function touch(file) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, "");
  return file;
}

for (const [version, layout] of [["chromium-1243", "chrome-linux64"], ["chromium-1100", "chrome-linux"]]) {
  test(`finds the ${layout} Playwright layout`, () => {
    const root = sandbox();
    const binary = touch(path.join(root, version, layout, "chrome"));
    assert.equal(findChrome({}, [root], []), binary);
  });
}

test("finds a chromium entry that is a symlink to the binary", { skip: process.platform === "win32" }, () => {
  const root = sandbox();
  const target = touch(path.join(sandbox(), "chrome"));
  fs.symlinkSync(target, path.join(root, "chromium"));
  assert.equal(findChrome({}, [root], []), path.join(root, "chromium"));
});

test("prefers $CHROME and falls back to system browsers", () => {
  const root = sandbox();
  const pinned = touch(path.join(root, "pinned"));
  const system = touch(path.join(root, "system"));
  assert.equal(findChrome({ CHROME: pinned }, [], [system]), pinned);
  assert.equal(findChrome({ CHROME: path.join(root, "gone") }, [], [system]), system);
});

test("returns null when no browser exists", () => {
  assert.equal(findChrome({}, [sandbox(), undefined], []), null);
});
