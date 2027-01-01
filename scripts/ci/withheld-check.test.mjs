import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { check, checkNames, isWithheld, mark, unmark } from "./withheld-check.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "withheld-check.mjs");
const MARKED = "Fixes the reader (details withheld, see SECURITY.md).\n";

function run(args, input) {
  return spawnSync("node", [SCRIPT, ...args], { input, encoding: "utf8" });
}

test("text without a marker is never checked", () => {
  assert.equal(isWithheld("peak RSS 4 GB on a 12 KiB file"), false);
  assert.deepEqual(check("peak RSS 4 GB on a 12 KiB file"), []);
});

test("each marker spelling turns the check on", () => {
  for (const marker of ["details withheld", "Details withheld", "see SECURITY.md"]) assert.equal(isWithheld(`x ${marker} y`), true);
});

test("clean generic text passes", () => {
  const text = `${MARKED}Defect class: super-linear work on a file-controlled count in the CSV reader.\nAcceptance: steps(8N) <= 8 * steps(N) + c.\nFix commit: abc1234.\n`;
  assert.deepEqual(check(text), []);
});

test("a number with a size unit is a defect", () => {
  for (const unit of ["KiB", "MiB", "GiB", "MB", "GB", "KB", "bytes", "byte"]) {
    const defects = check(`${MARKED}input of 12 ${unit} here`);
    assert.equal(defects.length, 1, unit);
    assert.match(defects[0], /^line 2: .*12 /);
  }
});

test("a number with a time or ratio unit is a defect", () => {
  for (const text of ["took 250 ms", "took 3 s", "took 3s", "ran 12 seconds", "a 40x blowup", "40 x blowup", "7 times larger", "9 levels deep"]) {
    assert.equal(check(`${MARKED}${text}`).length, 1, text);
  }
});

test("a ratio between two sizes is a defect", () => {
  assert.equal(check(`${MARKED}grows from 4 KB -> 2 MB`).length, 1);
  assert.equal(check(`${MARKED}grows from 4 KB to 2 MB`).length, 1);
});

test("N-fold is a defect", () => {
  assert.equal(check(`${MARKED}a 30-fold growth`).length, 1);
});

test("RSS and GB with a number are defects", () => {
  assert.equal(check(`${MARKED}RSS reached 3 GB`).length, 1);
  assert.equal(check(`${MARKED}RSS: 900`).length, 1);
});

test("a reproduced or measured line with a digit is a defect", () => {
  assert.equal(check(`${MARKED}Reproduced on main: 3 runs`).length, 1);
  assert.equal(check(`${MARKED}measured twice, 2 samples`).length, 1);
  assert.deepEqual(check(`${MARKED}Reproduced on main with the step counter`), []);
});

test("crafted input and generator snippets are defects", () => {
  assert.equal(check(`${MARKED}a crafted file with a long run`).length, 1);
  assert.equal(check(`${MARKED}python -c "print('a' * 10)"`).length, 1);
  assert.equal(check(`${MARKED}head -c 100 /dev/zero > f`).length, 1);
});

test("an exact byte count is a defect", () => {
  assert.equal(check(`${MARKED}the field is 0x7fffffff`).length, 1);
  assert.equal(check(`${MARKED}a length of 4294967295 in the header`).length, 1);
});

test("version numbers, issue numbers and shas are not defects", () => {
  assert.deepEqual(check(`${MARKED}Closes #3639 at 7224ced354aa, rule 19, node 22, 8N and N.`), []);
});

test("preflight summary step lines carry timings and are not defects", () => {
  assert.deepEqual(check(`${MARKED}PASS  fmt  (4.8s)\nFAIL  test  (988.8s)\nSKIP  msrv  (0s)\nWARN  step (1.2s)\nslowest: iqleb_core 78.3 s\n`), []);
});

