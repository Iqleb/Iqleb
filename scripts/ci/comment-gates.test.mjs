import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  linkSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, isAbsolute, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const sourceRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const classifier = join(sourceRoot, "scripts", "ci", "comment-only.mjs");
const stagedGuard = join(sourceRoot, "scripts", "ci", "staged-guard.mjs");
const conflictMarkers = join(sourceRoot, "scripts", "ci", "conflict-markers.mjs");
const protectedPaths = join(sourceRoot, "scripts", "ci", "protected-paths.mjs");
const lockedTests = join(sourceRoot, "scripts", "ci", "locked-tests.mjs");
const changedFiles = join(sourceRoot, ".agents", "policy", "changed-files.mjs");
const preCommit = join(sourceRoot, ".githooks", "pre-commit");
const watchCommand = join(sourceRoot, "scripts", "watch-command.mjs");
const heavyLock = join(tmpdir(), `iqleb-heavy-lock-${process.pid}`);
const codexHooks = join(sourceRoot, ".codex", "hooks");
const claudeHooks = join(sourceRoot, ".claude", "hooks");
const sessionStart = join(claudeHooks, "session-start.sh");
const cargoDenyVersion = readFileSync(sessionStart, "utf8").match(/^CARGO_DENY_VERSION="(.+)"$/m)[1];
const gitEnvironmentKeys = [
  "GIT_DIR",
  "GIT_WORK_TREE",
  "GIT_INDEX_FILE",
  "GIT_PREFIX",
  "GIT_COMMON_DIR",
];

function cleanEnvironment(overrides = {}) {
  const environment = { ...process.env };
  for (const key of gitEnvironmentKeys) delete environment[key];
  return { ...environment, IQLEB_HEAVY_LOCK: heavyLock, ...overrides };
}

function run(program, args, options = {}) {
  return spawnSync(program, args, {
    cwd: options.cwd,
    encoding: "utf8",
    env: options.env || cleanEnvironment(),
    input: options.input,
    windowsHide: true,
  });
}

function report(result) {
  return [result.stdout, result.stderr, result.error?.message].filter(Boolean).join("\n");
}

function expectStatus(result, status, label) {
  assert.equal(result.status, status, `${label} returned ${result.status}:\n${report(result)}`);
}

function git(root, args, environment) {
  const result = run("git", args, { cwd: root, env: environment });
  expectStatus(result, 0, `git ${args.join(" ")}`);
  return result.stdout.trim();
}

function gitPath(root, name) {
  const path = git(root, ["rev-parse", "--git-path", name]);
  return resolve(root, path);
}

