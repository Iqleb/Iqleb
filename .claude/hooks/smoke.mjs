#!/usr/bin/env node
import { existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  assert,
  createSmokeHarness,
  createSymlinkGuardFixture,
  expectCargoLockRunsRustGate,
  runStandardGuardCases,
} from "../../scripts/agent-hooks/smoke.mjs";

const harness = createSmokeHarness({
  hookDir: dirname(fileURLToPath(import.meta.url)),
  prefix: "claude",
});

function expectGuard(path, denied, cwd = harness.repoRoot) {
  const result = harness.hook(
    "guard-files.mjs",
    { cwd, tool_input: { file_path: path } },
    { expectStatus: denied ? 2 : 0 }
  );
  if (denied) {
    assert(result.stderr.trim().length > 0, `guard denial for ${path} should explain why`);
  }
}

try {
  runStandardGuardCases(expectGuard, (rel) => join(harness.repoRoot, ...rel.split("/")));
  createSymlinkGuardFixture(harness, expectGuard, {
    absolutePaths: true,
    checkDevCertSymlink: true,
  });

  const rustCounter = join(harness.temporary, "cargo-count.txt");
  harness.installFakeCargo("SMOKE_CARGO_COUNTER", "SMOKE_CARGO_FAIL");
  expectCargoLockRunsRustGate(harness, {
    session: `smoke-rust-${process.pid}`,
    counterVar: "SMOKE_CARGO_COUNTER",
    counterPath: rustCounter,
    pinBaseline: true,
  });

  const frontendCounter = join(harness.temporary, "pnpm-count.txt");
  harness.installFakePnpm("SMOKE_PNPM_COUNTER", "SMOKE_PNPM_FAIL");
  const frontendSession = `smoke-frontend-${process.pid}`;
  harness.baselineFor(frontendSession);
  writeFileSync(join(harness.repoTemporary, "tsconfig.smoke.json"), "{}\n", "utf8");
  harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: frontendSession },
    { env: harness.fakePathEnv({ SMOKE_PNPM_COUNTER: frontendCounter }) }
  );
  assert(
    existsSync(frontendCounter) && readFileSync(frontendCounter, "utf8").trim() === "1",
    "a tsconfig-only change did not run the frontend fast check"
  );

  const failSession = `smoke-fail-${process.pid}`;
  harness.baselineFor(failSession);
  writeFileSync(join(harness.repoTemporary, "Cargo.toml"), "", "utf8");
  const failEnv = harness.fakePathEnv({
    SMOKE_CARGO_COUNTER: join(harness.temporary, "fail-count.txt"),
    SMOKE_CARGO_FAIL: "1",
  });
  const failing = harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: failSession, stop_hook_active: false },
    { env: failEnv, expectStatus: 2 }
  );
  assert(
    failing.stderr.includes("Stop gate"),
    "a failing fast check should report the Stop gate failure on stderr"
  );
  harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: failSession, stop_hook_active: true },
    { env: failEnv, expectStatus: 0 }
  );

  const fixture = join(harness.temporary, "gate-fixture");
  const fixtureSubdirectory = join(fixture, "sub");
  const fixtureRust = join(fixture, "a", "x.rs");
  harness.run("git", ["init", "--quiet", fixture]);
  harness.run("git", ["config", "user.name", "smoke"], { cwd: fixture });
  harness.run("git", ["config", "user.email", "smoke@example.invalid"], { cwd: fixture });
  mkdirSync(fixtureSubdirectory);
  mkdirSync(dirname(fixtureRust));
  writeFileSync(fixtureRust, "fn x() {}\n", "utf8");
  harness.run("git", ["add", "a/x.rs"], { cwd: fixture });
  harness.run("git", ["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "fixture"], {
    cwd: fixture,
  });
  const subdirectoryCounter = join(harness.temporary, "subdirectory-count.txt");
  const stopFromSubdirectory = () =>
    harness.hook(
      "gate-changed.mjs",
      { cwd: fixtureSubdirectory, session_id: `smoke-subdirectory-${process.pid}` },
      { env: harness.fakePathEnv({ SMOKE_CARGO_COUNTER: subdirectoryCounter }) }
    );
  writeFileSync(fixtureRust, "fn x() { let _ = 1; }\n", "utf8");
  stopFromSubdirectory();
  writeFileSync(fixtureRust, "fn x() { let _ = 2; }\n", "utf8");
  stopFromSubdirectory();
  assert(
    existsSync(subdirectoryCounter) && readFileSync(subdirectoryCounter, "utf8").trim() === "2",
    "a second edit to a tracked Rust file outside the session's subdirectory reused a stale Stop-gate success"
  );
  writeFileSync(join(fixture, "a", "y.rs"), "fn y() {}\n", "utf8");
  stopFromSubdirectory();
  assert(
    existsSync(subdirectoryCounter) && readFileSync(subdirectoryCounter, "utf8").trim() === "3",
    "an untracked Rust file outside the session's subdirectory did not run the Rust fast check"
  );
  stopFromSubdirectory();
  assert(
    readFileSync(subdirectoryCounter, "utf8").trim() === "3",
    "an unchanged Stop from a subdirectory did not reuse the cached success"
  );

  const cargoCwdLog = join(harness.temporary, "cargo-cwd.txt");
  writeFileSync(join(fixture, "a", "z.rs"), "fn z() {}\n", "utf8");
  harness.hook(
    "gate-changed.mjs",
    { cwd: fixtureSubdirectory, session_id: `smoke-cargo-cwd-${process.pid}` },
    {
      env: harness.fakePathEnv({
        SMOKE_CARGO_COUNTER: subdirectoryCounter,
        SMOKE_CARGO_CWD: cargoCwdLog,
      }),
    }
  );
  assert(
    existsSync(cargoCwdLog) &&
      realpathSync(readFileSync(cargoCwdLog, "utf8").trim()) === realpathSync(fixture),
    "the Rust fast check did not start cargo from the repository top level"
  );

  console.log("claude hook smoke: ok");
} finally {
  harness.cleanup();
}
