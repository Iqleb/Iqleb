import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { READER_TOKENS } from "./issue-yield.mjs";
import { CANONICAL, FAMILY_TOKENS, GENERIC_TOKENS, PATH_RULES, SCHEMA, TYPE_PRECEDENCE, inferLabels, inferPriority, pathLabel } from "./auto-label-map.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "auto-label-map.mjs");
const ROOT = path.resolve(import.meta.dirname, "../..");
const run = (args, input = "") => spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", input });
const count = (prefix) => SCHEMA.labels.filter((label) => label.name.startsWith(prefix)).length;

test("the schema holds 62 labels, regression and type:chore in nine groups", () => {
  const names = SCHEMA.labels.map((label) => label.name);
  assert.equal(names.length, 64);
  assert.equal(new Set(names).size, 64);
  assert.deepEqual(names.filter((name) => /^P\d/.test(name)), ["P0-Critical", "P1-High", "P2-Medium", "P3-Low"]);
  assert.deepEqual([count("type:"), count("area:"), count("family:"), count("status:"), count("size:"), count("os:"), count("hunt:")], [9, 10, 12, 6, 5, 3, 8]);
  assert.deepEqual(names.filter((name) => !/^(P\d|type:|area:|family:|status:|size:|os:|hunt:)/.test(name)), ["found-by-agent", "agent:autonomous-ok", "agent:done", "security:withheld", "release-blocker", "regression", "tier:beta"]);
  assert.ok(!names.includes("type:defect-class"));
  assert.ok(!names.includes("os:any"));
});

test("every label has a six-digit colour and a description GitHub accepts", () => {
  for (const label of SCHEMA.labels) {
    assert.match(label.color, /^[0-9a-f]{6}$/, label.name);
    assert.equal(typeof label.description, "string", label.name);
    assert.ok(label.description.length > 0 && label.description.length <= 100, label.name);
  }
});

test("neutral grey is the colour of status:triage and of no other label", () => {
  assert.deepEqual(SCHEMA.labels.filter((label) => label.color === "ededed").map((label) => label.name), ["status:triage"]);
});

test("a legacy label is never canonical and names only canonical successors", () => {
  for (const [old, successors] of Object.entries(SCHEMA.legacy)) {
    assert.ok(!CANONICAL.has(old), old);
    for (const successor of successors) assert.ok(CANONICAL.has(successor), `${old} -> ${successor}`);
  }
});

test("the family table holds every reader token exactly once and only canonical families", () => {
  const all = Object.values(FAMILY_TOKENS).flat();
  assert.deepEqual([...all].sort(), [...READER_TOKENS].sort());
  for (const family of Object.keys(FAMILY_TOKENS)) assert.ok(CANONICAL.has(family), family);
  for (const token of GENERIC_TOKENS) assert.ok(all.includes(token), token);
  assert.deepEqual(TYPE_PRECEDENCE.slice().sort(), SCHEMA.labels.map((label) => label.name).filter((name) => name.startsWith("type:")).sort());
});

test("a path rule names a canonical area and, except the issue forms, a path of the repository", () => {
  for (const [prefix, label] of PATH_RULES) {
    assert.ok(CANONICAL.has(label), label);
    if (prefix === ".github/ISSUE_TEMPLATE/") continue;
    const exists = fs.existsSync(path.join(ROOT, prefix)) || fs.readdirSync(path.join(ROOT, path.dirname(prefix))).some((name) => name.startsWith(path.basename(prefix)));
    assert.ok(exists, prefix);
  }
});

test("a path maps to its area, the narrower rule first", () => {
  assert.equal(pathLabel("iqleb-image/src/svg.rs"), "area:backend");
  assert.equal(pathLabel("core/src/read/xls.rs"), "area:backend");
  assert.equal(pathLabel("core/fuzz/Cargo.lock"), "area:security");
  assert.equal(pathLabel("src/App.tsx"), "area:frontend");
  assert.equal(pathLabel("src-tauri/shell-ext/src/lib.rs"), "area:desktop-shell");
  assert.equal(pathLabel("cli/src/main.rs"), "area:cli");
  assert.equal(pathLabel("xtask/src/agent_skills/bodies.rs"), "area:ai-agents");
  assert.equal(pathLabel("scripts/agent-hooks/guard-files.mjs"), "area:ai-agents");
  assert.equal(pathLabel("xtask/src/preflight/steps.rs"), "area:devops");
  assert.equal(pathLabel("xtask/src/main.rs"), "area:infra");
  assert.equal(pathLabel("bench/run.mjs"), "area:infra");
  assert.equal(pathLabel(".github/dependabot.yml"), "area:dependencies");
  assert.equal(pathLabel(".github/ISSUE_TEMPLATE/00-bug-report.yml"), "area:workflows");
  assert.equal(pathLabel(".github/workflows/ci.yml"), "area:devops");
  assert.equal(pathLabel("./scripts/ci/docs-lint.mjs"), "area:devops");
  assert.equal(pathLabel("formats/src/lib.rs"), null);
  assert.equal(pathLabel("README.md"), null);
});

