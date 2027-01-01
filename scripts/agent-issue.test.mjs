import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { claimState, createGitHub, draftIssue, issueBody, liveLabels, main, namedIssues, parseTtl, rankQueue, readSlices, renderQueue, searchPaths, tickCriteria, titleTerms } from "./agent-issue.mjs";
import { inferLabels } from "./ci/auto-label-map.mjs";
import { parseForm } from "./ci/issue-forms-check.mjs";

const SCRIPT = path.join(import.meta.dirname, "agent-issue.mjs");
const REPO = "Iqleb/Iqleb";
const TITLE = "workflow: add token-efficient 1-command scripts/agent-issue.mjs CLI";
const TITLE_SEARCH = "search/issues?q=repo%3AIqleb%2FIqleb%20is%3Aissue%20in%3Atitle%20workflow%20token-efficient%201-command%20scripts%20agent-issue.mjs&sort=updated&order=desc&per_page=5";
const PATH_SEARCH = "search/issues?q=repo%3AIqleb%2FIqleb%20is%3Aissue%20in%3Abody%20%22scripts%2Fagent-issue.mjs%22&sort=updated&order=desc&per_page=5";
const LABELS_PATH = `repos/${REPO}/labels?per_page=100`;
const RECORDED_TITLE_SEARCH = { total_count: 1, items: [{ number: 4948, state: "open", title: "workflow: add token-efficient 1-command scripts/agent-issue.mjs CLI (file, split, check, next)" }] };
const RECORDED_PATH_SEARCH = { total_count: 2, items: [
  { number: 4949, state: "open", title: "workflow: add expiring cross-environment issue claiming via agent-issue.mjs claim and agent-worktree.mjs" },
  { number: 4948, state: "open", title: "workflow: add token-efficient 1-command scripts/agent-issue.mjs CLI (file, split, check, next)" },
] };
const EARLIER_LABELS = [{ name: "bug" }, { name: "enhancement" }, { name: "maintenance" }, { name: "needs-owner" }, { name: "P1-High" }, { name: "os:any" }, { name: "found-by-agent" }];
const ISSUE_4948 = {
  number: 4948,
  id: 9004948,
  title: "workflow: add token-efficient 1-command scripts/agent-issue.mjs CLI (file, split, check, next)",
  state: "open",
  labels: [{ name: "enhancement" }, { name: "maintenance" }, { name: "os:any" }],
  milestone: { number: 7, title: "M1 Main green, backlog cleared" },
  body: [
    "## Problem and outcome",
    "",
    "Depends on #4946. Target priority tier: `P1-High` (Size: `M`).",
    "",
    "## Scope",
    "",
    "- [ ] not a criterion",
    "",
    "## Acceptance criteria",
    "",
    "- [ ] `scripts/agent-issue.mjs` implements `file`, `split`, `check`, and `next`.",
    "- [ ] `file` runs duplicate pre-checks.",
    "- [x] `split` creates linked child sub-issues.",
    "- [ ] `check` ticks exact checkbox indices idempotently.",
    "",
    "## Validation",
    "",
    "- `node --test scripts/agent-issue.test.mjs`",
    "",
  ].join("\n"),
};

const accessOf = (login) => `GET repos/${REPO}/collaborators/${login}/permission`;

function cli(args, recorded, context = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "agent-issue-"));
  const file = path.join(dir, "recorded.json");
  if (recorded) fs.writeFileSync(file, JSON.stringify({ [accessOf("owner")]: { permission: "admin" }, ...recorded }));
  let out = "";
  let err = "";
  const run = () => assert.fail("a dry run called gh");
  const code = main([...args, "--dry-run", ...(recorded ? ["--recorded", file] : [])], { out: (text) => { out += text; }, err: (text) => { err += text; }, run, ...context });
  fs.rmSync(dir, { recursive: true, force: true });
  return { code, out, err };
}

const posts = (out) => out.split(/^REQUEST /m).slice(1).filter((block) => !block.startsWith("GET ")).map((block) => {
  const [first, ...rest] = block.split("\n");
  const json = rest.join("\n").match(/^\{[\s\S]*?^\}/m)?.[0];
  return { request: first, body: json ? JSON.parse(json) : null };
});

test("with --ready a stated priority makes the issue ready, and none leaves it in triage", () => {
  const ready = draftIssue({ title: "CSV reader drops the last row", criteria: ["the row is kept"], priority: "P1", paths: ["core/src/read/csv.rs"], type: "bug", ready: true });
  assert.deepEqual(ready.labels, ["P1-High", "type:bug", "area:backend", "family:tabular", "status:ready"]);
  const triage = draftIssue({ title: "CSV reader drops the last row", criteria: ["the row is kept"] });
  assert.deepEqual(triage.labels, ["family:tabular", "status:triage"]);
  assert.deepEqual(draftIssue({ title: "[P4] tidy the help text", criteria: ["x"], paths: ["cli/src/main.rs"], ready: true }).labels, ["P3-Low", "area:cli", "status:ready"]);
  assert.deepEqual(draftIssue({ title: "tidy", criteria: ["x"], priority: "P2-Medium", ready: true }).labels, ["P2-Medium", "status:ready"]);
  assert.deepEqual(draftIssue({ title: "tidy", criteria: ["x"], priority: "p4", ready: true }).labels, ["P3-Low", "status:ready"]);
});

test("without --ready an issue with a priority gets no status and waits for intake", () => {
  assert.deepEqual(draftIssue({ title: "tidy", criteria: ["x"], priority: "P2" }).labels, ["P2-Medium"]);
  assert.deepEqual(draftIssue({ title: "help text lies", criteria: ["x"], priority: "P3", foundBy: "Found while resolving #4948" }).labels, ["P3-Low", "found-by-agent"]);
});

test("needs-owner, hunt, found-by and withheld each add their labels", () => {
  assert.deepEqual(draftIssue({ title: "Decide the cap", criteria: ["a cap is recorded"], priority: "P2", needsOwner: true }).labels, ["P2-Medium", "status:needs-owner"]);
  assert.deepEqual(draftIssue({ title: "Decide the cap", criteria: ["a cap is recorded"], needsOwner: true }).labels, ["status:needs-owner"]);
  assert.deepEqual(draftIssue({ title: "help text lies", criteria: ["x"], priority: "P3", hunt: "docs-vs-binary", ready: true }).labels, ["P3-Low", "status:ready", "found-by-agent", "hunt:docs"]);
  assert.deepEqual(draftIssue({ title: "help text lies", criteria: ["x"], priority: "P3", hunt: "fuzz", ready: true }).labels, ["P3-Low", "status:ready", "found-by-agent", "hunt:fuzz"]);
  assert.deepEqual(draftIssue({ title: "help text lies", criteria: ["x"], priority: "P3", foundBy: "Found while resolving #4948", ready: true }).labels, ["P3-Low", "status:ready", "found-by-agent"]);
  const withheld = draftIssue({ title: "Reader does super-linear work", criteria: ["steps(8N) <= 8 * steps(N) + c"], priority: "P1", withheld: true, ready: true });
  assert.equal(withheld.title, "Reader does super-linear work (details withheld, see SECURITY.md)");
  assert.deepEqual(withheld.labels, ["P1-High", "type:bug", "area:backend", "area:security", "status:ready", "found-by-agent", "security:withheld"]);
  assert.match(withheld.body, /\n\nRecipes and measurements are in the resolver\/orchestrator report\.\n\n/);
  const marked = draftIssue({ title: withheld.title, criteria: ["x"], withheld: true });
  assert.equal(marked.title, withheld.title);
});

test("a draft refuses what the schema does not hold", () => {
  assert.throws(() => draftIssue({ title: " ", criteria: ["x"] }), /needs a title/);
  assert.throws(() => draftIssue({ title: "t", criteria: [] }), /at least one acceptance criterion/);
  assert.throws(() => draftIssue({ title: "t", criteria: ["x"], priority: "P5" }), /--priority takes P0 to P4/);
  assert.throws(() => draftIssue({ title: "t", criteria: ["x"], priority: "status:ready" }), /--priority takes P0 to P4/);
  assert.throws(() => draftIssue({ title: "t", criteria: ["x"], type: "task" }), /no type of/);
  assert.throws(() => draftIssue({ title: "t", criteria: ["x"], hunt: "luck" }), /--hunt takes one of mutation, docs-vs-binary/);
  assert.deepEqual(draftIssue({ title: "t", criteria: ["x"], type: "type:docs" }).labels, ["type:docs", "status:triage"]);
  assert.deepEqual(draftIssue({ title: "t", criteria: ["x"], type: "chore" }).labels, ["type:chore", "status:triage"]);
});

test("the body starts with the found-by line and lists scope, criteria and the parent", () => {
  assert.equal(
    issueBody({ title: "[P2] CSV reader drops the last row", problem: "The last row is lost.\n", criteria: ["- [ ] the row is kept", "* a test covers it", "[x] done twice"], paths: ["core/src/read/csv.rs", "cli/src/main.rs"], parent: 12, foundBy: "wave 3; method replayed the corpus", hunt: "corpus" }),
    "Found by: wave 3; theme corpus; method replayed the corpus\n\n### Priority\n\n_No response_\n\n### Summary and reproduction\n\nThe last row is lost.\n\n### Affected paths\n\n`core/src/read/csv.rs`, `cli/src/main.rs`\n\n### Acceptance criteria\n\n- [ ] the row is kept\n- [ ] a test covers it\n- [ ] done twice\n\n### Introduced by (PR number or unknown)\n\n_No response_\n\nPart of #12\n",
  );
  assert.equal(issueBody({ title: "[P2] CSV reader drops the last row", criteria: ["kept"], priority: "P2" }), "### Priority\n\nP2\n\n### Summary and reproduction\n\nCSV reader drops the last row\n\n### Affected paths\n\n_No response_\n\n### Acceptance criteria\n\n- [ ] kept\n\n### Introduced by (PR number or unknown)\n\n_No response_\n");
});

test("the found-by line keeps a stated theme and a resolver's own sentence", () => {
  const first = (options) => issueBody({ title: "t", criteria: ["x"], ...options }).split("\n")[0];
  assert.equal(first({ foundBy: "wave 3; theme fuzz; method cargo fuzz", hunt: "fuzz" }), "Found by: wave 3; theme fuzz; method cargo fuzz");
  assert.equal(first({ foundBy: "method read the review", hunt: "verifier" }), "Found by: theme verifier; method read the review");
  assert.equal(first({ foundBy: "Found while resolving #4948", hunt: "resolver" }), "Found while resolving #4948");
  assert.equal(first({ foundBy: "wave 1; method by hand" }), "Found by: wave 1; method by hand");
  assert.equal(first({ hunt: "audit" }), "Found by: theme audit");
  assert.equal(first({}), "### Priority");
});

test("the two searches are the title's words and the first path, over open and closed issues", () => {
  assert.deepEqual(titleTerms("[P1] CSV reader: the last row is lost when the file ends with CRLF and this must not"), ["reader", "last", "lost", "file", "ends"]);
  assert.deepEqual(titleTerms("[P1-High] reader: refuse zero width"), ["reader", "refuse", "zero", "width"]);
  assert.deepEqual(titleTerms("Fix it now"), []);
  assert.deepEqual(titleTerms("docs: docs repeat docs.md."), ["docs", "repeat", "docs.md"]);
  assert.deepEqual(searchPaths(REPO, TITLE, ["scripts/agent-issue.mjs", "docs/ci/gates.md"]), [TITLE_SEARCH, PATH_SEARCH]);
  assert.deepEqual(searchPaths(REPO, TITLE, []), [TITLE_SEARCH]);
  assert.deepEqual(searchPaths(REPO, "Fix it now", ["a/b.rs"]), ["search/issues?q=repo%3AIqleb%2FIqleb%20is%3Aissue%20in%3Abody%20%22a%2Fb.rs%22&sort=updated&order=desc&per_page=5"]);
  assert.deepEqual(searchPaths(REPO, "Fix it now", []), []);
  assert.ok(!TITLE_SEARCH.includes("is%3Aopen") && !TITLE_SEARCH.includes("state"));
});

test("a label GitHub lacks is sent under its earlier name or left out, never created", () => {
  assert.deepEqual(liveLabels(["P1-High", "type:bug", "area:infra", "status:needs-owner", "status:ready", "found-by-agent"], EARLIER_LABELS), {
    labels: ["P1-High", "bug", "maintenance", "needs-owner", "found-by-agent"],
    notes: ["label type:bug is not on GitHub yet: used bug", "label area:infra is not on GitHub yet: used maintenance", "label status:needs-owner is not on GitHub yet: used needs-owner", "label status:ready is not on GitHub yet: left out"],
  });
  assert.deepEqual(liveLabels(["type:bug"], ["type:bug", "bug"]), { labels: ["type:bug"], notes: [] });
  assert.deepEqual(liveLabels(["area:desktop-shell"], ["win-shell"]).labels, []);
  assert.deepEqual(liveLabels(["type:bug"], null), { labels: ["type:bug"], notes: ["labels on GitHub not read: add none that does not exist there"] });
});

