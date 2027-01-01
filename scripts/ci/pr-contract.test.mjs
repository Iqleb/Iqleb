import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { check, flagsFromFiles } from "./pr-body-check.mjs";
import { SECTIONS, riskOf, usesContract, written } from "./pr-contract.mjs";

const HEAD = "3ae427d9e30b445cda493a762bc3764309d7bd1f";
const BASE = "183758d5ff6901ffdd074631ce5160c7fd7007d2";
const fixture = (name) => fs.readFileSync(path.join(import.meta.dirname, "fixtures", name), "utf8");
const TEMPLATE = fs.readFileSync(path.resolve(import.meta.dirname, "../../.github/pull_request_template.md"), "utf8");
const GATE_FILES = ["scripts/mutation-sweep.mjs", ".claude/settings.json", "docs/contributing/workflow/verification-and-delivery.md"];
const WATCH_FILES = ["scripts/watch-command.mjs", "xtask/src/agent_skills/bodies_fragment_pr_ready.rs", "AGENTS.md"];
const SWEEP = "Mutation sweep: not applicable - the diff adds no branch a sweep could mutate";
const block = (body) => body.match(/^```mutation-sweep-v1\n[\s\S]*?\n```/m)[0];
const table = (body) => body.match(/^\| id \|[\s\S]*?(?=\n\n)/m)[0];
const evidence = (body) => body.match(/^## Evidence\n[\s\S]*?^PREFLIGHT ON THE FINAL HEAD: .*$/m)[0];

function contract({ keyword = "Closes #5951", behavior = "The verifier can read GitHub through a GET-only command. Writes stay refused.", falsifying = "- `node scripts/ci/gh-get.mjs repos/a/b -X DELETE` reaches `gh` instead of exiting 2.", risks = "No live call was made: the tests cover the argument handling alone.", extra = "" } = {}) {
  return [keyword, "", "## Behavior and scope", "", behavior, "", "## Falsifying scenario", "", falsifying, "", "## Risks and coverage gaps", "", risks, "", extra, ""].join("\n");
}

const pending = (body, files) => check(body, { head: HEAD, base: BASE, ...flagsFromFiles(body, files), evidence: false });

test("a merged body with the old headings still passes whole, by the rules it was written for", () => {
  const body = fixture("body-old-headings.txt");
  assert.equal(usesContract(body), false);
  assert.deepEqual(check(body, { head: HEAD, base: BASE, ...flagsFromFiles(body, GATE_FILES) }), []);
});

test("a merged batch body with the old headings passes while pending and still needs its old sections", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "pr-contract-"));
  const git = (...args) => spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: root });
  fs.mkdirSync(path.join(root, "xtask/src/agent_skills"), { recursive: true });
  fs.writeFileSync(path.join(root, WATCH_FILES[1]), "");
  git("init", "-q");
  git("add", "-A");
  git("commit", "-q", "-m", "Merge pull request #6200");
  const run = (text) => spawnSync(process.execPath, [path.join(import.meta.dirname, "pr-body-check.mjs"), "--body", "-", "--head", HEAD, "--pending", "--rust"], { cwd: root, input: text, encoding: "utf8" });
  const body = fixture("body-old-headings-batch.txt");
  assert.equal(run(body).status, 0, run(body).stderr);
  for (const [heading, defect] of [["Where else", /no non-empty Where else section/], ["Tests changed", /no Tests changed section/], ["Not exercised", /no non-empty Not exercised section/], ["Left undone", /without a Left undone section/]]) {
    assert.match(run(body.replace(`## ${heading}\n`, "## Dropped\n")).stderr, defect);
  }
  fs.rmSync(root, { recursive: true });
});

test("the same change passes on three sections and its negative control, with no transcribed fact", () => {
  const old = fixture("body-old-headings.txt");
  const body = contract({ extra: `${table(old)}\n\n${block(old)}` });
  assert.doesNotMatch(body, /Head:|Base:|Tree:|Run on|preflight summary/);
  assert.deepEqual(pending(body, GATE_FILES), []);
  assert.deepEqual(check(`${body}\n${evidence(old)}\n`, { head: HEAD, base: BASE, ...flagsFromFiles(body, GATE_FILES) }), []);
});