test("slowest step lines and comment ids are not defects", () => {
  assert.deepEqual(check(`${MARKED}slowest: xtask 19.8 s\nverification comment 6274311269 on the head\n`), []);
  assert.equal(check(`${MARKED}length 6274311269`).length, 1);
});

test("each leak pattern fires on its own", () => {
  for (const text of ["9 peak RSS", "2 samples measured", 'python -c "import os"', 's = "ab" * 40', "12345 entries", "4,294,967 entries"]) {
    assert.equal(check(`${MARKED}${text}`).length, 1, text);
  }
  assert.deepEqual(check(`${MARKED}1234 entries`), []);
});

test("case, hex, urandom and the bare word slowest are covered", () => {
  for (const text of ["a 10-FOLD growth", "Crafted input", "head -c 9 /dev/urandom", "cat /dev/zero", "the field is 0xdead", "slowest 19.8 s"]) {
    assert.equal(check(`${MARKED}${text}`).length, 1, text);
  }
  assert.deepEqual(check(`${MARKED}the field is 0xde`), []);
});

test("a step-like line with one space is not a summary line", () => {
  assert.equal(check(`${MARKED}PASS fmt (4.8s)`).length, 1);
});

test("a reported line is trimmed", () => {
  assert.deepEqual(check(`${MARKED}   took 250 ms  `), ["line 2: took 250 ms"]);
});

test("a defect line is reported once and numbered from one", () => {
  const defects = check(`${MARKED}clean\n12 MB and 3 seconds\n`);
  assert.deepEqual(defects, ["line 3: 12 MB and 3 seconds"]);
});

test("cli: exits 1 with the matching line on stderr", () => {
  const result = run(["--text", "-"], `${MARKED}took 250 ms\n`);
  assert.equal(result.status, 1);
  assert.equal(result.stderr, "line 2: took 250 ms\n");
});

test("cli: exits 0 on clean text and on unmarked text", () => {
  assert.equal(run(["--text", "-"], `${MARKED}generic\n`).status, 0);
  const unmarked = run(["--text", "-"], "took 250 ms\n");
  assert.equal(unmarked.status, 0);
  assert.equal(unmarked.stdout, "withheld-check: ok\n");
});

test("cli: an unknown option is a usage error", () => {
  const result = run(["--bogus"], "");
  assert.equal(result.status, 2);
  assert.match(result.stderr, /usage: /);
});

test("cli: a missing --text is a usage error", () => {
  assert.equal(run([], "").status, 2);
});

function scratch(t) {
  const root = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "wc-")));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const git = (...args) => spawnSync("git", args, { cwd: root, encoding: "utf8" });
  git("init", "-q", "-b", "main");
  return { root, git };
}

function stage({ root, git }, file, text) {
  fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
  fs.writeFileSync(path.join(root, file), text);
  assert.equal(git("add", file).status, 0);
}

test("force checks text without a marker", () => {
  assert.deepEqual(check("took 250 ms", { force: true }), ["line 1: took 250 ms"]);
  assert.deepEqual(check("took 250 ms", { force: false }), []);
  assert.equal(run(["--text", "-", "--withheld"], "took 250 ms\n").status, 1);
});

test("two commit subjects with a limit value are refused under the flag", () => {
  for (const subject of ["#3615 Lower the sample bound to 8 GiB so both bounds hold a few seconds, measured", "#3615 Refuse a sample file whose copies exceed 16 GiB in the pre-flight"]) {
    assert.equal(check(subject, { force: true }).length, 1, subject);
  }
  assert.deepEqual(check("#3615 Keep limit values and timings out of the public docs and test names", { force: true }), []);
});

test("mark and unmark create and remove the flag in the git dir of the worktree", (t) => {
  const repo = scratch(t);
  const file = mark(repo.root);
  assert.equal(file, path.join(repo.root, ".git", "iqleb-withheld"));
  assert.ok(fs.existsSync(file));
  assert.equal(repo.git("status", "--porcelain").stdout, "");
  assert.equal(unmark(repo.root), file);
  assert.ok(!fs.existsSync(file));
  assert.equal(unmark(repo.root), file);
});

