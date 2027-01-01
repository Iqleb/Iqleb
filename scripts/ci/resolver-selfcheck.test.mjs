import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { selfcheck } from "./resolver-selfcheck.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "resolver-selfcheck.mjs");
const FIXTURE = path.resolve(import.meta.dirname, "fixtures/body-without-evidence-block.txt");
const SWEEP_FILE = "docs/notes.md";

function git(cwd, ...args) {
  const result = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", ...args], { cwd, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trim();
}

function write(root, file, text) {
  fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
  fs.writeFileSync(path.join(root, file), text);
}

function repo(changes, message = "change") {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "selfcheck-"));
  const remote = path.join(dir, "remote.git");
  const root = path.join(dir, "work");
  git(dir, "init", "-q", "--bare", "-b", "main", remote);
  git(dir, "clone", "-q", remote, root);
  write(root, SWEEP_FILE, "alpha\n");
  write(root, ".agents/policy/alloc-lint-allowlist.txt", "# entries: 1\ncore/src/a.rs:Vec::with_capacity(old)  # reason\n");
  git(root, "add", "-A");
  git(root, "commit", "-qm", "base");
  git(root, "push", "-q", "origin", "HEAD:main");
  git(root, "checkout", "-qb", "feature");
  for (const [file, text] of Object.entries(changes)) write(root, file, text);
  git(root, "add", "-A");
  git(root, "commit", "-qm", message);
  git(root, "push", "-qu", "origin", "feature");
  return root;
}

function body(root, extra = "", { head } = {}) {
  const sha = head ?? git(root, "rev-parse", "HEAD");
  return `Refs #1\n\n## Evidence\nHead: ${sha}\nTree: ${git(root, "rev-parse", "HEAD^{tree}")}\nBase: ${git(root, "rev-parse", "origin/main")}\n\n\`\`\`\n=== preflight summary\nHEAD ${sha}\nPASS  fmt\n\`\`\`\nPREFLIGHT ON THE FINAL HEAD: yes\n\n## Not exercised\nnothing\n\n## Left undone\n#2\n${extra}`;
}

function run(root, text, ...args) {
  const file = path.join(root, "..", "body.md");
  fs.writeFileSync(file, text);
  const result = spawnSync("node", [SCRIPT, "--body", file, "--alloc-cmd", "true", ...args], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  return { status: result.status, lines: result.stdout.trim().split("\n"), stderr: result.stderr };
}

test("a pushed clean docs-only branch with a matching body passes", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const out = run(root, body(root));
  assert.equal(out.status, 0, out.lines.join("\n"));
  assert.equal(out.lines.at(-1), "RESOLVER SELFCHECK: pass (0 review items)");
});

test("a body whose Evidence head is stale fails head and body", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const out = run(root, body(root, "", { head: "29a30bad".padEnd(40, "0") }));
  assert.equal(out.status, 1);
  assert.ok(out.lines.some((line) => /^FAIL head: Evidence Head 29a30bad/.test(line)));
  assert.ok(out.lines.some((line) => /^FAIL body: Evidence Head 29a30bad/.test(line)));
  assert.equal(out.lines.at(-1), "RESOLVER SELFCHECK: fail (0 review items)");
});

test("an unpushed commit and a dirty tree fail head", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  write(root, "docs/b.md", "x\n");
  assert.ok(run(root, body(root)).lines.includes("FAIL head: the work tree is not clean"));
  git(root, "add", "-A");
  git(root, "commit", "-qm", "unpushed");
  assert.ok(run(root, body(root)).lines.some((line) => /^FAIL head: HEAD \w+ is not the upstream tip/.test(line)));
});

