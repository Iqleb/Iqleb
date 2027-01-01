#!/usr/bin/env node
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  assert,
  createSmokeHarness,
  createSymlinkGuardFixture,
  expectCargoLockRunsRustGate,
  runStandardGuardCases,
} from "../../scripts/agent-hooks/smoke.mjs";
import { patchPaths } from "./lib.mjs";

const harness = createSmokeHarness({
  hookDir: dirname(fileURLToPath(import.meta.url)),
  prefix: "codex",
});
const rustSmoke = join(harness.repoTemporary, "root.rs");
const rustChild = join(harness.repoTemporary, "child.rs");
const tsSmoke = join(harness.repoTemporary, "smoke.ts");
const tsconfigSmoke = join(harness.repoTemporary, "tsconfig.smoke.json");

function patchPayload(path, cwd = harness.repoRoot, operation = "Update", indent = "") {
  return {
    cwd,
    tool_input: {
      command: `*** Begin Patch\n${indent}*** ${operation} File: ${path}\n*** End Patch`,
    },
  };
}

function expectGuard(path, denied, cwd = harness.repoRoot, operation = "Update", indent = "") {
  const payload = patchPayload(path, cwd, operation, indent);
  const result = harness.hook("guard-files.mjs", payload);
  const output = result.stdout ? JSON.parse(result.stdout) : null;
  assert(
    (output?.hookSpecificOutput?.permissionDecision === "deny") === denied,
    `guard result for ${JSON.stringify(payload.tool_input.command)} did not match denied=${denied}`
  );
}

try {
  runStandardGuardCases(expectGuard, (rel) => rel);
  expectGuard("./src/formats.generated.ts", true);
  expectGuard(join(harness.repoRoot, "dev-cert", "key.pem"), true);
  expectGuard("../CHANGELOG.md", true, join(harness.repoRoot, "core"));
  expectGuard("cargo.LOCK", true);

  expectGuard("src/scratch.ts\n*** Move to: src/formats.generated.ts", true);
  expectGuard("src/scratch.ts\n*** Move to: src/scratch-moved.ts", false);

  expectGuard("src/formats.generated.ts", true, harness.repoRoot, "Update", " ");
  expectGuard("Cargo.lock", true, harness.repoRoot, "Delete", "\t");
  expectGuard("CHANGELOG.md", true, harness.repoRoot, "Add", "  ");
  expectGuard("README.md", false, harness.repoRoot, "Update", " ");
  for (const indent of ["\u00a0", "\u000b", "\u000c", "\u3000", "\u0085"]) {
    expectGuard("Cargo.lock", true, harness.repoRoot, "Delete", indent);
  }
  expectGuard("Cargo.lock\u0085", true, harness.repoRoot, "Delete");
  for (const filler of ["\n", "\r"]) {
    const started = performance.now();
    const found = patchPaths(`${filler.repeat(100000)}*** Delete File: Cargo.lock`);
    assert(found.length === 1, "padded patch lost its header");
    assert(performance.now() - started < 1000, "patchPaths is not linear on blank lines");
  }

  const { checkout, link } = createSymlinkGuardFixture(harness, expectGuard, {
    checkAgentsSkill: true,
  });

  const moved = join(checkout, "moved.rs");
  writeFileSync(moved, "pub fn moved( )->u8{1}\n", "utf8");
  harness.hook("fmt-rust.mjs", patchPayload("source.rs\n*** Move to: moved.rs", link));
  assert(
    readFileSync(moved, "utf8").includes("pub fn moved() -> u8"),
    "formatter did not format a moved Rust file through a linked checkout"
  );

  const indented = join(checkout, "indented.rs");
  writeFileSync(indented, "pub fn indented( )->u8{1}\n", "utf8");
  harness.hook("fmt-rust.mjs", patchPayload("indented.rs", checkout, "Update", "\t"));
  assert(
    readFileSync(indented, "utf8").includes("pub fn indented() -> u8"),
    "formatter did not format a Rust file named by an indented header"
  );

  const unformattedChild = "pub fn child( )->u8{1}\n";
  writeFileSync(
    rustSmoke,
    "mod child;\npub fn smoke( )->u8{child::child()}\n",
    "utf8"
  );
  writeFileSync(rustChild, unformattedChild, "utf8");
  harness.hook("fmt-rust.mjs", patchPayload("root.rs", harness.repoTemporary), {
    env: harness.fakePathEnv(),
  });
  assert(
    readFileSync(rustSmoke, "utf8").includes("pub fn smoke() -> u8"),
    "formatter did not format a subdirectory-relative patch path"
  );
  assert(
    readFileSync(rustChild, "utf8") === unformattedChild,
    "formatter recursed into an untouched Rust module"
  );
  rmSync(rustSmoke);
  rmSync(rustChild);
  harness.hook("fmt-rust.mjs", patchPayload("root.rs", harness.repoTemporary, "Delete"), {
    env: harness.fakePathEnv(),
  });

  const pnpmCounter = join(harness.temporary, "pnpm-count.txt");
  harness.installFakePnpm("CODEX_SMOKE_COUNTER", "CODEX_SMOKE_FAIL");
  const cargoCounter = join(harness.temporary, "cargo-count.txt");
  harness.installFakeCargo("CODEX_SMOKE_CARGO_COUNTER", "SMOKE_CARGO_FAIL");

  const gateEnv = harness.fakePathEnv({ CODEX_SMOKE_COUNTER: pnpmCounter });
  writeFileSync(tsSmoke, "export const smoke = true;\n", "utf8");
  const cacheSession = `smoke-cache-${process.pid}`;
  harness.trackGateCache(cacheSession);
  harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: cacheSession, stop_hook_active: false },
    { env: gateEnv }
  );
  assert(readFileSync(pnpmCounter, "utf8").trim() === "1", "typecheck did not run");
  writeFileSync(tsconfigSmoke, "{}\n", "utf8");
  harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: cacheSession, stop_hook_active: false },
    { env: gateEnv }
  );
  assert(
    readFileSync(pnpmCounter, "utf8").trim() === "2",
    "TypeScript config change reused a stale Stop-gate cache"
  );

  const failureSession = `smoke-failure-${process.pid}`;
  harness.trackGateCache(failureSession);
  const failEnv = harness.fakePathEnv({
    CODEX_SMOKE_COUNTER: pnpmCounter,
    CODEX_SMOKE_FAIL: "1",
  });
  harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: failureSession, stop_hook_active: false },
    { env: failEnv, expectStatus: 2 }
  );
  const second = harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: failureSession, stop_hook_active: true },
    { env: failEnv, expectStatus: 0 }
  );
  const secondOutput = JSON.parse(second.stdout);
  assert(secondOutput.continue === false, "second Stop failure was silently accepted");

  expectCargoLockRunsRustGate(harness, {
    session: `smoke-rust-gate-${process.pid}`,
    counterVar: "CODEX_SMOKE_CARGO_COUNTER",
    counterPath: cargoCounter,
  });

  console.log("codex hook smoke: ok");
} finally {
  harness.cleanup();
}