test("cli: --mark and --unmark report the flag path", (t) => {
  const { root } = scratch(t);
  const options = { cwd: root, encoding: "utf8" };
  const marked = spawnSync("node", [SCRIPT, "--mark"], options);
  assert.equal(marked.status, 0);
  assert.equal(marked.stdout, `withheld-check: marked ${path.join(root, ".git", "iqleb-withheld")}\n`);
  assert.ok(fs.existsSync(path.join(root, ".git", "iqleb-withheld")));
  assert.match(spawnSync("node", [SCRIPT, "--unmark"], options).stdout, /^withheld-check: unmarked /);
  assert.ok(!fs.existsSync(path.join(root, ".git", "iqleb-withheld")));
});

test("cli: mark outside a repository, a mode mix and --names without --staged are errors", (t) => {
  const outside = fs.mkdtempSync(path.join(os.tmpdir(), "wc-none-"));
  t.after(() => fs.rmSync(outside, { recursive: true, force: true }));
  assert.equal(spawnSync("node", [SCRIPT, "--mark"], { cwd: outside, encoding: "utf8", env: { ...process.env, GIT_CEILING_DIRECTORIES: path.dirname(outside) } }).status, 2);
  assert.equal(run(["--mark", "--unmark"], "").status, 2);
  assert.equal(run(["--names"], "").status, 2);
  assert.equal(run(["--text", "-", "--staged"], "").status, 2);
});

test("names: a size or time unit next to digits is flagged in a function, test() and it()", (t) => {
  const repo = scratch(t);
  stage(repo, "core/tests/a.rs", "fn caps_at_64_mib() {}\nfn waits_5_s() {}\nfn reads_4096_bytes() {}\nfn grows_3_fold() {}\nfn fine_case() {}\n");
  stage(repo, "scripts/a.test.mjs", `test("reads 3 levels", () => {});\nit('takes 40 ms', () => {});\ntest("reads 2 sheets", () => {});\n`);
  assert.deepEqual(checkNames(repo.root), [
    "name core/tests/a.rs:1: caps_at_64_mib (size, time or ratio unit)",
    "name core/tests/a.rs:2: waits_5_s (size, time or ratio unit)",
    "name core/tests/a.rs:3: reads_4096_bytes (size, time or ratio unit)",
    "name core/tests/a.rs:4: grows_3_fold (size, time or ratio unit)",
    "name scripts/a.test.mjs:1: reads 3 levels (size, time or ratio unit)",
    "name scripts/a.test.mjs:2: takes 40 ms (size, time or ratio unit)",
  ]);
});

test("names: hex constants, digit runs and seeded family names", (t) => {
  const repo = scratch(t);
  stage(repo, "core/tests/a.rs", "fn field_0x7fffffff() {}\nfn count_123456() {}\nfn seeded_family_3670_reads() {}\nfn utf8_case() {}\nfn sha256_case() {}\nfn md5s_case() {}\nfn v12x_case() {}\nfn case_3_x2_b() {}\nfn mask_0x7fff() {}\nfn mask_0x7ff() {}\nfn count_12345() {}\nfn count_1234() {}\n");
  assert.deepEqual(checkNames(repo.root), [
    "name core/tests/a.rs:1: field_0x7fffffff (hex constant)",
    "name core/tests/a.rs:2: count_123456 (five or more digits)",
    "name core/tests/a.rs:9: mask_0x7fff (hex constant)",
    "name core/tests/a.rs:11: count_12345 (five or more digits)",
  ]);
});

test("names: the deny list is per worktree, case insensitive and skips blanks and comments", (t) => {
  const repo = scratch(t);
  fs.writeFileSync(path.join(repo.root, ".git", "iqleb-withheld-deny"), "# words\n#\n\nLattice\n  \n");
  stage(repo, "core/tests/a.rs", "fn lattice_walk() {}\nfn the_LATTICE() {}\nfn other() {}\ntest(\"see #12\", () => {});\n");
  assert.deepEqual(checkNames(repo.root), ["name core/tests/a.rs:1: lattice_walk (deny list word)", "name core/tests/a.rs:2: the_LATTICE (deny list word)"]);
});