test("a body without an Evidence block prints its defects", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const out = run(root, fs.readFileSync(FIXTURE, "utf8"));
  const defects = out.lines.filter((line) => line.startsWith("FAIL body:"));
  assert.ok(defects.length >= 8, defects.join("\n"));
  assert.ok(defects.some((line) => /no Head: line/.test(line)));
  assert.ok(defects.some((line) => /Closes #N without a Left undone/.test(line)));
});

test("withheld text is checked in commit messages, test names and the fragment", () => {
  const root = repo({ "docs/changes/issue-1.md": "Fixes a reader (details withheld).\n", "core/tests/leak.rs": "fn caps_at_40mb() {}\n" }, "caps the read at 12 MiB");
  const lines = run(root, body(root)).lines;
  assert.ok(lines.some((line) => /^FAIL withheld: commit messages: line \d+: .*12 MiB/.test(line)), lines.join("\n"));
  assert.ok(lines.some((line) => /^FAIL withheld: test names: line 1: .*40mb/.test(line)));
});

test("--withheld turns the check on without a marker and its absence leaves it off", () => {
  const root = repo({ "docs/a.md": "plain text\n" }, "caps the read at 12 MiB");
  assert.ok(run(root, body(root)).lines.includes("PASS withheld (not applicable)"));
  assert.ok(run(root, body(root), "--withheld").lines.some((line) => /^FAIL withheld: commit messages/.test(line)));
});

test("alloc-lint prints the unlisted site and the stale entry", () => {
  const root = repo({ "core/src/a.rs": "fn f() {}\n" });
  write(root, "fake.mjs", `if (process.argv.includes("--print")) console.log("core/src/a.rs:Vec::with_capacity(n)  # new");\nelse process.exit(1);\n`);
  const out = run(root, body(root), "--alloc-cmd", `node ${path.join(root, "fake.mjs")}`);
  assert.ok(out.lines.includes("FAIL alloc-lint: unlisted site, add to the allowlist: core/src/a.rs:Vec::with_capacity(n)  # new"), out.lines.join("\n"));
  assert.ok(out.lines.some((line) => line.startsWith("FAIL body: no mutation-sweep-v1 block")));
  assert.ok(out.lines.includes("FAIL alloc-lint: stale allowlist entry, remove: core/src/a.rs:Vec::with_capacity(old)  # reason"));
});

test("alloc-lint fails when the command cannot run or fails without a site difference", () => {
  const root = repo({ "core/src/a.rs": "fn f() {}\n" });
  assert.ok(run(root, body(root), "--alloc-cmd", "no-such-program-xyz").lines.some((line) => /^FAIL alloc-lint: no-such-program-xyz did not run/.test(line)));
  write(root, "fake.mjs", `if (process.argv.includes("--print")) console.log("core/src/a.rs:Vec::with_capacity(old)  # reason");\nelse { console.error("boom"); process.exit(2); }\n`);
  assert.ok(run(root, body(root), "--alloc-cmd", `node ${path.join(root, "fake.mjs")}`).lines.some((line) => /^FAIL alloc-lint: .* exited 2: boom/.test(line)));
});

test("commit messages are read from the base to HEAD, not the symmetric difference", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  git(root, "checkout", "-q", "main");
  git(root, "commit", "-q", "--allow-empty", "-m", "caps the read at 12 MiB");
  git(root, "push", "-q", "origin", "main");
  git(root, "checkout", "-q", "feature");
  assert.ok(run(root, body(root), "--withheld").lines.includes("PASS withheld"));
});

test("a flagged sentence needs a Claims bullet and is listed for review", () => {
  const root = repo({ "docs/a.md": "The reader never allocates.\n" });
  const bare = run(root, body(root));
  assert.ok(bare.lines.some((line) => /^FAIL claims: 1 flagged/.test(line)));
  assert.ok(bare.lines.includes("REVIEW docs/a.md:1: The reader never allocates."));
  const claimed = run(root, body(root, "\n## Claims\n- never allocates: `cargo test -p core no_alloc`\n"));
  assert.equal(claimed.status, 0, claimed.lines.join("\n"));
  assert.equal(claimed.lines.at(-1), "RESOLVER SELFCHECK: pass (1 review items)");
});

function sweepBody(root, row, tail = "") {
  const block = `\`\`\`mutation-sweep-v1\n[{"id":"m1","file":"${SWEEP_FILE}","from":"alpha","verdict":"survived"}]\n\`\`\`\n`;
  return body(root, `\n## Mutants\n${block}\n| id | verdict |\n| --- | --- |\n${row}\n${tail}`);
}

test("a survivor with equivalent: and three outside: inputs passes, with two fails", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const three = run(root, sweepBody(root, "| m1 | survived: equivalent: ascii only; outside: a; b; c |"));
  assert.equal(three.status, 0, three.lines.join("\n"));
  const two = run(root, sweepBody(root, "| m1 | survived: equivalent: ascii only; outside: a; b |"));
  assert.ok(two.lines.some((line) => /^FAIL survivors: survivor m1 has 2 /.test(line)), two.lines.join("\n"));
});