test("ticking counts the checkboxes of the Acceptance criteria section from 1", () => {
  const result = tickCriteria(ISSUE_4948.body, [1, 3, 4]);
  assert.deepEqual({ ticked: result.ticked, already: result.already, missing: result.missing, checked: result.checked, total: result.total }, { ticked: [1, 4], already: [3], missing: [], checked: 3, total: 4 });
  assert.equal(result.body, ISSUE_4948.body.replace("- [ ] `scripts/agent-issue.mjs` implements", "- [x] `scripts/agent-issue.mjs` implements").replace("- [ ] `check` ticks", "- [x] `check` ticks"));
  assert.match(result.body, /- \[ \] not a criterion/);
  const again = tickCriteria(result.body, [1, 3, 4]);
  assert.deepEqual(again.ticked, []);
  assert.deepEqual(again.already, [1, 3, 4]);
  assert.equal(again.body, result.body);
  assert.deepEqual(tickCriteria(ISSUE_4948.body, [5, 2, 9]).missing, [5, 9]);
});

test("ticking keeps CRLF, other list markers, fenced text and later sections as they are", () => {
  const crlf = "## Acceptance criteria\r\n\r\n- [ ] one\r\n* [ ] two\r\n1. [ ] three\r\n  - [X] four\r\n```\r\n- [ ] fenced\r\n```\r\n- [] no box\r\n### Notes\r\n- [ ] five\r\n## Validation\r\n- [ ] outside\r\n";
  const result = tickCriteria(crlf, [1, 2, 3, 4, 5]);
  assert.equal(result.body, "## Acceptance criteria\r\n\r\n- [x] one\r\n* [x] two\r\n1. [x] three\r\n  - [X] four\r\n```\r\n- [ ] fenced\r\n```\r\n- [] no box\r\n### Notes\r\n- [x] five\r\n## Validation\r\n- [ ] outside\r\n");
  assert.deepEqual([result.ticked, result.already, result.total, result.checked], [[1, 2, 3, 5], [4], 5, 5]);
  const flat = tickCriteria("# Title\n- [ ] one\n## Other\n- [ ] two\n", [2]);
  assert.equal(flat.body, "# Title\n- [ ] one\n## Other\n- [x] two\n");
  assert.equal(flat.total, 2);
  const deeper = tickCriteria("### Acceptance criteria and checks\n- [ ] one\n## Next\n- [ ] two\n### Acceptance criteria\n- [ ] three\n", [2]);
  assert.equal(deeper.body, "### Acceptance criteria and checks\n- [ ] one\n## Next\n- [ ] two\n### Acceptance criteria\n- [x] three\n");
  assert.equal(deeper.total, 2);
});

test("a fence closes only with its own marker, and a heading inside one is no section", () => {
  const nested = "## Acceptance criteria\n~~~md\n```\n- [ ] inside\n~~~\n- [ ] one\n````\n```\n- [ ] still inside\n````\n- [ ] two\n";
  const result = tickCriteria(nested, [1, 2]);
  assert.equal(result.body, "## Acceptance criteria\n~~~md\n```\n- [ ] inside\n~~~\n- [x] one\n````\n```\n- [ ] still inside\n````\n- [x] two\n");
  assert.equal(result.total, 2);
  const quoted = tickCriteria("```\n## Acceptance criteria\n- [ ] example\n```\n- [ ] one\n", [1]);
  assert.equal(quoted.body, "```\n## Acceptance criteria\n- [ ] example\n```\n- [x] one\n");
  assert.equal(quoted.total, 1);
  const info = tickCriteria("```\n```js\n- [ ] inside\n```\n- [ ] one\n", [1]);
  assert.equal(info.body, "```\n```js\n- [ ] inside\n```\n- [x] one\n");
});

test("an open PR names an issue by its branch, its title or a closing keyword", () => {
  const taken = namedIssues([
    { head: { ref: "feature/issue-10-slug" }, title: "x", body: "mentions #99 in passing" },
    { headRefName: "claude/topic", title: "workflow: thing (#11)", body: null },
    { head: { ref: "issue-1200" }, title: "y", body: "Closes #12\nRefs #13, #14 and #15\nfixes: #16 resolved #17" },
    { head: { ref: "reissue-5x" }, title: "z", body: "prefs #18" },
  ]);
  assert.deepEqual([...taken].sort((a, b) => a - b), [10, 11, 12, 13, 14, 15, 16, 17, 1200]);
});

const queueIssue = (number, title, labels, milestone = null) => ({ number, title, labels: labels.map((name) => ({ name })), milestone: milestone ? { title: milestone, number: 1 } : null });
const QUEUE = [
  queueIssue(30, "third", ["P2-Medium", "status:ready", "size:M"], "M2 Later"),
  queueIssue(31, "no milestone", ["P2-Medium", "status:ready"]),
  queueIssue(32, "[P0] main is red", ["status:ready", "P3-Low"], "M10 Far"),
  queueIssue(33, "older", ["P2-Medium", "status:ready"], "M2 Later"),
  queueIssue(29, "first milestone", ["P2-Medium", "status:ready", "size:XS"], "M1 Main green, backlog cleared"),
  queueIssue(34, "tenth milestone", ["P2-Medium", "status:ready"], "M10 Far"),
  queueIssue(35, "triage", ["status:triage"]),
  queueIssue(36, "blocked as well", ["P0-Critical", "status:ready", "status:blocked"]),
  queueIssue(37, "has a PR", ["P0-Critical", "status:ready"]),
  queueIssue(38, "no priority", ["status:ready"], "M1 Main green, backlog cleared"),
  queueIssue(39, "not ready", ["P0-Critical"]),
  { ...queueIssue(40, "a pull request", ["P0-Critical", "status:ready"]), pull_request: {} },
  { number: 41, title: "string labels", labels: ["P1-High", "status:ready"], milestone: "M2 Later" },
];

test("the queue is ready issues without an open PR, by priority, milestone, then number", () => {
  const prs = [{ head: { ref: "feature/issue-37-x" }, title: "t", body: "" }];
  assert.deepEqual(rankQueue(QUEUE, prs, { limit: 50 }).map((issue) => issue.number), [32, 41, 29, 30, 33, 34, 31, 38]);
  assert.deepEqual(rankQueue(QUEUE, prs, { limit: 2 }).map((issue) => issue.number), [32, 41]);
  assert.deepEqual(rankQueue(QUEUE, prs, { limit: 50, milestone: "M1" }).map((issue) => issue.number), [29, 38]);
  assert.deepEqual(rankQueue(QUEUE, prs, { limit: 50, milestone: "M2 Later" }).map((issue) => issue.number), [41, 30, 33]);
  assert.deepEqual(rankQueue(QUEUE, prs, { limit: 50, milestone: "M" }), []);
  assert.equal(rankQueue(QUEUE).length, 9);
  assert.equal(rankQueue(QUEUE)[1].number, 37);
});

test("the queue table is one line per issue", () => {
  assert.equal(renderQueue(rankQueue(QUEUE, [], { limit: 4 })), "issue  pri  size  milestone  title\n#32  P0  -  M10  [P0] main is red\n#37  P0  -  -  has a PR\n#41  P1  -  M2  string labels\n#29  P2  XS  M1  first milestone\n");
  assert.equal(renderQueue([queueIssue(38, "no priority", ["status:ready"])]), "issue  pri  size  milestone  title\n#38  -  -  -  no priority\n");
  assert.equal(renderQueue([]), "no status:ready issue without an open PR or a claim\n");
});

test("slices come from inline JSON or a file and need a title and criteria", () => {
  const slices = [{ title: "a", criteria: ["x"], paths: ["core/a.rs"] }];
  assert.deepEqual(readSlices(JSON.stringify(slices)), slices);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "agent-issue-"));
  const file = path.join(dir, "slices.json");
  fs.writeFileSync(file, `\n ${JSON.stringify(slices)}`);
  assert.deepEqual(readSlices(file), slices);
  fs.rmSync(dir, { recursive: true, force: true });
  for (const bad of ["", "  ", "[]", "{}", "[null]", "[{\"title\":\"a\"}]", "[{\"title\":1,\"criteria\":[\"x\"]}]", "[{\"title\":\"a\",\"criteria\":[1]}]", "[{\"title\":\"a\",\"criteria\":[\"x\"],\"paths\":\"core\"}]", "[{", path.join(dir, "missing.json")]) {
    assert.throws(() => readSlices(bad), /--slices|each slice/, bad);
  }
});

test("a live request goes to gh api, with the body on standard input", () => {
  const calls = [];
  const answers = ["{\"number\":7}\n{\"number\":8}\n\n", "{\"number\":9,\"id\":90}", ""];
  const github = createGitHub({ run: (args, input) => { calls.push({ args, input }); return { status: 0, stdout: answers.shift(), stderr: "" }; } });
  assert.deepEqual(github.request({ path: "repos/o/r/issues?per_page=100", pages: true }), [{ number: 7 }, { number: 8 }]);
  assert.deepEqual(github.request({ method: "POST", path: "repos/o/r/issues", body: { title: "t" } }), { number: 9, id: 90 });
  assert.deepEqual(github.request({ method: "PATCH", path: "repos/o/r/issues/9", body: { body: "b" } }), {});
  assert.deepEqual(calls, [
    { args: ["api", "--method", "GET", "repos/o/r/issues?per_page=100", "--paginate", "--jq", ".[]"], input: undefined },
    { args: ["api", "--method", "POST", "repos/o/r/issues", "--input", "-"], input: "{\"title\":\"t\"}" },
    { args: ["api", "--method", "PATCH", "repos/o/r/issues/9", "--input", "-"], input: "{\"body\":\"b\"}" },
  ]);
  assert.equal(github.dryRun, false);
});

test("a failed gh call is an error that names the request", () => {
  const failing = (result) => createGitHub({ run: () => result });
  assert.throws(() => failing({ status: 1, stdout: "", stderr: "HTTP 404: Not Found\n" }).request({ path: "repos/o/r/issues/1" }), /^Error: GET repos\/o\/r\/issues\/1 failed: HTTP 404: Not Found$/);
  assert.throws(() => failing({ status: 4, stdout: "", stderr: "" }).request({ path: "p" }), /GET p failed: exit 4/);
  assert.throws(() => failing({ error: new Error("spawnSync gh ENOENT"), status: null }).request({ method: "POST", path: "p", body: {} }), /POST p failed: spawnSync gh ENOENT/);
});

test("a dry run prints each request, answers reads from the record and never calls gh", () => {
  let out = "";
  const github = createGitHub({ dryRun: true, recorded: { "GET a": [1], "POST b": { number: 5 } }, run: () => assert.fail("called gh"), out: (text) => { out += text; } });
  assert.deepEqual(github.request({ path: "a", pages: true }), [1]);
  assert.equal(github.request({ path: "c" }), null);
  assert.deepEqual(github.request({ method: "POST", path: "b", body: { x: 1 } }), { number: 5 });
  assert.deepEqual(github.request({ method: "POST", path: "repos/o/r/issues", body: { x: 1 } }), { number: "<new-1>", id: "<id of new-1>", html_url: "<url of new-1>" });
  assert.deepEqual(github.request({ method: "POST", path: "repos/o/r/issues/1/sub_issues", body: { x: 1 } }), {});
  assert.deepEqual(github.request({ method: "PATCH", path: "e" }), {});
  assert.deepEqual(github.request({ method: "POST", path: "repos/o/r/issues", body: { x: 2 } }), { number: "<new-2>", id: "<id of new-2>", html_url: "<url of new-2>" });
  assert.equal(out, "REQUEST GET a\nREQUEST GET c\nUNANSWERED: no recorded answer\nREQUEST POST b\n{\n  \"x\": 1\n}\nREQUEST POST repos/o/r/issues\n{\n  \"x\": 1\n}\nREQUEST POST repos/o/r/issues/1/sub_issues\n{\n  \"x\": 1\n}\nREQUEST PATCH e\nREQUEST POST repos/o/r/issues\n{\n  \"x\": 2\n}\n");
});

const FILE_ARGS = ["file", "--title", TITLE, "--priority", "P1", "--type", "enhancement", "--paths", "scripts/agent-issue.mjs,docs/ci/gates.md", "--criteria", "one\ntwo", "--criteria", "three"];

