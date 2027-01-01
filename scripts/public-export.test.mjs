import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { afterEach, beforeEach, test } from "node:test";
import { exportPublic, findings, publicText } from "./public-export.mjs";

const REPO = path.resolve(import.meta.dirname, "..");
const OLD = ["ahed-jneed", "Iqleb"].join("/");
const URL = `https://github.com/${OLD}`;
const AUTHOR = "Owner <1+owner@users.noreply.github.com>";
const STATUS = "**Live checks: none.** Text.\n";

let root;
let source;
const folder = () => path.join(root, "public");

function git(cwd, ...args) {
  const run = spawnSync("git", args, { cwd, encoding: "utf8", input: "" });
  assert.equal(run.status, 0, run.stderr);
  return run.stdout.trim();
}

function commit(files) {
  for (const [file, text] of Object.entries(files)) {
    mkdirSync(path.dirname(path.join(source, file)), { recursive: true });
    writeFileSync(path.join(source, file), text);
  }
  git(source, "add", "-A");
  git(source, "commit", "--quiet", "--no-verify", "-m", "private words");
}

const run = (more = {}) => exportPublic({ source, folder: folder(), author: AUTHOR, commit: "HEAD", ...more });

beforeEach(() => {
  root = mkdtempSync(path.join(tmpdir(), "public-export-"));
  source = path.join(root, "private");
  git(root, "init", "--quiet", "--initial-branch=main", source);
  for (const [key, value] of [["user.name", "t"], ["user.email", "person@home.test"], ["core.autocrlf", "false"]]) git(source, "config", key, value);
  commit({ "docs/ci.md": STATUS, "old.txt": "removed later" });
});

afterEach(() => rmSync(root, { recursive: true, force: true }));

test("the address changes and a link to a private record becomes its text", () => {
  assert.equal(publicText("a.md", `See [#12](${URL}/issues/12#issuecomment-3), [\`x[0]\`](${URL}/pull/4) and [new](${URL}/issues).`), "See #12, `x[0]` and [new](https://github.com/Iqleb/Iqleb/issues).");
  assert.equal(publicText("a.rs", `"${URL}/issues/12"`), '"https://github.com/Iqleb/Iqleb/issues/12"');
  assert.equal(publicText("a.mjs", OLD.replace("/", "%2F")), "Iqleb%2FIqleb");
});

test("other repositories and fuzz seeds keep their bytes", () => {
  const fork = `https://github.com/${OLD.replace("Iqleb", "orc-rust")} ${URL}-fork`;
  assert.equal(publicText("Cargo.toml", fork), fork);
  assert.equal(publicText("core/fuzz/corpus/a.md", URL), URL);
});

test("docs/ci.md of this repository can be switched to the public status", () => {
  const text = readFileSync(path.join(REPO, "docs/ci.md"), "latin1");
  assert.ok(text.includes("**Live checks: `CI`.**") || publicText("docs/ci.md", text).includes("**Live checks: `CI`.**"));
  assert.throws(() => publicText("docs/ci.md", "no status"), /must hold/);
});

test("the export is one commit with no private history, and keeps bytes and modes", () => {
  const bytes = Buffer.from([0, 255, 13, 10, 200]);
  rmSync(path.join(source, "old.txt"));
  writeFileSync(path.join(source, "run.sh"), "#!/bin/sh\r\nü\n");
  git(source, "add", "run.sh");
  git(source, "update-index", "--chmod=+x", "run.sh");
  commit({ "a.bin": bytes, "b.md": URL });
  git(source, "update-index", "--chmod=+x", "run.sh");
  git(source, "commit", "--quiet", "--no-verify", "--allow-empty", "-m", "mode");
  run();
  assert.equal(git(folder(), "log", "--all", "--format=%s|%an|%ae|%ce"), "Import Iqleb|Owner|1+owner@users.noreply.github.com|1+owner@users.noreply.github.com");
  assert.equal(git(folder(), "cat-file", "--batch-all-objects", "--batch-check").split("\n").filter((line) => line.includes(" commit ")).length, 1);
  assert.deepEqual(readFileSync(path.join(folder(), "a.bin")), bytes);
  assert.equal(readFileSync(path.join(folder(), "run.sh"), "utf8"), "#!/bin/sh\r\nü\n");
  assert.match(git(folder(), "ls-files", "--stage", "run.sh"), /^100755/);
  assert.equal(git(folder(), "ls-files"), "a.bin\nb.md\ndocs/ci.md\nrun.sh");
  assert.equal(git(folder(), "remote"), "");
});

test("a secret, a home folder or an address from the history stops the export", () => {
  const key = `-----BEGIN ${"RSA PRIVATE"} KEY-----\n${"A".repeat(64)}`;
  assert.deepEqual(findings("k", key, []), ["k: private key"]);
  assert.deepEqual(findings("t", `ghp${"_"}${"a1".repeat(18)}`, []), ["t: access token"]);
  assert.deepEqual(findings("h", ["C:", "Users", "AhedJ", "x"].join("\\"), []), ["h: home folder of the owner"]);
  commit({ "note.txt": "mail Person@home.test" });
  assert.throws(() => run(), /note\.txt: e-mail address of a commit/);
});

test("a personal author address or a folder in use is refused", () => {
  assert.throws(() => run({ author: "Owner <person@home.test>" }), /no-reply/);
  assert.throws(() => run({ folder: source }), /not empty/);
});