function setupFixture(t, { hooksPath = ".hooks-disabled" } = {}) {
  const root = mkdtempSync(join(tmpdir(), "iqleb-comment-gates-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const disabledHooks = join(root, ".hooks-disabled");
  mkdirSync(disabledHooks);
  git(root, ["init", "--quiet"]);
  git(root, ["config", "user.email", "comment-gates@example.test"]);
  git(root, ["config", "user.name", "Comment Gates"]);
  if (hooksPath !== null) git(root, ["config", "core.hooksPath", hooksPath]);
  mkdirSync(join(root, "src"), { recursive: true });
  mkdirSync(join(root, "scripts", "ci"), { recursive: true });
  const rust = join(root, "src", "lib.rs");
  const typescript = join(root, "src", "example.ts");
  writeFileSync(rust, "pub fn value() -> u8 {\n    1\n}\n", "utf8");
  writeFileSync(typescript, "export const value = 1;\n", "utf8");
  writeFileSync(join(root, "src", "pdf.rs"), 'pub const PDF: &[u8] = include_bytes!("fixture.pdf");\n', "utf8");
  writeFileSync(join(root, "src", "fixture.pdf"), Buffer.from([0x25, 0x50, 0x44, 0x46, 0x00, 0xff, 0xfe]));
  copyFileSync(classifier, join(root, "scripts", "ci", "comment-only.mjs"));
  copyFileSync(stagedGuard, join(root, "scripts", "ci", "staged-guard.mjs"));
  copyFileSync(conflictMarkers, join(root, "scripts", "ci", "conflict-markers.mjs"));
  copyFileSync(protectedPaths, join(root, "scripts", "ci", "protected-paths.mjs"));
  copyFileSync(lockedTests, join(root, "scripts", "ci", "locked-tests.mjs"));
  copyFileSync(watchCommand, join(root, "scripts", "watch-command.mjs"));
  mkdirSync(join(root, ".agents", "policy"), { recursive: true });
  copyFileSync(changedFiles, join(root, ".agents", "policy", "changed-files.mjs"));
  git(root, ["add", "src", "scripts", ".agents/policy"]);
  git(root, ["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "fixture"]);
  return { root, rust, typescript, head: git(root, ["rev-parse", "HEAD"]) };
}

function writeCommentChange(fixture) {
  writeFileSync(fixture.rust, "// Fixture value.\npub fn value() -> u8 {\n    1\n}\n", "utf8");
}

function writeCodeChange(fixture) {
  writeFileSync(fixture.rust, "pub fn value() -> u8 {\n    2\n}\n", "utf8");
  writeFileSync(fixture.typescript, "export const value = 2;\n", "utf8");
}

function stage(root, paths, environment) {
  git(root, ["add", "--", ...paths], environment);
}

function incrementScript(counterVariable) {
  return [
    "#!/bin/sh",
    '[ "$1" = fetch ] && exit 0',
    "count=0",
    `[ -f \"$${counterVariable}\" ] && count=$(cat \"$${counterVariable}\")`,
    "count=$((count + 1))",
    `printf '%s\\n' \"$count\" > \"$${counterVariable}\"`,
    "exit 23",
    "",
  ].join("\n");
}

function windowsIncrementScript(counterVariable) {
  return [
    "@echo off",
    "set count=0",
    `if exist \"%${counterVariable}%\" set /p count=<\"%${counterVariable}%\"`,
    "set /a count+=1",
    `> \"%${counterVariable}%\" echo %count%`,
    "exit /b 23",
    "",
  ].join("\r\n");
}

function nodeCounterScript() {
  return [
    'const { existsSync, readFileSync, writeFileSync } = require("node:fs");',
    'const { basename } = require("node:path");',
    'const key = { "cargo.exe": "COMMENT_GATE_CARGO_COUNTER", "rustfmt.exe": "COMMENT_GATE_RUSTFMT_COUNTER", "pnpm.exe": "COMMENT_GATE_PNPM_COUNTER" }[basename(process.argv0).toLowerCase()];',
    'if (key === "COMMENT_GATE_CARGO_COUNTER" && basename(process.argv[1] || "") === "fetch") process.exit(0);',
    "if (key && process.env[key]) {",
    "  const count = existsSync(process.env[key]) ? Number(readFileSync(process.env[key], \"utf8\")) : 0;",
    "  writeFileSync(process.env[key], `${count + 1}\\n`, \"utf8\");",
    "  process.exit(23);",
    "}",
    "",
  ].join("\n");
}

function linkNodeTool(directory, name) {
  const target = join(directory, `${name}.exe`);
  try {
    linkSync(process.execPath, target);
  } catch {
    copyFileSync(process.execPath, target);
  }
}

function installFakeTools(t) {
  const directory = mkdtempSync(join(tmpdir(), "iqleb-comment-tools-"));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  if (process.platform === "win32") {
    writeFileSync(join(directory, "counter.cjs"), nodeCounterScript(), "utf8");
    for (const name of ["cargo", "rustfmt", "pnpm"]) linkNodeTool(directory, name);
    writeFileSync(
      join(directory, "pnpm.cmd"),
      windowsIncrementScript("COMMENT_GATE_PNPM_COUNTER"),
      "utf8"
    );
  } else {
    for (const [name, counter] of [
      ["cargo", "COMMENT_GATE_CARGO_COUNTER"],
      ["rustfmt", "COMMENT_GATE_RUSTFMT_COUNTER"],
      ["pnpm", "COMMENT_GATE_PNPM_COUNTER"],
    ]) {
      const path = join(directory, name);
      writeFileSync(path, incrementScript(counter), "utf8");
      chmodSync(path, 0o755);
    }
  }
  return directory;
}

const rustfmt =
  process.env.RUSTFMT ||
  (process.env.PATH || "")
    .split(delimiter)
    .map((directory) => join(directory, process.platform === "win32" ? "rustfmt.exe" : "rustfmt"))
    .find((candidate) => existsSync(candidate));

function toolEnvironment(directory, counters, overrides = {}) {
  assert.ok(rustfmt, "the comment gate tests need rustfmt on PATH or in RUSTFMT");
  const environment = cleanEnvironment({
    PATH: `${directory}${delimiter}${process.env.PATH || ""}`,
    RUSTFMT: rustfmt,
    COMMENT_GATE_CARGO_COUNTER: counters.cargo,
    COMMENT_GATE_RUSTFMT_COUNTER: counters.rustfmt,
    COMMENT_GATE_PNPM_COUNTER: counters.pnpm,
    ...overrides,
  });
  if (process.platform === "win32") {
    environment.NODE_OPTIONS = [
      process.env.NODE_OPTIONS,
      `--require=${join(directory, "counter.cjs")}`,
    ]
      .filter(Boolean)
      .join(" ");
  }
  return environment;
}

function countersFor(root) {
  return {
    cargo: join(root, "cargo-count.txt"),
    rustfmt: join(root, "rustfmt-count.txt"),
    pnpm: join(root, "pnpm-count.txt"),
  };
}

function expectCount(path, expected, label) {
  const actual = existsSync(path) ? Number(readFileSync(path, "utf8").trim()) : 0;
  assert.equal(actual, expected, `${label} ran ${actual} times; expected ${expected}`);
}

function expectTool(result, path, command, label) {
  const actual = existsSync(path) ? Number(readFileSync(path, "utf8").trim()) : 0;
  if (actual === 1) return;
  assert.equal(process.platform, "win32", `${label} ran ${actual} times; expected 1`);
  assert.match(report(result), new RegExp(command), `${label} did not reach ${command}:\n${report(result)}`);
}

function bashProgram() {
  if (process.platform !== "win32") return "bash";
  const gitExecPath = run("git", ["--exec-path"], { env: cleanEnvironment() });
  expectStatus(gitExecPath, 0, "git --exec-path");
  const candidate = resolve(gitExecPath.stdout.trim(), "..", "..", "..", "bin", "bash.exe");
  return existsSync(candidate) ? candidate : "bash";
}

function runPreCommit(fixture, environment) {
  return run(bashProgram(), [preCommit], { cwd: fixture.root, env: environment });
}

function setSessionBase(fixture, prefix, session) {
  writeFileSync(gitPath(fixture.root, `${prefix}-session-base-${session}`), `${fixture.head}\n`, "utf8");
}

function runHook(script, fixture, payload, environment) {
  return run(process.execPath, [script], {
    cwd: fixture.root,
    env: environment,
    input: JSON.stringify(payload),
  });
}

function runSessionStart(fixture, environment) {
  return run(bashProgram(), [sessionStart], {
    cwd: fixture.root,
    env: environment,
    input: JSON.stringify({ session_id: `session-${process.pid}` }),
  });
}

function sessionStartEnvironment(fixture, tools, overrides = {}) {
  const environment = toolEnvironment(tools, countersFor(fixture.root), {
    CLAUDE_CODE_REMOTE: "true",
    CLAUDE_PROJECT_DIR: fixture.root,
    GIT_CONFIG_GLOBAL: join(fixture.root, "global.gitconfig"),
    GIT_CONFIG_NOSYSTEM: "1",
    HOME: join(fixture.root, "home"),
    USERPROFILE: join(fixture.root, "home"),
    IQLEB_WARM_CACHE: "0",
    ...overrides,
  });
  for (const [name, script] of [
    ["pkg-config", "exit 0"],
    ["cargo-deny", `echo "cargo-deny ${cargoDenyVersion}"`],
    ["curl", "exit 22"],
    ["rustup", 'if [ "$1 $2" = "target list" ]; then echo x86_64-pc-windows-gnu; fi'],
    ["x86_64-w64-mingw32-gcc", "exit 0"],
    ["strace", "exit 0"],
  ]) {
    const path = join(tools, name);
    writeFileSync(path, `#!/bin/sh\n${script}\n`, "utf8");
    chmodSync(path, 0o755);
  }
  mkdirSync(join(fixture.root, "node_modules"));
  return environment;
}

function hideHostToolchain(fixture, environment) {
  const hidden = new Set(["rustup", "x86_64-w64-mingw32-gcc", "sudo"]);
  const entries = environment.PATH.split(delimiter).map((directory, index) => {
    if (index === 0 || !directory || !existsSync(directory) || !readdirSync(directory).some((name) => hidden.has(name))) {
      return directory;
    }
    const filtered = join(fixture.root, `path-${index}`);
    mkdirSync(filtered);
    for (const name of readdirSync(directory)) {
      if (!hidden.has(name)) symlinkSync(join(directory, name), join(filtered, name));
    }
    return filtered;
  });
  environment.PATH = entries.join(delimiter);
}

const POSIX_STUBS = { skip: process.platform === "win32" && "Git for Windows' bash puts its own tools ahead of the stubs" };

test("SessionStart installs the repository gate only when core.hooksPath is unset", (t) => {
  const fixture = setupFixture(t, { hooksPath: null });
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools);
  const result = runSessionStart(fixture, environment);
  expectStatus(result, 0, "SessionStart without a configured Git hooks path");
  assert.equal(git(fixture.root, ["config", "--local", "--get", "core.hooksPath"], environment), ".githooks");
  assert.match(report(result), /session-start: Git hooks path set to \.githooks/);
  assert.match(report(result), /session-start: ready — `cargo xtask preflight` can run in full/);

  const resumed = runSessionStart(fixture, environment);
  expectStatus(resumed, 0, "resumed SessionStart");
  assert.equal(git(fixture.root, ["config", "--local", "--get", "core.hooksPath"], environment), ".githooks");
  assert.match(report(resumed), /session-start: Git hooks path already configured; leaving it unchanged/);

  mkdirSync(join(fixture.root, ".githooks"));
  copyFileSync(preCommit, join(fixture.root, ".githooks", "pre-commit"));
  chmodSync(join(fixture.root, ".githooks", "pre-commit"), 0o755);
  writeCodeChange(fixture);
  stage(fixture.root, ["src/lib.rs", "src/example.ts"], environment);
  const counters = countersFor(fixture.root);
  const commit = run("git", ["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "gate fixture"], {
    cwd: fixture.root,
    env: toolEnvironment(tools, counters, environment),
  });
  expectStatus(commit, 1, "commit through the installed repository gate");
  assert.match(report(commit), /PRE-COMMIT GATE FAILED/);
  expectCount(counters.cargo, 1, "installed pre-commit cargo");
});

test("SessionStart preserves configured Git hooks paths", (t) => {
  for (const hooksPath of [".githooks", ".hooks-disabled", "custom-hooks", ""]) {
    const fixture = setupFixture(t, { hooksPath });
    const tools = installFakeTools(t);
    const environment = sessionStartEnvironment(fixture, tools);
    const result = runSessionStart(fixture, environment);
    expectStatus(result, 0, `SessionStart with hooks path ${JSON.stringify(hooksPath)}`);
    const effective = run("git", ["config", "--get", "core.hooksPath"], {
      cwd: fixture.root,
      env: environment,
    });
    expectStatus(effective, 0, "effective configured Git hooks path");
    assert.equal(effective.stdout.trim(), hooksPath);
    assert.match(report(result), /session-start: Git hooks path already configured; leaving it unchanged/);
  }

  const fixture = setupFixture(t, { hooksPath: null });
  const tools = installFakeTools(t);
  const globalConfig = join(fixture.root, "global.gitconfig");
  git(fixture.root, ["config", "--file", globalConfig, "core.hooksPath", "custom-global-hooks"]);
  const environment = sessionStartEnvironment(fixture, tools);
  const result = runSessionStart(fixture, environment);
  expectStatus(result, 0, "SessionStart with a global Git hooks path");
  const local = run("git", ["config", "--local", "--get", "core.hooksPath"], {
    cwd: fixture.root,
    env: environment,
  });
  expectStatus(local, 1, "local Git hooks path without an override");
  assert.equal(git(fixture.root, ["config", "--get", "core.hooksPath"], environment), "custom-global-hooks");
  assert.match(report(result), /session-start: Git hooks path already configured; leaving it unchanged/);
});

test("SessionStart replaces a cargo-deny that is not the pinned version", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools);
  const pinned = runSessionStart(fixture, environment);
  expectStatus(pinned, 0, "SessionStart with the pinned cargo-deny");
  assert.match(report(pinned), new RegExp(`cargo-deny ${cargoDenyVersion} already present`));

  writeFileSync(join(tools, "cargo-deny"), '#!/bin/sh\necho "cargo-deny 0.1.0"\n', "utf8");
  const other = runSessionStart(fixture, environment);
  expectStatus(other, 0, "SessionStart with another cargo-deny");
  assert.match(report(other), new RegExp(`installing cargo-deny ${cargoDenyVersion}`));
  assert.equal(existsSync(join(fixture.root, "home", ".cargo", "bin", "cargo-deny")), false);
});

test("SessionStart refuses a cargo-deny download that fails its sha256 check", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const home = join(fixture.root, "home");
  const environment = sessionStartEnvironment(fixture, tools, { HOME: home });
  const release = `cargo-deny-${cargoDenyVersion}-x86_64-unknown-linux-musl`;
  mkdirSync(join(tools, release));
  writeFileSync(join(tools, release, "cargo-deny"), '#!/bin/sh\necho "cargo-deny tampered"\n', "utf8");
  writeFileSync(join(tools, "cargo-deny"), '#!/bin/sh\necho "cargo-deny 0.1.0"\n', "utf8");
  writeFileSync(
    join(tools, "curl"),
    `#!/bin/sh\nfor out; do :; done\ntar -czf "$out" -C "$(dirname "$0")" ${release}\n`,
    "utf8"
  );
  const result = runSessionStart(fixture, environment);
  expectStatus(result, 0, "SessionStart with a tampered cargo-deny download");
  assert.match(result.stderr, /session-start: cargo-deny download failed its sha256 check/);
  assert.match(report(result), /session-start: bootstrap incomplete/);
  assert.doesNotMatch(report(result), /can run in full/);
  assert.equal(existsSync(join(home, ".cargo", "bin", "cargo-deny")), false);
});

