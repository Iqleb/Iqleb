import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { generatedFileSources, protectedFileReason } from "../../.agents/policy/changed-files.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "staged-guard.mjs");
const CARGO_TOML = '[package]\nname = "a"\nversion = "0.1.0"\n\n[dependencies]\nserde = "1"\n';
const SKILL = ".agents/skills/example/SKILL.md";
const SIDECAR = ".agents/skills/example/agents/openai.yaml";
const CLAUDE_SKILL = ".claude/skills/example/SKILL.md";
const SOURCE_ROOTS = ["core-formats/src/", "xtask/src/agent_skills/"];
const sourceRoot = (source) => SOURCE_ROOTS.find((root) => source.startsWith(root)) ?? source;
const PAIRS = [
  ["src/formats.generated.ts", "core-formats/src/lib.rs"],
  ["website/data/formats.json", "core-formats/src/lib.rs"],
  ["src/ipc.generated.ts", "src-tauri/src/ipc_contract.rs"],
  [SKILL, "xtask/src/agent_skills/mod.rs"],
  [SIDECAR, "xtask/src/agent_skills/mod.rs"],
  [CLAUDE_SKILL, "xtask/src/agent_skills/mod.rs"],
];

function git(cwd, ...args) {
  return execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

function write(cwd, file, content) {
  const full = path.join(cwd, file);
  mkdirSync(path.dirname(full), { recursive: true });
  writeFileSync(full, content);
}

function repo(t) {
  const cwd = mkdtempSync(path.join(os.tmpdir(), "protected-paths-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  git(cwd, "init", "-q", "-b", "main");
  git(cwd, "config", "user.email", "t@example.com");
  git(cwd, "config", "user.name", "t");
  git(cwd, "config", "commit.gpgsign", "false");
  write(cwd, "CHANGELOG.md", "# Changelog\n");
  write(cwd, "Cargo.lock", "version = 3\n");
  write(cwd, "Cargo.toml", CARGO_TOML);
  const seeded = [
    "core-formats/src/lib.rs",
    "core-formats/src/input_format.rs",
    "core-formats/Cargo.toml",
    "xtask/src/agent_skills/bodies_capture_finish.rs",
    "xtask/src/main.rs",
  ];
  for (const file of [...PAIRS.flat(), ...seeded, "docs/other.md"]) write(cwd, file, "v1\n");
  git(cwd, "add", "-A");
  git(cwd, "commit", "-q", "-m", "init");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  return cwd;
}

function guard(cwd, args = [], env = {}) {
  const result = spawnSync("node", [SCRIPT, ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, ...env },
  });
  return { status: result.status, out: result.stdout + result.stderr };
}

function edit(cwd, file, content = "v2\n") {
  write(cwd, file, content);
  git(cwd, "add", "--", file);
}

function refused(result, file) {
  assert.equal(result.status, 1, result.out);
  assert.match(result.out, new RegExp(file.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")));
}

test("accepts an ordinary staged change", (t) => {
  const cwd = repo(t);
  edit(cwd, "docs/other.md");
  assert.equal(guard(cwd).status, 0);
});

test("refuses a staged CHANGELOG.md edit with the rule and the way out", (t) => {
  const cwd = repo(t);
  edit(cwd, "CHANGELOG.md");
  const result = guard(cwd);
  refused(result, "CHANGELOG.md");
  assert.match(result.out, /release-notes/);
  assert.match(result.out, /IQLEB_RELEASE_COMMIT=1/);
});

test("refuses deleting, chmodding, renaming and copying CHANGELOG.md", (t) => {
  const cwd = repo(t);
  git(cwd, "rm", "-q", "CHANGELOG.md");
  refused(guard(cwd), "CHANGELOG.md");
  git(cwd, "reset", "-q", "--hard");
  git(cwd, "update-index", "--chmod=+x", "CHANGELOG.md");
  refused(guard(cwd), "CHANGELOG.md");
  git(cwd, "reset", "-q", "--hard");
  git(cwd, "mv", "CHANGELOG.md", "docs/old.md");
  refused(guard(cwd), "CHANGELOG.md");
  git(cwd, "reset", "-q", "--hard");
  git(cwd, "clean", "-fdq");
  write(cwd, "docs/CHANGELOG.md", "copy\n");
  git(cwd, "add", "docs/CHANGELOG.md");
  refused(guard(cwd), "docs/CHANGELOG.md");
});

test("a release commit may change CHANGELOG.md and Cargo.lock and says so", (t) => {
  const cwd = repo(t);
  edit(cwd, "CHANGELOG.md");
  edit(cwd, "Cargo.lock");
  const result = guard(cwd, [], { IQLEB_RELEASE_COMMIT: "1" });
  assert.equal(result.status, 0, result.out);
  assert.match(result.out, /IQLEB_RELEASE_COMMIT=1 allows CHANGELOG\.md, Cargo\.lock/);
  assert.equal(guard(cwd, [], { IQLEB_RELEASE_COMMIT: "yes" }).status, 1);
});

test("the release override does not unlock generated files", (t) => {
  const cwd = repo(t);
  edit(cwd, "src/ipc.generated.ts");
  refused(guard(cwd, [], { IQLEB_RELEASE_COMMIT: "1" }), "src/ipc.generated.ts");
});

test("a release commit may stamp the site data and says so", (t) => {
  const cwd = repo(t);
  edit(cwd, "website/data/formats.json");
  refused(guard(cwd), "website/data/formats.json");
  const result = guard(cwd, [], { IQLEB_RELEASE_COMMIT: "1" });
  assert.equal(result.status, 0, result.out);
  assert.match(result.out, /IQLEB_RELEASE_COMMIT=1 allows website\/data\/formats\.json/);
});

test("refuses Cargo.lock without a dependency change and explains", (t) => {
  const cwd = repo(t);
  edit(cwd, "Cargo.lock");
  const result = guard(cwd);
  refused(result, "Cargo.lock");
  assert.match(result.out, /dependency change in a Cargo\.toml/);
  assert.match(result.out, /stop and ask/);
});

test("refuses Cargo.lock beside a Cargo.toml change that is not a dependency", (t) => {
  const cwd = repo(t);
  edit(cwd, "Cargo.lock");
  edit(cwd, "Cargo.toml", CARGO_TOML.replace("0.1.0", "0.2.0"));
  refused(guard(cwd), "Cargo.lock");
});

test("refuses Cargo.lock beside a comment-only or blank-line Cargo.toml change", (t) => {
  const cwd = repo(t);
  edit(cwd, "Cargo.lock");
  edit(cwd, "Cargo.toml", `${CARGO_TOML}\n# note\n`);
  refused(guard(cwd), "Cargo.lock");
});

const DEPENDENCY_CHANGES = {
  added: CARGO_TOML.replace('serde = "1"\n', 'serde = "1"\nanyhow = "1"\n'),
  removed: CARGO_TOML.replace('serde = "1"\n', ""),
  bumped: CARGO_TOML.replace('serde = "1"', 'serde = "2"'),
  "dev-dependency added": `${CARGO_TOML}\n[dev-dependencies]\ntempfile = "3"\n`,
  "build-dependency added": `${CARGO_TOML}\n[build-dependencies]\ncc = "1"\n`,
  "workspace dependency added": `${CARGO_TOML}\n[workspace.dependencies]\nrand = "0.8"\n`,
  "target dependency added": `${CARGO_TOML}\n[target.'cfg(windows)'.dependencies]\nwindows = "0.5"\n`,
  "dependency table added": `${CARGO_TOML}\n[dependencies.regex]\nversion = "1"\n`,
};

for (const [name, toml] of Object.entries(DEPENDENCY_CHANGES)) {
  test(`allows Cargo.lock with a Cargo.toml dependency ${name}`, (t) => {
    const cwd = repo(t);
    edit(cwd, "Cargo.lock");
    edit(cwd, "Cargo.toml", toml);
    assert.equal(guard(cwd).status, 0);
  });
}

test("a dependency change in a nested Cargo.toml allows the lock file", (t) => {
  const cwd = repo(t);
  write(cwd, "core/Cargo.toml", CARGO_TOML);
  git(cwd, "add", "-A");
  git(cwd, "commit", "-q", "-m", "core");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  edit(cwd, "Cargo.lock");
  edit(cwd, "core/Cargo.toml", DEPENDENCY_CHANGES.added);
  assert.equal(guard(cwd).status, 0);
});

test("a dependency change alone, without the lock file, passes", (t) => {
  const cwd = repo(t);
  edit(cwd, "Cargo.toml", DEPENDENCY_CHANGES.added);
  assert.equal(guard(cwd).status, 0);
});

test("refuses deleting Cargo.lock", (t) => {
  const cwd = repo(t);
  git(cwd, "rm", "-q", "Cargo.lock");
  refused(guard(cwd), "Cargo.lock");
});

test("refuses a mode change of Cargo.lock", (t) => {
  const cwd = repo(t);
  git(cwd, "update-index", "--chmod=+x", "Cargo.lock");
  refused(guard(cwd), "Cargo.lock");
});

test("refuses renaming Cargo.lock away", (t) => {
  const cwd = repo(t);
  git(cwd, "mv", "Cargo.lock", "docs/Cargo.lock.bak");
  refused(guard(cwd), "Cargo.lock");
});

for (const [generated, source] of PAIRS) {
  test(`refuses ${generated} without ${source}`, (t) => {
    const cwd = repo(t);
    edit(cwd, generated);
    const result = guard(cwd);
    refused(result, generated);
    assert.match(result.out, new RegExp(sourceRoot(source).replace(/\./g, "\\.")));
  });

  test(`allows ${generated} together with ${source}`, (t) => {
    const cwd = repo(t);
    edit(cwd, generated);
    edit(cwd, source);
    assert.equal(guard(cwd).status, 0);
  });

  test(`refuses ${generated} beside a mode-only change of ${source}`, (t) => {
    const cwd = repo(t);
    edit(cwd, generated);
    git(cwd, "update-index", "--chmod=+x", source);
    refused(guard(cwd), generated);
  });
}

test("refuses deleting a generated file without its source", (t) => {
  const cwd = repo(t);
  git(cwd, "rm", "-q", "src/formats.generated.ts");
  refused(guard(cwd), "src/formats.generated.ts");
});

test("a source change for one generated file does not unlock another", (t) => {
  const cwd = repo(t);
  edit(cwd, "src/formats.generated.ts");
  edit(cwd, "src-tauri/src/ipc_contract.rs");
  refused(guard(cwd), "src/formats.generated.ts");
});

const IPC_CONTRACT_SOURCES = [
  "core-formats/src/input_format.rs",
  "core/src/error/kinds.rs",
  "core/src/format/codec.rs",
  "core/src/note.rs",
  "core/src/rich_content/diagnostics.rs",
  "core/src/stats.rs",
  "src-tauri/src/commands/inspect.rs",
  "src-tauri/src/error.rs",
  "src-tauri/src/inputs/saving.rs",
  "src-tauri/src/inputs/mirror.rs",
];

for (const source of IPC_CONTRACT_SOURCES) {
  test(`allows src/ipc.generated.ts together with ${source}`, (t) => {
    const cwd = repo(t);
    write(cwd, source, "v1\n");
    git(cwd, "add", "-A");
    git(cwd, "commit", "-q", "--allow-empty", "-m", "seed");
    git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
    edit(cwd, "src/ipc.generated.ts");
    edit(cwd, source);
    assert.equal(guard(cwd).status, 0);
  });
}

for (const unrelated of ["core/src/lib.rs", "src-tauri/src/inputs/keep_both.rs"]) {
  test(`refuses src/ipc.generated.ts beside the unrelated ${unrelated}`, (t) => {
    const cwd = repo(t);
    write(cwd, unrelated, "v1\n");
    git(cwd, "add", "-A");
    git(cwd, "commit", "-q", "--allow-empty", "-m", "seed");
    git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
    edit(cwd, "src/ipc.generated.ts");
    edit(cwd, unrelated);
    const result = guard(cwd);
    refused(result, "src/ipc.generated.ts");
    assert.match(result.out, /src-tauri\/src\/ipc_contract\.rs or /);
  });
}

test("reports every protected offender", (t) => {
  const cwd = repo(t);
  edit(cwd, "CHANGELOG.md");
  edit(cwd, "Cargo.lock");
  edit(cwd, "src/ipc.generated.ts");
  const result = guard(cwd);
  assert.equal(result.status, 1);
  for (const file of ["CHANGELOG.md", "Cargo.lock", "src/ipc.generated.ts"]) assert.match(result.out, new RegExp(file.replace(".", "\\.")));
});

test("every generated file with a source is protected by the classifier", () => {
  for (const [generated, source] of PAIRS) {
    assert.ok(generatedFileSources(generated).includes(sourceRoot(source)));
    assert.notEqual(protectedFileReason(generated), "");
  }
  assert.deepEqual(generatedFileSources("src/App.tsx"), []);
});

function mergeMain(cwd, topicFile, mainEdits) {
  git(cwd, "checkout", "-q", "-b", "topic");
  edit(cwd, topicFile);
  git(cwd, "commit", "-q", "-m", "topic");
  git(cwd, "checkout", "-q", "main");
  for (const [file, content] of Object.entries(mainEdits)) edit(cwd, file, content);
  git(cwd, "commit", "-q", "-m", "main");
  git(cwd, "checkout", "-q", "topic");
  git(cwd, "merge", "--no-commit", "--no-ff", "main");
}

test("a clean merge of main into a branch is not refused", (t) => {
  const cwd = repo(t);
  mergeMain(cwd, "docs/other.md", { "CHANGELOG.md": "v2\n", "src/ipc.generated.ts": "v2\n" });
  assert.equal(guard(cwd).status, 0);
});

test("a merge that also hand-edits CHANGELOG.md is refused", (t) => {
  const cwd = repo(t);
  mergeMain(cwd, "docs/other.md", { "Cargo.toml": DEPENDENCY_CHANGES.added });
  edit(cwd, "CHANGELOG.md");
  refused(guard(cwd), "CHANGELOG.md");
});

test("a merge regenerates src/ipc.generated.ts from contract sources changed on both sides", (t) => {
  const cwd = repo(t);
  mergeMain(cwd, "src-tauri/src/ipc_contract.rs", { "core/src/note.rs": "v2\n" });
  edit(cwd, "src/ipc.generated.ts", "regenerated\n");
  assert.equal(guard(cwd).status, 0);
});

test("a merge that changes only the generated file is refused", (t) => {
  const cwd = repo(t);
  mergeMain(cwd, "docs/other.md", { "core/src/lib.rs": "v2\n" });
  edit(cwd, "src/ipc.generated.ts", "hand edit\n");
  refused(guard(cwd), "src/ipc.generated.ts");
});

test("a merge hand-editing src/formats.generated.ts is refused when only an ipc source changed on either side", (t) => {
  const cwd = repo(t);
  mergeMain(cwd, "src-tauri/src/ipc_contract.rs", { "core/src/note.rs": "v2\n" });
  edit(cwd, "src/formats.generated.ts", "hand edit\n");
  refused(guard(cwd), "src/formats.generated.ts");
});

test("a merge allows Cargo.lock when Cargo.toml changes dependencies against either parent", (t) => {
  const cwd = repo(t);
  git(cwd, "checkout", "-q", "-b", "topic");
  edit(cwd, "Cargo.toml", DEPENDENCY_CHANGES.bumped);
  edit(cwd, "Cargo.lock", "version = 3\n# topic\n");
  git(cwd, "commit", "-q", "-m", "topic");
  git(cwd, "checkout", "-q", "main");
  edit(cwd, "Cargo.toml", `${CARGO_TOML}\n[profile.dev.package]\nserde.opt-level = 0\n`);
  edit(cwd, "Cargo.lock", "version = 3\n# main\n");
  git(cwd, "commit", "-q", "-m", "main");
  git(cwd, "checkout", "-q", "topic");
  spawnSync("git", ["merge", "--no-commit", "--no-ff", "main"], { cwd, encoding: "utf8" });
  edit(cwd, "Cargo.toml", `${DEPENDENCY_CHANGES.bumped}\n[profile.dev.package]\nserde.opt-level = 0\n`);
  edit(cwd, "Cargo.lock", "version = 3\n# merged\n");
  const result = guard(cwd);
  assert.equal(result.status, 0, result.out);
});

test("a merge refuses Cargo.lock when Cargo.toml changes no dependencies against either parent", (t) => {
  const cwd = repo(t);
  git(cwd, "checkout", "-q", "-b", "topic");
  edit(cwd, "Cargo.toml", CARGO_TOML.replace("0.1.0", "0.2.0"));
  edit(cwd, "Cargo.lock", "version = 3\n# topic\n");
  git(cwd, "commit", "-q", "-m", "topic");
  git(cwd, "checkout", "-q", "main");
  edit(cwd, "Cargo.toml", `${CARGO_TOML}\n[profile.dev.package]\nserde.opt-level = 0\n`);
  edit(cwd, "Cargo.lock", "version = 3\n# main\n");
  git(cwd, "commit", "-q", "-m", "main");
  git(cwd, "checkout", "-q", "topic");
  spawnSync("git", ["merge", "--no-commit", "--no-ff", "main"], { cwd, encoding: "utf8" });
  edit(cwd, "Cargo.toml", `${CARGO_TOML.replace("0.1.0", "0.2.0")}\n[profile.dev.package]\nserde.opt-level = 0\n`);
  edit(cwd, "Cargo.lock", "version = 3\n# merged\n");
  refused(guard(cwd), "Cargo.lock");
});

function mergeParents(cwd, topic, main) {
  for (const [branch, files] of [["topic", topic], ["main", main]]) {
    git(cwd, "checkout", "-q", ...(branch === "topic" ? ["-b"] : []), branch);
    for (const [file, content] of Object.entries(files)) edit(cwd, file, content);
    git(cwd, "commit", "-q", "-m", branch);
  }
  git(cwd, "checkout", "-q", "topic");
  spawnSync("git", ["merge", "--no-commit", "--no-ff", "main"], { cwd, encoding: "utf8" });
}

test("a merge refuses a hand-edited Cargo.lock when only one parent changed it", (t) => {
  const bump = { "Cargo.toml": DEPENDENCY_CHANGES.bumped, "Cargo.lock": "version = 3\n# bumped\n" };
  const docs = { "docs/other.md": "v2\n" };
  for (const [topic, main] of [[docs, bump], [bump, docs]]) {
    const cwd = repo(t);
    mergeParents(cwd, topic, main);
    edit(cwd, "Cargo.lock", "version = 3\n# hand edit\n");
    refused(guard(cwd), "Cargo.lock");
  }
});

test("a merge refuses a hand-edited Cargo.lock when the other parent changed only a package version", (t) => {
  const version = (toml) => toml.replace("0.1.0", "0.2.0");
  assert.notEqual(version(DEPENDENCY_CHANGES.bumped), DEPENDENCY_CHANGES.bumped);
  const bump = { "Cargo.toml": DEPENDENCY_CHANGES.bumped, "Cargo.lock": "version = 3\n# bumped\n" };
  const release = { "Cargo.toml": version(CARGO_TOML) };
  for (const [topic, main] of [[release, bump], [bump, release]]) {
    const cwd = repo(t);
    mergeParents(cwd, topic, main);
    edit(cwd, "Cargo.toml", version(DEPENDENCY_CHANGES.bumped));
    edit(cwd, "Cargo.lock", "version = 3\n# hand edit\n");
    refused(guard(cwd), "Cargo.lock");
  }
});

test("a merge allows a lock that one parent changed when the other changed a dependency", (t) => {
  const cwd = repo(t);
  mergeParents(cwd, { "core/fuzz/Cargo.lock": "version = 3\n# topic\n" }, { "Cargo.toml": DEPENDENCY_CHANGES.bumped, "Cargo.lock": "version = 3\n# main\n" });
  edit(cwd, "core/fuzz/Cargo.lock", "version = 3\n# merged\n");
  assert.equal(guard(cwd).status, 0);
});

test("a merge that changes a dependency itself allows Cargo.lock when only one parent changed it", (t) => {
  const cwd = repo(t);
  mergeMain(cwd, "docs/other.md", { "Cargo.toml": DEPENDENCY_CHANGES.bumped, "Cargo.lock": "version = 3\n# main\n" });
  edit(cwd, "Cargo.toml", DEPENDENCY_CHANGES.added);
  edit(cwd, "Cargo.lock", "version = 3\n# merged\n");
  assert.equal(guard(cwd).status, 0);
});

test("--base accepts a clean branch", (t) => {
  const cwd = repo(t);
  edit(cwd, "docs/other.md");
  git(cwd, "commit", "-q", "-m", "docs");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base refuses a branch that changed Cargo.lock and says the same thing", (t) => {
  const cwd = repo(t);
  edit(cwd, "Cargo.lock");
  const staged = guard(cwd);
  git(cwd, "commit", "-q", "-m", "lock");
  const merged = guard(cwd, ["--base", "origin/main"]);
  assert.equal(merged.status, 1);
  assert.equal(merged.out, staged.out);
});

test("--base allows Cargo.lock with a dependency change across commits", (t) => {
  const cwd = repo(t);
  edit(cwd, "Cargo.lock");
  git(cwd, "commit", "-q", "-m", "lock");
  edit(cwd, "Cargo.toml", DEPENDENCY_CHANGES.added);
  git(cwd, "commit", "-q", "-m", "toml");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base judges the net change, so a reverted CHANGELOG.md passes", (t) => {
  const cwd = repo(t);
  edit(cwd, "CHANGELOG.md");
  git(cwd, "commit", "-q", "-m", "edit");
  edit(cwd, "CHANGELOG.md", "# Changelog\n");
  git(cwd, "commit", "-q", "-m", "revert");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base refuses a generated file without its source and accepts the pair", (t) => {
  const cwd = repo(t);
  edit(cwd, "src/formats.generated.ts");
  git(cwd, "commit", "-q", "-m", "generated");
  refused(guard(cwd, ["--base", "origin/main"]), "src/formats.generated.ts");
  edit(cwd, "core-formats/src/lib.rs");
  git(cwd, "commit", "-q", "-m", "source");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("any file under core-formats/src unlocks the formats generated file", (t) => {
  const cwd = repo(t);
  edit(cwd, "src/formats.generated.ts");
  edit(cwd, "core-formats/src/input_format.rs");
  assert.equal(guard(cwd).status, 0);
});

test("a core-formats file outside src does not unlock the formats generated file", (t) => {
  const cwd = repo(t);
  edit(cwd, "src/formats.generated.ts");
  edit(cwd, "core-formats/Cargo.toml");
  refused(guard(cwd), "src/formats.generated.ts");
});

test("any file under xtask/src/agent_skills unlocks the generated skill files", (t) => {
  const cwd = repo(t);
  edit(cwd, SKILL);
  edit(cwd, "xtask/src/agent_skills/bodies_capture_finish.rs");
  assert.equal(guard(cwd).status, 0);
});

test("a file outside xtask/src/agent_skills does not unlock the generated skill files", (t) => {
  const cwd = repo(t);
  edit(cwd, SKILL);
  edit(cwd, "xtask/src/main.rs");
  refused(guard(cwd), SKILL);
});

test("--base accepts a branch after main moved on and was merged in", (t) => {
  const cwd = repo(t);
  git(cwd, "checkout", "-q", "-b", "topic");
  edit(cwd, "docs/other.md");
  git(cwd, "commit", "-q", "-m", "topic");
  git(cwd, "checkout", "-q", "main");
  edit(cwd, "CHANGELOG.md");
  git(cwd, "commit", "-q", "-m", "main");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "checkout", "-q", "topic");
  git(cwd, "merge", "-q", "--no-edit", "main");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base honours the release override", (t) => {
  const cwd = repo(t);
  edit(cwd, "CHANGELOG.md");
  git(cwd, "commit", "-q", "-m", "release");
  assert.equal(guard(cwd, ["--base", "origin/main"], { IQLEB_RELEASE_COMMIT: "1" }).status, 0);
});

test("--base ignores protected changes that landed on main after the branch point", (t) => {
  const cwd = repo(t);
  git(cwd, "checkout", "-q", "-b", "topic");
  edit(cwd, "docs/other.md");
  git(cwd, "commit", "-q", "-m", "topic");
  git(cwd, "checkout", "-q", "main");
  edit(cwd, "CHANGELOG.md");
  git(cwd, "commit", "-q", "-m", "main");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "checkout", "-q", "topic");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("refuses a file renamed onto a protected name", (t) => {
  const cwd = repo(t);
  git(cwd, "mv", "docs/other.md", "docs/CHANGELOG.md");
  refused(guard(cwd), "docs/CHANGELOG.md");
});

const RECORD = ".agents/policy/advisory-lock-updates.txt";
const REGISTRY = 'source = "registry+https://github.com/rust-lang/crates.io-index"';
const sum = (digit) => `checksum = "${digit.repeat(64)}"`;
const lockOf = (packages) => `version = 4\n${packages.map(([name, version]) => `\n[[package]]\nname = "${name}"\nversion = "${version}"\n${REGISTRY}\n${sum("f")}\n`).join("")}`;
const LOCK_BEFORE = lockOf([["rustix", "1.1.5"], ["tempfile", "3.27.0"]]);
const LOCK_AFTER = lockOf([["rustix", "1.1.6"], ["tempfile", "3.27.0"]]);

function advisoryRepo(t, { lock = LOCK_BEFORE, record = "# <advisory-id> <crate> <new-version> #<issue>\n" } = {}) {
  const cwd = repo(t);
  write(cwd, "Cargo.lock", lock);
  write(cwd, RECORD, record);
  git(cwd, "add", "-A");
  git(cwd, "commit", "-q", "-m", "seed lock");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  return cwd;
}

function recordBump(cwd, line, lock = LOCK_AFTER) {
  edit(cwd, "Cargo.lock", lock);
  edit(cwd, RECORD, `# <advisory-id> <crate> <new-version> #<issue>\n${line}\n`);
}

test("a lock-only bump named by an added advisory record line passes", (t) => {
  const cwd = advisoryRepo(t);
  recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.6 #5079");
  const result = guard(cwd);
  assert.equal(result.status, 0, result.out);
});

test("refuses a lock bump whose record line names another crate or version", (t) => {
  for (const line of ["RUSTSEC-2026-0486 tempfile 1.1.6 #5079", "RUSTSEC-2026-0486 rustix 1.1.7 #5079"]) {
    const cwd = advisoryRepo(t);
    recordBump(cwd, line);
    refused(guard(cwd), "Cargo.lock");
  }
});

test("refuses a record line without an advisory id", (t) => {
  for (const line of ["rustix 1.1.6 #5079", "SEC-1 rustix 1.1.6 #5079", "RUSTSEC-2026-0486 rustix 1.1.6"]) {
    const cwd = advisoryRepo(t);
    recordBump(cwd, line);
    refused(guard(cwd), "Cargo.lock");
  }
});

test("refuses a recorded bump that also adds or removes a package", (t) => {
  const locks = [
    lockOf([["rustix", "1.1.6"], ["tempfile", "3.27.0"], ["evil", "1.0.0"]]),
    lockOf([["rustix", "1.1.6"]]),
  ];
  for (const lock of locks) {
    const cwd = advisoryRepo(t);
    recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.6 #5079", lock);
    refused(guard(cwd), "Cargo.lock");
  }
});

test("refuses a lock change with no version bump beside a record line", (t) => {
  const cwd = advisoryRepo(t);
  recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.5 #5079", `${LOCK_BEFORE}\n# edit\n`);
  refused(guard(cwd), "Cargo.lock");
});

test("an unchanged record line does not cover a later lock bump", (t) => {
  const cwd = advisoryRepo(t);
  edit(cwd, RECORD, "RUSTSEC-2026-0486 rustix 1.1.6 #5079\n");
  git(cwd, "commit", "-q", "-m", "record");
  edit(cwd, "Cargo.lock", LOCK_AFTER);
  const result = guard(cwd);
  refused(result, "Cargo.lock");
  assert.match(result.out, /advisory-lock-updates\.txt/);
});

test("--base allows a recorded lock-only bump", (t) => {
  const cwd = advisoryRepo(t);
  edit(cwd, RECORD, `# <advisory-id> <crate> <new-version> #<issue>\nRUSTSEC-2026-0486 rustix 1.1.6 #5079\n`);
  git(cwd, "commit", "-q", "-m", "record");
  edit(cwd, "Cargo.lock", LOCK_AFTER);
  git(cwd, "commit", "-q", "-m", "lock");
  const result = guard(cwd, ["--base", "origin/main"]);
  assert.equal(result.status, 0, result.out);
});

const UNREADABLE_PACKAGES = {
  "a header with a trailing space": '\n[[package]] \nname = "evil"\nversion = "1.0.0"\n',
  "an indented header": '\n  [[package]]\nname = "evil"\nversion = "1.0.0"\n',
  "keys without spaces": '\n[[package]]\nname="evil"\nversion="1.0.0"\n',
  "quoted keys": '\n[[package]]\n"name" = "evil"\n"version" = "1.0.0"\n',
  "an indented header and quoted keys": '\n  [[package]]\n"name" = "evil"\n"version" = "1.0.0"\n',
};

for (const [form, block] of Object.entries(UNREADABLE_PACKAGES)) {
  test(`refuses a recorded bump beside a package written with ${form}`, (t) => {
    const cwd = advisoryRepo(t);
    recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.6 #5079", `${LOCK_AFTER}${block}`);
    refused(guard(cwd), "Cargo.lock");
  });

  test(`refuses a recorded bump from an old lock with ${form}`, (t) => {
    const cwd = advisoryRepo(t, { lock: `${LOCK_BEFORE}${block}` });
    recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.6 #5079", `${LOCK_AFTER}${block}`);
    refused(guard(cwd), "Cargo.lock");
  });
}

for (const [ending, eol] of Object.entries({ LF: "\n", CRLF: "\r\n", "a trailing space": " \n" })) {
  test(`a record line already present with ${ending} does not cover a bump that adds only a comment`, (t) => {
    const line = "RUSTSEC-2026-0486 rustix 1.1.6 #5079";
    const cwd = advisoryRepo(t, { record: `# header${eol}${line}${eol}` });
    edit(cwd, "Cargo.lock", LOCK_AFTER);
    edit(cwd, RECORD, `# header${eol}${line}${eol}# note${eol}`);
    refused(guard(cwd), "Cargo.lock");
  });
}

test("refuses a recorded bump that also changes the source of an unbumped package", (t) => {
  const cwd = advisoryRepo(t);
  const lock = LOCK_AFTER.replace(`version = "3.27.0"\n${REGISTRY}`, 'version = "3.27.0"\nsource = "git+https://example.com/tempfile"');
  assert.notEqual(lock, LOCK_AFTER);
  recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.6 #5079", lock);
  refused(guard(cwd), "Cargo.lock");
});

test("refuses a recorded bump of a package without a registry source or a checksum", (t) => {
  for (const line of [`${REGISTRY}\n`, `${sum("f")}\n`]) {
    const cwd = advisoryRepo(t, { lock: LOCK_BEFORE.replace(line, "") });
    recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.6 #5079", LOCK_AFTER.replace(line, ""));
    refused(guard(cwd), "Cargo.lock");
  }
});

test("a recorded bump in a CRLF lock passes", (t) => {
  const cwd = advisoryRepo(t, { lock: LOCK_BEFORE.replace(/\n/g, "\r\n") });
  recordBump(cwd, "RUSTSEC-2026-0486 rustix 1.1.6 #5079", LOCK_AFTER.replace(/\n/g, "\r\n"));
  const result = guard(cwd);
  assert.equal(result.status, 0, result.out);
});

const block = (name, version, lines = []) => `\n[[package]]\nname = "${name}"\nversion = "${version}"\n${lines.map((line) => `${line}\n`).join("")}`;
const deps = (...names) => ["dependencies = [", ...names.map((name) => ` "${name}",`), "]"];
const TWO_RUSTIX_BEFORE = `version = 4\n${block("app", "0.1.0", deps("rustix 0.38.44", "rustix 1.1.5"))}${block("rustix", "0.38.44", [REGISTRY, sum("a")])}${block("rustix", "1.1.5", [REGISTRY, sum("b")])}${block("tempfile", "3.27.0", [REGISTRY, sum("c"), ...deps("rustix 1.1.5")])}`;
const TWO_RUSTIX_AFTER = TWO_RUSTIX_BEFORE.replace(/rustix 1\.1\.5/g, "rustix 1.1.6").replace('version = "1.1.5"', 'version = "1.1.6"').replace(sum("b"), sum("d"));
const RUSTIX_LINE = "RUSTSEC-2026-0486 rustix 1.1.6 #5079";

function twoRustix(t, lock) {
  const cwd = advisoryRepo(t, { lock: TWO_RUSTIX_BEFORE });
  recordBump(cwd, RUSTIX_LINE, lock);
  return guard(cwd);
}

test("a recorded bump of one of two locked versions passes with its dependents repointed", (t) => {
  const result = twoRustix(t, TWO_RUSTIX_AFTER);
  assert.equal(result.status, 0, result.out);
});

const REFUSED_BESIDE_TWO_VERSIONS = {
  "the unbumped version's checksum changed": TWO_RUSTIX_AFTER.replace(sum("a"), sum("e")),
  "the unbumped version's source changed": TWO_RUSTIX_AFTER.replace(`version = "0.38.44"\n${REGISTRY}`, 'version = "0.38.44"\nsource = "git+https://example.com/rustix"'),
  "the bumped version's source changed": TWO_RUSTIX_AFTER.replace(`version = "1.1.6"\n${REGISTRY}`, 'version = "1.1.6"\nsource = "git+https://example.com/rustix"'),
  "a dependent moved to the other version": TWO_RUSTIX_AFTER.replace(`${sum("c")}\ndependencies = [\n "rustix 1.1.6",`, `${sum("c")}\ndependencies = [\n "rustix 0.38.44",`),
  "the bumped version added beside the old one": TWO_RUSTIX_BEFORE.replace(/\n$/, `\n${block("rustix", "1.1.6", [REGISTRY, sum("d")])}`),
  "an unrecorded dependency edge added": TWO_RUSTIX_AFTER.replace(`${sum("c")}\ndependencies = [\n`, `${sum("c")}\ndependencies = [\n "app",\n`),
  "the lock format version changed": TWO_RUSTIX_AFTER.replace("version = 4\n", "version = 3\n"),
};

for (const [change, lock] of Object.entries(REFUSED_BESIDE_TWO_VERSIONS)) {
  test(`refuses a recorded bump when ${change}`, (t) => {
    assert.notEqual(lock, TWO_RUSTIX_AFTER);
    refused(twoRustix(t, lock), "Cargo.lock");
  });
}

const BOTH_LINES = "RUSTSEC-2026-0486 rustix 0.38.45 #5079\nRUSTSEC-2026-0486 rustix 1.1.6 #5079";
const BOTH_AFTER = TWO_RUSTIX_AFTER.replace(/rustix 0\.38\.44/g, "rustix 0.38.45").replace('version = "0.38.44"', 'version = "0.38.45"').replace(sum("a"), sum("e"));

function bothRustix(t, lock) {
  const cwd = advisoryRepo(t, { lock: TWO_RUSTIX_BEFORE });
  recordBump(cwd, BOTH_LINES, lock);
  return guard(cwd);
}

test("recorded bumps of both locked versions pass with each dependent on its own replacement", (t) => {
  const result = bothRustix(t, BOTH_AFTER);
  assert.equal(result.status, 0, result.out);
});

test("refuses recorded bumps of both locked versions that move a dependent from one to the other", (t) => {
  const swapped = BOTH_AFTER.replace(`${sum("c")}\ndependencies = [\n "rustix 1.1.6",`, `${sum("c")}\ndependencies = [\n "rustix 0.38.45",`);
  assert.notEqual(swapped, BOTH_AFTER);
  refused(bothRustix(t, swapped), "Cargo.lock");
});

const OUTSIDE_CARGO_LAYOUT = {
  "a multi-line string hiding a removed package": `version = 4\n${block("rustix", "1.1.6")}z = """\n${block("tempfile", "3.27.0")}y = """\n`,
  "a literal string value": LOCK_AFTER.replace('name = "tempfile"', "name = 'tempfile'"),
  "an inline table value": LOCK_AFTER.replace('version = "3.27.0"\n', 'version = "3.27.0"\nsource = { git = "x" }\n'),
  "an unknown key in a package": LOCK_AFTER.replace('version = "3.27.0"\n', 'version = "3.27.0"\nreplace = "evil 1.0.0"\n'),
  "an array under another key": LOCK_AFTER.replace('version = "3.27.0"\n', 'version = "3.27.0"\nfeatures = [\n "x",\n]\n'),
  "an array item without a comma": LOCK_AFTER.replace('version = "3.27.0"\n', 'version = "3.27.0"\ndependencies = [\n "rustix"\n]\n'),
  "an unclosed array": `${LOCK_AFTER}dependencies = [\n "rustix",\n`,
  "a duplicate version key": LOCK_AFTER.replace('version = "3.27.0"\n', 'version = "3.27.0"\nversion = "3.28.0"\n'),
  "a metadata table": `${LOCK_AFTER}\n[metadata]\n"checksum evil 1.0.0" = "x"\n`,
  "a patch table": `${LOCK_AFTER}\n[[patch.unused]]\nname = "evil"\nversion = "1.0.0"\n`,
  "a key before the first package other than version": LOCK_AFTER.replace("version = 4\n", "version = 4\nsource = \"x\"\n"),
};

for (const [form, lock] of Object.entries(OUTSIDE_CARGO_LAYOUT)) {
  test(`refuses a recorded bump to a lock with ${form}`, (t) => {
    const cwd = advisoryRepo(t);
    recordBump(cwd, RUSTIX_LINE, lock);
    refused(guard(cwd), "Cargo.lock");
  });
}