test("names: only added paths and added lines under test, fixture and mockdata paths count", (t) => {
  const repo = scratch(t);
  stage(repo, "core/tests/fixtures_8_mib.bin", "x\n");
  stage(repo, "tools/mockdata/family_9_s.json", "{}\n");
  stage(repo, "core/src/lib.rs", "fn caps_at_64_mib() {}\n");
  stage(repo, "docs/guide_8_mib.md", "# guide\n");
  assert.deepEqual(checkNames(repo.root), [
    "name core/tests/fixtures_8_mib.bin:0: core/tests/fixtures_8_mib.bin (size, time or ratio unit)",
    "name tools/mockdata/family_9_s.json:0: tools/mockdata/family_9_s.json (size, time or ratio unit)",
  ]);
  assert.equal(repo.git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "base", "--no-verify").status, 0);
  stage(repo, "core/tests/fixtures_8_mib.bin", "y\n");
  assert.deepEqual(checkNames(repo.root), []);
  stage(repo, "core/tests/fixtures_8_mib.bin", "y\nfn added_to_old_9_s() {}\n");
  assert.deepEqual(checkNames(repo.root), ["name core/tests/fixtures_8_mib.bin:2: added_to_old_9_s (size, time or ratio unit)"]);
});

test("cli: --names --staged exits 1 with the name lines and 0 when clean", (t) => {
  const repo = scratch(t);
  stage(repo, "core/tests/a.rs", "fn fine() {}\n");
  const options = { cwd: repo.root, encoding: "utf8" };
  assert.equal(spawnSync("node", [SCRIPT, "--names", "--staged"], options).status, 0);
  stage(repo, "core/tests/b.rs", "fn caps_at_64_mib() {}\n");
  const result = spawnSync("node", [SCRIPT, "--names", "--staged"], options);
  assert.equal(result.status, 1);
  assert.equal(result.stderr, "name core/tests/b.rs:1: caps_at_64_mib (size, time or ratio unit)\n");
});

test("names: IQLEB_STAGED_INDEX selects the index that is read", (t) => {
  const repo = scratch(t);
  stage(repo, "core/tests/a.rs", "fn fine() {}\n");
  const alternate = path.join(repo.root, ".git", "alternate-index");
  const env = { ...process.env, GIT_INDEX_FILE: alternate };
  fs.writeFileSync(path.join(repo.root, "core/tests/b.rs"), "fn caps_at_64_mib() {}\n");
  assert.equal(spawnSync("git", ["add", "core/tests/b.rs"], { cwd: repo.root, env }).status, 0);
  const options = { cwd: repo.root, encoding: "utf8" };
  assert.equal(spawnSync("node", [SCRIPT, "--names", "--staged"], options).status, 0);
  const result = spawnSync("node", [SCRIPT, "--names", "--staged"], { ...options, env: { ...process.env, IQLEB_STAGED_INDEX: alternate } });
  assert.equal(result.status, 1);
  assert.match(result.stderr, /caps_at_64_mib/);
});

function mergeScratch(t) {
  const repo = scratch(t);
  const git = (...args) => assert.equal(repo.git("-c", "user.name=t", "-c", "user.email=t@t", ...args).status, 0, args.join(" "));
  stage(repo, "core/tests/a.rs", "fn fine() {}\n");
  git("commit", "-qm", "base");
  git("branch", "side");
  stage(repo, "core/tests/a.rs", "fn fine() {}\nfn public_64_mib() {}\n");
  stage(repo, "core/tests/public_8_mib.bin", "x\n");
  git("commit", "-qm", "main");
  git("branch", "public");
  git("checkout", "-q", "side");
  stage(repo, "core/tests/b.rs", "fn own() {}\n");
  git("commit", "-qm", "side");
  return { ...repo, run: git };
}