test("SessionStart probes the other-platform toolchain before installing it", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools);
  hideHostToolchain(fixture, environment);
  const present = runSessionStart(fixture, environment);
  expectStatus(present, 0, "SessionStart with the other-platform toolchain present");
  assert.match(report(present), /x86_64-pc-windows-gnu target already present/);
  assert.match(report(present), /mingw-w64 already present/);
  assert.match(report(present), /can run in full/);

  const log = join(fixture.root, "installs.txt");
  for (const [name, script] of [
    ["rustup", `if [ "$1 $2" = "target list" ]; then exit 0; fi\necho "rustup $*" >> "${log}"`],
    ["x86_64-w64-mingw32-gcc", "exit 127"],
    ["sudo", `shift\necho "apt $*" >> "${log}"`],
  ]) {
    writeFileSync(join(tools, name), `#!/bin/sh\n${script}\n`, "utf8");
    chmodSync(join(tools, name), 0o755);
  }
  rmSync(join(tools, "x86_64-w64-mingw32-gcc"));
  const installed = runSessionStart(fixture, environment);
  expectStatus(installed, 0, "SessionStart installing the other-platform toolchain");
  assert.match(report(installed), /x86_64-pc-windows-gnu target installed/);
  assert.match(report(installed), /mingw-w64 installed/);
  const commands = readFileSync(log, "utf8");
  assert.match(commands, /rustup target add x86_64-pc-windows-gnu/);
  assert.match(commands, /apt-get install -y -qq --no-install-recommends gcc-mingw-w64-x86-64/);
});