test("a survivor listed under Removed mutants is not checked", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const text = sweepBody(root, "| m1 | survived: same output |");
  assert.ok(run(root, text).lines.some((line) => /^FAIL survivors: survivor m1/.test(line)));
  assert.ok(!run(root, `${text}\nRemoved mutants: m1\n`).lines.some((line) => /^FAIL survivors/.test(line)));
});

test("a survivor names a test, or fails when it names neither", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  assert.equal(run(root, sweepBody(root, "| m1 | survived: test: reader::guards_empty |")).status, 0);
  const none = run(root, sweepBody(root, "| m1 | survived: same output |"));
  assert.ok(none.lines.some((line) => /^FAIL survivors: survivor m1 has neither/.test(line)));
});

test("a test-hygiene script, when present, adds review items", () => {
  const root = repo({ "docs/a.md": "plain text\n", "scripts/ci/test-hygiene.mjs": `console.error("a.rs:3: reads the wall clock");process.exit(1);\n` });
  const out = run(root, body(root));
  assert.ok(out.lines.includes("REVIEW test-hygiene: a.rs:3: reads the wall clock"));
  assert.equal(out.lines.at(-1), "RESOLVER SELFCHECK: pass (1 review items)");
});

test("an added match arm in a source file is listed for review and a test file is not", () => {
  const root = repo({ "core/src/a.rs": "fn f(x: u8) -> u8 {\n    match x {\n        0 => 1,\n        Kind::A | Kind::B if x > 1 => 2,\n        _ => 3,\n    }\n}\n", "core/tests/a.rs": "fn t() {\n    match 1 {\n        1 => 2,\n    }\n}\n" });
  const out = run(root, body(root));
  const arms = out.lines.filter((line) => line.startsWith("REVIEW core/"));
  assert.deepEqual(arms.map((line) => line.split(":")[1]), ["3", "4", "5"], out.lines.join("\n"));
  assert.ok(arms[0].startsWith("REVIEW core/src/a.rs:3: match arm touched, name one test for it or say why arms share a path: 0 => 1,"));
  assert.match(out.lines.at(-1), /\(3 review items\)$/);
});

test("selfcheck rejects a base that does not exist", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  assert.throws(() => selfcheck(body(root), { root, base: "origin/nope" }), /origin\/nope/);
});

const CLAIM_PHRASES = ["before any", "before all", "before every", "only", "any", "every", "never", "always", "at most", "at least", "exactly", "unreachable", "upper bound", "12 s", "40ms", "3x", "~5 s"];

test("every claim phrase is listed for review and a plain sentence is not", () => {
  const lines = [...CLAIM_PHRASES.map((phrase) => `The reader is ${phrase} fine.`), "The reader is fine."];
  const root = repo({ "docs/a.md": `${lines.join("\n")}\n` });
  const out = run(root, body(root, "\n## Claims\n- c: `cmd`\n"));
  for (const [index, line] of lines.slice(0, -1).entries()) assert.ok(out.lines.includes(`REVIEW docs/a.md:${index + 1}: ${line}`), line);
  assert.ok(!out.lines.some((line) => line.endsWith("The reader is fine.")));
});

test("every test-name form is read by the withheld check", () => {
  const rust = ["fn a_40mb() {}", "pub fn b_40mb() {}", "pub async fn c_40mb() {}", "#[test] fn d_40mb() {}"];
  const js = [`test("e 40mb", () => {});`, `it("f 40mb", () => {});`];
  const root = repo({ "core/tests/a.rs": `${rust.join("\n")}\n`, "scripts/x.test.mjs": `${js.join("\n")}\n` });
  const out = run(root, body(root), "--withheld");
  assert.equal(out.lines.filter((line) => /^FAIL withheld: test names:/.test(line)).length, 6, out.lines.join("\n"));
});

test("a preflight summary HEAD that is another sha fails head", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const text = body(root).replace(/^HEAD .*$/m, `HEAD ${"1".repeat(40)}`);
  assert.ok(run(root, text).lines.some((line) => /^FAIL head: preflight summary HEAD 1{40} is not HEAD/.test(line)));
});