const PUBLIC_NAMES = [
  "name core/tests/public_8_mib.bin:0: core/tests/public_8_mib.bin (size, time or ratio unit)",
  "name core/tests/a.rs:2: public_64_mib (size, time or ratio unit)",
];

test("names: a merge is read for the names that no pushed parent has", (t) => {
  const repo = mergeScratch(t);
  repo.run("merge", "-q", "--no-ff", "--no-commit", "public");
  assert.deepEqual(checkNames(repo.root), PUBLIC_NAMES);
  repo.run("update-ref", "refs/remotes/origin/main", "public");
  assert.deepEqual(checkNames(repo.root), []);
  stage(repo, "core/tests/a.rs", "fn fine() {}\nfn public_64_mib() {}\nfn hidden_9_s() {}\n");
  stage(repo, "core/tests/hidden_7_s.bin", "x\n");
  assert.deepEqual(checkNames(repo.root), [
    "name core/tests/hidden_7_s.bin:0: core/tests/hidden_7_s.bin (size, time or ratio unit)",
    "name core/tests/a.rs:3: hidden_9_s (size, time or ratio unit)",
  ]);
  repo.run("commit", "-qm", "merge");
  stage(repo, "core/tests/a.rs", "fn renamed_64_mib() {}\n");
  assert.deepEqual(checkNames(repo.root), ["name core/tests/a.rs:1: renamed_64_mib (size, time or ratio unit)"]);
});

test("names: the merge hook accepts the names of a pushed branch", { skip: process.platform === "win32" }, (t) => {
  const repo = mergeScratch(t);
  const hooks = path.join(repo.root, ".git", "test-hooks");
  fs.mkdirSync(hooks);
  fs.writeFileSync(path.join(hooks, "pre-merge-commit"), `#!/bin/sh\nIQLEB_PRE_MERGE=1 exec "${process.execPath}" "${SCRIPT}" --names --staged\n`, { mode: 0o755 });
  const merge = () => repo.git("-c", "user.name=t", "-c", "user.email=t@t", "-c", `core.hooksPath=${hooks}`, "merge", "--no-ff", "-m", "merge", "public");
  assert.notEqual(merge().status, 0);
  repo.run("reset", "-q", "--merge");
  repo.run("update-ref", "refs/remotes/origin/main", "public");
  const merged = merge();
  assert.equal(merged.status, 0, merged.stderr);
});

test("cli: running with no mode names the options", () => {
  assert.match(run([], "").stderr, /exactly one of --text/);
});

test("an issue reference is not a figure", () => {
  assert.deepEqual(check("#3466 derive the case bounds from measured times and sizes", { force: true }), []);
  assert.deepEqual(check("#3337 #3338 Pin the ceilings; correct the measured claim", { force: true }), []);
  assert.deepEqual(check("Refs #12345 and #1234567", { force: true }), []);
  assert.equal(check("#3466 measured 3 runs", { force: true }).length, 1);
  assert.equal(check("#3466 took 12345 ms", { force: true }).length, 1);
  assert.equal(check("RSS #12 and 7", { force: true }).length, 1);
  assert.equal(check("took #40ms", { force: true }).length, 1);
});

test("names: fixture directories are read like test directories", (t) => {
  const repo = scratch(t);
  stage(repo, "fixtures/caps_5_mib.bin", "x\n");
  stage(repo, "tools/fixtures/a.rs", "fn size_64_mib() {}\n");
  stage(repo, "docs/fixtures/x_4096_bytes.json", "{}\n");
  assert.deepEqual(checkNames(repo.root), [
    "name docs/fixtures/x_4096_bytes.json:0: docs/fixtures/x_4096_bytes.json (size, time or ratio unit)",
    "name fixtures/caps_5_mib.bin:0: fixtures/caps_5_mib.bin (size, time or ratio unit)",
    "name tools/fixtures/a.rs:1: size_64_mib (size, time or ratio unit)",
  ]);
});