test("SessionStart warns instead of reporting ready when the other-platform install fails", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools);
  hideHostToolchain(fixture, environment);
  for (const [name, script] of [
    ["rustup", 'if [ "$1 $2" = "target list" ]; then exit 0; fi\nexit 1'],
    ["sudo", "exit 1"],
  ]) {
    writeFileSync(join(tools, name), `#!/bin/sh\n${script}\n`, "utf8");
    chmodSync(join(tools, name), 0o755);
  }
  rmSync(join(tools, "x86_64-w64-mingw32-gcc"));
  const result = runSessionStart(fixture, environment);
  expectStatus(result, 0, "SessionStart with a failing other-platform install");
  assert.match(result.stderr, /could not add the x86_64-pc-windows-gnu target/);
  assert.match(result.stderr, /could not install gcc-mingw-w64-x86-64/);
  assert.match(report(result), /session-start: bootstrap incomplete/);
  assert.doesNotMatch(report(result), /can run in full/);
});

function writeFetchStub(tools, log, { offline, online }) {
  writeFileSync(
    join(tools, "cargo"),
    [
      "#!/bin/sh",
      `echo "cargo $*" >> "${log}"`,
      `if [ "$*" = "fetch --locked --offline" ]; then exit ${offline}; fi`,
      `if [ "$*" = "fetch --locked" ]; then exit ${online}; fi`,
      "exit 23",
      "",
    ].join("\n"),
    "utf8"
  );
  chmodSync(join(tools, "cargo"), 0o755);
}

