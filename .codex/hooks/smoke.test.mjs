import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const smoke = fileURLToPath(new URL("smoke.mjs", import.meta.url));

test(
  "the smoke test never runs the cargo on PATH",
  { skip: process.platform === "win32" && "the logging cargo shim is a POSIX shell script" },
  () => {
    const shim = mkdtempSync(join(tmpdir(), "iqleb-codex-smoke-cargo-"));
    const log = join(shim, "cargo.log");
    try {
      writeFileSync(
        join(shim, "cargo"),
        `#!/bin/sh\nprintf '%s\\n' "$*" >> "$(dirname "$0")/cargo.log"\n`,
        "utf8"
      );
      chmodSync(join(shim, "cargo"), 0o755);
      const result = spawnSync(process.execPath, [smoke], {
        encoding: "utf8",
        env: { ...process.env, PATH: `${shim}${delimiter}${process.env.PATH || ""}` },
      });
      assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`);
      assert.match(result.stdout, /codex hook smoke: ok/);
      assert.equal(existsSync(log) ? readFileSync(log, "utf8") : "", "");
    } finally {
      rmSync(shim, { recursive: true, force: true });
    }
  }
);
