import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), "diff-fixtures.mjs");
const root = fs.mkdtempSync(path.join(os.tmpdir(), "diff-fixtures-test-"));
let counter = 0;
const shellBins = { skip: process.platform === "win32" && "fake binaries are /bin/sh scripts, which Windows cannot spawn" };

after(() => fs.rmSync(root, { recursive: true, force: true }));

const FORMATS = {
  formats: [
    { canonicalFormat: "csv", acceptedExtensions: ["csv"], allowedOutputs: ["json", "parquet"] },
    { canonicalFormat: "markdown", acceptedExtensions: ["md", "markdown"], allowedOutputs: ["docx"] },
    { canonicalFormat: "xls", acceptedExtensions: ["xls"], allowedOutputs: [] },
  ],
};

function stubCli(body = `echo "converted $2"`) {
  const file = path.join(root, `cli${counter++}.sh`);
  const script = `#!/bin/sh
case "$1" in
  formats) cat <<'EOF'
${JSON.stringify(FORMATS)}
EOF
  ;;
  *) ${body} ;;
esac
`;
  fs.writeFileSync(file, script, { mode: 0o755 });
  return file;
}

function repoWith(files) {
  const dir = fs.mkdtempSync(path.join(root, "repo-"));
  for (const [name, content] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
    fs.writeFileSync(path.join(dir, name), content);
  }
  return dir;
}

function fixtureRepo() {
  return repoWith({
    "core/tests/fixtures/a.csv": "x\n1\n",
    "core/tests/fixtures/sub/b.MD": "# t\n",
    "core/tests/fixtures/old.xls": "binary",
    "core/tests/fixtures/readme.unknown": "?",
    "core/fuzz/corpus/c.csv": "y\n2\n",
  });
}

function harness(args, env = {}) {
  const result = spawnSync(process.execPath, [SCRIPT, ...args], {
    encoding: "utf8",
    input: "",
    timeout: 120000,
    env: { ...process.env, ...env },
  });
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

function readCases(result) {
  const file = /case file: (\S+)/.exec(result.stderr)[1];
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

test("cases come from the supported-conversion table, one per allowed target plus inspect", shellBins, () => {
  const repo = fixtureRepo();
  const cli = stubCli();
  const result = harness(["--base-bin", cli, "--head-bin", cli, "--repo-root", repo, "--out", path.join(root, "r1.md")]);
  assert.equal(result.status, 0, result.stderr);
  const cases = readCases(result);
  const targets = (name) =>
    cases.filter((c) => c.args[0] === "convert" && c.args[1].endsWith(`/${name}`)).map((c) => c.args[3]).sort();
  assert.deepEqual(targets("a.csv"), ["json", "parquet"]);
  assert.deepEqual(targets("b.MD"), ["docx"]);
  assert.deepEqual(targets("old.xls"), []);
  assert.deepEqual(targets("readme.unknown"), []);
  assert.ok(cases.some((c) => c.args[0] === "inspect" && c.args.includes("--json") && c.args[1].endsWith("/old.xls")));
  assert.ok(!cases.some((c) => c.args[1].endsWith("/readme.unknown")));
  assert.ok(cases.some((c) => c.id.includes("core/fuzz/corpus/c.csv")));
  assert.equal(new Set(cases.map((c) => c.id)).size, cases.length);
  assert.match(result.stderr, /same: 9 different: 0 timeout: 0/);
});

test("a --corpus directory adds its files to the generated cases", shellBins, () => {
  const repo = fixtureRepo();
  const extra = repoWith({ "z.csv": "q\n" });
  const cli = stubCli();
  const result = harness(["--base-bin", cli, "--head-bin", cli, "--repo-root", repo, "--corpus", extra, "--out", path.join(root, "r2.md")]);
  assert.equal(result.status, 0, result.stderr);
  assert.ok(readCases(result).some((c) => c.inputs["z.csv"] === path.join(extra, "z.csv")));
});

test("--self-check fails when the same binary differs between two runs", shellBins, () => {
  const repo = fixtureRepo();
  const cli = stubCli(`echo "tick $(date +%s%N)"`);
  const result = harness(["--self-check", "--base-bin", cli, "--repo-root", repo, "--out", path.join(root, "r6.md")]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /self-check failed/);
});

test("usage errors exit 2", () => {
  assert.equal(harness([]).status, 2);
  assert.equal(harness(["--base-bin", "a"]).status, 2);
  assert.equal(harness(["--base-ref", "a", "--head-ref", "b"]).status, 2);
  assert.equal(harness(["--base-bin", "a", "--head-bin", "b", "--jobs", "0"]).status, 2);
  assert.equal(harness(["--base-bin", "a", "--head-bin", "b", "--base-ref", "a", "--head-ref", "b"]).status, 2);
});

function git(dir, ...args) {
  const result = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: dir, encoding: "utf8", input: "" });
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trim();
}