test("SessionStart fetches the locked crates only when the offline cache misses one", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools);
  const log = join(fixture.root, "cargo.txt");

  writeFetchStub(tools, log, { offline: 0, online: 1 });
  const cached = runSessionStart(fixture, environment);
  expectStatus(cached, 0, "SessionStart with a complete cargo cache");
  assert.match(report(cached), /locked crates already in the cargo cache/);
  assert.match(report(cached), /can run in full/);
  assert.equal(readFileSync(log, "utf8"), "cargo fetch --locked --offline\n");

  rmSync(log);
  writeFetchStub(tools, log, { offline: 101, online: 0 });
  const fetched = runSessionStart(fixture, environment);
  expectStatus(fetched, 0, "SessionStart with a cold cargo cache");
  assert.match(report(fetched), /locked crates fetched into the cargo cache/);
  assert.match(report(fetched), /can run in full/);
  assert.equal(readFileSync(log, "utf8"), "cargo fetch --locked --offline\ncargo fetch --locked\n");
});

function writeLoggingCargo(tools, log) {
  writeFileSync(join(tools, "cargo"), `#!/bin/sh\necho "cargo $*" >> "${log}"\n`, "utf8");
  chmodSync(join(tools, "cargo"), 0o755);
}

function waitFor(path) {
  const pause = new Int32Array(new SharedArrayBuffer(4));
  for (let tries = 0; tries < 200 && !existsSync(path); tries += 1) Atomics.wait(pause, 0, 0, 50);
  return existsSync(path);
}

test("SessionStart warms the cargo cache in the background once, in the preflight's build order", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools, { IQLEB_WARM_CACHE: "1" });
  const log = join(fixture.root, "cargo.txt");
  const tests = "test --workspace --locked --features iqleb/ts-export --no-run";
  writeLoggingCargo(tools, log);

  const started = runSessionStart(fixture, environment);
  expectStatus(started, 0, "SessionStart with the warm-up on");
  assert.match(report(started), /the cargo cache warm-up runs in the background/);
  assert.match(report(started), /can run in full/);
  assert.equal(waitFor(join(fixture.root, "target", ".iqleb-warm")), true);
  assert.deepEqual(readFileSync(log, "utf8").trim().split("\n"), [
    "cargo fetch --locked --offline",
    "cargo build -p xtask --locked",
    "cargo clippy --workspace --locked -- -D warnings",
    `cargo ${tests} --test integration`,
    `cargo ${tests} --test integration_documents --test integration_columnar`,
    `cargo ${tests}`,
  ]);

  rmSync(log);
  const resumed = runSessionStart(fixture, environment);
  assert.match(report(resumed), /cargo cache already warmed/);
  assert.equal(readFileSync(log, "utf8"), "cargo fetch --locked --offline\n");

  rmSync(log);
  rmSync(join(fixture.root, "target"), { recursive: true });
  const off = runSessionStart(fixture, { ...environment, IQLEB_WARM_CACHE: "0" });
  assert.match(report(off), /cargo cache warm-up is off/);
  assert.equal(existsSync(join(fixture.root, "target")), false);
  assert.equal(readFileSync(log, "utf8"), "cargo fetch --locked --offline\n");
});

