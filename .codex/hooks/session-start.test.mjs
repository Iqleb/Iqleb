import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, realpathSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { isAbsolute, join, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const hook = fileURLToPath(new URL("session-start.mjs", import.meta.url));

function git(cwd, args) {
  return execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();
}

function startSession(cwd, sessionId) {
  execFileSync(process.execPath, [hook], {
    input: JSON.stringify({ cwd, session_id: sessionId }),
    stdio: ["pipe", "ignore", "pipe"],
  });
}

test("resuming in a main or linked worktree keeps the session's own old baseline", () => {
  const root = realpathSync(mkdtempSync(join(tmpdir(), "iqleb-codex-session-start-")));
  try {
    const main = join(root, "main");
    const linked = join(root, "linked");
    execFileSync("git", ["init", "-q", main]);
    writeFileSync(join(main, "a"), "a\n", "utf8");
    git(main, ["add", "a"]);
    git(main, ["commit", "-qm", "a"]);
    git(main, ["worktree", "add", "-q", "--detach", linked]);

    for (const checkout of [main, linked]) {
      startSession(checkout, "keep");
      const raw = git(checkout, ["rev-parse", "--git-path", "codex-session-base-keep"]);
      const marker = isAbsolute(raw) ? raw : resolve(checkout, raw);
      assert.ok(existsSync(marker), `SessionStart did not create its baseline in ${checkout}`);
      writeFileSync(marker, "preserve-me\n", "utf8");
      const old = new Date(Date.now() - 20 * 24 * 60 * 60 * 1000);
      utimesSync(marker, old, old);

      startSession(checkout, "keep");
      assert.ok(existsSync(marker), `resume deleted the active session's baseline in ${checkout}`);
      assert.equal(readFileSync(marker, "utf8"), "preserve-me\n", checkout);
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