function buildRepo(headFiles) {
  const dir = repoWith({
    "cli.sh": `#!/bin/sh\ncase "$1" in formats) echo '${JSON.stringify(FORMATS)}';; *) echo base;; esac\n`,
    "src/lib.rs": "base\n",
    "core/tests/fixtures/a.csv": "x\n",
  });
  git(dir, "init", "-q", "-b", "main");
  git(dir, "config", "core.autocrlf", "false");
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "base");
  const baseRef = git(dir, "rev-parse", "HEAD");
  for (const [name, content] of Object.entries(headFiles)) fs.writeFileSync(path.join(dir, name), content);
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "head");
  return { dir, baseRef, headRef: git(dir, "rev-parse", "HEAD") };
}

function stubCargo() {
  const bin = fs.mkdtempSync(path.join(root, "path-"));
  const log = path.join(bin, "cargo.log");
  fs.writeFileSync(
    path.join(bin, "cargo.cmd"),
    `@mkdir "%CARGO_TARGET_DIR%\\debug"\r\n@copy cli.sh "%CARGO_TARGET_DIR%\\debug\\iqleb.exe" >nul\r\n`,
  );
  fs.writeFileSync(
    path.join(bin, "cargo"),
    `#!/bin/sh
echo "$CARGO_TARGET_DIR|$CARGO_PROFILE_RELEASE_LTO|$CARGO_PROFILE_RELEASE_CODEGEN_UNITS|$PWD|$*|$RUSTC_WORKSPACE_WRAPPER" >> "${log}"
case "$*" in *--release*) profile=release;; *) profile=debug;; esac
mkdir -p "$CARGO_TARGET_DIR/$profile"
cp "$PWD/cli.sh" "$CARGO_TARGET_DIR/$profile/iqleb"
`,
    { mode: 0o755 },
  );
  return { PATH: `${bin}${path.delimiter}${process.env.PATH}`, log };
}

function cargoLines(cargo) {
  return fs.readFileSync(cargo.log, "utf8").trim().split("\n").map((line) => line.split("|"));
}

function buildRun(repo, extra, cargo, env = {}) {
  const target = fs.mkdtempSync(path.join(root, "target-"));
  fs.writeFileSync(path.join(target, "keep"), "warm");
  const out = path.join(root, `b${counter++}.md`);
  const result = harness(["--repo-root", repo.dir, "--target-dir", target, "--out", out, ...extra], { PATH: cargo.PATH, ...env });
  return { ...result, target, out };
}

const HEAD_CLI = `#!/bin/sh\ncase "$1" in formats) echo '${JSON.stringify(FORMATS)}';; *) echo head;; esac\n`;