test("an issue with no priority anywhere gets status:triage and no priority", () => {
  assert.deepEqual(inferLabels({ title: "Simplify plain handling of stdin piping" }), ["status:triage"]);
  assert.equal(inferPriority({ title: "Simplify plain handling of stdin piping" }), null);
});

test("a title prefix gives the priority: P0 to P3 by name, P4 as P3-Low, suffixes accepted", () => {
  assert.equal(inferPriority({ title: "[P0] x" }), "P0-Critical");
  assert.equal(inferPriority({ title: "[P1] x" }), "P1-High");
  assert.equal(inferPriority({ title: "[P2] x" }), "P2-Medium");
  assert.equal(inferPriority({ title: "[P3] x" }), "P3-Low");
  assert.equal(inferPriority({ title: "[P4] x" }), "P3-Low");
  assert.equal(inferPriority({ title: "[P1-High] x" }), "P1-High");
  assert.equal(inferPriority({ title: "x [P2] inside" }), null);
  assert.deepEqual(inferLabels({ title: "[P2] Slow output" }), ["P2-Medium"]);
});

test("the title prefix wins over a priority label, release-blocker and the body", () => {
  assert.equal(inferPriority({ title: "[P2] x", labels: ["P0-Critical", "release-blocker"], body: "### Priority\n\nP3\n" }), "P2-Medium");
  assert.deepEqual(inferLabels({ title: "[P2] x", labels: ["P0-Critical", "release-blocker", "status:triage"] }), ["P2-Medium", "release-blocker"]);
});

test("an existing priority label is kept when the title has no prefix", () => {
  assert.equal(inferPriority({ title: "x", labels: ["P2-Medium"] }), "P2-Medium");
  assert.equal(inferPriority({ title: "x", labels: ["P2-Medium", "release-blocker"] }), "P2-Medium");
  assert.deepEqual(inferLabels({ title: "x", labels: ["P3-Low"] }), ["P3-Low"]);
});

test("an Introduced by answer that names a PR gives regression, and unknown or no answer does not", () => {
  const regression = (answer) => inferLabels({ title: "[P2] x", body: `### Introduced by (PR number or unknown)\n\n${answer}\n\n### Acceptance criteria\n\n- [ ] y\n` }).includes("regression");
  assert.deepEqual(["#5210", "5210", "https://github.com/Iqleb/Iqleb/pull/5210", "#5210, found by bisect"].map(regression), [true, true, true, true]);
  assert.deepEqual(["unknown", "_No response_", "#unknown", "5210a", "1.2", ""].map(regression), [false, false, false, false, false, false]);
  assert.ok(!inferLabels({ title: "[P2] x", body: "Introduced by #5210\n" }).includes("regression"));
  assert.ok(!inferLabels({ title: "[P2] x", body: "See ### Introduced by\n\n#5210\n" }).includes("regression"));
  assert.ok(!inferLabels({ title: "[P2] x", body: "### Summary\n\nIntroduced by\n#5210\n" }).includes("regression"));
});

test("an Introduced by answer in a body with Windows line endings is read like one with plain line endings", () => {
  const regression = (answer) => inferLabels({ title: "[P2] x", body: `### Introduced by (PR number or unknown)\r\n\r\n${answer}\r\n\r\n### Acceptance criteria\r\n\r\n- [ ] y\r\n` }).includes("regression");
  assert.deepEqual(["#5210", "5210", "https://github.com/Iqleb/Iqleb/pull/5210"].map(regression), [true, true, true]);
  assert.deepEqual(["unknown", "_No response_", ""].map(regression), [false, false, false]);
});