test("four outside inputs fail like two", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const out = run(root, sweepBody(root, "| m1 | survived: equivalent: ascii only; outside: a; b; c; d |"));
  assert.ok(out.lines.some((line) => /^FAIL survivors: survivor m1 has 4 /.test(line)), out.lines.join("\n"));
});

test("a diff that touches only iqleb-image/src runs alloc-lint", () => {
  const root = repo({ "iqleb-image/src/a.rs": "fn f() {}\n" });
  write(root, "fake.mjs", `process.exit(2);\n`);
  const out = run(root, body(root), "--alloc-cmd", `node ${path.join(root, "fake.mjs")}`);
  assert.ok(out.lines.some((line) => /^FAIL alloc-lint:/.test(line)), out.lines.join("\n"));
});

test("a missing --body and an unknown flag are usage errors with exit 2", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  for (const args of [[], ["--body", "x", "--no-such-flag"]]) {
    const result = spawnSync("node", [SCRIPT, ...args], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(result.status, 2, args.join(" "));
    assert.match(result.stderr, /usage:/);
  }
});

test("a flagged sentence inside a code fence is not listed for review", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const out = run(root, body(root, "\n```\nnever inside\n```\nnever outside\n\n## Claims\n- c: `cmd`\n"));
  assert.ok(out.lines.some((line) => /^REVIEW PR body:\d+: never outside$/.test(line)));
  assert.ok(!out.lines.some((line) => line.endsWith("never inside")));
});

test("a survivor id is matched as a whole word", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const out = run(root, sweepBody(root, "| m1 | survived: same output |", "\nm10 has test: other\nm1-x equivalent: a; outside: a; b; c\nxm1 has test: other\npre-m1 has test: other\n"));
  assert.ok(out.lines.some((line) => /^FAIL survivors: survivor m1 has neither/.test(line)), out.lines.join("\n"));
});

function moveMain(root) {
  const old = git(root, "rev-parse", "origin/main");
  git(root, "checkout", "-q", "--detach", "origin/main");
  write(root, "docs/upstream.md", "upstream\n");
  git(root, "add", "-A");
  git(root, "commit", "-qm", "upstream");
  git(root, "push", "-q", "origin", "HEAD:main");
  git(root, "checkout", "-q", "feature");
  git(root, "fetch", "-q", "origin", "main");
  return old;
}

test("an Evidence Base the head does not contain fails head with one line", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  moveMain(root);
  const moved = git(root, "rev-parse", "origin/main");
  const out = run(root, body(root));
  assert.equal(out.status, 1);
  const failures = out.lines.filter((line) => line.startsWith("FAIL"));
  assert.deepEqual(failures, [`FAIL head: Evidence Base ${moved} is not an ancestor of HEAD ${git(root, "rev-parse", "HEAD")}; merge origin/main into the branch, then rerun cargo xtask preflight --merged and cargo xtask pr-evidence`]);
});

test("an Evidence Base the head contains passes head whether it equals or lags origin/main", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const equal = run(root, body(root));
  assert.equal(equal.status, 0, equal.lines.join("\n"));
  const old = moveMain(root);
  const lagging = body(root).replace(`Base: ${git(root, "rev-parse", "origin/main")}`, `Base: ${old}`);
  const out = run(root, lagging, "--base", old);
  assert.equal(out.status, 0, out.lines.join("\n"));
});

test("--no-evidence skips the Evidence head checks but still requires a pushed clean head", () => {
  const root = repo({ "docs/a.md": "plain text\n" });
  const pending = "Refs #1\n\n## Not exercised\nnothing\n\n## Left undone\n#2\n";
  assert.equal(run(root, pending).status, 1);
  const out = run(root, pending, "--no-evidence");
  assert.equal(out.status, 0, out.lines.join("\n"));
  write(root, "docs/a.md", "dirty\n");
  assert.ok(run(root, pending, "--no-evidence").lines.includes("FAIL head: the work tree is not clean"));
});

