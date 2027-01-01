import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  linkSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join, sep } from "node:path";
import { git, gitPath, repoRoot } from "./lib.mjs";

export function assert(condition, message) {
  if (!condition) throw new Error(message);
}

export function createSmokeHarness({ hookDir, prefix }) {
  const root = repoRoot(process.cwd());
  const head = git(root, ["rev-parse", "HEAD"]).trim();
  const temporary = mkdtempSync(join(tmpdir(), `iqleb-${prefix}-hooks-`));
  const repoTemporary = mkdtempSync(join(root, "core", `.${prefix}-hook-smoke-`));
  const stateFiles = new Set();
  let cargoNodeOptions;

  function run(program, args, options = {}) {
    const result = spawnSync(program, args, {
      cwd: options.cwd || root,
      encoding: "utf8",
      input: options.input,
      env: options.env || process.env,
    });
    if (options.expectStatus === undefined && result.status !== 0) {
      throw new Error(
        `${program} ${args.join(" ")} failed (${result.status}):\n` +
          `${result.stdout || ""}\n${result.stderr || result.error?.message || ""}`
      );
    }
    if (options.expectStatus !== undefined) {
      assert(
        result.status === options.expectStatus,
        `${program} returned ${result.status}; expected ${options.expectStatus}: ${result.stderr}`
      );
    }
    return result;
  }

  function hook(script, payload, options = {}) {
    return run(process.execPath, [join(hookDir, script)], {
      cwd: root,
      input: JSON.stringify(payload),
      env: options.env,
      expectStatus: options.expectStatus,
    });
  }

  function trackState(name) {
    const path = gitPath(root, name);
    stateFiles.add(path);
    return path;
  }

  function trackGateCache(session) {
    return trackState(`${prefix}-stop-gate-${session}.sha256`);
  }

  function baselineFor(session) {
    const path = trackState(`${prefix}-session-base-${session}`);
    writeFileSync(path, `${head}\n`, "utf8");
    trackGateCache(session);
    return path;
  }

  function writeFake(name, windowsBody, posixBody) {
    const path = join(temporary, process.platform === "win32" ? `${name}.cmd` : name);
    writeFileSync(path, process.platform === "win32" ? windowsBody : posixBody, "utf8");
    if (process.platform !== "win32") chmodSync(path, 0o755);
  }

  function counterBody(counterVar, failVar) {
    return {
      windows:
        `@echo off\r\nset count=0\r\nif exist "%${counterVar}%" set /p count=<"%${counterVar}%"\r\n` +
        `set /a count+=1\r\n> "%${counterVar}%" echo %count%\r\n` +
        `if "%${failVar}%"=="1" exit /b 1\r\nexit /b 0\r\n`,
      posix:
        `#!/bin/sh\ncount=0\n[ -f "$${counterVar}" ] && count=$(cat "$${counterVar}")\n` +
        `[ -n "$SMOKE_CARGO_CWD" ] && pwd -P >> "$SMOKE_CARGO_CWD"\n` +
        `count=$((count + 1))\nprintf '%s\\n' "$count" > "$${counterVar}"\n` +
        `[ "\${${failVar}:-0}" = 1 ] && exit 1\nexit 0\n`,
    };
  }

  function installFakeCargo(counterVar, failVar) {
    if (process.platform === "win32") {
      const executable = join(temporary, "cargo.exe");
      try {
        linkSync(process.execPath, executable);
      } catch {
        copyFileSync(process.execPath, executable);
      }
      const counter = join(temporary, "counter.cjs");
      writeFileSync(
        counter,
        [
          'const { basename } = require("node:path");',
          "if (/^cargo(\\.exe)?$/i.test(basename(process.execPath))) {",
          '  const fs = require("node:fs");',
          `  const file = process.env.${counterVar};`,
          "  if (file) {",
          '    const count = fs.existsSync(file) ? Number(fs.readFileSync(file, "utf8")) : 0;',
          '    fs.writeFileSync(file, `${count + 1}\\n`);',
          "  }",
          "  if (process.env.SMOKE_CARGO_CWD) fs.appendFileSync(process.env.SMOKE_CARGO_CWD, process.cwd() + String.fromCharCode(10));",
          `  process.exit(process.env.${failVar} === "1" ? 1 : 0);`,
          "}",
        ].join("\n"),
        "utf8"
      );
      cargoNodeOptions = [process.env.NODE_OPTIONS, `--require=${counter}`]
        .filter(Boolean)
        .join(" ");
      return;
    }
    const body = counterBody(counterVar, failVar);
    writeFake("cargo", body.windows, body.posix);
  }

  function installFakePnpm(counterVar, failVar) {
    const body = counterBody(counterVar, failVar);
    writeFake("pnpm", body.windows, body.posix);
  }

  function fakePathEnv(extra = {}) {
    return {
      ...process.env,
      PATH: `${temporary}${delimiter}${process.env.PATH || ""}`,
      ...(cargoNodeOptions && { NODE_OPTIONS: cargoNodeOptions }),
      ...extra,
    };
  }

  function cleanup() {
    rmSync(repoTemporary, { recursive: true, force: true });
    for (const path of stateFiles) rmSync(path, { force: true });
    rmSync(temporary, { recursive: true, force: true });
  }

  return {
    repoRoot: root,
    temporary,
    repoTemporary,
    run,
    hook,
    trackGateCache,
    baselineFor,
    installFakeCargo,
    installFakePnpm,
    fakePathEnv,
    cleanup,
  };
}