test("a form's Priority answer is read when the title and the labels give none", () => {
  assert.equal(inferPriority({ title: "x", body: "### Summary\n\nfoo\n\n### Priority\n\nP2\n\n### Steps\n" }), "P2-Medium");
  assert.equal(inferPriority({ title: "x", body: "### Priority\n\nP4 (backlog)\n" }), "P3-Low");
  assert.equal(inferPriority({ title: "x", body: "### Priority\n\n_No response_\n" }), null);
  assert.equal(inferPriority({ title: "x", body: "text about ### Priority P1" }), null);
});

test("release-blocker gives P1-High and a red-main title gives P0-Critical, only without a stated priority", () => {
  assert.equal(inferPriority({ title: "Validate upgrades", labels: ["release-blocker"] }), "P1-High");
  assert.equal(inferPriority({ title: "main is red: clippy fails in xtask" }), "P0-Critical");
  assert.equal(inferPriority({ title: "Red main after #5000", labels: ["release-blocker"] }), "P0-Critical");
  assert.equal(inferPriority({ title: "the domain is redirected" }), null);
});

test("status:triage is neither added beside another status nor kept beside a priority", () => {
  assert.deepEqual(inferLabels({ title: "x", labels: ["status:needs-owner"] }), ["status:needs-owner"]);
  assert.deepEqual(inferLabels({ title: "x", labels: ["status:ready", "status:triage"] }), ["status:ready"]);
  assert.deepEqual(inferLabels({ title: "Decision: allow add-ons" }), ["status:needs-owner"]);
  assert.deepEqual(inferLabels({ title: "Owner action: make the repository public" }), ["status:needs-owner"]);
});

test("no type is invented: a type comes from a label or a title prefix, and only one stays", () => {
  assert.deepEqual(inferLabels({ title: "[P2] fix a crash in the reader" }), ["P2-Medium"]);
  assert.deepEqual(inferLabels({ title: "[P3] Epic: Typefaces" }), ["P3-Low", "type:epic"]);
  assert.deepEqual(inferLabels({ title: "[P3] docs: say where the priority is read" }), ["P3-Low", "type:docs"]);
  assert.deepEqual(inferLabels({ title: "Bump a dependency", labels: ["type:chore", "type:tech-debt"] }), ["type:tech-debt", "status:triage"]);
  assert.deepEqual(inferLabels({ title: "Bump a dependency", labels: ["type:chore"] }), ["type:chore", "status:triage"]);
  assert.deepEqual(inferLabels({ title: "[P3] refactor: split the reader" }), ["P3-Low", "type:refactor"]);
  assert.deepEqual(inferLabels({ title: "[P3] Proposal: a post-merge sentinel" }), ["P3-Low", "type:research"]);
  assert.deepEqual(inferLabels({ title: "[P3] x", labels: ["type:enhancement", "type:bug"] }), ["P3-Low", "type:bug"]);
  assert.deepEqual(inferLabels({ title: "[P3] Tracking: add-ons", labels: ["type:enhancement", "type:feature"] }), ["P3-Low", "type:epic"]);
});

test("a family comes from a format name or a family word at the head of the title", () => {
  const family = (title) => inferLabels({ title }).filter((label) => label.startsWith("family:"));
  assert.deepEqual(family("[P3] Parquet reader: nested lists are not charged"), ["family:tabular"]);
  assert.deepEqual(family("XLS: a directory entry named `workbook`"), ["family:tabular"]);
  assert.deepEqual(family("Audio: decode Ogg Vorbis with more than two channels"), ["family:audio"]);
  assert.deepEqual(family("3D models: convert glTF and GLB (beta)"), ["family:models"]);
  assert.deepEqual(family("Typefaces: Google woff2 reference comparison"), ["family:fonts"]);
  assert.deepEqual(family("vCard and iCalendar: add real exports"), ["family:contacts-cal"]);
  assert.deepEqual(family("Decks: open PPTX to PDF output in three viewers"), ["family:documents", "family:decks"]);
  assert.deepEqual(family("Archives: CAB LZX decompression"), ["family:archives"]);
});

test("a common word that is also a format name gives no family", () => {
  const family = (title) => inferLabels({ title }).filter((label) => label.startsWith("family:"));
  assert.deepEqual(family("[P1] fix sub crash"), []);
  assert.deepEqual(family("[P1] the doc of the obj cache is wrong"), []);
  assert.deepEqual(family("pr-evidence prints JSON and HTML, and the arrow keys move"), []);
  assert.deepEqual(family("workflow: record the diff-fixtures run on the 974-file csv corpus"), []);
  assert.deepEqual(family("The audio of the meeting"), []);
});