test("generated evidence stays checked against the head in a contract body", () => {
  const body = `${contract({ extra: SWEEP })}\n${evidence(fixture("body-old-headings.txt"))}\n`;
  assert.ok(check(body, { head: "a".repeat(40), base: BASE }).some((defect) => /^Evidence Head .* is not the PR head/.test(defect)));
  assert.ok(check(contract({ extra: SWEEP }), { head: HEAD, base: BASE }).includes("no Head: line in the Evidence block"));
});

test("a contract body names each required section it lacks", () => {
  for (const title of SECTIONS) {
    const body = contract().replace(`## ${title}\n`, "## Dropped\n");
    assert.deepEqual(pending(body, ["cli/README.md"]), [`no non-empty ${title} section`]);
  }
});

test("a comment, a placeholder or a bare none is no content", () => {
  for (const text of ["", "<!-- what would show this is wrong -->", "none", "N/A.", "**TBD**", "not applicable", "todo"]) {
    assert.deepEqual(pending(contract({ falsifying: text }), ["cli/README.md"]), ["no non-empty Falsifying scenario section"], text);
    assert.deepEqual(pending(contract({ risks: text }), ["cli/README.md"]), ["no non-empty Risks and coverage gaps section"], text);
  }
});

test("only the risks and the applicable evidence accept none with a reason", () => {
  const reason = "none, because the text is not read by any program.";
  assert.deepEqual(pending(contract({ risks: reason }), ["cli/README.md"]), []);
  assert.deepEqual(pending(contract({ risks: "none, because." }), ["cli/README.md"]), ["no non-empty Risks and coverage gaps section"]);
  assert.deepEqual(pending(contract({ falsifying: "None of the rows after 100 may be missing: `iqleb a.csv` prints 101.", risks: "None of the\nWindows paths were run, only Linux." }), ["cli/README.md"]), []);
  assert.deepEqual(pending(contract({ risks: "None of the above." }), ["cli/README.md"]), ["no non-empty Risks and coverage gaps section"]);
  assert.deepEqual(pending(contract({ risks: "None of the above.\n\nSee the other sections." }), ["cli/README.md"]), ["no non-empty Risks and coverage gaps section"]);
  for (const key of ["behavior", "falsifying"]) assert.equal(pending(contract({ [key]: reason }), ["cli/README.md"]).length, 1, key);
});

test("a native change needs its manual record", () => {
  for (const file of ["src-tauri/src/window.rs", "src-tauri/tauri.conf.json", "xtask/src/sparse_manifest.rs", "scripts/windows/build-and-package.ps1", "core/src/output/windows.rs"]) {
    const missing = pending(contract({ extra: SWEEP }), [file]);
    assert.ok(missing.includes("no non-empty Native manual evidence section (say what was run on which system, or `not run: <reason>`)"), file);
    const recorded = pending(contract({ extra: `${SWEEP}\n\n## Native manual evidence\n\nnot run: no Windows 11 host was available.` }), [file]);
    assert.ok(!recorded.some((defect) => /Native/.test(defect)), file);
  }
  for (const file of ["src-tauri/AGENTS.md", "core/tests/atomic_output/windows_names.rs", "src/App.tsx"]) assert.equal(flagsFromFiles("", [file]).native, false, file);
});

test("a reader change needs an independent fixture and its negative control, and no run lines", () => {
  const files = ["core/src/read/orc.rs"];
  assert.deepEqual(pending(contract(), files), [
    'no mutation-sweep-v1 block with a killed, survived or timeout entry and no "Mutation sweep: not applicable - <reason of at least 20 characters>" line',
    "no non-empty Independent fixtures section (name the file and the program other than Iqleb that wrote it, or `none, because <reason>`)",
  ]);
  assert.deepEqual(pending(contract({ extra: `${SWEEP}\n\n## Independent fixtures\n\npyarrow 21 wrote the ORC file in the new test.` }), files), []);
});