test("a Claims bullet that needs another host or the network fails and is pointed to Not exercised", () => {
  const root = repo({ "docs/a.md": "plain\n" });
  const claims = (bullet) => run(root, body(root, `\n## Claims\n- ${bullet}\n`));
  for (const bullet of ["The capped children keep their headroom: `cargo test -- avro_` on Linux.", "The count holds under WSL2: `node count.mjs`", "The gate passes on macOS: `cargo xtask gate`", "It holds on linux too: `cargo xtask gate`", "The other modules pass: the Linux-only `xls_` run", "The licence is MIT: `gh api repos/o/r/license`", "No open PR shares a file: `gh pr list --json files`", "No advisory is open: `curl -s https://example.invalid/advisories`", "The page lists it: https://example.invalid/page"]) {
    const refused = claims(bullet);
    assert.equal(refused.status, 1, bullet);
    assert.ok(refused.lines.some((line) => line.startsWith("FAIL claims: a bullet under `## Claims` needs Linux, macOS, WSL or the network") && line.includes("`## Not exercised`") && line.includes(bullet.slice(0, 30))), refused.lines.join("\n"));
  }
  for (const bullet of ["The reader refuses the file: `cargo xtask test --test integration -- refuses`", "The builders need nothing from Linux: `cargo xtask test -- xls_`", "The `linux` job needs `windows`: `release.yml:452`", "The product never calls the network: `rg 'https?://' src`", "The reader rejects `http://` addresses: `cargo test -- rejects_http`"]) {
    const local = claims(bullet);
    assert.equal(local.status, 0, local.lines.join("\n"));
  }
});

test("a differential run older than a source file the PR changed after it fails", () => {
  const root = repo({ "core/src/a.rs": "fn a() {}\n", "docs/a.md": "plain\n" });
  const ran = git(root, "rev-parse", "HEAD");
  const differential = (sha) => run(root, body(root, `\n- Run on (differential): ${sha}\n- Files since (differential): 1 files, reason\n`));
  write(root, "docs/a.md", "plainer\n");
  git(root, "commit", "-qam", "docs");
  git(root, "push", "-q");
  const docsOnly = differential(ran.slice(0, 12));
  assert.ok(docsOnly.lines.includes("PASS differential"), docsOnly.lines.join("\n"));
  write(root, "core/src/a.rs", "fn a() -> u8 { 1 }\n");
  git(root, "commit", "-qam", "source");
  git(root, "push", "-q");
  const stale = differential(ran.slice(0, 12));
  assert.equal(stale.status, 1);
  assert.ok(stale.lines.includes(`FAIL differential: Run on (differential) ${ran.slice(0, 12)} is older than 1 conversion source file this PR changed after it (core/src/a.rs); run the differential again on the head`), stale.lines.join("\n"));
  assert.ok(differential(git(root, "rev-parse", "HEAD")).lines.includes("PASS differential"));
  assert.ok(differential("0123456789ab").lines.includes("PASS differential"));
  write(root, "core/src/tests.rs", "fn t() {}\n");
  git(root, "add", "-A");
  git(root, "commit", "-qm", "test sibling");
  git(root, "push", "-q");
  assert.ok(differential(git(root, "rev-parse", "HEAD~1")).lines.includes("PASS differential"));
  assert.ok(run(root, body(root)).lines.includes("PASS differential"));
});

test("a source file that only a merge of main changed after the differential does not make it stale", () => {
  const lines = Array.from({ length: 20 }, (_, index) => `fn f${index}() {}`);
  const root = repo({ "docs/a.md": "plain\n" });
  git(root, "checkout", "-q", "-b", "other", "origin/main");
  write(root, "core/src/a.rs", `${lines.join("\n")}\n`);
  git(root, "add", "-A");
  git(root, "commit", "-qm", "main adds the file");
  git(root, "push", "-q", "origin", "HEAD:main");
  git(root, "checkout", "-q", "feature");
  git(root, "fetch", "-q");
  git(root, "merge", "-q", "--no-edit", "origin/main");
  write(root, "core/src/a.rs", `${["fn first() {}", ...lines.slice(1)].join("\n")}\n`);
  git(root, "commit", "-qam", "the PR changes the first line");
  const ran = git(root, "rev-parse", "HEAD");
  git(root, "checkout", "-q", "other");
  write(root, "core/src/a.rs", `${[...lines.slice(0, 19), "fn last() {}"].join("\n")}\n`);
  git(root, "add", "-A");
  git(root, "commit", "-qm", "main moves");
  git(root, "push", "-q", "origin", "HEAD:main");
  git(root, "checkout", "-q", "feature");
  git(root, "fetch", "-q");
  git(root, "merge", "-q", "--no-edit", "origin/main");
  git(root, "push", "-q");
  const merged = run(root, body(root, `\n- Run on (differential): ${ran}\n- Files since (differential): none\n`));
  assert.ok(merged.lines.includes("PASS differential"), merged.lines.join("\n"));
});