test("both refs build into the one target directory, head first, and each binary is the copy taken after its own build", shellBins, () => {
  const repo = buildRepo({ "cli.sh": HEAD_CLI, "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  const result = buildRun(repo, ["--base-ref", repo.baseRef, "--head-ref", repo.headRef], cargo);
  assert.equal(result.status, 1, result.stderr);
  const lines = cargoLines(cargo);
  assert.equal(lines.length, 2);
  assert.equal(lines[0][0], result.target);
  assert.equal(lines[1][0], result.target);
  assert.notEqual(lines[0][3], lines[1][3]);
  assert.ok(fs.existsSync(path.join(result.target, "keep")));
  assert.ok(fs.existsSync(path.join(result.target, "debug", "iqleb")));
  assert.match(result.stderr, /same: 0 different: 3 timeout: 0/);
  assert.equal(git(repo.dir, "worktree", "list").split("\n").length, 1);
  for (const line of lines) assert.ok(line[3] === repo.dir || !fs.existsSync(line[3]));
});

test("a ref built in a worktree gets a workspace wrapper and the checkout's own build gets none", shellBins, () => {
  const repo = buildRepo({ "cli.sh": HEAD_CLI, "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  buildRun(repo, ["--base-ref", repo.baseRef], cargo, { RUSTC_WORKSPACE_WRAPPER: "" });
  const [head, base] = cargoLines(cargo);
  assert.equal(head[3], repo.dir);
  assert.equal(head[5], "");
  assert.notEqual(base[3], repo.dir);
  assert.ok(fs.statSync(base[5]).isFile());
});

function cargoWorkspace() {
  const formats = JSON.stringify({ formats: [{ canonicalFormat: "csv", acceptedExtensions: ["csv"], allowedOutputs: ["json"] }] });
  const manifest = (name, extra) => `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2021"\n${extra}`;
  const dir = repoWith({
    ".gitignore": "target\n",
    "Cargo.toml": `[workspace]\nresolver = "2"\nmembers = ["core", "app"]\n`,
    "core/Cargo.toml": manifest("toy-core", ""),
    "core/src/lib.rs": "pub fn answer() -> u32 {\n    1\n}\n",
    "core/tests/answer.rs": "#[test]\nfn head_answer() {\n    assert_eq!(toy_core::answer(), 2);\n}\n",
    "core/tests/fixtures/a.csv": "x\n",
    "app/Cargo.toml": manifest("iqleb", `[features]\nts-export = []\n[dependencies]\ntoy-core = { path = "../core" }\n`),
    "app/src/main.rs": `fn main() {\n    match std::env::args().nth(1).as_deref() {\n        Some("formats") => println!("{}", r#"${formats}"#),\n        _ => println!("{}", toy_core::answer()),\n    }\n}\n`,
  });
  const cargo = (...args) => spawnSync("cargo", args, { cwd: dir, encoding: "utf8", input: "", env: { ...process.env, CARGO_TARGET_DIR: path.join(dir, "target"), CARGO_INCREMENTAL: "0" } });
  assert.equal(cargo("generate-lockfile", "--offline").status, 0);
  git(dir, "init", "-q", "-b", "main");
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "base");
  const baseRef = git(dir, "rev-parse", "HEAD");
  fs.writeFileSync(path.join(dir, "core/src/lib.rs"), "pub fn answer() -> u32 {\n    2\n}\n");
  git(dir, "commit", "-q", "-a", "-m", "head");
  return { dir, baseRef, cargo };
}

const realCargo = { skip: (process.platform === "win32" && "the wrapper is /usr/bin/env") || (spawnSync("cargo", ["--version"], { input: "" }).status !== 0 && "cargo is not installed") };

test("a test of the checkout after a --base-ref build links the checkout's library, not the base's", realCargo, () => {
  const repo = cargoWorkspace();
  const out = path.join(root, `b${counter++}.md`);
  const result = harness(["--repo-root", repo.dir, "--base-ref", repo.baseRef, "--out", out], { CARGO_TARGET_DIR: path.join(repo.dir, "target"), CARGO_INCREMENTAL: "0", CARGO_NET_OFFLINE: "true" });
  assert.equal(result.status, 1, result.stderr);
  assert.match(result.stderr, /same: 0 different: 2 timeout: 0/);
  const after = repo.cargo("test", "--locked", "--offline", "--workspace");
  assert.equal(after.status, 0, after.stdout + after.stderr);
});

test("--target-dir defaults to CARGO_TARGET_DIR, then to the repository's target directory", shellBins, () => {
  const repo = buildRepo({ "cli.sh": HEAD_CLI, "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  const fromEnv = path.join(root, "env-target");
  harness(["--repo-root", repo.dir, "--base-ref", repo.baseRef, "--out", path.join(root, `b${counter++}.md`)], { PATH: cargo.PATH, CARGO_TARGET_DIR: fromEnv });
  harness(["--repo-root", repo.dir, "--base-ref", repo.baseRef, "--out", path.join(root, `b${counter++}.md`)], { PATH: cargo.PATH, CARGO_TARGET_DIR: "" });
  const targets = cargoLines(cargo).map((line) => line[0]);
  assert.deepEqual(targets, [fromEnv, fromEnv, path.join(repo.dir, "target"), path.join(repo.dir, "target")]);
  assert.ok(fs.existsSync(fromEnv));
});

test("--base-ref with --head-bin builds only the base and leaves the given head binary alone", shellBins, () => {
  const repo = buildRepo({ "cli.sh": HEAD_CLI, "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  const head = stubCli(`echo head`);
  const before = fs.readFileSync(head);
  const result = buildRun(repo, ["--base-ref", repo.baseRef, "--head-bin", head], cargo);
  assert.equal(result.status, 1, result.stderr);
  assert.equal(cargoLines(cargo).length, 1);
  assert.deepEqual(fs.readFileSync(head), before);
  assert.ok(fs.existsSync(path.join(result.target, "keep")));
  assert.equal(git(repo.dir, "worktree", "list").split("\n").length, 1);
});

test("the report header names the profile and both shas, and the digest repeats across runs", shellBins, () => {
  const repo = buildRepo({ "cli.sh": HEAD_CLI, "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  const first = buildRun(repo, ["--base-ref", repo.baseRef, "--head-ref", repo.headRef], cargo);
  const second = buildRun(repo, ["--base-ref", repo.baseRef, "--head-ref", repo.headRef], cargo);
  const report = fs.readFileSync(first.out, "utf8");
  assert.match(report, new RegExp(`^# Differential report\\n\\n- profile: dev\\n- base: ${repo.baseRef}\\n- head: ${repo.headRef}\\n- same:`));
  assert.equal(digestOf(first), digestOf(second));
});

test("--profile chooses the cargo arguments and environment", shellBins, () => {
  const repo = buildRepo({ "cli.sh": HEAD_CLI, "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  const args = ["--base-ref", repo.baseRef, "--head-ref", repo.headRef];
  buildRun(repo, args, cargo);
  buildRun(repo, [...args, "--profile", "release"], cargo);
  buildRun(repo, [...args, "--profile", "release-fast"], cargo);
  const lines = cargoLines(cargo);
  const forms = lines.map((line) => [line[1], line[2], /--release/.test(line[4])]);
  assert.deepEqual(forms.slice(0, 2), [["", "", false], ["", "", false]]);
  assert.deepEqual(forms.slice(2, 4), [["", "", true], ["", "", true]]);
  assert.deepEqual(forms.slice(4), Array(2).fill(["off", "16", true]));
  assert.match(lines[0][4], /^build --locked --workspace --features iqleb\/ts-export --bin iqleb$/);
});

test("the same ref on both sides with --self-check prints no differences", shellBins, () => {
  const repo = buildRepo({ "cli.sh": HEAD_CLI, "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  const result = buildRun(repo, ["--base-ref", repo.headRef, "--head-ref", repo.headRef, "--self-check"], cargo);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stderr, /self-check: base versus base has no differences/);
});

test("build option combinations that name no side or two sources for one side exit 2", () => {
  const cargo = stubCargo();
  const env = { PATH: cargo.PATH };
  assert.equal(harness(["--base-bin", "a", "--base-ref", "x", "--head-bin", "b"], env).status, 2);
  assert.equal(harness(["--base-bin", "a", "--head-bin", "b", "--profile", "dev"], env).status, 2);
  assert.equal(harness(["--base-bin", "a", "--head-bin", "b", "--target-dir", "t"], env).status, 2);
  assert.equal(harness(["--base-ref", "x", "--profile", "fast"], env).status, 2);
});

test("byte-identical binaries from refs that differ in Rust sources are a stale build", () => {
  const repo = buildRepo({ "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  for (const extra of [["--head-ref", repo.headRef], []]) {
    const result = buildRun(repo, ["--base-ref", repo.baseRef, ...extra], cargo);
    assert.equal(result.status, 2);
    assert.match(result.stderr, /stale build/);
    assert.equal(git(repo.dir, "worktree", "list").split("\n").length, 1);
    assert.ok(fs.existsSync(path.join(result.target, "keep")));
  }
});

test("a head binary identical to the built base is a stale build when the checkout changed Rust sources", () => {
  const repo = buildRepo({ "src/lib.rs": "head\n" });
  const cargo = stubCargo();
  const baseBuilt = path.join(root, `copy${counter++}.sh`);
  fs.copyFileSync(path.join(repo.dir, "cli.sh"), baseBuilt);
  const result = buildRun(repo, ["--base-ref", repo.baseRef, "--head-bin", baseBuilt], cargo);
  assert.equal(result.status, 2);
  assert.match(result.stderr, /stale build/);
});

test("identical binaries are fine when the refs differ only outside Rust sources", shellBins, () => {
  const repo = buildRepo({ "README.md": "docs\n" });
  const cargo = stubCargo();
  const result = buildRun(repo, ["--base-ref", repo.baseRef, "--head-ref", repo.headRef], cargo);
  assert.equal(result.status, 0, result.stderr);
});

const BIG = Buffer.from(Array.from({ length: 20000 }, (_, i) => (i * 7 + 3) % 251));

function damageRepo() {
  const dir = repoWith({});
  fs.mkdirSync(path.join(dir, "core/tests/fixtures"), { recursive: true });
  fs.writeFileSync(path.join(dir, "core/tests/fixtures/big.csv"), BIG);
  fs.writeFileSync(path.join(dir, "core/tests/fixtures/small.csv"), "a,b\n1,2\n");
  return dir;
}

function digestOf(result) {
  return /^digest: ([0-9a-f]{64})$/m.exec(result.stdout)?.[1];
}

function damaged(repo, cli, extra = []) {
  return harness(["--base-bin", cli, "--head-bin", cli, "--repo-root", repo, "--out", path.join(root, `d${counter++}.md`), ...extra]);
}

test("--damaged is deterministic across runs and --jobs, and the digest is the last stdout line", shellBins, () => {
  const repo = damageRepo();
  const cli = stubCli(`echo "size $(wc -c < "$2") $(cksum < "$2")"`);
  const first = damaged(repo, cli, ["--damaged", "1", "--jobs", "1"]);
  assert.equal(first.status, 0, first.stderr);
  const digest = digestOf(first);
  assert.ok(digest);
  assert.match(first.stdout.trimEnd().split("\n").at(-1), /^digest: [0-9a-f]{64}$/);
  assert.equal(digestOf(damaged(repo, cli, ["--damaged", "1", "--jobs", "4"])), digest);
  assert.equal(digestOf(damaged(repo, cli, ["--damaged", "1", "--jobs", "3"])), digest);
});

test("a different seed changes the corpus and the digest", shellBins, () => {
  const repo = damageRepo();
  const cli = stubCli(`echo "size $(wc -c < "$2")"`);
  const one = damaged(repo, cli, ["--damaged", "1"]);
  const two = damaged(repo, cli, ["--damaged", "2"]);
  assert.notEqual(digestOf(one), digestOf(two));
  const ids = (result, kind) => readCases(result).map((c) => c.id).filter((id) => id.includes(`~${kind}`) && id.startsWith("inspect|"));
  assert.notDeepEqual(ids(one, "cut"), ids(two, "cut"));
  assert.notDeepEqual(ids(one, "flip"), ids(two, "flip"));
});

function loggedCopies(seed) {
  const repo = damageRepo();
  const original = path.join(repo, "core/tests/fixtures/big.csv");
  const log = path.join(root, `log${counter++}`);
  const cli = stubCli(`case "$1$2" in inspect*big.csv) printf '%s %s\\n' "$(wc -c < "$2")" "$(cmp -l ${original} "$2" 2>/dev/null | head -1)" >> ${log};; esac; echo ok`);
  const result = damaged(repo, cli, ["--damaged", seed]);
  assert.equal(result.status, 0, result.stderr);
  const rows = [...new Set(fs.readFileSync(log, "utf8").trim().split("\n"))].map((line) => line.trim().split(/\s+/));
  assert.ok(Buffer.compare(fs.readFileSync(original), BIG) === 0);
  return {
    cuts: rows.filter(([size]) => Number(size) < BIG.length).map(([size]) => Number(size)),
    flips: rows.filter(([size, offset]) => Number(size) === BIG.length && offset).map(([, offset]) => Number(offset) - 1),
  };
}

test("damaged copies truncate at head or 1 KiB steps and flip inside the first 4 KiB, the last 4 KiB and anywhere", shellBins, () => {
  const { cuts, flips } = loggedCopies("5");
  assert.ok(cuts.length >= 1 && cuts.length <= 8);
  assert.ok(cuts.every((size) => size < 600 || size % 1024 === 0), cuts.join());
  assert.ok(flips.length >= 2 && flips.length <= 3);
  assert.ok(flips.some((offset) => offset < 4096));
  assert.ok(flips.some((offset) => offset >= BIG.length - 4096));
  assert.ok(flips.every((offset) => offset >= 0 && offset < BIG.length));
});

test("every flip changes its byte even for a seed whose raw mask draw is zero", shellBins, () => {
  assert.equal(loggedCopies("39").flips.length, 3);
});

test("damaged copies live in a temp directory that is removed on exit", shellBins, () => {
  const repo = damageRepo();
  const result = damaged(repo, stubCli(), ["--damaged", "1"]);
  const damagedInput = Object.values(readCases(result).find((c) => c.id.includes("~")).inputs)[0];
  assert.ok(!fs.existsSync(damagedInput));
  assert.ok(!damagedInput.startsWith(repo));
});

test("--damaged-cases and --damaged-bytes cap the damaged corpus", shellBins, () => {
  const repo = damageRepo();
  const cli = stubCli();
  const damagedCount = (extra) => readCases(damaged(repo, cli, ["--damaged", "1", ...extra])).filter((c) => c.id.includes("~")).length;
  assert.ok(damagedCount([]) > 5);
  assert.ok(damagedCount(["--damaged-cases", "5"]) <= 5);
  assert.equal(damagedCount(["--damaged-cases", "0"]), 0);
  assert.ok(damagedCount(["--damaged-bytes", "100"]) < damagedCount([]));
});

test("the digest changes when a single outcome changes, even if both sides agree", shellBins, () => {
  const repo = damageRepo();
  const same = damaged(repo, stubCli(`echo ok`), ["--damaged", "1", "--self-check"]);
  const changed = damaged(repo, stubCli(`case "$1" in inspect) echo changed;; *) echo ok;; esac`), ["--damaged", "1", "--self-check"]);
  assert.equal(same.status, 0);
  assert.equal(changed.status, 0);
  assert.notEqual(digestOf(same), digestOf(changed));
});

test("the digest covers both sides", shellBins, () => {
  const repo = damageRepo();
  const a = stubCli(`echo ok`);
  const b = stubCli(`echo other`);
  const run = (base, head) => digestOf(harness(["--base-bin", base, "--head-bin", head, "--repo-root", repo, "--damaged", "1", "--out", path.join(root, `e${counter++}.md`)]));
  assert.notEqual(run(a, a), run(a, b));
  assert.notEqual(run(a, b), run(b, a));
});

test("--expect-digest exits 0 on a match or prefix and 1 naming both digests otherwise", shellBins, () => {
  const repo = damageRepo();
  const base = stubCli(`echo ok`);
  const head = stubCli(`echo "size $(wc -c < "$2")"`);
  const args = ["--base-bin", base, "--head-bin", head, "--repo-root", repo, "--damaged", "1", "--out", path.join(root, `x${counter++}.md`)];
  const digest = digestOf(harness(args));
  assert.equal(harness([...args, "--expect-digest", digest]).status, 1);
  const same = stubCli(`echo ok`);
  const sameArgs = ["--base-bin", same, "--head-bin", same, "--repo-root", repo, "--damaged", "1", "--out", path.join(root, `x${counter++}.md`)];
  const good = digestOf(harness(sameArgs));
  assert.equal(harness([...sameArgs, "--expect-digest", good]).status, 0);
  assert.equal(harness([...sameArgs, "--expect-digest", good.slice(0, 16)]).status, 0);
  const wrong = harness([...sameArgs, "--expect-digest", "0".repeat(16)]);
  assert.equal(wrong.status, 1);
  assert.match(wrong.stderr, /digest mismatch: expected 0{16} got [0-9a-f]{16}/);
  assert.equal(harness([...sameArgs, "--expect-digest", "xyz"]).status, 2);
});

test("--expect-digest mismatch lists the first differing cases", shellBins, () => {
  const repo = damageRepo();
  const base = stubCli(`echo ok`);
  const head = stubCli(`echo no`);
  const result = harness(["--base-bin", base, "--head-bin", head, "--repo-root", repo, "--damaged", "1", "--expect-digest", "0".repeat(16), "--out", path.join(root, `y${counter++}.md`)]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /\| convert\\\|/);
});

test("damaged option values are validated", () => {
  assert.equal(harness(["--base-bin", "a", "--head-bin", "b", "--damaged", ""]).status, 2);
  assert.equal(harness(["--base-bin", "a", "--head-bin", "b", "--damaged", "1", "--damaged-cases", "-1"]).status, 2);
  assert.equal(harness(["--base-bin", "a", "--head-bin", "b", "--damaged-bytes", "x"]).status, 2);
});

function refusingHead(extra = "") {
  return stubCli(`case "$2" in */a.csv) ${extra}echo "refused | no EOF record" >&2; exit 1 ;; *) echo converted ;; esac`);
}

test("cases the base converts and the head refuses are counted and listed with fixture, damage tag and sentence", shellBins, () => {
  const repo = fixtureRepo();
  const reportFile = path.join(root, "refusals.md");
  const result = harness(["--base-bin", stubCli(), "--head-bin", refusingHead(), "--repo-root", repo, "--damaged", "1", "--out", reportFile]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /new refusals: \d+/);
  const report = fs.readFileSync(reportFile, "utf8");
  assert.match(report, /^- new refusals: \d+$/m);
  const section = report.split("## Converted before, refused now")[1];
  assert.match(section, /\| convert\\\|core\/tests\/fixtures\/a\.csv\\\|json \| core\/tests\/fixtures\/a\.csv \| - \| refused \\\| no EOF record \|/);
  assert.match(section, /\| inspect\\\|core\/tests\/fixtures\/a\.csv~(?:cut|flip)\S* \| core\/tests\/fixtures\/a\.csv \| (?:cut|flip)\S* \|/);
  assert.doesNotMatch(section, /c\.csv|b\.MD/);
});

test("a base that refuses too, or a head that converts, lists nothing", shellBins, () => {
  const repo = fixtureRepo();
  const reportFile = path.join(root, "none.md");
  const both = harness(["--base-bin", refusingHead(), "--head-bin", refusingHead(), "--repo-root", repo, "--out", reportFile]);
  assert.equal(both.status, 0, both.stderr);
  assert.match(both.stderr, /new refusals: 0/);
  assert.doesNotMatch(fs.readFileSync(reportFile, "utf8"), /Converted before/);
  const fixed = harness(["--base-bin", refusingHead(), "--head-bin", stubCli(), "--repo-root", repo, "--out", reportFile]);
  assert.match(fixed.stderr, /new refusals: 0/);
});

test("the listing stops at the cap and says how many more there are", shellBins, () => {
  const repo = repoWith(Object.fromEntries(Array.from({ length: 60 }, (_, i) => [`core/tests/fixtures/d${i}/a.csv`, "x\n"])));
  const reportFile = path.join(root, "cap.md");
  harness(["--base-bin", stubCli(), "--head-bin", refusingHead(), "--repo-root", repo, "--out", reportFile]);
  const report = fs.readFileSync(reportFile, "utf8");
  assert.match(report, /^- new refusals: 180$/m);
  const listed = report.split("## Converted before, refused now")[1].split("\n").filter((line) => /^\| (?:convert|inspect)\\\|/.test(line));
  assert.equal(listed.length, 50);
  assert.match(report, /130 more not listed/);
});

test("--fail-on-new-refusal exits 1 for a refusal, and 0 for other differences", shellBins, () => {
  const repo = fixtureRepo();
  const out = path.join(root, "flag.md");
  const refused = harness(["--base-bin", stubCli(), "--head-bin", refusingHead(), "--repo-root", repo, "--fail-on-new-refusal", "--out", out]);
  assert.equal(refused.status, 1);
  const changed = harness(["--base-bin", stubCli(`echo base`), "--head-bin", stubCli(`echo head`), "--repo-root", repo, "--out", out]);
  assert.equal(changed.status, 1);
  const flagged = harness(["--base-bin", stubCli(`echo base`), "--head-bin", stubCli(`echo head`), "--repo-root", repo, "--fail-on-new-refusal", "--out", out]);
  assert.equal(flagged.status, 0, flagged.stderr);
  assert.match(flagged.stderr, /different: 9 timeout: 0 new refusals: 0/);
});

test("exactly 50 new refusals are all listed without a more-not-listed line", shellBins, () => {
  const repo = repoWith(Object.fromEntries(Array.from({ length: 25 }, (_, i) => [`core/tests/fixtures/d${i}/b.md`, "# t\n"])));
  const head = stubCli(`case "$2" in */b.md) echo refused >&2; exit 1 ;; *) echo converted ;; esac`);
  const reportFile = path.join(root, "exact.md");
  harness(["--base-bin", stubCli(), "--head-bin", head, "--repo-root", repo, "--out", reportFile]);
  const report = fs.readFileSync(reportFile, "utf8");
  assert.match(report, /^- new refusals: 50$/m);
  assert.equal(report.split("## Converted before, refused now")[1].split("\n").filter((line) => /^\| (?:convert|inspect)\\\|/.test(line)).length, 50);
  assert.doesNotMatch(report, /more not listed/);
});

test("--fail-on-new-refusal keeps a harness error exit code", shellBins, () => {
  const cli = stubCli();
  const result = harness(["--base-bin", cli, "--head-bin", cli, "--repo-root", fixtureRepo(), "--fail-on-new-refusal", "--timeout", "abc", "--out", path.join(root, "bad.md")]);
  assert.equal(result.status, 2);
});

function singleCsvRepo() {
  return repoWith({ "core/tests/fixtures/a.csv": "x\n1\n" });
}

test("a head that times out is a timeout and not a new refusal", shellBins, () => {
  const reportFile = path.join(root, "hang.md");
  const result = harness(["--base-bin", stubCli(), "--head-bin", stubCli(`sleep 30`), "--repo-root", singleCsvRepo(), "--timeout", "1", "--out", reportFile]);
  assert.match(result.stderr, /timeout: 3 new refusals: 0/);
  assert.doesNotMatch(fs.readFileSync(reportFile, "utf8"), /Converted before/);
});

test("--fail-on-new-refusal exits 1 for a single timeout when nothing else differs", shellBins, () => {
  const head = stubCli(`case "$*" in *parquet*) sleep 30 ;; *) echo converted ;; esac`);
  const result = harness(["--base-bin", stubCli(`echo converted`), "--head-bin", head, "--repo-root", singleCsvRepo(), "--timeout", "1", "--fail-on-new-refusal", "--out", path.join(root, "one-hang.md")]);
  assert.match(result.stderr, /same: 2 different: 0 timeout: 1 new refusals: 0/);
  assert.equal(result.status, 1);
});

test("a head sentence is clipped after 120 characters and not before", shellBins, () => {
  const run = (length) => {
    const head = stubCli(`printf '%0${length}d\\n' 0 | tr 0 x >&2; exit 1`);
    const reportFile = path.join(root, `sentence${length}.md`);
    harness(["--base-bin", stubCli(), "--head-bin", head, "--repo-root", singleCsvRepo(), "--out", reportFile]);
    return fs.readFileSync(reportFile, "utf8");
  };
  assert.match(run(120), new RegExp(`\\| x{120} \\|`));
  assert.match(run(121), new RegExp(`\\| x{120}… \\|`));
});

test("the refusal listing is sorted by case id, not by the order the cases were generated", shellBins, () => {
  const reportFile = path.join(root, "sorted.md");
  harness(["--base-bin", stubCli(), "--head-bin", refusingHead(), "--repo-root", singleCsvRepo(), "--damaged", "1", "--out", reportFile]);
  const ids = fs.readFileSync(reportFile, "utf8").split("## Converted before, refused now")[1].split("\n").flatMap((line) => /^\| ((?:convert|inspect)\\\|\S+) \|/.exec(line)?.[1] ?? []);
  assert.ok(ids.length > 3);
  assert.deepEqual(ids, [...ids].sort((a, b) => (a < b ? -1 : 1)));
});

test("fixture names with a pipe, a tilde or a newline keep the report tables intact", shellBins, () => {
  const name = "we~ird|na\nme.csv";
  const repo = repoWith({ [`core/tests/fixtures/${name}`]: "x\n1\n" });
  const reportFile = path.join(root, "names.md");
  const head = stubCli(`case "$2" in *.csv) echo refused >&2; exit 1 ;; *) echo converted ;; esac`);
  harness(["--base-bin", stubCli(), "--head-bin", head, "--repo-root", repo, "--out", reportFile]);
  const report = fs.readFileSync(reportFile, "utf8");
  const rows = report.split("\n").filter((line) => line.startsWith("| core/") || line.startsWith("| convert") || line.startsWith("| inspect"));
  assert.ok(rows.length >= 6, report);
  for (const row of rows) assert.ok(/ \| /.test(row) && row.endsWith(" |"), row);
  const listed = report.split("## Converted before, refused now")[1].split("\n").filter((line) => line.startsWith("| convert"));
  assert.equal(listed.length, 2);
  assert.match(listed[0], /^\| convert\\\|core\/tests\/fixtures\/we~ird\\\|na↵me\.csv\\\|json \| core\/tests\/fixtures\/we~ird\\\|na↵me\.csv \| - \| refused \|$/);
});

function corpusCache() {
  return repoWith({
    "src/ok.csv": "a\n1\n",
    "src/x.stream": "stream-bytes-0123456789",
    "src/plain.stream": "other",
  });
}

function manifestRepo() {
  const repo = fixtureRepo();
  const dir = path.join(repo, "scripts", "corpus");
  fs.mkdirSync(dir, { recursive: true });
  const file = (p, ext) => ({ path: p, size: 1, sha256: "a".repeat(64), ...(ext ? { ext } : {}) });
  const files = [file("ok.csv"), file("x.stream", "csv"), file("plain.stream")];
  fs.writeFileSync(path.join(dir, "manifest.json"), JSON.stringify({ version: 1, sources: [{ id: "src", repo: "o/r", commit: "a".repeat(40), license: "MIT", files }] }));
  return repo;
}

test("--corpus stages manifest ext files under the corpus root and under one source folder", shellBins, () => {
  const repo = manifestRepo();
  const cache = corpusCache();
  const cli = stubCli();
  for (const dir of [cache, path.join(cache, "src")]) {
    const result = harness(["--base-bin", cli, "--head-bin", cli, "--repo-root", repo, "--corpus", dir, "--out", path.join(root, `m${counter++}.md`)]);
    assert.equal(result.status, 0, result.stderr);
    const cases = readCases(result).filter((c) => c.id.includes("corpus:"));
    assert.ok(cases.some((c) => c.args[0] === "inspect" && c.args[1] === "{in}/x.csv" && c.inputs["x.csv"].endsWith("x.stream")));
    assert.ok(!cases.some((c) => c.args[1].includes("plain")));
  }
});

test("--damaged copies of a staged-extension corpus file keep the staged name", shellBins, () => {
  const repo = manifestRepo();
  const cache = corpusCache();
  const cli = stubCli();
  const args = ["--base-bin", cli, "--head-bin", cli, "--repo-root", repo, "--corpus", cache, "--damaged", "7"];
  const first = harness([...args, "--out", path.join(root, `s${counter++}.md`)]);
  const second = harness([...args, "--out", path.join(root, `s${counter++}.md`)]);
  assert.equal(first.status, 0, first.stderr);
  const copies = readCases(first).filter((c) => c.id.includes("x.stream~"));
  assert.ok(copies.length > 0);
  assert.ok(copies.every((c) => c.args[1] === "{in}/x.csv" && Object.keys(c.inputs).join() === "x.csv"));
  assert.equal(digestOf(first), digestOf(second));
  assert.match(digestOf(first), /^[0-9a-f]{64}$/);
});
