import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { check, flagsFromFiles } from "./pr-body-check.mjs";
import { RUN_KINDS, closingRefs } from "./pr-body-parse.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "pr-body-check.mjs");
const BASE = "5db0369b72bdb866aae5bd8bfeab30940c88e435";
const HEAD = "7224ced354aabd7466efda198d866eac7003e83f";
const TREE = "f0cfa438fe418b42f8b7bd201647fedf4491e57b";
const OLD_HEAD = "afa700bb3e9e9dad34ce95cc544ed1f59e187d44";
const MERGED_HEAD = "bff09946234da8e098ae6d4a7430e70f5eb6298a";
const SPAWN_LIMIT_MS = 120000;
const SUMMARY_TITLE = "=== preflight summary — paste this into the PR body ===";

function sweepBlock(verdicts) {
  const entries = verdicts.map((verdict, index) => ({ id: `M${index + 1}`, file: "a.txt", from: "alpha", verdict }));
  return `\`\`\`mutation-sweep-v1\n${JSON.stringify(entries)}\n\`\`\``;
}

function body({
  head = HEAD,
  tree = TREE,
  base = BASE,
  summaryHead = head,
  summaryLines = ["PASS  fmt  (4.8s)", "PASS  test  (988.8s)", "SKIP  msrv  — opt-in; pass --msrv"],
  summaryTitle = SUMMARY_TITLE,
  verdict = "PREFLIGHT ON THE FINAL HEAD: yes",
  mutation = `| id | mutation | verdict |\n|---|---|---|\n| M1 | limit 4095 to 4096 | killed |\n| M2 | \`<=\` to \`<\` | survived: equivalent |\n\n${sweepBlock(["killed", "survived"])}`,
  notExercised = "## Not exercised\n\nWindows and macOS.",
  keyword = "Closes #2927",
  leftUndone = "## Left undone\n\nnone",
  testsChanged = "## Tests changed\n\nnone",
  prose = "",
  runs = "",
  whereElse = /^##\s*where else/im.test(prose) ? "" : "## Where else\n\nnone, because no other reader, command or platform shares this path.",
} = {}) {
  const evidence = [
    "## Evidence",
    "",
    base === null ? null : `- Base: ${base} (origin/main, merged: yes)`,
    head === null ? null : `- Head: ${head}`,
    tree === null ? null : `- Tree: ${tree}`,
    "- Host: Linux 6.18.44-fc-v139, 4 CPUs, euid 0",
  ].filter((line) => line !== null);
  const summary = summaryTitle === null ? [] : ["", "```text", summaryTitle, "ROOT  /work/Iqleb", ...(summaryHead === null ? [] : [`HEAD  ${summaryHead}`]), ...summaryLines, "```"];
  return [
    keyword,
    "",
    leftUndone,
    "",
    testsChanged,
    "",
    prose,
    "",
    whereElse,
    "",
    runs,
    "",
    "## Tests (failing before, mutation table)",
    "",
    mutation,
    "",
    ...evidence,
    ...summary,
    "",
    verdict,
    "",
    notExercised,
    "",
  ].join("\n");
}

function run(text, args = []) {
  const result = spawnSync("node", [SCRIPT, "--body", "-", ...args], { input: text, encoding: "utf8", timeout: SPAWN_LIMIT_MS });
  return { status: result.status, out: result.stdout, err: result.stderr };
}

function failures(result) {
  return result.err.split("\n").filter(Boolean);
}

test("a correct body passes", () => {
  const result = run(body(), ["--head", HEAD, "--base", BASE, "--rust"]);
  assert.equal(result.status, 0, result.err);
  assert.equal(failures(result).length, 0);
});

test("a 12-hex prefix of the head is accepted", () => {
  assert.equal(run(body(), ["--head", HEAD.slice(0, 12)]).status, 0);
});

test("an 11-hex prefix is refused", () => {
  const result = run(body(), ["--head", HEAD.slice(0, 11)]);
  assert.equal(result.status, 2);
  assert.match(result.err, /--head/);
});

test("the body is read from a file", () => {
  const file = path.join(import.meta.dirname, "pr-body-check.mjs");
  const result = spawnSync("node", [SCRIPT, "--body", file, "--head", HEAD], { encoding: "utf8", timeout: SPAWN_LIMIT_MS, input: "" });
  assert.equal(result.status, 1);
});

test("evidence head older than the merged head is rejected", () => {
  const result = run(body({ head: OLD_HEAD, tree: TREE, summaryHead: OLD_HEAD }), ["--head", MERGED_HEAD]);
  assert.equal(result.status, 1);
  assert.deepEqual(failures(result).length, 2);
  assert.match(result.err, new RegExp(`Evidence Head ${OLD_HEAD} is not the PR head ${MERGED_HEAD}`));
});