test("an area comes from --paths, a path in the title and the paths of the Scope or Affected paths section", () => {
  assert.deepEqual(inferLabels({ title: "[P1] fix sub crash", paths: ["iqleb-image/src/lib.rs"] }), ["P1-High", "area:backend"]);
  assert.deepEqual(inferLabels({ title: "[P3] `scripts/ci/docs-lint.mjs` has no test" }), ["P3-Low", "area:devops"]);
  const body = "## Problem\n\n`src/App.tsx` is mentioned here only.\n\n## Scope\n\n- `cli/src/main.rs`\n- `.github/dependabot.yml`\n\n## Validation\n\n`src-tauri/src/lib.rs`\n";
  assert.deepEqual(inferLabels({ title: "[P3] x", body }), ["P3-Low", "area:cli", "area:dependencies"]);
  const form = "### Summary and reproduction\r\n\r\n`src/App.tsx` is mentioned here only.\r\n\r\n### Affected paths\r\n\r\n`.github/dependabot.yml`,cli/src/main.rs\r\n\r\n### Acceptance criteria\r\n\r\n- [ ] `src-tauri/src/lib.rs`\r\n";
  assert.deepEqual(inferLabels({ title: "[P3] x", body: form }), ["P3-Low", "area:cli", "area:dependencies"]);
  assert.deepEqual(inferLabels({ title: "[P3] x", body: "### Affected paths\n\n_No response_\n" }), ["P3-Low"]);
  assert.deepEqual(inferLabels({ title: "[P3] workflow: one command" }), ["P3-Low", "area:workflows"]);
  assert.deepEqual(inferLabels({ title: "[P3] Dependency: revisit the ignore" }), ["P3-Low", "area:dependencies"]);
});

test("the withheld marker in the title gives security:withheld and area:security", () => {
  assert.deepEqual(inferLabels({ title: "[P3] .xls reader: slow sheet list (details withheld, see SECURITY.md)" }), ["P3-Low", "area:security", "family:tabular", "security:withheld"]);
  assert.deepEqual(inferLabels({ title: "[P3] Reword SECURITY.md" }), ["P3-Low"]);
});

test("labels outside the schema are not returned and the order is the schema's", () => {
  assert.deepEqual(inferLabels({ title: "[P2] x", labels: ["bug", "os:any", "hunt:fuzz", "found-by-agent", "os:linux", "type:bug"] }), ["P2-Medium", "type:bug", "found-by-agent", "os:linux", "hunt:fuzz"]);
});

test("the same input gives the same output twice", () => {
  const input = { title: "[P3] PDF import: sweep the mutants", body: "## Scope\n\n`core/src/read/pdf.rs`\n", labels: ["found-by-agent"] };
  assert.deepEqual(inferLabels(input), inferLabels(input));
  assert.deepEqual(inferLabels({ ...input, labels: inferLabels(input) }), inferLabels(input));
});

test("the command prints one label per line, or JSON", () => {
  const plain = run(["--title", "[P2] Parquet output is slow", "--paths", "core/src/write/parquet.rs,cli/src/main.rs", "--labels", "found-by-agent"]);
  assert.equal(plain.status, 0, plain.stderr);
  assert.equal(plain.stdout, "P2-Medium\narea:backend\narea:cli\nfamily:tabular\nfound-by-agent\n");
  const json = run(["--title", "x", "--body", "-", "--json"], "### Priority\r\n\r\nP1\r\n");
  assert.equal(json.status, 0, json.stderr);
  assert.deepEqual(JSON.parse(json.stdout), ["P1-High"]);
});

test("--help prints the usage and classifies nothing; a bad or empty call exits 2", () => {
  for (const flag of ["--help", "-h"]) {
    const help = run([flag]);
    assert.equal(help.status, 0);
    assert.match(help.stdout, /^usage: node scripts\/ci\/auto-label-map\.mjs/);
    assert.ok(!/^status:triage$/m.test(help.stdout));
  }
  for (const args of [[], ["--nope"], ["--body", path.join(import.meta.dirname, "no-such-file")]]) {
    const bad = run(args);
    assert.equal(bad.status, 2, args.join(" "));
    assert.equal(bad.stdout, "");
    assert.match(bad.stderr, /usage:/);
  }
});