test("SessionStart's warm-up stops its cargo stage for a waiting command and runs the stage again", { skip: process.platform !== "linux" && "the hook reads /proc/locks" }, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools, { IQLEB_WARM_CACHE: "1" });
  const log = join(fixture.root, "cargo.txt");
  const held = join(fixture.root, "held");
  writeFileSync(
    join(tools, "cargo"),
    `#!/bin/bash\necho "cargo $*" >> "${log}"\nif [ "$1" = clippy ] && [ ! -e "${held}" ]; then\n  flock --no-fork "${held}.lock" sh -c 'touch "${held}"; exec sleep 30'\n  exit 1\nfi\n`,
    "utf8"
  );
  chmodSync(join(tools, "cargo"), 0o755);

  expectStatus(runSessionStart(fixture, environment), 0, "SessionStart with the warm-up on");
  assert.equal(waitFor(held), true);
  const command = run("flock", ["--timeout", "20", `${held}.lock`, "true"], { cwd: fixture.root, env: environment });
  expectStatus(command, 0, "a command waiting for the lock of a warm-up stage");
  assert.equal(waitFor(join(fixture.root, "target", ".iqleb-warm")), true);
  const stages = readFileSync(log, "utf8").split("\n");
  assert.equal(stages.filter((line) => line.startsWith("cargo clippy")).length, 2);
  assert.match(readFileSync(join(fixture.root, "target", ".iqleb-warm.log"), "utf8"), /stopped `cargo clippy` for a waiting command/);
});

test("SessionStart updates Rust when it is not the API surface list's version and warns naming both when it still differs", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools);
  const calls = join(fixture.root, "rustup.txt");
  const list = join(fixture.root, "docs", "architecture");
  mkdirSync(list, { recursive: true });
  writeFileSync(join(tools, "rustc"), '#!/bin/sh\necho "rustc $(cat "$RUSTC_VERSION_FILE") (abc 2026-01-01)"\n', "utf8");
  chmodSync(join(tools, "rustc"), 0o755);
  const version = join(fixture.root, "rustc-version");
  writeFileSync(version, "1.0.0");
  writeFileSync(
    join(tools, "rustup"),
    `#!/bin/sh\nif [ "$1 $2" = "target list" ]; then echo x86_64-pc-windows-gnu; exit 0; fi\necho "rustup $*" >> "${calls}"\nif [ -n "$RUSTUP_INSTALLS" ]; then printf '%s' "$RUSTUP_INSTALLS" > "${version}"; fi\n`,
    "utf8"
  );
  const env = { ...environment, RUSTC_VERSION_FILE: version };

  const unread = runSessionStart(fixture, env);
  assert.match(report(unread), /could not read the Rust version .* the active Rust 1\.0\.0 was not checked/);
  assert.match(report(unread), /can run in full/);
  assert.equal(existsSync(calls), false);

  writeFileSync(join(list, "library-api-surface.tsv"), "# rustdoc JSON format_version 61, rustc 2.0.0 (abc 2026-01-01)\n");
  const stale = runSessionStart(fixture, env);
  assert.match(report(stale), /Rust 1\.0\.0 is not the 2\.0\.0 the API surface list was made with/);
  assert.match(report(stale), /bootstrap incomplete/);
  assert.equal(readFileSync(calls, "utf8"), "rustup update --no-self-update\n");

  const updated = runSessionStart(fixture, { ...env, RUSTUP_INSTALLS: "2.0.0" });
  assert.match(report(updated), /Rust updated to 2\.0\.0/);
  assert.match(report(updated), /can run in full/);

  const current = runSessionStart(fixture, env);
  assert.match(report(current), /Rust 2\.0\.0 matches the API surface list/);
});

test("SessionStart warns with the fetch command instead of reporting ready when the fetch fails", POSIX_STUBS, (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const environment = sessionStartEnvironment(fixture, tools);
  writeFetchStub(tools, join(fixture.root, "cargo.txt"), { offline: 101, online: 101 });
  const result = runSessionStart(fixture, environment);
  expectStatus(result, 0, "SessionStart with a failing cargo fetch");
  assert.match(result.stderr, /session-start: cargo fetch --locked failed — run it before `cargo xtask preflight`/);
  assert.match(report(result), /session-start: bootstrap incomplete/);
  assert.doesNotMatch(report(result), /can run in full/);
});

test("pre-commit skips tools for staged full-line comments", (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const counters = countersFor(fixture.root);
  writeCommentChange(fixture);
  stage(fixture.root, ["src/lib.rs"]);
  const result = runPreCommit(fixture, toolEnvironment(tools, counters));
  expectStatus(result, 0, "pre-commit comment diff");
  expectCount(counters.cargo, 0, "pre-commit cargo");
});

test("pre-commit classifies the supplied index without unstaged code", (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const counters = countersFor(fixture.root);
  const index = join(fixture.root, "selected.index");
  const indexEnvironment = cleanEnvironment({ GIT_INDEX_FILE: index });
  git(fixture.root, ["read-tree", "HEAD"], indexEnvironment);
  writeCommentChange(fixture);
  stage(fixture.root, ["src/lib.rs"], indexEnvironment);
  writeFileSync(fixture.rust, "// Fixture value.\npub fn value() -> u8 {\n    2\n}\n", "utf8");
  const result = runPreCommit(
    fixture,
    toolEnvironment(tools, counters, { GIT_INDEX_FILE: index })
  );
  expectStatus(result, 0, "pre-commit selected-index comment diff");
  expectCount(counters.cargo, 0, "pre-commit selected-index cargo");
});