test("a correct Head with a pasted summary for another head is rejected", () => {
  const result = run(body({ summaryHead: OLD_HEAD }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.equal(failures(result).length, 1);
  assert.match(result.err, /summary HEAD/);
});

test("a body with no Head line is rejected", () => {
  const result = run(body({ head: null, summaryHead: HEAD }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /no Head/);
});

test("a missing or malformed Tree is rejected", () => {
  assert.match(run(body({ tree: null }), ["--head", HEAD]).err, /Tree/);
  const short = run(body({ tree: TREE.slice(0, 39) }), ["--head", HEAD]);
  assert.equal(short.status, 1);
  assert.match(short.err, /Tree/);
});

test("a missing Base is rejected, and a Base other than --base is rejected", () => {
  assert.match(run(body({ base: null }), ["--head", HEAD]).err, /Base/);
  const other = run(body(), ["--head", HEAD, "--base", OLD_HEAD]);
  assert.equal(other.status, 1);
  assert.match(other.err, /Base/);
});

test("a body without a preflight summary block is rejected", () => {
  const result = run(body({ summaryTitle: null }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /preflight summary/);
});

test("a summary block without a HEAD line is rejected", () => {
  const result = run(body({ summaryHead: null }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /HEAD line/);
});

test("a FAIL step in the summary is rejected", () => {
  const result = run(body({ summaryLines: ["PASS  fmt  (4.8s)", "FAIL  test  (12.0s)"] }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /FAIL.*test/);
});

test("PREFLIGHT ON THE FINAL HEAD: NO is rejected with its reason", () => {
  const result = run(body({ verdict: "PREFLIGHT ON THE FINAL HEAD: NO (saved HEAD a, current HEAD b)" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /PREFLIGHT ON THE FINAL HEAD: NO \(saved HEAD a/);
});

test("a body without a sweep block is rejected only with --rust", () => {
  const text = body({ mutation: "No table." });
  assert.equal(run(text, ["--head", HEAD]).status, 0);
  const result = run(text, ["--head", HEAD, "--rust"]);
  assert.equal(result.status, 1);
  assert.match(result.err, /mutation-sweep-v1 block/);
});

const rustErr = (mutation, extra = {}) => run(body({ mutation, ...extra }), ["--head", HEAD, "--rust"]);
const SWEEP_DEFECT = /no mutation-sweep-v1 block/;

test("a prose or table-only sweep without a parsing block is rejected with --rust", () => {
  const table = "| mutation | verdict |\n|---|---|\n| a | killed |";
  assert.match(rustErr(table).err, SWEEP_DEFECT);
  assert.match(rustErr("- Mutation sweep: 5 mutants, all killed.").err, SWEEP_DEFECT);
  assert.equal(run(body({ mutation: table }), ["--head", HEAD]).status, 0);
});

test("a body whose sweep is one prose line is rejected with --rust", () => {
  const text = fs.readFileSync(path.join(import.meta.dirname, "fixtures", "body-without-evidence-block.txt"), "utf8");
  assert.match(run(text, ["--head", HEAD, "--rust"]).err, SWEEP_DEFECT);
});

test("a block needs one killed, survived or timeout entry", () => {
  assert.match(rustErr(sweepBlock([])).err, SWEEP_DEFECT);
  assert.match(rustErr(sweepBlock(["invalid", "compile-error"])).err, SWEEP_DEFECT);
  assert.doesNotMatch(rustErr(sweepBlock(["invalid", "timeout"])).err, SWEEP_DEFECT);
  assert.doesNotMatch(rustErr(`| M1 | a | killed |\n${sweepBlock(["killed"])}`).err, SWEEP_DEFECT);
});

test("a block that does not parse gets only the block defect", () => {
  const result = rustErr("```mutation-sweep-v1\n[{\n```");
  assert.doesNotMatch(result.err, SWEEP_DEFECT);
  assert.match(result.err, /mutation-sweep-v1 block is not a JSON array/);
});

test("Mutation sweep: not applicable needs a dash and a reason of 20 characters", () => {
  const line = (text) => rustErr(text);
  assert.equal(line("Mutation sweep: not applicable - docs-only tooling change, no Rust logic").status, 0);
  assert.equal(line("- **Mutation sweep:** not applicable \u2014 the diff only renames a test helper").status, 0);
  assert.match(line("Mutation sweep: not applicable - too short").err, SWEEP_DEFECT);
  assert.match(line("Mutation sweep: not applicable").err, SWEEP_DEFECT);
  assert.match(line("Mutation sweep: not applicable because the change is only a rename").err, SWEEP_DEFECT);
  assert.match(line("See Mutation sweep: not applicable - quoted from another body, long enough").err, SWEEP_DEFECT);
});

test("a mutation row with a compile-error verdict is rejected unless marked removed or invalid", () => {
  const rows = (last) => body({ mutation: `| mutation | verdict |\n|---|---|\n| limit 4095 to 4096 | killed |\n${last}\n\n${sweepBlock(["killed"])}` });
  const rejected = run(rows("| `<=` to `<` | compile-error |"), ["--head", HEAD, "--rust"]);
  assert.equal(rejected.status, 1);
  assert.match(rejected.err, /compile-error/);
  for (const note of ["removed", "invalid"]) {
    assert.equal(run(rows(`| \`<=\` to \`<\` | compile-error: ${note} |`), ["--head", HEAD, "--rust"]).status, 0);
  }
});

test("a killed row that only mentions compile-error in its change is not a compile-error row", () => {
  const text = body({ mutation: `| mutation | change | verdict |\n|---|---|---|\n| a | \`x\` to \`y\`, not a compile-error | killed |\n\n${sweepBlock(["killed"])}` });
  assert.equal(run(text, ["--head", HEAD, "--rust"]).status, 0);
});

test("an escaped pipe inside a killed row does not start a compile-error cell", () => {
  const text = body({ mutation: `| mutation | change | verdict |\n|---|---|---|\n| a | \`x \\| compile-error: y\` | killed |\n\n${sweepBlock(["killed"])}` });
  assert.equal(run(text, ["--head", HEAD, "--rust"]).status, 0);
});

test("a compile-error verdict cell is refused whatever its column and unless that cell says removed or invalid", () => {
  const rows = (cell) => body({ mutation: `| mutation | verdict | note |\n|---|---|---|\n| a | killed | x |\n| b | ${cell} | removed from the list |\n\n${sweepBlock(["killed"])}` });
  assert.equal(run(rows("compile-error"), ["--head", HEAD, "--rust"]).status, 1);
  assert.equal(run(rows("compile-error (removed)"), ["--head", HEAD, "--rust"]).status, 0);
});

test("a mutation table of compile-error rows alone has no killed or survived verdict", () => {
  const text = body({ mutation: "| mutation | verdict |\n|---|---|\n| a | compile-error: removed |" });
  const result = run(text, ["--head", HEAD, "--rust"]);
  assert.equal(result.status, 1);
  assert.match(result.err, /no mutation-sweep-v1 block/);
});

test("a body without a Not exercised section is rejected", () => {
  const result = run(body({ notExercised: "" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /Not exercised/);
});

test("an empty Not exercised section is rejected", () => {
  const result = run(body({ notExercised: "## Not exercised\n\n" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /Not exercised/);
});

test("every defect is listed, one per line", () => {
  const result = run(body({ head: OLD_HEAD, summaryHead: OLD_HEAD, tree: null, verdict: "PREFLIGHT ON THE FINAL HEAD: NO (x)", notExercised: "" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.equal(failures(result).length, 5);
});

test("usage errors exit 2", () => {
  assert.equal(run("", []).status, 2);
  assert.equal(run("", ["--head", "zz"]).status, 2);
  assert.equal(spawnSync("node", [SCRIPT, "--head", HEAD], { encoding: "utf8", input: "", timeout: SPAWN_LIMIT_MS }).status, 2);
});

test("an upper-case --head is accepted", () => {
  assert.equal(run(body(), ["--head", HEAD.toUpperCase()]).status, 0);
});

test("a line that only starts with HEAD is not the summary HEAD line", () => {
  const result = run(body({ summaryHead: null, summaryLines: ["HEADER 1234"] }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /HEAD line/);
});

test("a pr-evidence block whose summary has no title line is read by its HEAD line", () => {
  const text = body({ summaryTitle: "ROOT  /work/Iqleb" });
  assert.equal(run(text, ["--head", HEAD]).status, 0);
  const stale = run(body({ summaryTitle: "ROOT  /work/Iqleb", summaryHead: OLD_HEAD }), ["--head", HEAD]);
  assert.equal(stale.status, 1);
  assert.match(stale.err, /summary HEAD/);
});

test("a prose mention of the NO statement is not a verdict", () => {
  const text = body({ verdict: "The line `PREFLIGHT ON THE FINAL HEAD: NO (x)` is rejected.\nPREFLIGHT ON THE FINAL HEAD: yes" });
  assert.equal(run(text, ["--head", HEAD]).status, 0);
});

function labelled(lines) {
  return body().replace(/^- (Base|Head|Tree):.*\n/gm, "").replace("## Evidence\n", `## Evidence\n\n${lines.join("\n")}\n`);
}

test("labels with sha, a parenthetical and backticks are accepted", () => {
  const text = labelled([`- Base sha (origin/main head): \`${BASE}\``, `- Head sha: \`${HEAD}\``, `- Tree sha: \`${TREE}\``]);
  const result = run(text, ["--head", HEAD, "--base", BASE]);
  assert.equal(result.status, 0, result.err);
});

test("plain lines and bold labels are accepted", () => {
  const plain = labelled([`Base: ${BASE}`, `Head: ${HEAD}`, `Tree: ${TREE}`]);
  assert.equal(run(plain, ["--head", HEAD]).status, 0);
  const bold = labelled([`- **Base sha:** ${BASE}`, `- **Head sha:** \`${HEAD}\``, `**Tree**: ${TREE}`]);
  assert.equal(run(bold, ["--head", HEAD]).status, 0);
});

test("a wrong head in backticks is still reported", () => {
  const text = labelled([`- Base sha: ${BASE}`, `- Head sha: \`${OLD_HEAD}\``, `- Tree sha: ${TREE}`]);
  const result = run(text, ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /Evidence Head afa700bb.* is not the PR head/);
});

test("a short sha in backticks is still reported", () => {
  const text = labelled([`- Base sha: ${BASE}`, `- Head sha: \`${HEAD}\``, `- Tree sha: \`${TREE.slice(0, 39)}\``]);
  const result = run(text, ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /Tree is not 40 hex/);
});

test("Closes without a Left undone section is rejected", () => {
  const result = run(body({ leftUndone: "" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /Closes #N without a Left undone/);
});

test("Closes with Left undone none passes, in any case and with a full stop", () => {
  assert.equal(run(body({ leftUndone: "## Left undone\n\nNone." }), ["--head", HEAD]).status, 0);
  assert.equal(run(body({ leftUndone: "## Left undone\n\n**none**" }), ["--head", HEAD]).status, 0);
});

test("Closes with a non-empty Left undone is rejected", () => {
  const result = run(body({ leftUndone: "## Left undone\n\n- criterion 2: #3200" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /use Refs/);
  assert.equal(failures(result).length, 1);
});

test("Fixes and Resolves count as Closes", () => {
  for (const keyword of ["Fixes #1", "resolves #1", "- Closes #1"]) {
    assert.match(run(body({ keyword, leftUndone: "" }), ["--head", HEAD]).err, /Left undone/);
  }
});

test("Refs with Left undone listing issue numbers passes without Closes", () => {
  const text = body({ keyword: "Refs #2927", leftUndone: "## Left undone\n\n- criterion 2: #3200" });
  assert.equal(run(text, ["--head", HEAD]).status, 0);
});

test("Refs without a Left undone section passes", () => {
  assert.equal(run(body({ keyword: "Refs #2927", leftUndone: "" }), ["--head", HEAD]).status, 0);
});

test("a Left undone section that names no issue number is rejected", () => {
  const result = run(body({ keyword: "Refs #2927", leftUndone: "## Left undone\n\ncriterion 2 later" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /names no issue number/);
});

test("an empty Left undone section is rejected", () => {
  const result = run(body({ keyword: "Refs #2927", leftUndone: "## Left undone\n" }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /empty/);
});

test("a prose mention of closing without a number is not a reference, a mid-line Closes #N is", () => {
  assert.equal(run(body({ keyword: "Refs #2927\n\nThis PR closes nothing on its own.", leftUndone: "" }), ["--head", HEAD]).status, 0);
  const result = run(body({ keyword: "This PR closes nothing and Closes #1 is only quoted here", leftUndone: "" }), ["--head", HEAD]);
  assert.deepEqual(failures(result), ["prose would close #1 on merge: reword it or write Closes #1 on its own line"]);
});

test("closingRefs finds the issues GitHub closes for words in prose", () => {
  const text = [
    "Close #4975 and #4976 when the remaining criteria land.",
    "Note that this does not close #4336.",
    "After merge, close #3110 as not planned (option 2).",
  ].join("\n");
  assert.deepEqual(closingRefs(text).map((ref) => ref.number), [4975, 4336, 3110]);
});

test("every keyword form GitHub acts on is a closing reference", () => {
  const words = ["close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved", "Closes:"];
  assert.deepEqual(closingRefs(words.map((word, index) => `x ${word} #${index + 1}`).join("\n")).map((ref) => ref.number), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  assert.deepEqual(closingRefs("prefix #1, hotfix #2, closer #3, refs #4\n"), []);
});

test("a closing keyword inside a code span or fence is not a reference", () => {
  assert.deepEqual(closingRefs("Write `Closes #1` or ``fixes #2`` here.\n```text\nCloses #3\n```\n~~~\nfix #4\n~~~\n"), []);
});

test("a Refs-only body whose prose would close an issue is refused and names it", () => {
  const text = body({ keyword: "Refs #2927", prose: "Close #4975 when the remaining criteria land.", leftUndone: "## Left undone\n\n#4975" });
  const result = run(text, ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.deepEqual(failures(result), ["prose would close #4975 on merge: reword it or write Closes #4975 on its own line"]);
});

test("a closing reference after a code span at the start of a line is refused", () => {
  const text = body({ keyword: "Refs #2927", prose: "- `a.mjs` fixes #12", leftUndone: "## Left undone\n\n#12" });
  assert.deepEqual(failures(run(text, ["--head", HEAD])), ["prose would close #12 on merge: reword it or write Closes #12 on its own line"]);
});

test("only a matching closing fence ends a fence, and a backtick run with a later backtick opens none", () => {
  const text = ["````", "```", "fixes #1", "```", "````", "~~~", "```", "fixes #2", "~~~", "```a``` fixes #3", "this closes #7"].join("\n");
  assert.deepEqual(closingRefs(text).map((ref) => ref.number), [3, 7]);
});

test("a closing keyword after Refs on a keyword line is refused", () => {
  const result = run(body({ keyword: "Refs #8, fixes #9", leftUndone: "" }), ["--head", HEAD]);
  assert.deepEqual(failures(result), ["prose would close #9 on merge: reword it or write Closes #9 on its own line"]);
});

test("Tests changed is required only with --rust", () => {
  const text = body({ testsChanged: "" });
  assert.equal(run(text, ["--head", HEAD]).status, 0);
  const result = run(text, ["--head", HEAD, "--rust"]);
  assert.equal(result.status, 1);
  assert.match(result.err, /Tests changed/);
});

const ISSUE_LESS = [
  "Criterion 3 is unmet.",
  "- criterion 2 was not met",
  "Criterion 4 was re-scoped to the parser only.",
  "criteria 1 and 2 are deferred",
  "Criterion 5 is out of scope here.",
  "Criterion 6 is left for a separate issue.",
  "Criterion 2 is skipped per the orchestrator decision.",
  "Per the orchestrator rule, criterion 3 stays open.",
];

for (const line of ISSUE_LESS) {
  test(`a line without an issue number is rejected: ${line}`, () => {
    const result = run(body({ keyword: "Refs #2927", prose: line }), ["--head", HEAD]);
    assert.equal(result.status, 1);
    assert.match(result.err, /names no issue number/);
    assert.equal(failures(result).length, 1);
  });
}

test("the same lines naming an issue number pass", () => {
  for (const line of ISSUE_LESS) {
    assert.equal(run(body({ keyword: "Refs #2927", prose: `${line} See #3200.` }), ["--head", HEAD]).status, 0, line);
  }
});

test("prose that is not about a criterion, and fenced code, pass", () => {
  const prose = ["The parser is deferred to a lazy path.", "Windows is out of scope for this check.", "```text", "criterion 1 is unmet", "```"].join("\n");
  assert.equal(run(body({ keyword: "Refs #2927", prose }), ["--head", HEAD]).status, 0);
});

test("the Left undone section is not scanned for the phrases", () => {
  const leftUndone = "## Left undone\n\n- criterion 2 is deferred: #3200";
  assert.equal(run(body({ keyword: "Refs #2927", leftUndone }), ["--head", HEAD]).status, 0);
});

test("a criterion line without a deferral phrase passes", () => {
  const prose = "Criterion 2 is met by the new test.";
  assert.equal(run(body({ keyword: "Refs #2927", prose }), ["--head", HEAD]).status, 0);
});

test("a deferral line elsewhere is flagged even when Left undone names an issue", () => {
  const leftUndone = "## Left undone\n\n- criterion 2: #3200";
  const result = run(body({ keyword: "Refs #2927", leftUndone, prose: "Criterion 3 is deferred." }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.equal(failures(result).length, 1);
});

test("a Left undone line that calls a criterion deferred is not scanned, whatever else the section names", () => {
  const leftUndone = "## Left undone\n\n- criterion 2 is deferred\n- criterion 3: #3200";
  assert.equal(run(body({ keyword: "Refs #2927", leftUndone }), ["--head", HEAD]).status, 0);
});

test("a bare decision rule citation for a criterion is flagged", () => {
  const result = run(body({ keyword: "Refs #2927", prose: "Criterion 2 is skipped by the decision rule." }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /names no issue number/);
});

const STALE = "afa700bb3e9e";
const DIGEST_LINE = "Digest (corpus replay): 9f2c4a7e1b3d5f60";
const runLines = (sha, extra = []) => [
  `Run on (differential): ${sha}`,
  `Run on (mutation sweep): ${sha}`,
  `Run on (corpus replay): ${sha}`,
  DIGEST_LINE,
  ...extra,
].join("\n");
const sinceLines = (value) => ["differential", "mutation sweep", "corpus replay"].map((kind) => `Files since (${kind}): ${value}`);

test("runs on the head pass with --runs, whatever the sha length", () => {
  assert.equal(run(body({ runs: runLines(HEAD) }), ["--head", HEAD, "--rust", "--runs"]).status, 0);
  assert.equal(run(body({ runs: runLines(HEAD.slice(0, 12)) }), ["--head", HEAD, "--rust", "--runs"]).status, 0);
  assert.equal(run(body({ runs: runLines(HEAD) }), ["--head", HEAD.slice(0, 12), "--runs"]).status, 0);
});

test("a Run on sha that is not the head with no Files since line is one defect per run kind", () => {
  const result = run(body({ runs: runLines(STALE) }), ["--head", HEAD, "--rust"]);
  assert.equal(result.status, 1);
  assert.deepEqual(failures(result), [
    `stale differential evidence: run on ${STALE}, head is ${HEAD}`,
    `stale mutation sweep evidence: run on ${STALE}, head is ${HEAD}`,
    `stale corpus replay evidence: run on ${STALE}, head is ${HEAD}`,
  ]);
});

test("Files since: none and Files since: n files, reason accept an older Run on sha", () => {
  assert.equal(run(body({ runs: runLines(STALE, sinceLines("none")) }), ["--head", HEAD, "--rust", "--runs"]).status, 0);
  assert.equal(run(body({ runs: runLines(STALE, sinceLines("2 files, docs only")) }), ["--head", HEAD, "--runs"]).status, 0);
});

test("a malformed Files since line is a defect", () => {
  for (const value of ["", "n/a", "3 files", "3 files,", "some files, docs", "xnone", "see none", "nonexistent"]) {
    const result = run(body({ runs: runLines(STALE, sinceLines(value)) }), ["--head", HEAD, "--runs"]);
    assert.equal(result.status, 1, value);
    assert.equal(failures(result).length, 3, value);
    assert.match(result.err, /Files since \(differential\)/);
  }
});

test("a Files since line for another kind does not excuse a stale run", () => {
  const text = runLines(STALE, ["Files since (differential): none", "Files since (mutation sweep): none"]);
  const result = run(body({ runs: text }), ["--head", HEAD, "--runs"]);
  assert.deepEqual(failures(result), [`stale corpus replay evidence: run on ${STALE}, head is ${HEAD}`]);
});

test("a corpus replay without Digest is a defect, with or without --runs", () => {
  const text = runLines(HEAD).replace(DIGEST_LINE, "");
  for (const flags of [["--rust"], ["--runs"]]) {
    const result = run(body({ runs: text }), ["--head", HEAD, ...flags]);
    assert.deepEqual(failures(result), ["no Digest (corpus replay) line with a hex digest"]);
  }
  const short = runLines(HEAD).replace("9f2c4a7e1b3d5f60", "9f2c");
  assert.equal(run(body({ runs: short }), ["--head", HEAD, "--runs"]).status, 1);
});

test("a Run on value that is not a sha is a defect", () => {
  const result = run(body({ runs: runLines("main") }), ["--head", HEAD, "--runs"]);
  assert.equal(failures(result).length, 3);
  assert.match(result.err, /Run on \(differential\) is not 8 to 40 hex digits: main/);
});

test("--runs wants a Run on line or not applicable for each run kind", () => {
  const result = run(body(), ["--head", HEAD, "--runs"]);
  assert.equal(result.status, 1);
  assert.equal(failures(result).length, 3);
  assert.match(result.err, /no Run on \(mutation sweep\) line/);
  const text = "Differential: not applicable\nMutation sweep: **not applicable**\nCorpus replay: not applicable";
  assert.equal(run(body({ runs: text }), ["--head", HEAD, "--runs"]).status, 0);
});

test("a body with no Run on lines passes without --runs, which keeps older bodies green", () => {
  assert.equal(run(body(), ["--head", HEAD, "--rust"]).status, 0);
  assert.equal(run(body(), ["--head", HEAD]).status, 0);
  assert.equal(run(body({ runs: runLines(STALE) }), ["--head", HEAD]).status, 0);
});

test("a Run on label may be bold, listed, or carry a backticked sha", () => {
  const text = [`- **Run on (differential):** \`${HEAD}\``, `> Run on (mutation sweep): ${HEAD}`, `* Run on (corpus replay): ${HEAD}`, `- Digest (corpus replay): \`9f2c4a7e1b3d5f60\``].join("\n");
  assert.equal(run(body({ runs: text }), ["--head", HEAD, "--runs"]).status, 0);
});

test("--rust and --files with any .rs path want a non-empty Where else section", () => {
  assert.match(run(body({ whereElse: "" }), ["--head", HEAD, "--rust"]).err, /no non-empty Where else section/);
  assert.match(run(body({ whereElse: "## Where else\n\n" }), ["--head", HEAD, "--rust"]).err, /no non-empty Where else section/);
  assert.equal(run(body(), ["--head", HEAD, "--rust"]).status, 0);
  assert.match(withFiles(["xtask/src/main.rs"], body({ whereElse: "" })).err, /no non-empty Where else section/);
  assert.equal(withFiles(["xtask/src/main.rs"], body()).status, 0);
  assert.doesNotMatch(withFiles(["docs/a.md"], body({ whereElse: "", mutation: "", testsChanged: "" })).err, /Where else/);
});

test("--readers wants a non-empty Where else section", () => {
  assert.match(run(body({ whereElse: "" }), ["--head", HEAD, "--readers"]).err, /Where else/);
  assert.match(run(body({ whereElse: "## Where else\n\n" }), ["--head", HEAD, "--readers"]).err, /Where else/);
  assert.equal(run(body({ prose: "## Where else\n\nThe ORC and Avro readers share no code with this path." }), ["--head", HEAD, "--readers"]).status, 0);
  assert.equal(run(body(), ["--head", HEAD]).status, 0);
});

test("a test step printed with the build and run split and its slowest binaries is still accepted", () => {
  const summaryLines = [
    "PASS  fmt  (4.8s)",
    "PASS  test  (1104.0s: build 312.4s, run 791.6s)",
    "      slowest: integration 700.2 s",
    "      slowest: sqlite 90.0 s",
    "      slowest: iqleb_core/integration 182.2 s",
    "      slowest: iqleb_cli/integration 141.6 s",
    "SKIP  msrv  — opt-in; pass --msrv",
  ];
  assert.equal(run(body({ summaryLines }), ["--head", HEAD, "--rust"]).status, 0);
});

test("Files since: none may be followed by free text", () => {
  for (const value of ["none of this PR's hunks; merged origin/main changed other code only", "none: docs only", "None.", "none; checked"]) {
    assert.equal(run(body({ runs: runLines(STALE, sinceLines(value)) }), ["--head", HEAD, "--runs"]).status, 0, value);
  }
});

test("a Run on sha of 8 hex digits is accepted and 7 is not; --head keeps 12", () => {
  assert.equal(run(body({ runs: runLines(HEAD.slice(0, 8)) }), ["--head", HEAD, "--runs"]).status, 0);
  const short = run(body({ runs: runLines(HEAD.slice(0, 7)) }), ["--head", HEAD, "--runs"]);
  assert.match(short.err, /Run on \(differential\) is not 8 to 40 hex digits/);
  assert.equal(run(body(), ["--head", HEAD.slice(0, 8)]).status, 2);
});

test("a Run on line with no kind is one defect, not one per kind", () => {
  for (const line of [`Run on: ${HEAD.slice(0, 8)}`, `- **Run on:** \`${HEAD}\``]) {
    const result = run(body({ runs: line }), ["--head", HEAD, "--runs"]);
    assert.deepEqual(failures(result), ["Run on line has no (differential|mutation sweep|corpus replay) kind"]);
  }
  assert.equal(run(body({ runs: `Run on: ${HEAD}` }), ["--head", HEAD, "--rust"]).status, 0);
  assert.equal(run(body({ runs: `Run on: ${HEAD}` }), ["--head", HEAD]).status, 0);
});

test("a kind-less Run on line does not hide a kind that is missing", () => {
  const text = [`Run on: ${HEAD}`, `Run on (differential): ${HEAD}`].join("\n");
  const result = run(body({ runs: text }), ["--head", HEAD, "--runs"]);
  assert.deepEqual(failures(result), ["no Run on (mutation sweep) line (or a \"mutation sweep: not applicable\" line)", "no Run on (corpus replay) line (or a \"corpus replay: not applicable\" line)"]);
});

test("a Run on line with neither a colon nor a kind is not the kind-less defect", () => {
  const result = run(body({ runs: `Run on ${HEAD}` }), ["--head", HEAD, "--runs"]);
  assert.equal(failures(result).length, 3);
  assert.match(result.err, /no Run on \(differential\) line/);
});

function withFiles(paths, text, args = []) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pr-body-files-"));
  try {
    const file = path.join(dir, "files.txt");
    fs.writeFileSync(file, paths.join("\n"));
    return run(text, ["--head", HEAD, "--files", file, ...args]);
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
}

test("--files with a reader path implies --rust, --runs and --readers", () => {
  const result = withFiles(["core/src/read/orc.rs", "docs/a.md"], body({ whereElse: "" }));
  assert.equal(result.status, 1);
  assert.match(result.err, /no Run on \(differential\) line/);
  assert.match(result.err, /no Run on \(mutation sweep\) line/);
  assert.match(result.err, /Where else/);
  assert.match(withFiles(["core/src/read/orc.rs"], body({ mutation: "" })).err, /no mutation-sweep-v1 block/);
});

test("--files core/src/read.rs is a reader path and core/src/reader.rs is not", () => {
  assert.equal(flagsFromFiles("", ["core/src/read.rs"]).readers, true);
  assert.equal(flagsFromFiles("", ["core/src/reader.rs"]).readers, false);
  assert.equal(flagsFromFiles("", ["core/src/reader.rs"]).rust, true);
});

test("--files under iqleb-image/src is a reader path; core/src outside read is not", () => {
  assert.equal(flagsFromFiles("", ["iqleb-image/src/decode/a.rs"]).readers, true);
  const core = flagsFromFiles("", ["core/src/convert/a.rs"]);
  assert.deepEqual([core.rust, core.runs, core.readers], [true, true, false]);
});

test("--files with only tooling Rust paths implies --rust and not --runs", () => {
  const ok = withFiles(["xtask/src/main.rs", "scripts/ci/a.mjs"], body());
  assert.equal(ok.status, 0, ok.err);
  assert.match(withFiles(["xtask/src/main.rs"], body({ mutation: "" })).err, /no mutation-sweep-v1 block/);
  assert.match(withFiles(["xtask/src/main.rs"], body({ testsChanged: "" })).err, /Tests changed/);
});

test("--files with no Rust, core or image path implies nothing", () => {
  const text = body({ mutation: "", testsChanged: "" });
  assert.equal(withFiles(["docs/a.md", "core/Cargo.toml", "core/srcs/x.txt", "core/tests/read/a.rs.txt"], text).status, 0);
  assert.equal(withFiles([], text).status, 0);
});

test("--files paths with Windows separators and blank lines are read", () => {
  assert.match(withFiles(["", "core\\src\\read\\orc.rs"], body({ whereElse: "" })).err, /Where else/);
  assert.match(withFiles(["core/src/read/orc.rs\r", "docs/a.md\r"], body({ mutation: "" })).err, /no mutation-sweep-v1 block/);
});

test("a MOVE PROOF: IDENTICAL line stops --files from implying --rust, --runs and --readers", () => {
  const moved = body({ prose: "MOVE PROOF: IDENTICAL (units 3 -> 3, rewrapped 0, fns 3 -> 3, tests 1 -> 1)", mutation: "", testsChanged: "" });
  const result = withFiles(["iqleb-image/src/decode/a.rs", "core/src/read/b.rs"], moved);
  assert.doesNotMatch(result.err, /Run on|Where else|mutation table|Tests changed/);
});

test("a MOVE PROOF: DIFFERENT line or a quoted IDENTICAL still implies every flag", () => {
  for (const prose of ["MOVE PROOF: DIFFERENT (only-old 1)", "see MOVE PROOF: IDENTICAL above"]) {
    const err = withFiles(["iqleb-image/src/decode/a.rs"], body({ prose, mutation: "", whereElse: "" })).err;
    assert.match(err, /no Run on/);
    assert.match(err, /Where else/);
    assert.match(err, /no mutation-sweep-v1 block/);
  }
});

test("an explicit flag still applies when --files implies less", () => {
  assert.match(withFiles(["docs/a.md"], body(), ["--runs"]).err, /no Run on \(differential\)/);
  assert.match(withFiles(["docs/a.md"], body({ mutation: "" }), ["--rust"]).err, /no mutation-sweep-v1 block/);
  assert.match(withFiles(["docs/a.md"], body({ whereElse: "" }), ["--readers"]).err, /Where else/);
  const moved = body({ prose: "MOVE PROOF: IDENTICAL (units 1 -> 1)", whereElse: "" });
  assert.match(withFiles(["iqleb-image/src/a.rs"], moved, ["--runs"]).err, /no Run on/);
  assert.match(withFiles(["iqleb-image/src/a.rs"], moved, ["--readers"]).err, /Where else/);
  assert.match(withFiles(["iqleb-image/src/a.rs"], body({ prose: "MOVE PROOF: IDENTICAL (units 1 -> 1)", mutation: "" }), ["--rust"]).err, /no mutation-sweep-v1 block/);
});

test("--files - reads the paths from stdin and both from stdin is a usage error", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pr-body-files-"));
  try {
    const file = path.join(dir, "body.md");
    fs.writeFileSync(file, body({ whereElse: "" }));
    const result = spawnSync("node", [SCRIPT, "--body", file, "--head", HEAD, "--files", "-"], { input: "core/src/read/a.rs\n", encoding: "utf8", timeout: SPAWN_LIMIT_MS });
    assert.match(result.stderr, /Where else/);
    assert.equal(run(body(), ["--head", HEAD, "--files", "-"]).status, 2);
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
});

function makeTree(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pr-body-root-"));
  for (const [relPath, content] of Object.entries(files)) {
    const abs = path.join(dir, relPath);
    fs.mkdirSync(path.dirname(abs), { recursive: true });
    fs.writeFileSync(abs, content);
  }
  spawnSync("git", ["init", "-q"], { cwd: dir });
  spawnSync("git", ["add", "-A"], { cwd: dir });
  spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "t"], { cwd: dir });
  return dir;
}

function whereElse(section, files, extra = []) {
  const root = makeTree(files);
  return run(body({ prose: `## Where else\n\n${section}\n` }), ["--head", HEAD, "--root", root, ...extra]);
}

test("a Where else section names levels.rs and page_body_agrees that the tree lacks", () => {
  const root = makeTree({
    "core/src/read/parquet_guard/pages.rs": "fn check_page_memory() {}\nfn max_expansion() {}\nfn validate_page() {}\n",
    "core/src/read/parquet_guard/page_header.rs": "fn parse() {}\n",
    "core/src/lib.rs": "mod parquet_guard;\nfn inflate() {}\n",
  });
  const text = fs.readFileSync(path.join(import.meta.dirname, "fixtures", "body-with-missing-names.txt"), "utf8");
  const result = run(text, ["--head", "d46f4761bd5b84805eaaa7898f3244fa901f6c66", "--root", root]);
  const lines = failures(result);
  assert.ok(lines.includes("Where else names 'levels.rs' which is not in the tree"), result.err);
  assert.ok(lines.includes("Where else names 'page_body_agrees' which is not in the tree"), result.err);
  assert.equal(lines.filter((line) => line.startsWith("Where else")).length, 2, result.err);
});

test("a Where else path that does not exist is a defect and one that exists is not", () => {
  const missing = whereElse("- `core/src/read/nope.rs` was searched.", { "a.txt": "x\n" });
  assert.equal(missing.status, 1);
  assert.match(missing.err, /Where else path 'core\/src\/read\/nope\.rs' does not exist/);
  assert.doesNotMatch(whereElse("- `core/src/read/nope.rs` was searched.", { "core/src/read/nope.rs": "x\n" }).err, /Where else/);
});

test("a Where else path with a line number needs that many lines", () => {
  const files = { "src/a.rs": "one\ntwo\nthree\n" };
  assert.doesNotMatch(whereElse("- `src/a.rs:3`", files).err, /Where else/);
  assert.match(whereElse("- `src/a.rs:4`", files).err, /Where else path 'src\/a\.rs:4' has only 3 lines/);
});

test("a Where else identifier, Type::name or file name must be in the tree", () => {
  const files = { "src/a.rs": "struct Reader;\nfn read_page() { Reader::open(); }\n", "src/b/levels.rs": "x\n" };
  assert.doesNotMatch(whereElse("- `read_page` `Reader::open` `levels.rs`", files).err, /Where else/);
  assert.match(whereElse("- `read_pages`", files).err, /Where else names 'read_pages' which is not in the tree/);
  assert.match(whereElse("- `Reader::close`", files).err, /Where else names 'Reader::close' which is not in the tree/);
  assert.match(whereElse("- `level.rs`", files).err, /Where else names 'level\.rs' which is not in the tree/);
  assert.match(whereElse("- `elevels.rs`", files).err, /Where else names 'elevels\.rs' which is not in the tree/);
});

test("a Where else token in a fence, a glob or with spaces, and tokens outside the section, are not checked", () => {
  const text = body({
    prose: "A stray `missing_fn` and `core/nope.rs` outside.\n\n## Where else\n\n```sh\n`missing_fn` `core/nope.rs`\n```\n\n- `core/read/*.rs` `cargo run -q` `MAX_PAGE` `x/<y>.rs`\n",
  });
  const result = run(text, ["--head", HEAD, "--root", makeTree({ "a.txt": "x\n" })]);
  assert.doesNotMatch(result.err, /Where else (names|path)/);
});

test("--root defaults to the current directory and a root that is not a git work tree is a usage error", () => {
  const name = ["absent", "from", "tree", "3506"].join("_");
  const text = body({ prose: `## Where else\n\n- \`${name}\`\n` });
  assert.match(run(text, ["--head", HEAD]).err, new RegExp(`Where else names '${name}'`));
  const bare = fs.mkdtempSync(path.join(os.tmpdir(), "pr-body-bare-"));
  const result = run(text, ["--head", HEAD, "--root", bare]);
  assert.equal(result.status, 2);
});

test("a Where else path that the PR adds but has not committed passes", () => {
  const root = makeTree({ "a.txt": "x\n" });
  fs.writeFileSync(path.join(root, "new_reader.rs"), "fn a() {}\n");
  const result = run(body({ prose: "## Where else\n\n- `new_reader.rs` and `./new_reader.rs`\n" }), ["--head", HEAD, "--root", root]);
  assert.doesNotMatch(result.err, /Where else/);
});

test("a Where else name is matched as a whole word and a file name as a whole segment", () => {
  const files = { "src/a.rs": "fn read_page() {}\n", "src/sublevels.rs": "x\n", "top.rs": "x\n", ".gitignore": "ignored.rs\n" };
  const root = makeTree(files);
  fs.writeFileSync(path.join(root, "ignored.rs"), "x\n");
  const result = run(body({ prose: "## Where else\n\n- `read_pag` `levels.rs` `top.rs` `ignored.rs`\n" }), ["--head", HEAD, "--root", root]);
  assert.deepEqual(failures(result).filter((line) => line.startsWith("Where else")).sort(), ["Where else names 'ignored.rs' which is not in the tree", "Where else names 'levels.rs' which is not in the tree", "Where else names 'read_pag' which is not in the tree"]);
});

test("a Where else token named twice is one defect", () => {
  const result = whereElse("- `gone_fn` and `gone_fn` and `a/gone.rs` and `a/gone.rs`", { "a.txt": "x\n" });
  assert.equal(failures(result).filter((line) => line.startsWith("Where else")).length, 2, result.err);
});

test("a Where else path that resolves outside --root is refused without being read", () => {
  const root = makeTree({ "a.txt": "x\n" });
  const secret = `${root}-secret.txt`;
  fs.writeFileSync(secret, "1\n2\n3\n");
  const absolute = secret.replace(/^[A-Za-z]:/, "").replaceAll("\\", "/");
  const result = run(body({ prose: `## Where else\n\n- \`../${path.basename(secret)}:9\` \`${absolute}\`\n` }), ["--head", HEAD, "--root", root]);
  fs.rmSync(secret);
  const lines = failures(result).filter((line) => line.startsWith("Where else"));
  assert.equal(lines.length, 2, result.err);
  assert.ok(lines.every((line) => line.endsWith("is outside the repository")), result.err);
});

test("a crate-relative Where else path is matched in --root, not in the current directory", () => {
  const files = { "a/unique_dir_3506/mod.rs": "x\n" };
  assert.doesNotMatch(whereElse("- `unique_dir_3506/mod.rs`", files).err, /Where else/);
  assert.match(whereElse("- `unique_dir_3506/mod.rs`", { "a.txt": "x\n" }).err, /Where else path 'unique_dir_3506\/mod\.rs' does not exist/);
});

test("without --root the current directory is the root", () => {
  const result = run(body({ prose: "## Where else\n\n- `scripts/ci/path-claims.mjs`\n" }), ["--head", HEAD]);
  assert.doesNotMatch(result.err, /Where else/);
});

test("an identifier of another project is named in plain text, not in backticks", () => {
  const external = ["repetition", "type", "3506"].join("_");
  const files = { "a.txt": "x\n" };
  assert.match(whereElse(`- the thrift field \`${external}\``, files).err, new RegExp(`Where else names '${external}'`));
  assert.doesNotMatch(whereElse(`- the thrift field ${external}`, files).err, /Where else/);
});

test("a Where else name of Type::name may have digits and the type starts with a capital", () => {
  const files = { "a.txt": "x\n" };
  assert.match(whereElse("- `Reader::open2`", files).err, /Where else names 'Reader::open2' which is not in the tree/);
  assert.doesNotMatch(whereElse("- `foo_mod::gone_fn`", files).err, /Where else/);
});

test("a Where else symlink that points outside --root is refused without being read", () => {
  const root = makeTree({ "a.txt": "x\n" });
  const outside = `${root}-out`;
  fs.mkdirSync(path.join(outside, "dir"), { recursive: true });
  fs.writeFileSync(path.join(outside, "secret.txt"), "1\n2\n3\n4\n5\n6\n");
  fs.writeFileSync(path.join(outside, "dir", "x.rs"), "1\n2\n3\n4\n5\n6\n");
  fs.symlinkSync(path.join(outside, "secret.txt"), path.join(root, "s.txt"));
  fs.symlinkSync(path.join(outside, "dir"), path.join(root, "link_dir"));
  fs.symlinkSync(path.join(outside, "nowhere.rs"), path.join(root, "dangling.rs"));
  const result = run(body({ prose: "## Where else\n\n- `./s.txt:9` `./link_dir/x.rs` `./dangling.rs`\n" }), ["--head", HEAD, "--root", root]);
  fs.rmSync(outside, { recursive: true });
  const lines = failures(result).filter((line) => line.startsWith("Where else"));
  assert.deepEqual(lines.sort(), ["Where else path './dangling.rs' does not exist", "Where else path './link_dir/x.rs' is outside the repository", "Where else path './s.txt:9' is outside the repository"]);
});

test("a --root given through a symlink is the same tree", () => {
  const root = makeTree({ "core/src/a.rs": "one\ntwo\n" });
  const link = `${root}-link`;
  fs.symlinkSync(root, link);
  const result = run(body({ prose: "## Where else\n\n- `core/src/a.rs:2` `./core/src/a.rs`\n" }), ["--head", HEAD, "--root", link]);
  fs.rmSync(link);
  assert.doesNotMatch(result.err, /Where else/);
});

test("a body about a withheld issue is refused when it holds a figure", () => {
  const result = run(body({ prose: "Fixes the reader (details withheld, see SECURITY.md).\nPeak was 4 GB." }), ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /withheld: line \d+: Peak was 4 GB\./);
});

test("a generic body about a withheld issue and a figure without the marker pass", () => {
  assert.equal(run(body({ prose: "Fixes the reader (details withheld, see SECURITY.md)." }), ["--head", HEAD]).status, 0);
  assert.equal(run(body({ prose: "Peak was 4 GB." }), ["--head", HEAD]).status, 0);
});

const FOOTER = "\n\n---\n_Generated by [Claude Code](https://claude.ai/code/session_01ExamplePlaceholder00)_\n";
const SESSION_URL = "https://claude.ai/code/session_01ExamplePlaceholder00";

test("tool attribution in the author-written text is refused", () => {
  for (const line of ["Co-authored-by: Claude <noreply@anthropic.com>", "Claude-Session: https://example.test/x", "Generated with [Claude Code](https://claude.ai/code)", "generated by Codex", "- see https://claude.ai/code/session_01Abc"]) {
    const result = run(body({ prose: line }), ["--head", HEAD]);
    assert.equal(result.status, 1, line);
    assert.match(result.err, /carries tool attribution or a session link/, line);
  }
});

test("the same text in a trailing appended footer is accepted", () => {
  assert.equal(run(body() + FOOTER, ["--head", HEAD]).status, 0);
  assert.equal(run(body() + `\n${SESSION_URL}` + FOOTER, ["--head", HEAD]).status, 0);
  assert.equal(run(body() + FOOTER + "\n\n", ["--head", HEAD]).status, 0);
});

test("a footer that is not the last block does not hide attribution", () => {
  const result = run(body() + FOOTER + "\nGenerated with Claude Code\n", ["--head", HEAD]);
  assert.equal(result.status, 1);
  assert.match(result.err, /carries tool attribution/);
  const two = run(body({ prose: `${SESSION_URL}` }) + FOOTER, ["--head", HEAD]);
  assert.equal(two.status, 1);
});

test("a bare session URL before a rule that is not followed by an italic link line stays author text", () => {
  const result = run(body() + `\n${SESSION_URL}\n\n---\nplain closing text\n`, ["--head", HEAD]);
  assert.equal(result.status, 1);
});

test("ordinary mentions of the words claude or generated pass", () => {
  assert.equal(run(body({ prose: "The generated file was regenerated; see the claude skill docs." }), ["--head", HEAD]).status, 0);
});

test("a trailing bare session URL is the appended footer, with or without a rule", () => {
  assert.equal(run(body() + `\n${SESSION_URL}\n`, ["--head", HEAD]).status, 0);
  assert.equal(run(body() + `\n${SESSION_URL}\n\n\n`, ["--head", HEAD]).status, 0);
});

test("a session URL in the middle of the body or a co-authored-by line stays a defect beside a footer", () => {
  assert.equal(run(body({ prose: SESSION_URL }) + `\n${SESSION_URL}\n`, ["--head", HEAD]).status, 1);
  assert.equal(run(body({ prose: "Co-authored-by: Codex <x@y.z>" }) + `\n${SESSION_URL}\n`, ["--head", HEAD]).status, 1);
});

function gitTree(files, subjects) {
  const dir = makeTree(files);
  for (const subject of subjects) spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", subject], { cwd: dir });
  return dir;
}

function whereElseRefs(section, files = { "docs/changes/issue-7.md": "# x\n" }, subjects = ["start (#10)"], extraProse = "") {
  const root = gitTree({ "a.txt": "alpha\n", ...files }, subjects);
  return run(body({ prose: `${extraProse}## Where else\n\n${section}\n` }), ["--head", HEAD, "--root", root]);
}

test("a Where else #N above the highest number in the git log is a finding", () => {
  const result = whereElseRefs("Same defect as #999.");
  assert.equal(result.status, 1);
  assert.match(result.err, /Where else: issue #999 is above the highest number in the git log \(#10\)/);
});

test("a Where else #N below the highest number that no source names is a REVIEW line and does not fail", () => {
  const result = whereElseRefs("Same defect as #5.");
  assert.equal(result.status, 0, result.err);
  assert.match(result.err, /REVIEW Where else: issue #5 /);
});

test("a Where else #N named in the git log, in docs/changes or in a committed doc is silent", () => {
  const result = whereElseRefs("#10 #11 #7 #13", { "docs/changes/issue-7.md": "# x\n", "docs/o.md": "# o\n\n#13\n" }, ["start (#10)", "x\n\nRefs #11"]);
  assert.equal(result.status, 0, result.err);
  assert.doesNotMatch(result.err, /#1[0-3]|#7/);
});

test("a #N outside the Where else section is not checked", () => {
  const result = whereElseRefs("none", undefined, undefined, "Follow-up #999 is filed.\n\n");
  assert.equal(result.status, 0, result.err);
  assert.doesNotMatch(result.err, /#999/);
});

test('a Where else see "<heading>" naming a missing heading is a finding; a present heading is silent', () => {
  const missing = whereElseRefs('Siblings: see "Nowhere" below.');
  assert.equal(missing.status, 1);
  assert.match(missing.err, /Where else 'see "Nowhere"' names no heading in the PR body/);
  assert.equal(whereElseRefs('Siblings: see "Not exercised" below.').status, 0);
});

const TEMPLATE = fs.readFileSync(path.resolve(import.meta.dirname, "fixtures/pr-template-4945.txt"), "utf8");
const PR_EVIDENCE = [
  "### Evidence",
  `- Base: ${BASE} (origin/main, merged: yes)`,
  `- Head: ${HEAD}`,
  `- Tree: ${TREE}`,
  "- Branch: feature/issue-4945-pr-template",
  "- Working tree clean: yes",
  "- Host: Linux 6.18.44-fc-v139, 4 CPUs, euid 0",
  "",
  "```text",
  SUMMARY_TITLE,
  "ROOT  /work/Iqleb",
  `HEAD  ${HEAD}`,
  "PASS  fmt  (4.8s)",
  "PASS  test  (988.8s)",
  "```",
  "",
  "PREFLIGHT ON THE FINAL HEAD: yes",
].join("\n");
const SWEEP_NOT_APPLICABLE_LINE = "Mutation sweep: not applicable - the diff adds no branch a sweep could mutate";

function filledTemplate({ evidence = PR_EVIDENCE, whereElse = "", tests = "", runs = [] } = {}) {
  const put = (text, heading, added) => (added === "" ? text : text.replace(`${heading}\n`, `${heading}\n\n${added}\n`));
  let text = TEMPLATE.replace("#<n>", "#4945");
  text = put(text, "## Where else", whereElse);
  text = put(text, "## Tests (failing before, mutation table)", tests);
  text = text.replace("\n## Not exercised\n", `\n${[evidence, ...runs].join("\n")}\n\n## Not exercised\n\nWindows and macOS.\n`);
  return text;
}

test("the PR template with the pr-evidence output pasted and Not exercised written passes", () => {
  const result = run(filledTemplate(), ["--head", HEAD, "--base", BASE]);
  assert.equal(result.status, 0, result.err);
  assert.equal(result.out, "pr-body-check: ok\n");
});

test("the filled PR template passes with --rust once Where else and the sweep line are written", () => {
  const text = filledTemplate({ whereElse: "none, because no other reader shares this path.", tests: SWEEP_NOT_APPLICABLE_LINE });
  const result = run(text, ["--head", HEAD, "--base", BASE, "--rust"]);
  assert.equal(result.status, 0, result.err);
});

test("the filled PR template passes as a reader PR with run lines or not-applicable lines", () => {
  const args = ["--head", HEAD, "--base", BASE, "--rust", "--runs", "--readers"];
  const whereElse = "none, because no other reader shares this path.";
  const withRuns = filledTemplate({ whereElse, tests: SWEEP_NOT_APPLICABLE_LINE, runs: runLines(HEAD).split("\n").map((line) => `- ${line}`) });
  assert.equal(run(withRuns, args).status, 0, run(withRuns, args).err);
  const without = filledTemplate({ whereElse, tests: SWEEP_NOT_APPLICABLE_LINE, runs: ["Differential: not applicable", "Mutation sweep: not applicable", "Corpus replay: not applicable"] });
  assert.equal(run(without, args).status, 0, run(without, args).err);
});

test("the filled PR template passes with Refs and a numbered Left undone", () => {
  const text = filledTemplate().replace("Closes #4945", "Refs #4945").replace("## Left undone\n\nnone", "## Left undone\n\n#5000");
  assert.equal(run(text, ["--head", HEAD, "--base", BASE]).status, 0);
});

test("no placeholder of the unfilled PR template is read as a value", () => {
  const result = run(TEMPLATE, ["--head", HEAD, "--rust", "--runs", "--readers"]);
  assert.equal(result.status, 1);
  assert.deepEqual(failures(result), [
    "no Head: line in the Evidence block",
    "Tree is missing",
    "Base is missing",
    "no preflight summary block (`=== preflight summary` or a `HEAD <sha>` line)",
    'no mutation-sweep-v1 block with a killed, survived or timeout entry and no "Mutation sweep: not applicable - <reason of at least 20 characters>" line',
    ...RUN_KINDS.map((kind) => `no Run on (${kind}) line (or a "${kind}: not applicable" line)`),
    "no non-empty Where else section (name the sibling readers and writers searched for the same defect)",
    "no non-empty Not exercised section",
  ]);
});

test("the PR template has every heading and names every evidence field the check reads", () => {
  const headings = ["Left undone", "Root cause", "Change", "Where else", "Tests (failing before, mutation table)", "Tests changed", "Evidence", "Not exercised"];
  assert.deepEqual(TEMPLATE.match(/^## .+$/gm), headings.map((heading) => `## ${heading}`));
  assert.match(TEMPLATE, /^Closes #<n>\n/);
  assert.match(TEMPLATE, /Refs #<n>/);
  const fields = ["`Base:`", "`Head:`", "`Tree:`", "`=== preflight summary`", "`HEAD`", "`PREFLIGHT ON THE FINAL HEAD:`", "Run on (<kind>)", "Files since (<kind>)", "Digest (corpus replay)", "`<Kind>: not applicable`", "`mutation-sweep-v1`", "`not applicable - `", ...RUN_KINDS];
  for (const name of fields) assert.ok(TEMPLATE.includes(name), name);
});

function baseRepo(prFile) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pr-body-base-"));
  const git = (...args) => spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: dir, encoding: "utf8" }).stdout.trim();
  const commit = (file, text) => {
    fs.writeFileSync(path.join(dir, file), text);
    git("add", "-A");
    git("commit", "-q", "-m", file);
    return git("rev-parse", "HEAD");
  };
  git("init", "-q");
  fs.writeFileSync(path.join(dir, "a.txt"), "alpha\n");
  const start = commit("b.txt", "b0\n");
  const side = commit("b.txt", "b1\n");
  const base = commit("c.txt", "c\n");
  git("checkout", "-q", start);
  const head = commit(prFile, "pr\n");
  git("checkout", "-q", base);
  const files = path.join(dir, ".git", "pr-files.txt");
  fs.writeFileSync(files, `${prFile}\n`);
  return { dir, start, side, base, head, files };
}

function staleBase(repo, { evidence = repo.start, prose = "" } = {}) {
  return run(body({ head: repo.head, base: evidence, prose }), ["--head", repo.head, "--base", repo.base, "--root", repo.dir, "--files", repo.files]);
}

const lag = (overlap, passed) => `- Base lag: 2 commits, ${overlap} overlapping files (.rs or manifest overlap: no; merge-check passed: ${passed})`;

test("an Evidence Base the head descends from, with no path shared with the incoming range, is tolerated", () => {
  const repo = baseRepo("pr.txt");
  const result = staleBase(repo);
  assert.equal(result.status, 0, result.err);
  assert.equal(result.out, "pr-body-check: ok\n");
  assert.equal(result.err, `Evidence Base ${repo.start} is not ${repo.base}: tolerated (head descends from it; ${repo.start}..${repo.base} changes 2 paths, none of the PR's 1)\n`);
});

test("an Evidence Base whose incoming range changes a PR path is a defect that names the overlap", () => {
  const repo = baseRepo("b.txt");
  const result = staleBase(repo);
  assert.equal(result.status, 1);
  assert.deepEqual(failures(result), [`Evidence Base ${repo.start} is not ${repo.base}: not tolerated (${repo.start}..${repo.base} changes 1 of the PR's paths: b.txt; no Base lag line with 0 overlapping files or merge-check passed: yes)`]);
});

test("an Evidence Base the head does not descend from is a defect even with a Base lag line", () => {
  const repo = baseRepo("pr.txt");
  const result = staleBase(repo, { evidence: repo.side, prose: lag(0, "yes") });
  assert.equal(result.status, 1);
  assert.deepEqual(failures(result), [`Evidence Base ${repo.side} is not ${repo.base}: not tolerated (head ${repo.head} does not descend from ${repo.side})`]);
});

test("an Evidence Base that is not a commit in the root is a defect", () => {
  const repo = baseRepo("pr.txt");
  const result = staleBase(repo, { evidence: BASE });
  assert.deepEqual(failures(result), [`Evidence Base ${BASE} is not ${repo.base}: not tolerated (${BASE} is not a commit in ${repo.dir})`]);
});

test("a single Base lag line with 0 overlapping files or merge-check passed: yes tolerates an overlap", () => {
  const repo = baseRepo("b.txt");
  for (const prose of [lag(0, "no"), lag(1, "yes"), `${lag(0, "no")}\n  ${lag(1, "no")}`]) {
    const result = staleBase(repo, { prose });
    assert.equal(result.status, 0, result.err);
    assert.equal(result.err, `Evidence Base ${repo.start} is not ${repo.base}: tolerated (head descends from it; the Base lag line has 0 overlapping files or merge-check passed: yes)\n`);
  }
});

test("a Base lag line with an overlap and no passing merge-check, repeated or malformed tolerates nothing", () => {
  const repo = baseRepo("b.txt");
  for (const prose of [lag(1, "no"), `${lag(0, "no")}\n${lag(0, "no")}`, `${lag(0, "maybe")}`, `${lag(0, "no")} `, ` ${lag(0, "no")}`, lag(0, "no; merge-check passed: yes")]) {
    const result = staleBase(repo, { prose });
    assert.equal(result.status, 1, prose);
    assert.match(result.err, /: not tolerated \(/, prose);
  }
});

test("without --files the PR paths come from git diff <base>...<head> in the root", () => {
  const repo = baseRepo("b.txt");
  const result = run(body({ head: repo.head, base: repo.start }), ["--head", repo.head, "--base", repo.base, "--root", repo.dir]);
  assert.equal(result.status, 1);
  assert.match(result.err, /changes 1 of the PR's paths: b\.txt;/);
});

test("with evidence off, a body awaiting its evidence passes and keeps every other check", () => {
  const pending = body({ head: null, tree: null, base: null, summaryTitle: null, verdict: "", mutation: sweepBlock(["not run"]) });
  assert.deepEqual(check(pending, { head: HEAD, base: BASE, rust: true, evidence: false }), []);
  assert.deepEqual(check(pending.replace("## Not exercised\n\nWindows and macOS.", ""), { head: HEAD, base: BASE, rust: true, evidence: false }), ["no non-empty Not exercised section"]);
  const landed = check(pending, { head: HEAD, base: BASE, rust: true });
  assert.ok(landed.includes("no Head: line in the Evidence block"), landed.join("\n"));
  assert.ok(landed.some((defect) => defect.startsWith("mutation M1: verdict is not run")), landed.join("\n"));
});

test("--pending skips the Evidence block still to come and keeps every other rule", () => {
  const before = body({ head: "f".repeat(40), summaryHead: "f".repeat(40) });
  assert.match(run(before, ["--head", HEAD]).err, /Evidence Head/);
  assert.equal(run(before, ["--head", HEAD, "--pending"]).status, 0);
  const bare = body({ head: "f".repeat(40), summaryHead: "f".repeat(40), notExercised: "" });
  assert.deepEqual(failures(run(bare, ["--head", HEAD, "--pending"])), ["no non-empty Not exercised section"]);
});