test("file stops on a possible duplicate before any write", () => {
  const result = cli(FILE_ARGS, { [`GET ${TITLE_SEARCH}`]: RECORDED_TITLE_SEARCH, [`GET ${PATH_SEARCH}`]: RECORDED_PATH_SEARCH, [`GET ${LABELS_PATH}`]: EARLIER_LABELS });
  assert.equal(result.code, 3);
  assert.deepEqual(posts(result.out), []);
  assert.ok(!result.out.includes(LABELS_PATH));
  assert.match(result.out, /^possible duplicate: #4948 \[open\] workflow: add token-efficient 1-command scripts\/agent-issue\.mjs CLI \(file, split, check, next\)\n/m);
  assert.equal(result.out.match(/possible duplicate/g).length, 2);
  assert.match(result.err, /^agent-issue: nothing filed: comment on a match instead, or name the ones that are a different problem with --not-duplicate\n$/);
  const partly = cli([...FILE_ARGS, "--not-duplicate", "4948"], { [`GET ${TITLE_SEARCH}`]: RECORDED_TITLE_SEARCH, [`GET ${PATH_SEARCH}`]: RECORDED_PATH_SEARCH });
  assert.equal(partly.code, 3);
  assert.equal(partly.out.match(/possible duplicate/g).length, 1);
  assert.match(partly.out, /#4949 \[open\]/);
});

test("file creates the issue with the labels GitHub has and links the parent", () => {
  const recorded = { [`GET ${TITLE_SEARCH}`]: RECORDED_TITLE_SEARCH, [`GET ${PATH_SEARCH}`]: { items: [{ number: 77, state: "closed", title: "a pull request", pull_request: {} }, { number: 4042, state: "open", title: "the parent" }] }, [`GET ${LABELS_PATH}`]: EARLIER_LABELS };
  const result = cli([...FILE_ARGS, "--not-duplicate", "#4948", "--parent", "4042", "--found-by", "Found while resolving #4948", "--ready"], recorded);
  assert.equal(result.code, 0, result.err);
  assert.deepEqual(posts(result.out), [
    { request: `POST repos/${REPO}/issues`, body: { title: TITLE, body: "Found while resolving #4948\n\n### Priority\n\nP1\n\n### Summary and reproduction\n\nworkflow: add token-efficient 1-command scripts/agent-issue.mjs CLI\n\n### Affected paths\n\n`scripts/agent-issue.mjs`, `docs/ci/gates.md`\n\n### Acceptance criteria\n\n- [ ] one\n- [ ] two\n- [ ] three\n\n### Introduced by (PR number or unknown)\n\n_No response_\n\nPart of #4042\n", labels: ["P1-High", "enhancement", "maintenance", "found-by-agent"] } },
    { request: `POST repos/${REPO}/issues/4042/sub_issues`, body: { sub_issue_id: "<id of new-1>" } },
  ]);
  assert.match(result.out, /would file #<new-1> <url of new-1>\nlabels: P1-High, enhancement, maintenance, found-by-agent\nlabel type:enhancement is not on GitHub yet: used enhancement\n/);
  assert.match(result.out, /label status:ready is not on GitHub yet: left out\n/);
  assert.match(result.out, /dry run: no call made\n$/);
});

test("file with no recorded search says so and still prints the request", () => {
  const result = cli(["file", "--title", "Fix it now", "--criteria", "x", "--paths", "core/a.rs", "--repo", "o/r"]);
  assert.equal(result.code, 0);
  assert.match(result.out, /^REQUEST GET search\/issues\?q=repo%3Ao%2Fr%20is%3Aissue%20in%3Abody%20%22core%2Fa\.rs%22&sort=updated&order=desc&per_page=5\nUNANSWERED: no recorded answer\nduplicate search unanswered: run the printed searches before filing\nREQUEST GET repos\/o\/r\/labels\?per_page=100\nUNANSWERED/);
  assert.deepEqual(posts(result.out).map((post) => [post.request, post.body.labels, "milestone" in post.body]), [["POST repos/o/r/issues", ["area:backend", "status:triage"], false]]);
});

test("file reads the problem text from a file", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "agent-issue-"));
  const file = path.join(dir, "problem.md");
  fs.writeFileSync(file, "First line.\r\nSecond line.\r\n");
  const result = cli(["file", "--title", "Fix it now", "--criteria", "x", "--body", file]);
  assert.match(posts(result.out)[0].body.body, /^### Priority\n\n_No response_\n\n### Summary and reproduction\n\nFirst line\.\nSecond line\.\n\n### Affected paths/);
  assert.equal(cli(["file", "--title", "Fix it now", "--criteria", "x", "--body", path.join(dir, "missing.md")]).code, 2);
  fs.rmSync(dir, { recursive: true, force: true });
});

const SLICES = JSON.stringify([
  { title: "PNG reader: refuse a zero-width image", criteria: ["a zero-width PNG is refused"], paths: ["iqleb-image/src/png.rs"], type: "bug" },
  { title: "docs: describe the split helper", criteria: ["workflow.md names it"], priority: "P3", body: "The helper is undocumented." },
]);

test("split files linked sub-issues with the parent's area, family, priority and milestone", () => {
  const parent = { ...ISSUE_4948, title: `[P1] ${ISSUE_4948.title}`, labels: [{ name: "enhancement" }, { name: "maintenance" }, { name: "area:pictures" }, { name: "status:in-progress" }, { name: "size:L" }] };
  const result = cli(["split", "--parent", "4948", "--slices", SLICES, "--ready"], { [`GET repos/${REPO}/issues/4948`]: parent, [`GET ${LABELS_PATH}`]: ["P1-High", "P3-Low", "type:bug", "type:docs", "area:infra", "area:backend", "family:images", "status:ready"] });
  assert.equal(result.code, 0, result.err);
  const sent = posts(result.out);
  assert.deepEqual(sent.map((post) => post.request), [`POST repos/${REPO}/issues`, `POST repos/${REPO}/issues/4948/sub_issues`, `POST repos/${REPO}/issues`, `POST repos/${REPO}/issues/4948/sub_issues`]);
  assert.deepEqual(sent[0].body, { title: "PNG reader: refuse a zero-width image", body: "### Priority\n\nP1\n\n### Summary and reproduction\n\nPNG reader: refuse a zero-width image\n\n### Affected paths\n\n`iqleb-image/src/png.rs`\n\n### Acceptance criteria\n\n- [ ] a zero-width PNG is refused\n\n### Introduced by (PR number or unknown)\n\n_No response_\n\nPart of #4948\n", labels: ["P1-High", "type:bug", "area:backend", "area:infra", "family:images", "status:ready"], milestone: 7 });
  assert.deepEqual(sent[1].body, { sub_issue_id: "<id of new-1>" });
  assert.deepEqual([sent[2].body.labels, sent[2].body.milestone], [["P3-Low", "type:docs", "area:infra", "family:images", "status:ready"], 7]);
  assert.match(sent[2].body.body, /^### Priority\n\nP3\n\n### Summary and reproduction\n\nThe helper is undocumented\.\n\n/);
  assert.deepEqual(sent[3].body, { sub_issue_id: "<id of new-2>" });
  assert.equal(result.out.match(/would file #<new-\d>/g).length, 2);
});

test("split sends a milestone only by number and a parent with no priority leaves triage", () => {
  const parent = { number: 5, title: "Epic: readers", labels: ["tracking", "area:backend"], milestone: "v0.1.0", body: null };
  const result = cli(["split", "--parent", "5", "--slices", "[{\"title\":\"Fix it now\",\"criteria\":[\"x\"]}]"], { [`GET repos/${REPO}/issues/5`]: parent, [`GET ${LABELS_PATH}`]: null });
  assert.deepEqual(posts(result.out)[0].body.labels, ["area:backend", "status:triage"]);
  assert.equal("milestone" in posts(result.out)[0].body, false);
  assert.match(result.out, /^milestone "v0\.1\.0" has no number in the answer: set it on the new issues by hand\n/m);
  const bare = cli(["split", "--parent", "5", "--slices", "[{\"title\":\"Fix it now\",\"criteria\":[\"x\"]}]"], { [`GET repos/${REPO}/issues/5`]: { number: 5, title: "t" } });
  assert.equal("milestone" in posts(bare.out)[0].body, false);
});

test("split files nothing when one slice may be a duplicate or the parent is unanswered", () => {
  const search = searchPaths(REPO, "docs: describe the split helper", [])[0];
  const recorded = { [`GET repos/${REPO}/issues/4948`]: ISSUE_4948, [`GET ${search}`]: { items: [{ number: 4948, state: "open", title: "the parent" }, { number: 600, state: "CLOSED", title: "docs: the split helper" }] } };
  const result = cli(["split", "--parent", "4948", "--slices", SLICES], recorded);
  assert.equal(result.code, 3);
  assert.deepEqual(posts(result.out), []);
  assert.match(result.out, /^slice 2: possible duplicate: #600 \[closed\] docs: the split helper\n/m);
  assert.equal(result.out.match(/possible duplicate/g).length, 1);
  assert.equal(cli(["split", "--parent", "4948", "--slices", SLICES, "--not-duplicate", "600"], recorded).code, 0);
  const unanswered = cli(["split", "--parent", "4948", "--slices", SLICES]);
  assert.equal(unanswered.code, 1);
  assert.equal(unanswered.err, `agent-issue: GET repos/${REPO}/issues/4948 is unanswered: pass --recorded with its answer\n`);
  assert.deepEqual(posts(unanswered.out), []);
});

test("a failed write says how many issues were filed before it", () => {
  let out = "";
  let err = "";
  let created = 0;
  const run = (args) => {
    const [, , method, target] = args;
    if (method === "GET" && target.startsWith("search/")) return { status: 0, stdout: "{\"items\":[]}", stderr: "" };
    if (method === "GET" && target.includes("/labels")) return { status: 0, stdout: "", stderr: "" };
    if (method === "GET") return { status: 0, stdout: JSON.stringify(ISSUE_4948), stderr: "" };
    if (target.endsWith("/sub_issues")) return { status: 0, stdout: "{}", stderr: "" };
    created += 1;
    return created === 1 ? { status: 0, stdout: "{\"number\":901,\"id\":1,\"html_url\":\"https://example.invalid/901\"}", stderr: "" } : { status: 1, stdout: "", stderr: "HTTP 422" };
  };
  const code = main(["split", "--parent", "4948", "--slices", SLICES], { out: (text) => { out += text; }, err: (text) => { err += text; }, run });
  assert.equal(code, 1);
  assert.equal(out, "filed #901 https://example.invalid/901\nlabels: \nlabel type:bug is not on GitHub yet: left out\nlabel area:backend is not on GitHub yet: left out\nlabel area:infra is not on GitHub yet: left out\nlabel family:images is not on GitHub yet: left out\nlabel status:triage is not on GitHub yet: left out\n");
  assert.equal(err, `agent-issue: POST repos/${REPO}/issues failed: HTTP 422; 1 of 2 filed (#901)\n`);
});

test("check sends the body with only the named boxes ticked, and nothing when they already are", () => {
  const issuePath = `repos/${REPO}/issues/4948`;
  const result = cli(["check", "4948", "--done", "1, 3"], { [`GET ${issuePath}`]: ISSUE_4948 });
  assert.equal(result.code, 0, result.err);
  assert.deepEqual(posts(result.out), [{ request: `PATCH ${issuePath}`, body: { body: ISSUE_4948.body.replace("- [ ] `scripts/agent-issue.mjs` implements", "- [x] `scripts/agent-issue.mjs` implements") } }]);
  assert.match(result.out, /#4948: would tick 1; already ticked 3; 2 of 4 checked\ndry run: no call made\n$/);
  const again = cli(["check", "#4948", "--done", "3"], { [`GET ${issuePath}`]: ISSUE_4948 });
  assert.deepEqual(posts(again.out), []);
  assert.match(again.out, /#4948: nothing to tick; already ticked 3; 1 of 4 checked\n/);
  const missing = cli(["check", "4948", "--done", "2,5"], { [`GET ${issuePath}`]: ISSUE_4948 });
  assert.equal(missing.code, 1);
  assert.deepEqual(posts(missing.out), []);
  assert.equal(missing.err, "agent-issue: #4948 has 4 criteria, no 5; nothing written\n");
  assert.equal(cli(["check", "4948", "--done", "1"], { [`GET ${issuePath}`]: { number: 4948, body: null } }).code, 1);
  assert.equal(cli(["check", "4948", "--done", "1"]).code, 1);
});

test("the body has the five sections of a maintainer issue, in their order", () => {
  const wanted = ["### Priority", "### Summary and reproduction", "### Affected paths", "### Acceptance criteria", "### Introduced by (PR number or unknown)"];
  const headings = (body) => body.split("\n").filter((line) => /^#{1,6}\s/.test(line));
  assert.deepEqual(headings(issueBody({ title: "t", criteria: ["x"] })), wanted);
  assert.deepEqual(headings(draftIssue({ title: "[P2] t", criteria: ["x"], paths: ["core/a.rs"], parent: 3, foundBy: "wave 1", withheld: true }).body), wanted);
});

test("a report from each public form gets its labels, waits for intake, and is ready only after triage", () => {
  const dir = path.join(import.meta.dirname, "..", ".github", "ISSUE_TEMPLATE");
  const types = { "00-bug-report.yml": ["type:bug"], "01-idea.yml": ["type:feature"], "02-question.yml": [] };
  assert.deepEqual(fs.readdirSync(dir).filter((file) => file !== "config.yml"), Object.keys(types));
  const issuePath = `GET repos/${REPO}/issues/7`;
  const listPath = `GET repos/${REPO}/issues?state=open&per_page=100`;
  const prsPath = `GET repos/${REPO}/pulls?state=open&per_page=100`;
  const status = (labels) => labels.filter((label) => /^(status|type):/.test(label)).sort();
  for (const [file, type] of Object.entries(types)) {
    const form = parseForm(fs.readFileSync(path.join(dir, file), "utf8"), file);
    const asked = form.body.filter((field) => field.type !== "markdown");
    for (const known of [true, false]) {
      const answer = ({ type: kind, attributes, validations }) => (known || validations?.required ? (kind === "dropdown" ? attributes.options[0] : attributes.placeholder) : "_No response_");
      const body = asked.map((field) => `### ${field.attributes.label}\n\n${answer(field)}`).join("\n\n");
      const issue = { number: 7, state: "open", title: "It does not work", body, labels: form.labels.map((name) => ({ name })), milestone: null, comments: 0 };
      assert.deepEqual(status(inferLabels({ title: issue.title, body, labels: form.labels })), ["status:triage", ...type], file);
      const intake = cli(["intake"], { [listPath]: [issue], [prsPath]: [], [`${issuePath}/timeline?per_page=100`]: [] });
      assert.equal(intake.code, 0, intake.err);
      assert.match(intake.out, /^#7 /m, file);
      const early = cli(["ready", "7", "--session", "s"], { [issuePath]: issue, [prsPath]: [], [`${issuePath}/timeline?per_page=100`]: [], [`${issuePath}/comments?per_page=100`]: [] });
      assert.equal(early.code, 2, early.out);
      assert.deepEqual(posts(early.out), []);
      const triaged = { ...issue, body: `${body}\n\n### Acceptance criteria\n\n- [ ] every row is kept\n`, labels: [...issue.labels, { name: "P2-Medium" }] };
      const ready = cli(["ready", "7", "--session", "s"], { [issuePath]: triaged, [prsPath]: [], [`${issuePath}/timeline?per_page=100`]: [], [`${issuePath}/comments?per_page=100`]: [] });
      assert.equal(ready.code, 0, ready.err);
      assert.match(ready.out, /status:ready/);
    }
  }
});

test("auto-label-map gives the body the command writes the areas of --paths", () => {
  const files = ["src-tauri/src/lib.rs", "core/src/read/csv.rs", "scripts/ci/docs-lint.mjs", ".github/ISSUE_TEMPLATE/00-bug-report.yml"];
  const label = (args, input = "") => spawnSync(process.execPath, [path.join(import.meta.dirname, "ci", "auto-label-map.mjs"), ...args, "--json"], { input, encoding: "utf8" });
  const areas = (result) => JSON.parse(result.stdout).filter((name) => name.startsWith("area:"));
  const fromBody = label(["--body", "-"], draftIssue({ title: "t", criteria: ["x"], paths: files }).body);
  assert.equal(fromBody.status, 0, fromBody.stderr);
  assert.deepEqual(areas(fromBody), areas(label(["--paths", files.join(",")])));
  assert.deepEqual([...areas(fromBody)].sort(), ["area:backend", "area:desktop-shell", "area:devops", "area:workflows"]);
});

test("check ticks the criteria of a form-filed issue and of one filed in the earlier layout", () => {
  const issuePath = `repos/${REPO}/issues/7`;
  const form = "### Priority\r\n\r\nP2\r\n\r\n### Summary and reproduction\r\n\r\n- [ ] not a criterion\r\n\r\n### Affected paths\r\n\r\ncore/src/read/csv/\r\n\r\n### Acceptance criteria\r\n\r\n- [ ] one\r\n- [ ] two\r\n\r\n### Introduced by (PR number or unknown)\r\n\r\n- [ ] #5210";
  const earlier = "Found by: wave 1\n\n## Problem and outcome\n\nlost\n\n## Scope\n\n- `core/a.rs`\n\n## Acceptance criteria\n\n- [ ] one\n- [ ] two\n\nPart of #3\n";
  for (const body of [form, earlier]) {
    const result = cli(["check", "7", "--done", "2"], { [`GET ${issuePath}`]: { number: 7, body } });
    assert.equal(result.code, 0, result.err);
    assert.deepEqual(posts(result.out), [{ request: `PATCH ${issuePath}`, body: { body: body.replace("- [ ] two", "- [x] two") } }]);
    assert.match(result.out, /#7: would tick 2; 1 of 2 checked\n/);
  }
});

test("next prints the queue from the recorded lists and needs all three", () => {
  const issuesPath = `GET repos/${REPO}/issues?state=open&labels=status:ready&per_page=100`;
  const claimedPath = `GET repos/${REPO}/issues?state=open&labels=status:in-progress&per_page=100`;
  const prsPath = `GET repos/${REPO}/pulls?state=open&per_page=100`;
  const quiet = QUEUE.map((issue) => ({ ...issue, comments: 0 }));
  const timelines = Object.fromEntries(quiet.map((issue) => [`GET repos/${REPO}/issues/${issue.number}/timeline?per_page=100`, []]));
  const recorded = { ...timelines, [issuesPath]: quiet, [claimedPath]: [], [prsPath]: [{ head: { ref: "feature/issue-32-red" }, title: "t", body: "" }] };
  const result = cli(["next", "--limit", "2", "--milestone", "M2"], recorded);
  assert.equal(result.code, 0, result.err);
  assert.equal(result.out, `REQUEST ${issuesPath}\nREQUEST ${claimedPath}\nREQUEST ${prsPath}\nREQUEST GET repos/${REPO}/issues/41/timeline?per_page=100\nREQUEST GET repos/${REPO}/issues/30/timeline?per_page=100\nissue  pri  size  milestone  title\n#41  P1  -  M2  string labels\n#30  P2  M  M2  third\ndry run: no call made\n`);
  assert.equal(cli(["next"], recorded).out.split("\n").filter((line) => line.startsWith("#")).length, 8);
  assert.equal(cli(["next"], { [issuesPath]: quiet, [claimedPath]: [] }).code, 1);
  assert.equal(cli(["next"], { [issuesPath]: quiet, [prsPath]: [] }).code, 1);
  assert.equal(cli(["next"], { [claimedPath]: [], [prsPath]: [] }).code, 1);
  for (const limit of ["0", "-1", "1.5", "ten"]) assert.equal(cli(["next", "--limit", limit], recorded).code, 2, limit);
});

test("a usage error exits 2 and writes nothing", () => {
  for (const args of [["file", "--criteria", "x"], ["file", "--title", "t"], ["file", "--title", "t", "--criteria", "x", "--parent", "abc"], ["file", "--title", "t", "--criteria", "x", "--not-duplicate", "1,x"], ["file", "--title", "t", "--criteria", "x", "--unknown"], ["file", "--title", "t", "--criteria", "x", "--repo", "norepo"], ["split", "--slices", SLICES], ["split", "--parent", "1"], ["check", "--done", "1"], ["check", "1", "2", "--done", "1"], ["check", "1"], ["check", "1", "--done", "0"], ["check", "x", "--done", "1"], ["frobnicate"], ["claim", "--session", "s", "--branch", "b"], ["claim", "1", "2", "--session", "s", "--branch", "b"], ["claim", "1", "--branch", "b"], ["claim", "1", "--session", "two words", "--branch", "b"], ["claim", "1", "--session", "s"], ["claim", "1", "--session", "s", "--branch", "b", "--ttl", "0h"], ["release", "--session", "s"], ["release", "1"], ["release", "1", "--session", "s", "--status", "blocked"]]) {
    const result = cli(args, undefined, { env: {}, branch: () => "" });
    assert.equal(result.code, 2, args.join(" "));
    assert.equal(result.out, "", args.join(" "));
    assert.match(result.err, /^agent-issue: .+\nusage: node scripts\/agent-issue\.mjs <command>/);
  }
  let err = "";
  assert.equal(main(["next", "--recorded", "x.json"], { out: () => {}, err: (text) => { err += text; }, run: () => assert.fail("called gh") }), 2);
  assert.match(err, /--recorded answers the reads of --dry-run/);
  assert.equal(main(["next", "--dry-run", "--recorded", path.join(os.tmpdir(), "agent-issue-missing.json")], { out: () => {}, err: () => {}, run: () => assert.fail("called gh") }), 2);
});

test("the command line closes stdin, prints help and fails cleanly with no gh on the path", () => {
  const spawn = (args, env = process.env) => spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env, timeout: 60_000 });
  const help = spawn(["--help"]);
  assert.equal(help.status, 0);
  assert.match(help.stdout, /^usage: node scripts\/agent-issue\.mjs <command> \[options\]/);
  assert.equal(spawn(["check", "--help"]).status, 0);
  assert.equal(spawn([]).status, 2);
  const dry = spawn(["check", "4948", "--done", "1", "--dry-run"]);
  assert.equal(dry.status, 1);
  assert.match(dry.stdout, /^REQUEST GET repos\/Iqleb\/Iqleb\/issues\/4948\nUNANSWERED/);
  const empty = fs.mkdtempSync(path.join(os.tmpdir(), "agent-issue-path-"));
  const live = spawn(["next"], { ...process.env, PATH: empty, Path: empty });
  fs.rmSync(empty, { recursive: true, force: true });
  assert.equal(live.status, 1);
  assert.match(live.stderr, /^agent-issue: GET repos\/Iqleb\/Iqleb\/issues\?state=open&labels=status:ready&per_page=100 failed: /);
  assert.equal(live.stdout, "");
});

const NOW = Date.parse("2026-11-20T02:00:00Z");
const HOUR = 3_600_000;
const at = (ms) => new Date(ms).toISOString().replace(".000Z", "Z");
const comment = (id, body, created = NOW - HOUR, login = "owner") => ({ id, body, created_at: at(created), user: { login } });
const claimed = (id, session, expires, created) => comment(id, `CLAIMED session:${session} branch:feature/issue-7-${session} expires:${at(expires)}`, created);
const ISSUE_PATH = `GET repos/${REPO}/issues/7`;
const PRS_PATH = `GET repos/${REPO}/pulls?state=open&per_page=100`;
const COMMENTS_PATH = `GET repos/${REPO}/issues/7/comments?per_page=100`;
const READY_ISSUE = { number: 7, state: "open", title: "seven", labels: [{ name: "P2-Medium" }, { name: "status:ready" }, { name: "size:S" }] };
const CLOCK = { now: () => NOW, env: { CLAUDE_CODE_SESSION_ID: "me" }, branch: () => "feature/issue-7-me" };
const claimRun = (args, { issue = READY_ISSUE, prs = [], comments = [] } = {}, context = CLOCK) => cli(args, { [ISSUE_PATH]: issue, [PRS_PATH]: prs, [COMMENTS_PATH]: comments, [TIMELINE_PATH]: [], [OTHER_HEADS]: [] }, context);
const POST_CLAIM = `POST repos/${REPO}/issues/7/comments`;
const timelineOf = (number) => `GET repos/${REPO}/issues/${number}/timeline?per_page=100`;
const TIMELINE_PATH = timelineOf(7);
const headsOf = (branch) => `GET repos/${REPO}/git/matching-refs/heads/${branch}?per_page=100`;
const OTHER_HEADS = headsOf("feature/issue-7-other");

test("a time to live is minutes or hours, from one minute to 24 hours", () => {
  assert.equal(parseTtl("4h"), 4 * HOUR);
  assert.equal(parseTtl("1m"), 60_000);
  assert.equal(parseTtl("24h"), 24 * HOUR);
  assert.equal(parseTtl("1440m"), 24 * HOUR);
  for (const bad of ["25h", "1441m", "0m", "0h", "4", "h", "4d", "1.5h", "-1h", " 4h", ""]) assert.throws(() => parseTtl(bad), /--ttl takes minutes or hours up to 24h/, bad);
});

test("a claim holds until its expiry, and one more millisecond ends it", () => {
  const comments = [claimed(1, "a", NOW + HOUR)];
  assert.deepEqual(claimState(comments, NOW), { holder: { id: 1, session: "a", branch: "feature/issue-7-a", expires: NOW + HOUR }, lost: [], active: true });
  assert.equal(claimState(comments, NOW + HOUR - 1).active, true);
  assert.equal(claimState(comments, NOW + HOUR).active, false);
  assert.equal(claimState(comments, NOW + HOUR).holder.session, "a");
  assert.deepEqual(claimState([], NOW), { holder: null, lost: [], active: false });
});

test("a claim never holds longer than 24 hours after GitHub's creation time", () => {
  const created = NOW - HOUR;
  const forever = [comment(1, "CLAIMED session:a branch:b expires:2099-01-01T00:00:00Z", created)];
  assert.equal(claimState(forever, NOW).holder.expires, created + 24 * HOUR);
  assert.equal(claimState(forever, created + 24 * HOUR - 1).active, true);
  assert.equal(claimState(forever, created + 24 * HOUR).active, false);
  assert.equal(claimState([{ id: 1, body: "CLAIMED session:a branch:b expires:2099-01-01T00:00:00Z" }], NOW).holder.expires, NOW + 24 * HOUR);
});

test("only the first line of a comment claims or releases, in the exact form", () => {
  const not = ["quoted\nCLAIMED session:a branch:b expires:2099-01-01T00:00:00Z", " CLAIMED session:a branch:b expires:2099-01-01T00:00:00Z", "CLAIMED session:a branch:b expires:soon", "CLAIMED session:a branch:b", "CLAIMED session:a branch:b expires:2099-01-01T00:00:00Z and more", "claimed session:a branch:b expires:2099-01-01T00:00:00Z"];
  for (const body of not) assert.equal(claimState([comment(1, body)], NOW).holder, null, body);
  const withNote = claimState([comment(1, `CLAIMED session:a branch:b expires:${at(NOW + HOUR)}\r\nStacked on PR #5139.`)], NOW);
  assert.equal(withNote.active, true);
  const held = claimed(1, "a", NOW + HOUR);
  for (const body of ["RELEASED session:b status:ready", "note\nRELEASED session:a status:ready", "RELEASED session:ab", "RELEASED session:"]) assert.equal(claimState([held, comment(2, body)], NOW).active, true, body);
  for (const body of ["RELEASED session:a status:ready", "RELEASED session:a", "RELEASED session:a status:needs-review\nPR #9 is ready."]) assert.equal(claimState([held, comment(2, body)], NOW).holder, null, body);
});

test("the comment GitHub numbered first holds, whatever order the list comes in", () => {
  const first = claimed(11, "a", NOW + 4 * HOUR, NOW - 2000);
  const second = claimed(12, "b", NOW + 4 * HOUR, NOW - 1000);
  for (const comments of [[first, second], [second, first]]) {
    const state = claimState(comments, NOW);
    assert.equal(state.holder.session, "a");
    assert.deepEqual(state.lost.map((claim) => [claim.id, claim.session]), [[12, "b"]]);
  }
  assert.equal(claimState([{ ...first, id: "11" }, { ...second, id: "9" }], NOW).holder.session, "b");
});

test("a lost claim never holds later, a release frees the issue, and the holder renews", () => {
  const first = claimed(1, "a", NOW - 2 * HOUR, NOW - 6 * HOUR);
  const lost = claimed(2, "b", NOW + HOUR, NOW - 5 * HOUR);
  assert.equal(claimState([first, lost], NOW).holder.session, "a");
  assert.equal(claimState([first, lost], NOW).active, false);
  const renewed = claimed(3, "a", NOW + HOUR, NOW - 3 * HOUR);
  assert.deepEqual([claimState([first, lost, renewed], NOW).holder.id, claimState([first, lost, renewed], NOW).active], [3, true]);
  const after = claimed(4, "b", NOW + HOUR, NOW - 2 * HOUR);
  assert.equal(claimState([first, after], NOW).holder.session, "b");
  const atExpiry = claimed(4, "b", NOW + HOUR, NOW - 2 * HOUR - 1);
  assert.equal(claimState([first, atExpiry], NOW).holder.session, "a");
  const released = comment(5, "RELEASED session:a status:ready", NOW - 5 * HOUR - 1000);
  const next = claimed(6, "b", NOW + HOUR, NOW - 5 * HOUR);
  assert.deepEqual(claimState([first, released, next], NOW).holder.session, "b");
  assert.deepEqual(claimState([first, lost, released], NOW), { holder: null, lost: [], active: false });
});

test("--session defaults to CLAUDE_CODE_SESSION_ID before CODEX_SESSION_ID", () => {
  const both = claimRun(["claim", "7"], {}, { ...CLOCK, env: { CODEX_SESSION_ID: "codex", CLAUDE_CODE_SESSION_ID: "claude" } });
  assert.match(posts(both.out)[0].body.body, /^CLAIMED session:claude /);
});

test("claim posts the comment first and leaves the labels for the confirming run", () => {
  const result = claimRun(["claim", "7"]);
  assert.equal(result.code, 0, result.err);
  assert.deepEqual(posts(result.out), [{ request: POST_CLAIM, body: { body: "CLAIMED session:me branch:feature/issue-7-me expires:2026-11-20T06:00:00Z" } }]);
  assert.match(result.out, /#7: post the comment, record the comments again and run claim again for the label requests\n/);
  const stated = claimRun(["claim", "7", "--ttl", "30m", "--session", "s-1", "--branch", "claude/x"], {}, { now: () => NOW, env: {}, branch: () => assert.fail("read the branch") });
  assert.equal(posts(stated.out)[0].body.body, "CLAIMED session:s-1 branch:claude/x expires:2026-11-20T02:30:00Z");
  assert.equal(posts(claimRun(["claim", "7"], {}, { ...CLOCK, env: { CODEX_SESSION_ID: "codex" } }).out)[0].body.body, "CLAIMED session:codex branch:feature/issue-7-me expires:2026-11-20T06:00:00Z");
});

test("the confirming run sets status:in-progress and drops ready, triage and needs-review", () => {
  const comments = [claimed(1, "me", NOW + 4 * HOUR, NOW - 1000)];
  const result = claimRun(["claim", "7"], { comments });
  assert.equal(result.code, 0, result.err);
  assert.deepEqual(posts(result.out), [
    { request: `POST repos/${REPO}/issues/7/labels`, body: { labels: ["status:in-progress"] } },
    { request: `DELETE repos/${REPO}/issues/7/labels/status%3Aready`, body: null },
  ]);
  assert.match(result.out, /#7: held by session me on feature\/issue-7-me until 2026-11-20T06:00:00Z\n/);
  const labelled = claimRun(["claim", "7"], { comments, issue: { ...READY_ISSUE, labels: ["status:in-progress", "status:triage", "status:needs-review", "size:S"] } });
  assert.deepEqual(posts(labelled.out).map((post) => post.request), [`DELETE repos/${REPO}/issues/7/labels/status%3Atriage`, `DELETE repos/${REPO}/issues/7/labels/status%3Aneeds-review`]);
});

test("the holder's claim is renewed only when less than half the time to live is left", () => {
  const half = claimRun(["claim", "7"], { comments: [claimed(1, "me", NOW + 2 * HOUR)] });
  assert.deepEqual(posts(half.out).map((post) => post.request), [`POST repos/${REPO}/issues/7/labels`, `DELETE repos/${REPO}/issues/7/labels/status%3Aready`]);
  const less = claimRun(["claim", "7"], { comments: [claimed(1, "me", NOW + 2 * HOUR - 1)] });
  assert.deepEqual(posts(less.out), [{ request: POST_CLAIM, body: { body: "CLAIMED session:me branch:feature/issue-7-me expires:2026-11-20T06:00:00Z" } }]);
  const own = claimRun(["claim", "7"], { comments: [claimed(1, "me", NOW - HOUR, NOW - 5 * HOUR)] });
  assert.equal(own.code, 0, own.err);
  assert.equal(posts(own.out)[0].request, POST_CLAIM);
});

test("claim refuses an issue that an open PR of another branch names, a closed issue and a pull request", () => {
  const taken = claimRun(["claim", "7"], { prs: [{ number: 90, head: { ref: "feature/issue-7-other" }, title: "t", body: "" }] });
  assert.equal(taken.code, 4);
  assert.equal(taken.err, "agent-issue: #7 is named by open PR #90 on feature/issue-7-other\n");
  assert.deepEqual(posts(taken.out), []);
  assert.equal(claimRun(["claim", "7"], { prs: [{ number: 91, headRefName: "x", title: "Fix (#7)", body: "" }] }).code, 4);
  assert.equal(claimRun(["claim", "7"], { prs: [{ number: 92, head: { ref: "x" }, title: "t", body: "Refs #7" }] }).code, 4);
  const own = claimRun(["claim", "7"], { prs: [{ number: 93, head: { ref: "feature/issue-7-me" }, title: "#7", body: "Closes #7" }, { number: 94, head: { ref: "y" }, title: "#8", body: "" }] });
  assert.equal(own.code, 0, own.err);
  assert.equal(posts(own.out).length, 1);
  const closed = claimRun(["claim", "7"], { issue: { ...READY_ISSUE, state: "CLOSED" } });
  assert.deepEqual([closed.code, closed.err, posts(closed.out).length], [4, "agent-issue: #7 is closed\n", 0]);
  assert.equal(claimRun(["claim", "7"], { issue: { ...READY_ISSUE, pull_request: {} } }).code, 2);
});

test("claim refuses an issue another session holds, up to the claim's last millisecond", () => {
  const held = claimRun(["claim", "7"], { comments: [claimed(1, "other", NOW + 1)] });
  assert.equal(held.code, 4);
  assert.equal(held.err, "agent-issue: #7 is held by session other on feature/issue-7-other until 2026-11-20T02:00:00Z\n");
  assert.deepEqual(posts(held.out), []);
  const forced = claimRun(["claim", "7", "--force-expired"], { comments: [claimed(1, "other", NOW + 1)] });
  assert.deepEqual([forced.code, posts(forced.out).length], [4, 0]);
});

test("a claim that ran out with no release is taken over only with --force-expired", () => {
  const comments = [claimed(1, "other", NOW, NOW - 4 * HOUR)];
  const refused = claimRun(["claim", "7"], { comments });
  assert.equal(refused.code, 4);
  assert.equal(refused.err, "agent-issue: #7: the claim of session other on feature/issue-7-other ran out 2026-11-20T02:00:00Z with no release; read that branch, then pass --force-expired\n");
  assert.deepEqual(posts(refused.out), []);
  const forced = claimRun(["claim", "7", "--force-expired"], { comments });
  assert.equal(forced.code, 0, forced.err);
  assert.deepEqual(posts(forced.out).map((post) => post.request), [POST_CLAIM]);
  const released = claimRun(["claim", "7"], { comments: [...comments, comment(2, "RELEASED session:other status:ready")] });
  assert.deepEqual([released.code, posts(released.out).length], [0, 1]);
});

function live(script) {
  const calls = [];
  const run = (args, input) => {
    const key = `${args[2]} ${args[3]}`;
    calls.push(input ? `${key} ${input}` : key);
    const answers = script[key];
    if (!answers?.length) return { status: 1, stdout: "", stderr: `no recorded answer for ${key}` };
    const answer = answers.length > 1 ? answers.shift() : answers[0];
    if (answer instanceof Error) return { status: 1, stdout: "", stderr: answer.message };
    return { status: 0, stdout: Array.isArray(answer) ? answer.map((item) => JSON.stringify(item)).join("\n") : JSON.stringify(answer), stderr: "" };
  };
  return { run, calls };
}

function liveClaim(session, commentReads, extra = {}) {
  const script = { [accessOf("owner")]: [{ permission: "admin" }], [ISSUE_PATH]: [READY_ISSUE], [PRS_PATH]: [[]], [TIMELINE_PATH]: [[]], [OTHER_HEADS]: [[]], [COMMENTS_PATH]: commentReads, [POST_CLAIM]: [{ id: 99 }], [`POST repos/${REPO}/issues/7/labels`]: [[]], [`DELETE repos/${REPO}/issues/7/labels/status%3Aready`]: [{}], ...extra };
  const { run, calls } = live(script);
  let out = "";
  let err = "";
  const code = main(["claim", "7", "--session", session, "--branch", `feature/issue-7-${session}`], { out: (text) => { out += text; }, err: (text) => { err += text; }, run, now: () => NOW, env: {} });
  return { code, out, err, writes: calls.filter((call) => !call.startsWith("GET ")) };
}

test("of two sessions that both post a claim, the one GitHub numbered first wins and the other takes its comment back", () => {
  const first = claimed(101, "east", NOW + 4 * HOUR, NOW);
  const second = claimed(102, "west", NOW + 4 * HOUR, NOW);
  const both = [second, first];
  const east = liveClaim("east", [[], both]);
  assert.equal(east.code, 0, east.err);
  assert.deepEqual(east.writes, [
    `POST repos/${REPO}/issues/7/comments {"body":"CLAIMED session:east branch:feature/issue-7-east expires:2026-11-20T06:00:00Z"}`,
    `POST repos/${REPO}/issues/7/labels {"labels":["status:in-progress"]}`,
    `DELETE repos/${REPO}/issues/7/labels/status%3Aready`,
  ]);
  assert.equal(east.out, "#7: held by session east on feature/issue-7-east until 2026-11-20T06:00:00Z\n");
  const west = liveClaim("west", [[], both], { [`DELETE repos/${REPO}/issues/comments/102`]: [{}] });
  assert.equal(west.code, 4);
  assert.deepEqual(west.writes, [
    `POST repos/${REPO}/issues/7/comments {"body":"CLAIMED session:west branch:feature/issue-7-west expires:2026-11-20T06:00:00Z"}`,
    `DELETE repos/${REPO}/issues/comments/102`,
  ]);
  assert.equal(west.err, "agent-issue: #7 is held by session east on feature/issue-7-east until 2026-11-20T06:00:00Z; deleted this session's later claim\n");
  const eastAlone = liveClaim("east", [[], [first]]);
  assert.deepEqual([eastAlone.code, eastAlone.writes.length], [0, 3]);
  const lateWest = liveClaim("west", [[first]]);
  assert.deepEqual([lateWest.code, lateWest.writes], [4, []]);
});

test("the loser of a race in a dry run is told to delete its comment", () => {
  const result = claimRun(["claim", "7"], { comments: [claimed(101, "east", NOW + 4 * HOUR, NOW), claimed(102, "me", NOW + 4 * HOUR, NOW), claimed(103, "north", NOW + 4 * HOUR, NOW)] });
  assert.equal(result.code, 4);
  assert.deepEqual(posts(result.out), [{ request: `DELETE repos/${REPO}/issues/comments/102`, body: null }]);
  assert.match(result.err, /until 2026-11-20T06:00:00Z; delete this session's later claim\n$/);
});

test("a claim that GitHub's list does not show after the post is an error, with no label written and no second post", () => {
  const hidden = liveClaim("east", [[]]);
  assert.equal(hidden.code, 1);
  assert.equal(hidden.err, "agent-issue: the claim on #7 was posted but GitHub's comment list does not show it yet: run claim again\n");
  assert.deepEqual(hidden.writes.map((write) => write.split(" ").slice(0, 2).join(" ")), [POST_CLAIM]);
  const offline = liveClaim("east", [new Error("error connecting to api.github.com")], { [ISSUE_PATH]: [new Error("error connecting to api.github.com")] });
  assert.deepEqual([offline.code, offline.writes], [1, []]);
  assert.match(offline.err, /^agent-issue: GET repos\/Iqleb\/Iqleb\/issues\/7 failed: error connecting to api\.github\.com\n$/);
});

function skewedGh(comments, lag) {
  const writes = [];
  let next = 200;
  const run = (args, input) => {
    const [method, route] = [args[2], args[3]];
    if (method !== "GET") writes.push(`${method} ${route}`);
    if (`${method} ${route}` === ISSUE_PATH) return { status: 0, stdout: JSON.stringify(READY_ISSUE), stderr: "" };
    if (`${method} ${route}` === accessOf("owner")) return { status: 0, stdout: JSON.stringify({ permission: "admin" }), stderr: "" };
    if ([PRS_PATH, TIMELINE_PATH, OTHER_HEADS].includes(`${method} ${route}`)) return { status: 0, stdout: "", stderr: "" };
    if (`${method} ${route}` === COMMENTS_PATH) return { status: 0, stdout: comments.map((kept) => JSON.stringify(kept)).join("\n"), stderr: "" };
    if (`${method} ${route}` === POST_CLAIM) {
      const posted = { id: next++, body: JSON.parse(input).body, created_at: at(NOW - lag), user: { login: "owner" } };
      comments.push(posted);
      return { status: 0, stdout: JSON.stringify(posted), stderr: "" };
    }
    const deleted = route.match(/^repos\/[^/]+\/[^/]+\/issues\/comments\/(\d+)$/);
    if (method === "DELETE" && deleted) {
      comments.splice(comments.findIndex((kept) => String(kept.id) === deleted[1]), 1);
      return { status: 0, stdout: "", stderr: "" };
    }
    return { status: 1, stdout: "", stderr: `unexpected ${method} ${route}` };
  };
  return { run, writes };
}

test("a forced claim that loses to an expiry GitHub's clock has not reached says so, takes its comment back and never piles up", () => {
  const holder = claimed(1, "other", NOW - 5 * 60_000, NOW - 4 * HOUR);
  const comments = [holder];
  const gh = skewedGh(comments, 10 * 60_000);
  for (const round of [1, 2]) {
    let err = "";
    const code = main(["claim", "7", "--force-expired", "--session", "me", "--branch", "feature/issue-7-me"], { out: () => {}, err: (text) => { err += text; }, run: gh.run, now: () => NOW, env: {} });
    assert.equal(code, 4, `round ${round}: ${err}`);
    assert.equal(err, "agent-issue: #7 lost to session other on feature/issue-7-other, whose claim holds until 2026-11-20T01:55:00Z by GitHub's comment times; deleted this session's later claim\n");
    assert.deepEqual(comments, [holder]);
  }
  assert.deepEqual(gh.writes, [POST_CLAIM, `DELETE repos/${REPO}/issues/comments/200`, POST_CLAIM, `DELETE repos/${REPO}/issues/comments/201`]);
});

test("release sets the status before it posts the release, and needs-review when an open PR is no draft", () => {
  const issue = { ...READY_ISSUE, labels: ["status:in-progress", "status:ready", "P2-Medium"] };
  const comments = [claimed(1, "me", NOW + HOUR)];
  const paused = claimRun(["release", "7"], { issue, comments, prs: [{ number: 9, draft: true, head: { ref: "feature/issue-7-me" }, title: "#7", body: "" }, { number: 10, draft: false, head: { ref: "z" }, title: "#8", body: "" }] });
  assert.equal(paused.code, 0, paused.err);
  assert.deepEqual(posts(paused.out), [
    { request: `DELETE repos/${REPO}/issues/7/labels/status%3Ain-progress`, body: null },
    { request: POST_CLAIM, body: { body: "RELEASED session:me status:ready" } },
  ]);
  assert.match(paused.out, /#7: would release as ready\n/);
  const ready = claimRun(["release", "7"], { issue, comments, prs: [{ number: 9, draft: false, head: { ref: "feature/issue-7-me" }, title: "#7", body: "" }] });
  assert.deepEqual(posts(ready.out), [
    { request: `POST repos/${REPO}/issues/7/labels`, body: { labels: ["status:needs-review"] } },
    { request: `DELETE repos/${REPO}/issues/7/labels/status%3Ain-progress`, body: null },
    { request: `DELETE repos/${REPO}/issues/7/labels/status%3Aready`, body: null },
    { request: POST_CLAIM, body: { body: "RELEASED session:me status:needs-review" } },
  ]);
  const stated = cli(["release", "7", "--status", "needs-review", "--session", "me"], { [ISSUE_PATH]: issue, [COMMENTS_PATH]: comments }, { now: () => NOW, env: {} });
  assert.equal(stated.code, 0, stated.err);
  assert.equal(posts(stated.out).at(-1).body.body, "RELEASED session:me status:needs-review");
  assert.doesNotMatch(stated.out, /pulls/);
  assert.equal(posts(claimRun(["release", "7", "--status", "ready"], { issue, comments, prs: [{ number: 9, draft: false, head: { ref: "x" }, title: "#7", body: "" }] }).out).at(-1).body.body, "RELEASED session:me status:ready");
});

test("release frees an own claim that ran out, only drops the label on a closed issue, and leaves another session's claim", () => {
  const issue = { ...READY_ISSUE, labels: ["status:in-progress"] };
  const stale = claimRun(["release", "7"], { issue, comments: [claimed(1, "me", NOW - HOUR, NOW - 5 * HOUR)] });
  assert.deepEqual(posts(stale.out).map((post) => post.request), [`POST repos/${REPO}/issues/7/labels`, `DELETE repos/${REPO}/issues/7/labels/status%3Ain-progress`, POST_CLAIM]);
  const closed = claimRun(["release", "7", "--status", "ready"], { issue: { ...issue, state: "closed" }, comments: [claimed(1, "me", NOW + HOUR)] });
  assert.deepEqual(posts(closed.out), [
    { request: `DELETE repos/${REPO}/issues/7/labels/status%3Ain-progress`, body: null },
    { request: POST_CLAIM, body: { body: "RELEASED session:me status:closed" } },
  ]);
  const other = claimRun(["release", "7"], { issue, comments: [claimed(1, "other", NOW + HOUR)] });
  assert.deepEqual([other.code, posts(other.out).length], [4, 0]);
  assert.match(other.err, /#7 is held by session other/);
  for (const comments of [[], [claimed(1, "other", NOW - HOUR, NOW - 5 * HOUR)], [claimed(1, "me", NOW + HOUR), comment(2, "RELEASED session:me status:ready")]]) {
    const none = claimRun(["release", "7"], { issue, comments });
    assert.deepEqual([none.code, posts(none.out).length], [0, 0]);
    assert.match(none.out, /#7: session me holds no claim; nothing released\n/);
  }
});

test("a live release writes through gh api", () => {
  const { run, calls } = live({ [accessOf("owner")]: [{ permission: "admin" }], [ISSUE_PATH]: [{ ...READY_ISSUE, labels: ["status:in-progress"] }], [COMMENTS_PATH]: [[claimed(1, "me", NOW + HOUR)]], [`POST repos/${REPO}/issues/7/labels`]: [[]], [`DELETE repos/${REPO}/issues/7/labels/status%3Ain-progress`]: [{}], [POST_CLAIM]: [{ id: 5 }] });
  let out = "";
  assert.equal(main(["release", "7", "--status", "ready", "--session", "me"], { out: (text) => { out += text; }, err: (text) => assert.fail(text), run, now: () => NOW, env: {} }), 0);
  assert.equal(out, "#7: released as ready\n");
  assert.deepEqual(calls.slice(3), [`POST repos/${REPO}/issues/7/labels {"labels":["status:ready"]}`, `DELETE repos/${REPO}/issues/7/labels/status%3Ain-progress`, `POST repos/${REPO}/issues/7/comments {"body":"RELEASED session:me status:ready"}`]);
});

test("next leaves out a held issue and lists an in-progress one whose claim ran out", () => {
  const readyPath = `GET repos/${REPO}/issues?state=open&labels=status:ready&per_page=100`;
  const claimedPath = `GET repos/${REPO}/issues?state=open&labels=status:in-progress&per_page=100`;
  const commentsOf = (number) => `GET repos/${REPO}/issues/${number}/comments?per_page=100`;
  const ready = [queueIssue(50, "held", ["P0-Critical", "status:ready"]), queueIssue(51, "free", ["P1-High", "status:ready"]), { ...queueIssue(52, "no comment", ["P2-Medium", "status:ready"]), comments: 0 }, queueIssue(53, "ran out", ["P2-Medium", "status:ready"]), queueIssue(58, "beyond the limit", ["P3-Low", "status:ready"])];
  const inProgress = [queueIssue(54, "stale", ["P0-Critical", "status:in-progress"]), queueIssue(55, "working", ["P0-Critical", "status:in-progress"]), queueIssue(56, "by hand", ["P0-Critical", "status:in-progress"]), { ...queueIssue(57, "by hand, no comment", ["P0-Critical", "status:in-progress"]), comments: 0 }, queueIssue(59, "released", ["P0-Critical", "status:in-progress"])];
  const recorded = {
    [readyPath]: ready,
    [claimedPath]: inProgress,
    [PRS_PATH]: [],
    [commentsOf(50)]: [claimed(1, "a", NOW + 1)],
    [commentsOf(51)]: [comment(2, "a note")],
    [commentsOf(53)]: [claimed(3, "a", NOW, NOW - 4 * HOUR)],
    [commentsOf(54)]: [claimed(4, "gone", NOW - HOUR, NOW - 5 * HOUR)],
    [commentsOf(55)]: [claimed(5, "busy", NOW + HOUR)],
    [commentsOf(56)]: [comment(6, "taking this")],
    [commentsOf(59)]: [claimed(7, "a", NOW - HOUR, NOW - 5 * HOUR), comment(8, "RELEASED session:a status:ready")],
  };
  Object.assign(recorded, Object.fromEntries([...ready, ...inProgress].map((issue) => [timelineOf(issue.number), []])));
  const result = cli(["next", "--limit", "4"], recorded, { now: () => NOW });
  assert.equal(result.code, 0, result.err);
  assert.equal(result.out.split("\n").filter((line) => line.startsWith("#")).join("\n"), "#54  P0  -  -  stale (claim of gone on feature/issue-7-gone ran out 2026-11-20T01:00:00Z)\n#51  P1  -  -  free\n#52  P2  -  -  no comment\n#53  P2  -  -  ran out");
  assert.doesNotMatch(result.out, /issues\/5[278]\/comments/);
  const withPr = cli(["next"], { ...recorded, [PRS_PATH]: [{ head: { ref: "feature/issue-54-x" }, title: "t", body: "" }] }, { now: () => NOW });
  assert.doesNotMatch(withPr.out, /#54/);
  const { [commentsOf(51)]: dropped, [commentsOf(53)]: alsoDropped, ...partial } = recorded;
  const unanswered = cli(["next", "--limit", "4"], partial, { now: () => NOW });
  assert.equal(unanswered.code, 1);
  assert.equal(unanswered.err, `agent-issue: ${commentsOf(51)}, ${commentsOf(53)} unanswered: pass --recorded with the answers\n`);
  assert.doesNotMatch(unanswered.out, /issues\/58\/comments/);
});

const readyFormIssue = (number, title, body, labels = []) => ({ number, title, body, labels: [...labels, "status:ready"].map((name) => ({ name })), milestone: null });

test("agent-issue next ranks and shows a body-only form answer", () => {
  const queue = rankQueue([readyFormIssue(7, "plain", ""), readyFormIssue(8, "form", "### Problem\n\nx\n\n### Priority\n\nP2\n\n### Size\n\nS"), readyFormIssue(9, "labelled", "", ["P3-Low"])]);
  assert.deepEqual(queue.map((issue) => issue.number), [8, 9, 7]);
  assert.equal(renderQueue(queue), "issue  pri  size  milestone  title\n#8  P2  -  -  form\n#9  P3  -  -  labelled\n#7  -  -  -  plain\n");
});

test("intake lists open issues with no status or only triage that no open PR names", () => {
  const all = `GET repos/${REPO}/issues?state=open&per_page=100`;
  const issues = [
    queueIssue(50, "fresh", ["P2-Medium"]),
    queueIssue(51, "in triage", ["status:triage"]),
    queueIssue(52, "ready already", ["P1-High", "status:ready"]),
    queueIssue(53, "owner", ["status:needs-owner"]),
    queueIssue(54, "named by a PR", ["P0-Critical"]),
    { ...queueIssue(55, "a pull request", []), pull_request: {} },
  ];
  const result = cli(["intake"], { [all]: issues, [PRS_PATH]: [{ number: 9, title: "#54 fix", body: "", head: { ref: "x" } }] });
  assert.equal(result.code, 0, result.err);
  assert.match(result.out, /#50 {2}P2/);
  assert.match(result.out, /#51 {2}-/);
  assert.doesNotMatch(result.out, /#5[2-5] /);
  assert.ok(result.out.indexOf("#50") < result.out.indexOf("#51"));
  assert.match(cli(["intake"], { [all]: [issues[2]], [PRS_PATH]: [] }).out, /no open issue waits for intake\n/);
  assert.equal(cli(["intake", "--limit", "0"], {}).code, 2);
});

test("ready sets status:ready, drops triage and posts a READY comment", () => {
  const issue = { number: 7, state: "open", title: "seven", labels: [{ name: "P2-Medium" }, { name: "status:triage" }], body: "### Acceptance criteria\n\n- [ ] it works\n" };
  const run = (changed) => claimRun(["ready", "7"], { issue: changed });
  const result = run(issue);
  assert.equal(result.code, 0, result.err);
  assert.deepEqual(posts(result.out), [
    { request: `POST repos/${REPO}/issues/7/labels`, body: { labels: ["status:ready"] } },
    { request: `DELETE repos/${REPO}/issues/7/labels/status%3Atriage`, body: null },
    { request: POST_CLAIM, body: { body: "READY session:me" } },
  ]);
  assert.match(result.out, /#7: would mark ready\n/);
  const again = run({ ...issue, labels: [{ name: "P2-Medium" }, { name: "status:ready" }] });
  assert.equal(again.code, 0, again.err);
  assert.deepEqual(posts(again.out), []);
  assert.match(again.out, /#7: already ready\n/);
  const both = run({ ...issue, labels: [{ name: "P2-Medium" }, { name: "status:ready" }, { name: "status:triage" }] });
  assert.deepEqual(posts(both.out).map((post) => post.request), [`DELETE repos/${REPO}/issues/7/labels/status%3Atriage`, POST_CLAIM]);
});

test("ready refuses an issue without a priority or criteria, a held status or a closed issue", () => {
  const base = { number: 7, state: "open", title: "seven", labels: [{ name: "P2-Medium" }], body: "- [ ] it works\n" };
  const run = (issue) => claimRun(["ready", "7"], { issue });
  const cases = [
    [{ ...base, labels: [] }, /has no priority/],
    [{ ...base, body: "no boxes" }, /has no acceptance checkbox/],
    [{ ...base, labels: [{ name: "P2-Medium" }, { name: "status:blocked" }] }, /has status:blocked; only an issue waiting for intake/],
    [{ ...base, labels: [{ name: "P2-Medium" }, { name: "status:in-progress" }] }, /has status:in-progress/],
    [{ ...base, state: "closed" }, /#7 is closed/],
  ];
  for (const [issue, message] of cases) {
    const result = run(issue);
    assert.equal(result.code, 2, result.out);
    assert.match(result.err, message);
    assert.deepEqual(posts(result.out), []);
  }
});

const HEAD_SHA = "170197717aaaabbbbccccddddeeeeffff0000111";
const OPEN_ISSUE = { number: 7, state: "open", title: "seven", labels: [{ name: "P2-Medium" }, { name: "status:ready" }], body: "- [ ] it works\n" };
const withLabels = (...labels) => ({ ...OPEN_ISSUE, labels: labels.map((name) => ({ name })) });
const released = (line) => [claimed(1, "gone", NOW - HOUR, NOW - 5 * HOUR), comment(2, line), comment(3, "RELEASED session:gone status:ready")];
const PARKED = released("PARKED: the fresh attempt failed review / unblock: one more fix / branch feature/issue-5789");
const merged = (body, mergedAt = "2026-11-19T00:00:00Z") => ({ event: "cross-referenced", source: { issue: { number: 90, title: "t", body, pull_request: { merged_at: mergedAt } } } });
const recordedFor = ({ issue = OPEN_ISSUE, comments = [], prs = [], timeline = [], refs } = {}) => ({ [ISSUE_PATH]: issue, [COMMENTS_PATH]: comments, [PRS_PATH]: prs, [TIMELINE_PATH]: timeline, ...(refs ? { [OTHER_HEADS]: refs } : {}) });
const verdict = (scenario) => {
  const result = cli(["eligibility", "7"], recordedFor(scenario), { now: () => NOW, env: {} });
  assert.equal(result.code, 0, result.err);
  const [entry] = JSON.parse(result.out.slice(result.out.indexOf("[\n"), result.out.lastIndexOf("\n]") + 2));
  return [entry.eligible, entry.reasons.map((reason) => reason.code)];
};
const nextRows = (scenario) => {
  const issue = { ...(scenario.issue ?? OPEN_ISSUE), comments: scenario.comments?.length ?? 0 };
  const recorded = { ...recordedFor({ ...scenario, issue }), [`GET repos/${REPO}/issues?state=open&labels=status:ready&per_page=100`]: [issue], [`GET repos/${REPO}/issues?state=open&labels=status:in-progress&per_page=100`]: [] };
  const result = cli(["next"], recorded, { now: () => NOW });
  assert.equal(result.code, 0, result.err);
  return result.out.split("\n").filter((line) => line.startsWith("#"));
};

const INELIGIBLE = [
  ["a released label over a parked issue", { comments: PARKED }, ["parked"]],
  ["an explicit HOLD line", { comments: [comment(1, "HOLD: the owner decides first")] }, ["parked"]],
  ["an epic", { issue: withLabels("P1-High", "status:ready", "type:epic") }, ["epic"]],
  ["a parent with open sub-issues", { issue: { ...OPEN_ISSUE, sub_issues_summary: { total: 4, completed: 2 } } }, ["parent"]],
  ["a blocked label", { issue: withLabels("P2-Medium", "status:ready", "status:blocked") }, ["blocked"]],
  ["an open dependency", { issue: { ...OPEN_ISSUE, issue_dependencies_summary: { blocked_by: 1 } } }, ["blocked"]],
  ["an owner decision", { issue: withLabels("P2-Medium", "status:ready", "status:needs-owner") }, ["needs-owner"]],
  ["a pending review", { issue: withLabels("P2-Medium", "status:ready", "status:needs-review") }, ["needs-review"]],
  ["a finished session on an issue without criteria", { issue: { ...withLabels("P2-Medium", "status:ready", "agent:done"), body: "seven" } }, ["delivered"]],
  ["a finished session with every box ticked", { issue: { ...withLabels("P2-Medium", "status:ready", "agent:done"), body: "- [x] it works\n" } }, ["delivered"]],
  ["every box ticked", { issue: { ...OPEN_ISSUE, body: "- [x] it works\n" } }, ["delivered"]],
  ["a merged PR that closes it", { timeline: [merged("Closes #7")] }, ["delivered"]],
  ["a live claim", { comments: [claimed(1, "other", NOW + HOUR)] }, ["claimed"]],
  ["a foreign train PR that names it", { prs: [{ number: 90, head: { ref: "integration/train" }, base: { ref: "main" }, title: "train", body: "Closes #7" }] }, ["open-pr"]],
];

test("next, claim, ready and eligibility agree on what is not executable", () => {
  for (const [name, scenario, codes] of INELIGIBLE) {
    assert.deepEqual(verdict(scenario), [false, codes], name);
    assert.deepEqual(nextRows(scenario), [], name);
    const claim = cli(["claim", "7", "--force-expired"], recordedFor(scenario), CLOCK);
    assert.deepEqual([claim.code, posts(claim.out)], [4, []], name);
    const marked = cli(["ready", "7"], recordedFor(scenario), CLOCK);
    assert.deepEqual([marked.code, posts(marked.out)], [2, []], name);
  }
});

test("an open, unmerged, failed, partial or lifted record stays eligible", () => {
  for (const scenario of [
    {},
    { timeline: [merged("Closes #7", null), merged("Refs #7"), merged("Closes #8"), { event: "labeled" }] },
    { issue: { ...OPEN_ISSUE, state_reason: "reopened" }, timeline: [merged("Closes #7")] },
    { issue: { ...OPEN_ISSUE, sub_issues_summary: { total: 2, completed: 2 } } },
    { comments: [...PARKED, comment(4, "UNPARKED: fix the abort case")] },
    { comments: released("note: not PARKED: here") },
  ]) {
    assert.deepEqual(verdict(scenario), [true, []], JSON.stringify(scenario));
    assert.equal(nextRows(scenario).length, 1, JSON.stringify(scenario));
  }
});

test("an expired claim is taken over only after its live branch head is read", () => {
  const comments = [claimed(1, "other", NOW - HOUR, NOW - 5 * HOUR)];
  const prs = [{ number: 90, head: { ref: "feature/issue-7-other" }, title: "t", body: "" }];
  const refs = [{ ref: "refs/heads/feature/issue-7-other-2", object: { sha: "f".repeat(40) } }, { ref: "refs/heads/feature/issue-7-other", object: { sha: HEAD_SHA } }];
  const take = (extra, scenario = {}) => cli(["claim", "7", "--force-expired", "--branch", "feature/issue-7-other", ...extra], recordedFor({ comments, prs, refs, ...scenario }), CLOCK);
  for (const extra of [[], ["--head", "f".repeat(40)], ["--head", "170197"]]) {
    const stale = take(extra);
    assert.deepEqual([stale.code, posts(stale.out)], [4, []], extra.join(" "));
    assert.ok(stale.err.includes(`feature/issue-7-other is at ${HEAD_SHA}`), stale.err);
  }
  for (const head of [HEAD_SHA, HEAD_SHA.slice(0, 9)]) assert.equal(posts(take(["--head", head]).out)[0].request, POST_CLAIM, head);
  assert.equal(posts(take([], { refs: [] }).out)[0].request, POST_CLAIM);
  const retarget = cli(["claim", "7", "--force-expired", "--head", HEAD_SHA], recordedFor({ comments, prs, refs }), CLOCK);
  assert.deepEqual([retarget.code, posts(retarget.out)], [4, []]);
  assert.match(retarget.err, /named by open PR #90 on feature\/issue-7-other/);
});

test("release never restores status:ready over a hold", () => {
  const comments = [comment(1, "PARKED: needs Windows"), claimed(2, "me", NOW + HOUR)];
  const parked = claimRun(["release", "7"], { issue: withLabels("status:in-progress"), comments });
  assert.deepEqual(posts(parked.out)[0].body, { labels: ["status:blocked"] });
  assert.equal(posts(parked.out).at(-1).body.body, "RELEASED session:me status:blocked");
  const owner = claimRun(["release", "7"], { issue: withLabels("status:in-progress", "status:needs-owner"), comments: [claimed(1, "me", NOW + HOUR)] });
  assert.deepEqual(posts(owner.out).map((post) => post.request), [`DELETE repos/${REPO}/issues/7/labels/status%3Ain-progress`, POST_CLAIM]);
  assert.equal(posts(owner.out).at(-1).body.body, "RELEASED session:me status:needs-owner");
});

test("eligibility with no number reports every ready and in-progress issue and writes nothing", () => {
  const issue = { ...OPEN_ISSUE, comments: 0 };
  const epic = { ...withLabels("P1-High", "status:ready", "type:epic"), number: 8, comments: 0 };
  const result = cli(["eligibility"], { [`GET repos/${REPO}/issues?state=open&labels=status:ready&per_page=100`]: [issue, epic], [`GET repos/${REPO}/issues?state=open&labels=status:in-progress&per_page=100`]: [], [PRS_PATH]: [], [TIMELINE_PATH]: [], [timelineOf(8)]: [] }, { now: () => NOW });
  assert.equal(result.code, 0, result.err);
  assert.deepEqual(posts(result.out), []);
  const report = JSON.parse(result.out.slice(result.out.indexOf("[\n"), result.out.lastIndexOf("\n]") + 2));
  assert.deepEqual(report.map((entry) => [entry.number, entry.eligible]), [[7, true], [8, false]]);
});

test("the holder and a session on the open PR's branch keep claiming once every box is ticked", () => {
  const issue = { ...OPEN_ISSUE, body: "- [x] it works\n" };
  const holder = claimRun(["claim", "7"], { issue, comments: [claimed(1, "me", NOW + HOUR)] });
  assert.equal(holder.code, 0, holder.err);
  const fixer = claimRun(["claim", "7"], { issue, prs: [{ number: 9, head: { ref: "feature/issue-7-me" }, title: "#7", body: "" }] });
  assert.equal(fixer.code, 0, fixer.err);
  assert.equal(claimRun(["claim", "7"], { issue }).code, 4);
});

test("only an explicit UNPARKED: line lifts a hold, whatever order the comments arrive in", () => {
  for (const body of ["PARKED: x", "HOLD (owner): x", "**PARKED:** x", "## HOLD: x"]) assert.equal(verdict({ comments: [comment(1, body)] })[0], false, body);
  for (const body of ["HOLD lifted", "PARKED items are listed below"]) assert.equal(verdict({ comments: [comment(1, body)] })[0], true, body);
  const hold = comment(1, "HOLD (owner): do not land until I decide");
  for (const body of ["DECISION: use crate foo for the parser", "DECISION (default applied): go", "UNPARKED soon?"]) assert.equal(verdict({ comments: [hold, comment(2, body)] })[0], false, body);
  for (const body of ["UNPARKED: go", "UNPARKED (owner): go", "**UNPARKED:** go"]) assert.equal(verdict({ comments: [comment(2, body), hold] })[0], true, body);
});

test("ready never removes status:blocked, also after a lifted hold", () => {
  const comments = [comment(1, "PARKED: x"), comment(2, "UNPARKED: go")];
  const result = claimRun(["ready", "7"], { issue: withLabels("P2-Medium", "status:blocked"), comments });
  assert.deepEqual([result.code, posts(result.out)], [2, []]);
  assert.match(result.err, /has status:blocked/);
});

test("claim refuses a pending review or a hand-set in-progress unless the open PR's branch is claimed", () => {
  for (const status of ["status:needs-review", "status:in-progress"]) {
    const issue = withLabels("P2-Medium", status);
    const refused = claimRun(["claim", "7"], { issue });
    assert.deepEqual([refused.code, posts(refused.out)], [4, []], status);
    const fixer = claimRun(["claim", "7"], { issue, prs: [{ number: 9, head: { ref: "feature/issue-7-me" }, title: "#7", body: "" }] });
    assert.equal(fixer.code, 0, fixer.err);
  }
});

test("eligibility refuses an issue nobody marked ready", () => {
  assert.deepEqual(verdict({ issue: withLabels("status:triage") }), [false, ["not-ready"]]);
  assert.deepEqual(verdict({ issue: withLabels("P2-Medium", "status:in-progress"), comments: [claimed(1, "gone", NOW - HOUR, NOW - 5 * HOUR)] }), [true, []]);
});

test("intake, release and the legacy owner label apply the shared rule", () => {
  const listed = cli(["intake"], { [`GET repos/${REPO}/issues?state=open&per_page=100`]: [queueIssue(60, "epic", ["type:epic"]), queueIssue(61, "legacy owner", ["needs-owner"]), queueIssue(62, "fresh", [])], [PRS_PATH]: [] });
  assert.match(listed.out, /#62 /);
  assert.doesNotMatch(listed.out, /#6[01] /);
  const blocked = claimRun(["release", "7"], { issue: withLabels("status:in-progress", "status:blocked"), comments: [claimed(1, "me", NOW + HOUR)] });
  assert.equal(posts(blocked.out).at(-1).body.body, "RELEASED session:me status:blocked");
});

test("the holder of a live claim renews it whatever the issue became, and nobody else claims it", () => {
  const ending = NOW + HOUR;
  for (const [name, issue, notes] of [
    ["blocked", withLabels("P2-Medium", "status:in-progress", "status:blocked"), []],
    ["an open dependency", { ...withLabels("status:in-progress"), issue_dependencies_summary: { blocked_by: 1 } }, []],
    ["owner-held", withLabels("status:in-progress", "status:needs-owner"), []],
    ["a parent", { ...withLabels("status:in-progress"), sub_issues_summary: { total: 2, completed: 1 } }, []],
    ["parked", withLabels("status:in-progress"), [comment(2, "PARKED: needs Windows")]],
  ]) {
    const run = (session, expires) => claimRun(["claim", "7", "--force-expired"], { issue, comments: [claimed(1, session, expires, NOW - 3 * HOUR), ...notes] });
    const renewed = run("me", ending);
    assert.equal(renewed.code, 0, `${name}: ${renewed.err}`);
    assert.deepEqual(posts(renewed.out).map((post) => [post.request, post.body.body]), [[POST_CLAIM, `CLAIMED session:me branch:feature/issue-7-me expires:${at(NOW + 4 * HOUR)}`]], name);
    for (const [refused, why] of [[run("other", ending), /#7 is held by session other/], [run("other", NOW - HOUR), /#7 is not executable/], [run("me", NOW - HOUR), /#7 is not executable/]]) {
      assert.deepEqual([refused.code, posts(refused.out)], [4, []], name);
      assert.match(refused.err, why, name);
    }
    const lost = claimRun(["claim", "7"], { issue, comments: [claimed(1, "me", NOW - 2 * HOUR, NOW - 3 * HOUR), ...notes, claimed(3, "other", ending, NOW - HOUR), claimed(4, "me", ending, NOW - HOUR / 2)] });
    assert.equal(lost.code, 4, name);
    assert.deepEqual(posts(lost.out).map((post) => post.request), [`DELETE repos/${REPO}/issues/comments/4`], name);
  }
});

test("agent:done leaves an issue with an open criterion executable", () => {
  const issue = { ...withLabels("P2-Medium", "status:ready", "agent:done"), body: "- [x] it reads\n- [ ] it works\n" };
  assert.deepEqual(verdict({ issue, timeline: [merged("Refs #7")] }), [true, []]);
  assert.equal(nextRows({ issue, timeline: [merged("Refs #7")] }).length, 1);
  assert.equal(claimRun(["claim", "7"], { issue }).code, 0);
  assert.deepEqual(verdict({ issue, timeline: [merged("Closes #7")] }), [false, ["delivered"]]);
});

test("a closing keyword in code, in a comment or after a negation delivers nothing", () => {
  for (const body of ["Write `Closes #7` in the body", "``a ` Closes #7``", "```\nCloses #7\n```", "~~~\nCloses #7\n~~~", "<!-- Closes #7 -->", "This does not fix #7", "It doesn't yet close #7.", "It cannot fully resolve #7", "It never fixes #7", "It no longer closes #7", "This does **not** close #7"]) {
    assert.deepEqual(verdict({ timeline: [merged(body)] }), [true, []], body);
  }
  for (const body of ["Closes #7", "`main` moved. Closes #7", "Does not fix #8, but closes #7", "Not run on Windows.\nCloses #7", "Not run on Windows\nCloses #7", "A lone ` here.\nCloses #7 in `main`", "This does not fix #7. The next commit fixes #7", "```x``` is renamed.\nCloses #7", "This not only closes #7 but adds tests", "Whether or not CI runs, this closes #7", "Whether or not CI runs this closes #7"]) {
    assert.deepEqual(verdict({ timeline: [merged(body)] }), [false, ["delivered"]], body);
  }
});

function liveVerdict(comments, access) {
  const { run, calls } = live({ [ISSUE_PATH]: [OPEN_ISSUE], [PRS_PATH]: [[]], [TIMELINE_PATH]: [[]], [COMMENTS_PATH]: [comments], ...access });
  let out = "";
  let err = "";
  assert.equal(main(["eligibility", "7"], { out: (text) => { out += text; }, err: (text) => { err += text; }, run, now: () => NOW, env: {} }), 0, err);
  return { codes: JSON.parse(out)[0].reasons.map((reason) => reason.code), err, lookups: calls.filter((call) => call.includes("/collaborators/")) };
}

const by = (login, id, body, extra = {}) => ({ ...comment(id, body, NOW - HOUR, login), ...extra });
const LIVE_CLAIM = `CLAIMED session:x branch:b expires:${at(NOW + HOUR)}`;

test("a control comment counts only from an account that may write, whatever its association says", () => {
  for (const [permission, trusted] of [["admin", true], ["write", true], ["read", false], ["none", false], [undefined, false]]) {
    const access = { [accessOf("owner")]: [{ permission: "admin" }], [accessOf("guest")]: [{ permission }] };
    const codes = (...comments) => liveVerdict(comments, access).codes;
    const association = { author_association: "MEMBER" };
    assert.deepEqual(codes(by("guest", 1, "HOLD: x", association)), trusted ? ["parked"] : [], `hold ${permission}`);
    assert.deepEqual(codes(by("owner", 1, "HOLD: x"), by("guest", 2, "UNPARKED: go", association)), trusted ? [] : ["parked"], `lift ${permission}`);
    assert.deepEqual(codes(by("guest", 1, LIVE_CLAIM, association)), trusted ? ["claimed"] : [], `claim ${permission}`);
    assert.deepEqual(codes(by("owner", 1, LIVE_CLAIM), by("guest", 2, "RELEASED session:x status:ready", association)), trusted ? [] : ["claimed"], `release ${permission}`);
  }
});

test("a control comment is ignored when the access of its author cannot be read, and the reason is printed", () => {
  const access = { [accessOf("owner")]: [{ permission: "admin" }], [accessOf("guest")]: [new Error("HTTP 502")] };
  const held = by("owner", 1, "HOLD: x");
  const lifted = liveVerdict([held, by("guest", 2, "UNPARKED: go"), by("guest", 3, "UNPARKED: go")], access);
  assert.deepEqual(lifted.codes, ["parked"]);
  assert.equal(lifted.lookups.length, 2);
  assert.equal(lifted.err, `agent-issue: ignored the control comments of guest: ${accessOf("guest")} failed: HTTP 502\n`);
  const nobody = liveVerdict([held, by(null, 2, "UNPARKED: go"), { ...held, id: 3, body: "UNPARKED: go", user: null }], access);
  assert.deepEqual([nobody.codes, nobody.lookups.length], [["parked"], 1]);
});

test("an account without write access can neither block a claim nor end one", () => {
  const access = { [accessOf("guest")]: [{ permission: "read" }], [accessOf("owner")]: [{ permission: "write" }] };
  const mine = claimed(9, "east", NOW + 4 * HOUR, NOW);
  const foreign = by("guest", 1, LIVE_CLAIM);
  const taken = liveClaim("east", [[foreign], [foreign, mine]], access);
  assert.equal(taken.code, 0, taken.err);
  const held = liveClaim("east", [[claimed(1, "other", NOW + HOUR), by("guest", 2, "RELEASED session:other status:ready")]], access);
  assert.deepEqual([held.code, held.writes], [4, []]);
});

test("a comment that controls nothing needs no lookup, and a dry run asks for the missing one", () => {
  assert.deepEqual(liveVerdict([by("guest", 1, "DECISION: go")], {}).lookups, []);
  const dry = cli(["eligibility", "7"], recordedFor({ comments: [by("guest", 1, "HOLD: x")] }), { now: () => NOW, env: {} });
  assert.deepEqual([dry.code, dry.err], [1, `agent-issue: ${accessOf("guest")} is unanswered: pass --recorded with its answer\n`]);
});

test("next and ready ignore a hold from an account without write access", () => {
  const access = { [accessOf("guest")]: { permission: "read" } };
  const hold = by("guest", 1, "HOLD: x");
  const listed = (label) => `GET repos/${REPO}/issues?state=open&labels=${label}&per_page=100`;
  const next = cli(["next"], { ...recordedFor({ comments: [hold] }), ...access, [listed("status:ready")]: [{ ...OPEN_ISSUE, comments: 1 }], [listed("status:in-progress")]: [] }, CLOCK);
  assert.match(next.out, /^#7 /m, next.err);
  const ready = cli(["ready", "7"], { ...recordedFor({ comments: [hold] }), ...access }, CLOCK);
  assert.deepEqual([ready.code, ready.out.includes("#7: already ready")], [0, true], ready.err);
});