export function runStandardGuardCases(expectGuard, formatPath) {
  expectGuard(formatPath("CHANGELOG.md"), true);
  expectGuard(formatPath("Cargo.lock"), true);
  expectGuard(formatPath("src/formats.generated.ts"), true);
  expectGuard(formatPath("dev-cert/key.pem"), true);
  expectGuard(formatPath("README.md"), false);
  expectGuard(formatPath("core/src/lib.rs"), false);
  expectGuard(formatPath("src/formats.generated.ts.bak"), false);
  expectGuard(formatPath("changelog.md"), true);
  expectGuard(formatPath("CARGO.LOCK"), true);
  expectGuard(formatPath("SRC/formats.generated.ts"), true);
  expectGuard(formatPath("DEV-CERT/key.pem"), true);
}

export function createSymlinkGuardFixture(harness, expectGuard, {
  absolutePaths = false,
  checkDevCertSymlink = false,
  checkAgentsSkill = false,
} = {}) {
  const checkout = join(harness.temporary, "checkout");
  const link = join(harness.temporary, "link");
  harness.run("git", ["init", "--quiet", checkout]);
  symlinkSync(checkout, link, "junction");
  if (checkDevCertSymlink) {
    const certificates = join(harness.temporary, "certificates");
    mkdirSync(certificates);
    symlinkSync(certificates, join(checkout, "dev-cert"), "junction");
  }
  const pathInLink = (parts) => (absolutePaths ? join(link, ...parts) : parts.join("/"));
  expectGuard(pathInLink(["src", "formats.generated.ts"]), true, link);
  if (checkDevCertSymlink) {
    expectGuard(pathInLink(["dev-cert", "key.pem"]), true, link);
  }
  if (checkAgentsSkill) {
    expectGuard(join(link, ".agents", "skills", "new-skill", "SKILL.md"), true, link);
  }
  expectGuard(pathInLink(["README.md"]), false, link);

  const throughLink = `${link}${sep}..${sep}checkout${sep}`;
  expectGuard(`${throughLink}src${sep}formats.generated.ts`, true, link);
  if (checkDevCertSymlink) {
    expectGuard(`${throughLink}src${sep}formats.generated.ts`, true, checkout);
    expectGuard(`${throughLink}dev-cert${sep}key.pem`, true, link);
  }
  if (checkAgentsSkill) {
    expectGuard(`${throughLink}.agents${sep}skills${sep}new-skill${sep}SKILL.md`, true, checkout);
  }
  expectGuard(`${checkout}${sep}..${sep}link${sep}src${sep}formats.generated.ts`, true, link);
  expectGuard(`${throughLink}README.md`, false, link);

  const linkIntoSource = join(harness.temporary, "linkintosrc");
  mkdirSync(join(checkout, "src"), { recursive: true });
  symlinkSync(join(checkout, "src"), linkIntoSource, "junction");
  expectGuard(join(linkIntoSource, "formats.generated.ts"), true, linkIntoSource);
  expectGuard(join(linkIntoSource, "scratch.ts"), false, linkIntoSource);

  return { checkout, link };
}

export function expectCargoLockRunsRustGate(harness, {
  session,
  counterVar,
  counterPath,
  pinBaseline = false,
}) {
  if (pinBaseline) harness.baselineFor(session);
  else harness.trackGateCache(session);
  writeFileSync(join(harness.repoTemporary, "Cargo.lock"), "# smoke fixture\n", "utf8");
  harness.hook(
    "gate-changed.mjs",
    { cwd: harness.repoRoot, session_id: session, stop_hook_active: false },
    { env: harness.fakePathEnv({ [counterVar]: counterPath }) }
  );
  assert(
    existsSync(counterPath) && readFileSync(counterPath, "utf8").trim() === "1",
    "a Cargo.lock-only change did not run the Rust fast check"
  );
}