test("pre-commit sends executable staged edits to the normal gate", (t) => {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const counters = countersFor(fixture.root);
  writeCodeChange(fixture);
  stage(fixture.root, ["src/lib.rs", "src/example.ts"]);
  const result = runPreCommit(fixture, toolEnvironment(tools, counters));
  expectStatus(result, 1, "pre-commit code diff");
  expectCount(counters.cargo, 1, "pre-commit cargo");
});

const INDEX_PROBE = [
  'const { execFileSync } = require("node:child_process");',
  "const index = process.env.IQLEB_STAGED_INDEX;",
  'const listed = execFileSync("git", ["diff", "--cached", "--name-only"], { env: { ...process.env, GIT_INDEX_FILE: index }, encoding: "utf8" });',
  'require("node:fs").writeFileSync(process.env.PROBE_CAPTURE, `${index}\\n${listed}`);',
  "",
].join("\n");
const SLOT_PROBE = 'require("node:fs").copyFileSync(require("node:path").join(process.env.IQLEB_HEAVY_LOCK, "owner.txt"), process.env.PROBE_CAPTURE);\n';

function installProbe(t, fixture, source) {
  const directory = mkdtempSync(join(tmpdir(), "iqleb-index-probe-"));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const capture = join(directory, "capture.txt");
  writeFileSync(join(directory, "probe.cjs"), source, "utf8");
  writeFileSync(join(directory, "cargo"), '#!/bin/sh\nexec node "$(dirname "$0")/probe.cjs"\n', "utf8");
  chmodSync(join(directory, "cargo"), 0o755);
  writeFileSync(join(directory, "cargo.cmd"), '@node "%~dp0probe.cjs"\r\n', "utf8");
  mkdirSync(join(fixture.root, ".githooks"));
  copyFileSync(preCommit, join(fixture.root, ".githooks", "pre-commit"));
  chmodSync(join(fixture.root, ".githooks", "pre-commit"), 0o755);
  git(fixture.root, ["config", "core.hooksPath", ".githooks"]);
  return {
    capture,
    environment: cleanEnvironment({ PATH: `${directory}${delimiter}${process.env.PATH || ""}`, PROBE_CAPTURE: capture }),
  };
}