test("a conversion change outside the readers asks for a differential or says why not", () => {
  const files = ["core/src/convert/csv.rs"];
  const defect = "no differential: name the `diff-fixtures.mjs` command or write `Differential: not applicable - <reason of at least 20 characters>`";
  assert.deepEqual(pending(contract({ extra: SWEEP }), files), [defect]);
  assert.deepEqual(pending(contract({ extra: `${SWEEP}\nDifferential: not applicable` }), files), [defect]);
  assert.deepEqual(pending(contract({ extra: `${SWEEP}\nDifferential: not applicable - the change only renames a local variable` }), files), []);
  assert.deepEqual(pending(contract({ extra: `${SWEEP}\nDifferential: \`node scripts/diff-fixtures.mjs --base-ref origin/main\`` }), files), []);
});

test("a high-risk change needs a negative control in any language, and an older body does not", () => {
  const defect = /^no mutation-sweep-v1 block/;
  for (const file of ["scripts/mutation-sweep.mjs", ".github/workflows/ci.yml", "Cargo.lock"]) {
    assert.match(pending(contract(), [file])[0], defect, file);
    assert.deepEqual(pending(contract({ extra: SWEEP }), [file]), [], file);
  }
  assert.deepEqual(pending(contract(), ["src/App.tsx"]), []);
  const old = fixture("body-old-headings.txt").replace(/^```mutation-sweep-v1\n[\s\S]*?\n```/m, "");
  assert.ok(!pending(old, GATE_FILES).some((line) => defect.test(line)));
});

test("a verified code move needs no negative control", () => {
  const moved = contract({ extra: "MOVE PROOF: IDENTICAL (units 3 -> 3)" });
  assert.deepEqual(pending(moved, ["xtask/src/preflight/steps.rs"]), []);
});

test("Refs needs Left undone, and Closes beside open work is still refused", () => {
  assert.deepEqual(pending(contract({ keyword: "Refs #5951" }), ["cli/README.md"]), ["Refs without a Left undone section (list the follow-up issue numbers)"]);
  assert.deepEqual(pending(contract({ keyword: "Refs #5951", extra: "## Left undone\n\n#6000 waits for the owner." }), ["cli/README.md"]), []);
  assert.deepEqual(pending(contract({ extra: "## Left undone\n\n#6000" }), ["cli/README.md"]), ["Closes #N although Left undone is not `none`; use Refs #N"]);
});