test("a Tests or Where else bullet that needs another host or the network fails, and Not exercised and other sections do not", () => {
  const root = repo({ "docs/a.md": "plain\n" });
  const pr5962 = "A live `gh api repos/Iqleb/Iqleb/license --jq .license.spdx_id` printed `MIT`.";
  const refused = [
    ["Tests (failing before, mutation table)", pr5962],
    ["Tests", "`cargo test` on Linux: 3 passed."],
    ["Tests changed", "`gh label list --json name` shows the new label."],
    ["Tests", "A live `node count.mjs` run printed 3."],
    ["Tests", "3 rows match.\n\n### Mutation table\n\n- `curl -s https://example.invalid/rows` returns 3 rows."],
    ["Where else", "No open PR has it: `gh search prs --state open claims`."],
    ["Tests", "The page answers: `wget -q https://example.invalid/`"],
    ["Tests", "The page answers: `Invoke-WebRequest https://example.invalid/`"],
    ["Tests", "Checked against live GitHub: `node count.mjs`"],
  ];
  for (const [heading, bullet] of refused) {
    const out = run(root, body(root, `\n## ${heading}\n- ${bullet}\n`));
    assert.equal(out.status, 1, bullet);
    assert.ok(out.lines.some((line) => line.startsWith(`FAIL claims: a bullet under \`## ${heading}\` needs Linux, macOS, WSL or the network`) && line.includes("move it to `## Not exercised`") && line.includes(bullet.split("\n").at(-1).replace(/^- /, "").slice(0, 30))), out.lines.join("\n"));
  }
  const kept = [
    ["Not exercised", `- ${pr5962}`],
    ["Change", `- ${pr5962}`],
    ["Summary", "- `cargo test` on Linux: 3 passed."],
    ["Tests", "`cargo test` on Linux: 3 passed, in a sentence."],
    ["Tests", "- No live ticket is older than a minute: `node --test scripts/lock.test.mjs`"],
    ["Tests", "- `cargo xtask test -- live_preview`: 3 passed."],
    ["Tests", "```\n- `curl -s https://example.invalid/` on Linux\n```"],
    ["Tests", "  ~~~\n  - `curl -s https://example.invalid/` on Linux\n  ~~~"],
    ["Not exercised", "### Tests\n\n- `curl -s https://example.invalid/` on Linux"],
  ];
  for (const [heading, text] of kept) {
    const out = run(root, body(root, `\n## ${heading}\n${text}\n`));
    assert.ok(out.lines.every((line) => !line.startsWith("FAIL claims: a bullet")), out.lines.join("\n"));
  }
});

test("a contract body answers flagged sentences with its falsifying scenario", () => {
  const root = repo({ "docs/a.md": "The reader never allocates.\n" });
  const contract = (scenario) => run(root, `Closes #1\n\n## Behavior and scope\n\nThe note is new.\n\n## Falsifying scenario\n\n${scenario}\n\n## Risks and coverage gaps\n\nWindows was not run.\n`, "--no-evidence");
  const passed = contract("- `cargo test -p core no_alloc` counts an allocation.");
  assert.equal(passed.status, 0, passed.lines.join("\n"));
  assert.ok(passed.lines.includes("REVIEW docs/a.md:1: The reader never allocates."));
  assert.ok(contract("").lines.includes("FAIL body: no non-empty Falsifying scenario section"));
  const refused = contract("- `cargo test no_alloc` fails on macOS.");
  assert.equal(refused.status, 1);
  assert.ok(refused.lines.some((line) => line.startsWith("FAIL claims: a bullet under `## Falsifying scenario`") && line.includes("move it to `## Risks and coverage gaps`")), refused.lines.join("\n"));
});