for (const [label, commitArguments, unstageCode] of [
  ["git commit <path>", ["commit", "-m", "probe", "src/lib.rs"], false],
  ["git commit -a", ["commit", "-a", "-m", "probe"], true],
]) {
  test(`pre-commit hands preflight the index being committed for ${label}`, (t) => {
    const fixture = setupFixture(t);
    writeFileSync(join(fixture.root, "NOTE.md"), "Docs.\n", "utf8");
    git(fixture.root, ["add", "NOTE.md"]);
    git(fixture.root, ["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "docs"]);
    const probe = installProbe(t, fixture, INDEX_PROBE);
    writeFileSync(join(fixture.root, "NOTE.md"), "Docs, edited.\n", "utf8");
    git(fixture.root, ["add", "NOTE.md"]);
    writeCodeChange(fixture);
    if (unstageCode) git(fixture.root, ["reset", "--quiet", "--", "src/lib.rs"]);
    git(fixture.root, ["-c", "commit.gpgsign=false", ...commitArguments], probe.environment);
    const [index, ...listed] = readFileSync(probe.capture, "utf8").split(/\r?\n/);
    assert.ok(isAbsolute(index), `index passed to preflight is not absolute: ${index}`);
    assert.ok(listed.includes("src/lib.rs"), `index passed to preflight lists ${listed.join(", ")}`);
    assert.notEqual(resolve(index), gitPath(fixture.root, "index"));
  });
}

test("pre-commit runs cargo inside the heavy slot and frees it afterwards", (t) => {
  const fixture = setupFixture(t);
  const probe = installProbe(t, fixture, SLOT_PROBE);
  writeCodeChange(fixture);
  git(fixture.root, ["add", "src/lib.rs"]);
  git(fixture.root, ["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "probe"], probe.environment);
  const owner = JSON.parse(readFileSync(probe.capture, "utf8"));
  assert.equal(owner.name, "pre-commit");
  assert.equal(owner.command, "cargo xtask preflight --profile fast");
  assert.equal(existsSync(heavyLock), false);
});

for (const [name, script, payload] of [
  [
    "Codex",
    join(codexHooks, "fmt-rust.mjs"),
    (fixture) => ({
      cwd: fixture.root,
      tool_input: { command: "*** Begin Patch\n*** Update File: src/lib.rs\n*** End Patch" },
    }),
  ],
  [
    "Claude",
    join(claudeHooks, "fmt-rust.mjs"),
    (fixture) => ({
      cwd: fixture.root,
      tool_name: "Edit",
      tool_input: { file_path: fixture.rust },
    }),
  ],
]) {
  test(`${name} formatter skips comment-only Rust diffs`, (t) => {
    const fixture = setupFixture(t);
    const tools = installFakeTools(t);
    const counters = countersFor(fixture.root);
    writeCommentChange(fixture);
    const result = runHook(script, fixture, payload(fixture), toolEnvironment(tools, counters));
    expectStatus(result, 0, `${name} formatter comment diff`);
    expectCount(counters.cargo, 0, `${name} formatter cargo`);
    expectCount(counters.rustfmt, 0, `${name} formatter rustfmt`);
  });

  test(`${name} formatter still runs for executable Rust diffs`, (t) => {
    const fixture = setupFixture(t);
    const tools = installFakeTools(t);
    const counters = countersFor(fixture.root);
    writeCodeChange(fixture);
    const result = runHook(script, fixture, payload(fixture), toolEnvironment(tools, counters));
    expectStatus(result, 1, `${name} formatter code diff`);
    if (name === "Codex") {
      expectTool(result, counters.rustfmt, "rustfmt", "Codex formatter rustfmt");
    } else {
      expectTool(result, counters.cargo, "cargo", "Claude formatter cargo");
    }
  });
}

test("Claude formatter formats the edited file's package and no other", (t) => {
  const fixture = setupFixture(t);
  const unformatted = "pub fn value( )->u8{ 1 }\n";
  const source = (name) => join(fixture.root, name, "src", "lib.rs");
  writeFileSync(
    join(fixture.root, "Cargo.toml"),
    '[workspace]\nresolver = "2"\nmembers = ["edited", "other"]\n',
    "utf8"
  );
  for (const name of ["edited", "other"]) {
    mkdirSync(join(fixture.root, name, "src"), { recursive: true });
    writeFileSync(
      join(fixture.root, name, "Cargo.toml"),
      `[package]\nname = "${name}"\nversion = "0.0.0"\nedition = "2021"\n`,
      "utf8"
    );
    writeFileSync(source(name), unformatted, "utf8");
  }
  const result = runHook(
    join(claudeHooks, "fmt-rust.mjs"),
    fixture,
    { cwd: fixture.root, tool_name: "Edit", tool_input: { file_path: source("edited") } },
    cleanEnvironment()
  );
  expectStatus(result, 0, "Claude formatter in a workspace");
  assert.equal(readFileSync(source("edited"), "utf8"), "pub fn value() -> u8 {\n    1\n}\n");
  assert.equal(readFileSync(source("other"), "utf8"), unformatted);
});

function runStopGate(t, script, prefix, label, change) {
  const fixture = setupFixture(t);
  const tools = installFakeTools(t);
  const counters = countersFor(fixture.root);
  const session = `${prefix}-${label}-${process.pid}`;
  setSessionBase(fixture, prefix, session);
  change(fixture);
  const payload = { cwd: fixture.root, session_id: session, stop_hook_active: false };
  return { counters, result: runHook(script, fixture, payload, toolEnvironment(tools, counters)) };
}

for (const [name, script, prefix] of [
  ["Codex", join(codexHooks, "gate-changed.mjs"), "codex"],
  ["Claude", join(claudeHooks, "gate-changed.mjs"), "claude"],
]) {
  test(`${name} stop gate skips tools for comment-only Rust diffs`, (t) => {
    const { counters, result } = runStopGate(t, script, prefix, "comment", writeCommentChange);
    expectStatus(result, 0, `${name} stop gate comment diff`);
    expectCount(counters.cargo, 0, `${name} stop gate cargo`);
    expectCount(counters.pnpm, 0, `${name} stop gate pnpm`);
  });

  test(`${name} stop gate runs normal tools for executable diffs`, (t) => {
    const { counters, result } = runStopGate(t, script, prefix, "code", writeCodeChange);
    expectStatus(result, 2, `${name} stop gate code diff`);
    expectTool(result, counters.cargo, "cargo", `${name} stop gate cargo`);
    expectTool(result, counters.pnpm, "pnpm", `${name} stop gate pnpm`);
  });

  for (const [label, relative] of [
    ["accented", "src/é.rs"],
    ["emoji", "src/😀.rs"],
    ["spaced", "src/a b.rs"],
    ["quoted", 'src/a"b.rs'],
    ["backslashed", "src/a\\b.rs"],
    ["tabbed", "src/a\tb.rs"],
  ].filter(([, relative]) => process.platform !== "win32" || !/["\\\t]/.test(relative))) {
    for (const [mode, prepare] of [
      ["untracked", () => {}],
      ["committed", (fixture) => {
        git(fixture.root, ["add", "--", relative]);
        git(fixture.root, ["-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "named file"]);
      }],
    ]) {
      test(`${name} stop gate runs cargo for ${mode} ${label} Rust file names`, (t) => {
        const { counters, result } = runStopGate(t, script, prefix, `${label}-${mode}`, (fixture) => {
          writeFileSync(join(fixture.root, relative), "pub fn value() -> u8 {\n    3\n}\n", "utf8");
          prepare(fixture);
        });
        expectStatus(result, 2, `${name} stop gate ${label} file name`);
        expectTool(result, counters.cargo, "cargo", `${name} stop gate cargo`);
      });
    }
  }
}