test("the unfilled template is refused for each required section and nothing it holds counts as an answer", () => {
  assert.equal(usesContract(TEMPLATE), true);
  assert.deepEqual(TEMPLATE.match(/^## .+$/gm), SECTIONS.map((title) => `## ${title}`));
  const defects = pending(TEMPLATE, ["src-tauri/src/a.rs", "core/src/read/orc.rs", "core/src/convert/csv.rs"]);
  assert.equal(defects.length, SECTIONS.length + 4, defects.join("\n"));
  assert.doesNotMatch(TEMPLATE, /diff-fixtures\.mjs/, "a body that names the script needs no differential");
});

test("the filled template passes before the preflight and with the generated evidence", () => {
  const filled = SECTIONS.reduce((text, title) => text.replace(`## ${title}\n`, `## ${title}\n\nA sentence about ${title.toLowerCase()}.\n`), TEMPLATE.replace("#<n>", "#5951"));
  assert.deepEqual(pending(filled, ["src/App.tsx"]), []);
  assert.deepEqual(check(`${filled}\n${evidence(fixture("body-old-headings.txt"))}\n`, { head: HEAD, base: BASE }), []);
});

test("risk names its reason, takes the highest path and fails closed on an unknown diff", () => {
  assert.deepEqual(riskOf(["docs/a.md", "README.md"]), { level: "low", reasons: [] });
  assert.deepEqual(riskOf(["src/App.tsx", "docs/a.md"]), { level: "standard", reasons: [] });
  assert.deepEqual(riskOf(["docs/a.md", "core/src/read/orc.rs"]), { level: "high", reasons: ["core/src/read/orc.rs: reads untrusted files"] });
  for (const file of ["core/src/rich_content/pdf.rs", "core/src/rich_content/mail/mbox.rs", "core/src/archive/zip/read.rs", "core/src/audio.rs", "core/src/video/mkv.rs", "core/src/subtitle/vtt.rs", "core/src/document_security/pdf.rs"]) assert.deepEqual(riskOf([file]), { level: "high", reasons: [`${file}: parses untrusted file content`] });
  assert.equal(riskOf(["core/src/write/csv.rs"]).level, "standard");
  assert.deepEqual(riskOf([]), { level: "high", reasons: ["the changed paths are unknown"] });
});

test("headings and answers inside a code fence are not sections", () => {
  const quoted = `Closes #1\n\n\`\`\`md\n${SECTIONS.map((title) => `## ${title}\n\nfoo`).join("\n\n")}\n\`\`\`\n`;
  assert.equal(usesContract(quoted), false);
  assert.ok(pending(quoted, ["cli/README.md"]).length > 0);
  assert.deepEqual(pending(contract({ falsifying: "```sh\n```" }), ["cli/README.md"]), ["no non-empty Falsifying scenario section"]);
});

test("a fenced shell comment, a quoted comment mark and a deeper heading stay in their section", () => {
  for (const fence of ["```", "```sh", "~~~"]) {
    const scenario = `${fence}\n# setup\niqleb a.csv\n${fence.slice(0, 3)}\n\nIt prints two rows.`;
    assert.deepEqual(pending(contract({ falsifying: scenario }), ["cli/README.md"]), [], fence);
    assert.equal(written(contract({ falsifying: scenario }), "Falsifying scenario"), scenario);
  }
  for (const scenario of ["Text after `<!--` disappears.", "The `` `<!--` `` marker.", "```--all``` prints two rows.", "### Steps\n\nOpen the file."]) assert.equal(written(contract({ falsifying: scenario }), "Falsifying scenario"), scenario);
  for (const behavior of ["Text after `<!--` disappears.", "The `` `<!--` `` marker.", "```--all``` prints two rows."]) assert.deepEqual(pending(contract({ behavior }), ["cli/README.md"]), [], behavior);
  assert.deepEqual(pending(contract().replaceAll("\n", "\r\n"), ["cli/README.md"]), []);
});

test("an answer may be written in any script", () => {
  assert.deepEqual(pending(contract({ falsifying: "يظهر الصف الأخير فارغا." }), ["cli/README.md"]), []);
});

test("a manual record of not run needs its reason", () => {
  const native = (text) => pending(contract({ extra: `## Native manual evidence\n\n${text}` }), ["src-tauri/src/window.rs"]).filter((defect) => /Native/.test(defect)).length;
  assert.deepEqual(["not run", "`Not run.`", "not run: n/a", "not run: no Windows host", "not run: لا يتوفر جهاز ويندوز هنا", "Windows 11: opened the dialog."].map(native), [1, 1, 1, 0, 0, 0]);
});

test("a transcribed differential head does not replace the replay", () => {
  assert.equal(pending(contract({ extra: `${SWEEP}\n- Run on (differential): ${HEAD}` }), ["core/src/convert/csv.rs"]).length, 1);
});

test("agent rules, the merge rule and evidence producers are high risk", () => {
  for (const file of ["AGENTS.md", "src-tauri/AGENTS.md", "CLAUDE.md", "docs/ci.md", "docs/ci/solo-maintainer-policy.md", "docs/ci/local-preflight.md", ".claude/agents/reviewer.md", ".codex/agents/code-reviewer.toml", "scripts/diff-fixtures.mjs", "scripts/diff-run.mjs", "scripts/corpus/run.mjs"]) assert.equal(riskOf([file]).level, "high", file);
});