test("names: a staged diff far over 4 KB is read to its last line", (t) => {
  const repo = scratch(t);
  const filler = Array.from({ length: 400 }, (_, index) => `fn plain_case_${index}() {}`).join("\n");
  stage(repo, "core/tests/big.rs", `${filler}\nfn caps_at_64_mib() {}\n`);
  stage(repo, "core/tests/fixture_data.bin", "y".repeat(100_000));
  assert.deepEqual(checkNames(repo.root), ["name core/tests/big.rs:401: caps_at_64_mib (size, time or ratio unit)"]);
});

test("names: units are matched in any letter case", (t) => {
  const repo = scratch(t);
  stage(repo, "core/tests/a.rs", "fn parses_5_MB_file() {}\nfn grows_3X() {}\nfn waits_2_Ms() {}\n");
  stage(repo, "scripts/a.test.mjs", `it('reads 64 KiB', () => {});\n`);
  assert.deepEqual(checkNames(repo.root), [
    "name core/tests/a.rs:1: parses_5_MB_file (size, time or ratio unit)",
    "name core/tests/a.rs:2: grows_3X (size, time or ratio unit)",
    "name core/tests/a.rs:3: waits_2_Ms (size, time or ratio unit)",
    "name scripts/a.test.mjs:1: reads 64 KiB (size, time or ratio unit)",
  ]);
});

test("a file named security.md in another directory does not turn the check on", () => {
  for (const text of ["See docs/security/security.md for the model.", "[model](../security/security.md) 12 KiB", "docs/security/SECURITY.md", "docs\\security\\security.md"]) assert.equal(isWithheld(text), false, text);
  for (const text of ["see SECURITY.md", "see ./SECURITY.md", "[policy](../../SECURITY.md)", "/SECURITY.md", "(SECURITY.md)", "https://github.com/o/r/blob/main/SECURITY.md"]) assert.equal(isWithheld(text), true, text);
});

const SHA = "0123456789abcdef0123456789abcdef01234567";
const EVIDENCE = [
  "### Evidence",
  `- Base: ${SHA} (origin/main, merged: yes)`,
  `- Base: ${SHA} (preflight base, origin/main ${SHA} not merged)`,
  `- Head: ${SHA}`,
  `- Tree: ${SHA}`,
  "- Branch: feature/issue-6298-slug",
  "- Host: Linux 6.18.44-fc-v3140, 8 CPUs, euid 0",
  "- Working tree clean: yes",
  "- Host: MINGW64_NT-10.0-26300 3.6.6-1cdd4371.x86_64, 32 CPUs, euid 197609",
  "- Host: (unavailable), 4 CPUs, euid 0",
  "- Base lag: 12345 commits, 12345 overlapping files (.rs or manifest overlap: no; merge-check passed: yes)",
].join("\n");

test("evidence field lines pr-evidence writes are not defects", () => {
  assert.deepEqual(check(`${MARKED}${EVIDENCE}\n`), []);
});

test("the same figures outside an exact evidence field line are defects", () => {
  for (const text of [
    "the host has euid 197609",
    "- Host: MINGW64_NT-10.0-26300 3.6.6-1cdd4371.x86_64, 32 CPUs, euid 197609 and 4 GB",
    "- Host: a 4 GB box, 32 CPUs, euid 197609",
    "- Branch: grows to 12345 entries",
    "- Host: crafted 4GB, 12345 CPUs, euid 99999",
    "- Host: Linux 512MiB, 32 CPUs, euid 0",
    "- Branch: reproduced:4GiB",
    `- Head: ${SHA} after 12345 entries`,
    "Host: MINGW64_NT-10.0-26300 3.6.6-1cdd4371.x86_64, 32 CPUs, euid 197609",
  ]) {
    assert.equal(check(`${MARKED}${text}`).length, 1, text);
  }
});
