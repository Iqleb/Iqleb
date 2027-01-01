import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { slugify, headingSlugs } from "./docs-lint.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "docs-lint.mjs");

function makeRepo(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "docs-lint-test-"));
  for (const [relPath, content] of Object.entries(files)) {
    const abs = path.join(dir, relPath);
    fs.mkdirSync(path.dirname(abs), { recursive: true });
    fs.writeFileSync(abs, content);
  }
  return dir;
}

function run(dir, paths = [], args = []) {
  return spawnSync("node", [SCRIPT, ...args], { cwd: dir, input: paths.join("\n"), encoding: "utf8" });
}

function runWithOpenStdin(dir, args = [], writeStdin) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [SCRIPT, ...args], {
      cwd: dir,
      stdio: ["pipe", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";
    let timedOut = false;
    const watchdog = setTimeout(() => {
      timedOut = true;
      child.kill();
    }, 60_000);

    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    child.on("close", (status, signal) => {
      clearTimeout(watchdog);
      resolve({ status, signal, stdout, stderr, timedOut });
    });
    writeStdin?.(child.stdin);
  });
}

test("slugify keeps underscores (GitHub does not treat them as strippable formatting)", () => {
  assert.equal(slugify("Schema `text_edge`"), "schema-text_edge");
});

test("slugify strips backtick/asterisk/tilde formatting and collapses spaces to hyphens", () => {
  assert.equal(slugify("`ci-ok` — the **required** check"), "ci-ok--the-required-check");
});

test("headingSlugs ignores a heading-like line inside a fenced code block", () => {
  const content = ["# Real Heading", "", "```sh", "# Not A Heading", "```", ""].join("\n");
  assert.deepEqual([...headingSlugs(content)], ["real-heading"]);
});

test("CRLF line endings are flagged", () => {
  const dir = makeRepo({ "NOTE.md": "# Title\r\n\r\nbody\r\n" });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /CRLF/);
});

test("a missing trailing newline is flagged", () => {
  const dir = makeRepo({ "NOTE.md": "# Title\n\nbody" });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /trailing newline/);
});

test("trailing whitespace is flagged with the right line number", () => {
  const dir = makeRepo({ "NOTE.md": "# Title\n\nbody   \nmore\n" });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /NOTE\.md:3: trailing whitespace/);
});

test("a duplicate heading anchor within one file is flagged", () => {
  const dir = makeRepo({ "NOTE.md": "# CLI\n\ntext\n\n## CLI\n\nmore text\n" });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /duplicate heading anchor #cli/);
});

test("a heading-like comment inside a fenced code block does not collide with a real heading", () => {
  const dir = makeRepo({
    "NOTE.md": ["# CLI", "", "```sh", "# CLI", "cargo build", "```", ""].join("\n"),
  });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 0, result.stderr);
});

test("a same-file anchor link to a heading with an underscore resolves correctly", () => {
  const dir = makeRepo({
    "NOTE.md": ["# Overview", "", "See [details](#schema-text_edge).", "", "## Schema `text_edge`", ""].join(
      "\n",
    ),
  });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 0, result.stderr);
});

test("a same-file anchor link with the underscore wrongly hyphenated is flagged", () => {
  const dir = makeRepo({
    "NOTE.md": ["# Overview", "", "See [details](#schema-text-edge).", "", "## Schema `text_edge`", ""].join(
      "\n",
    ),
  });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /does not match any heading/);
});

test("a link to a nonexistent file is flagged", () => {
  const dir = makeRepo({ "NOTE.md": "# Title\n\n[gone](missing.md)\n" });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /does not exist/);
});

test("a cross-file fragment link is validated against the target file's own headings", () => {
  const dir = makeRepo({
    "a.md": "# A\n\n[b](b.md#right-section)\n[b bad](b.md#wrong-section)\n",
    "b.md": "# B\n\n## Right Section\n",
  });
  const result = run(dir, ["a.md"]);
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.stderr, /#right-section/);
  assert.match(result.stderr, /'b\.md#wrong-section' — no #wrong-section heading in b\.md/);
});

test("an external link and a mailto link are never checked against the filesystem", () => {
  const dir = makeRepo({
    "NOTE.md": "# Title\n\n[site](https://example.com/x)\n[me](mailto:a@example.com)\n",
  });
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 0, result.stderr);
});

test("docs/archive/** is exempt from every check", () => {
  const dir = makeRepo({
    "docs/archive/OLD.md": "Title\r\n\r\n[gone](nowhere.md)   \n# One\n# One\n",
  });
  const result = run(dir, ["docs/archive/OLD.md"]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /0 file\(s\) checked/);
});

test("CHANGELOG.md is exempt", () => {
  const dir = makeRepo({ "CHANGELOG.md": "no trailing newline, trailing ws   " });
  const result = run(dir, ["CHANGELOG.md"]);
  assert.equal(result.status, 0, result.stderr);
});

test("a path that no longer exists on disk is an error, not a skip", () => {
  const dir = makeRepo({ "keep.md": "# Keep\n" });
  const result = run(dir, ["keep.md", "gone-in-a-later-commit.md"]);
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.stdout, /no issues/);
  assert.match(result.stderr, /gone-in-a-later-commit\.md: file does not exist/);
});

test("non-UTF-8 content is flagged", () => {
  const dir = makeRepo({ "NOTE.md": "placeholder\n" });
  fs.writeFileSync(path.join(dir, "NOTE.md"), Buffer.from([0xff, 0xfe, 0x00, 0x01]));
  const result = run(dir, ["NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /not valid UTF-8/);
});

test("a new doc under docs/ with no inbound link is flagged as unindexed", () => {
  const dir = makeRepo({
    "docs/README.md": "# Docs\n",
    "docs/orphan.md": "# Orphan\n",
  });
  const result = run(dir, ["docs/orphan.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /not linked from any file under docs\//);
});

test("a new doc under docs/ linked from docs/README.md is not flagged", () => {
  const dir = makeRepo({
    "docs/README.md": "# Docs\n\nSee [the new page](new-page.md).\n",
    "docs/new-page.md": "# New Page\n",
  });
  const result = run(dir, ["docs/new-page.md"]);
  assert.equal(result.status, 0, result.stderr);
});

test("a non-doc path in the input (e.g. a Rust file alongside its own fragment) is silently ignored", () => {
  const dir = makeRepo({
    "docs/changes/task-1.md": "Category: Added\n\nSomething shipped.\n",
    "core/src/convert.rs": "fn main() {}   \n",
  });
  const result = run(dir, ["docs/changes/task-1.md", "core/src/convert.rs"]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /1 file\(s\) checked/);
});

test("docs/changes/**, docs/archive/**, and docs/README.md itself are exempt from the indexed check", () => {
  const dir = makeRepo({
    "docs/README.md": "# Docs\n",
    "docs/changes/task-1.md": "Category: Added\n\nSomething.\n",
    "docs/archive/history.md": "# History\n",
  });
  for (const p of ["docs/changes/task-1.md", "docs/archive/history.md", "docs/README.md"]) {
    const result = run(dir, [p]);
    assert.equal(result.status, 0, `${p}: ${result.stderr}`);
  }
});

test("argv invocation with a violation is reported and exits non-zero", () => {
  const dir = makeRepo({
    "docs/README.md": "# Docs\n",
    "docs/NOTE.md": "# Title\n\ntrailing   \n",
  });
  const result = run(dir, [], ["docs/NOTE.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /trailing whitespace/);
});

test("argv invocation on an exempt file exits non-zero", () => {
  const dir = makeRepo({ "docs/archive/OLD.md": "# Old\n" });
  const result = run(dir, [], ["docs/archive/OLD.md"]);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /exempt from docs-lint/);
});

test("argv invocation on a non-doc file exits non-zero", () => {
  const dir = makeRepo({ "core/src/lib.rs": "pub fn foo() {}\n" });
  const result = run(dir, [], ["core/src/lib.rs"]);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /not a documentation file/);
});

test("empty input exits non-zero", () => {
  const dir = makeRepo({ "docs/README.md": "# Docs\n" });
  const result = run(dir, []);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /no input paths provided/);
});

test(
  "no arguments with an idle open stdin exits with an actionable error",
  async () => {
    const dir = makeRepo({ "docs/README.md": "# Docs\n" });
    const result = await runWithOpenStdin(dir);
    assert.equal(result.timedOut, false);
    assert.equal(result.signal, null);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /stdin read timed out/);
    assert.match(result.stderr, /ensure piped input completes within 5 seconds/);
  },
);

test("stdin that stays open after data is rejected instead of accepting a partial list", async () => {
  const dir = makeRepo({ "docs/README.md": "# Docs\n" });
  const result = await runWithOpenStdin(dir, [], (stdin) => stdin.write("docs/README.md\n"));
  assert.equal(result.timedOut, false);
  assert.equal(result.signal, null);
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.stdout, /file\(s\) checked/);
  assert.match(result.stderr, /stdin read timed out/);
});

test("a completed delayed stdin pipeline checks its paths", async () => {
  const dir = makeRepo({ "docs/README.md": "# Docs\n" });
  const result = await runWithOpenStdin(dir, [], (stdin) => {
    stdin.write("docs/");
    setTimeout(() => stdin.end("README.md\n"), 100);
  });
  assert.equal(result.timedOut, false);
  assert.equal(result.signal, null);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /1 file\(s\) checked, no issues/);
});

test("explicit paths do not wait for an open stdin", async () => {
  const dir = makeRepo({ "docs/README.md": "# Docs\n" });
  const result = await runWithOpenStdin(dir, ["docs/README.md"]);
  assert.equal(result.timedOut, false);
  assert.equal(result.signal, null);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /1 file\(s\) checked, no issues/);
});

const AWKWARD_DOC_NAMES = [
  "docs/café-bad.md",
  "docs/with space.md",
  "docs/emoji-😀.md",
  'docs/quote"d.md',
  "docs/back\\slash.md",
  "docs/tab\tname.md",
].filter((name) => process.platform !== "win32" || !/["\\\t]/.test(name));

for (const name of AWKWARD_DOC_NAMES) {
  test(`stdin mode lints the real name ${JSON.stringify(name)}`, () => {
    const dir = makeRepo({ [name]: "trailing  \n" });
    const result = run(dir, [name]);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /trailing whitespace/);
    assert.doesNotMatch(result.stdout, /0 file\(s\) checked/);
  });
}

test("stdin mode reports a git-quoted name as skipped instead of passing silently", () => {
  const dir = makeRepo({ "docs/café-bad.md": "trailing  \n" });
  const result = run(dir, ['"docs/caf\\303\\251-bad.md"']);
  assert.match(result.stdout, /0 file\(s\) checked/);
  assert.match(result.stderr, /skipped 1 input line\(s\)/);
});

test("stdin mode counts every line it skipped as not documentation", () => {
  const dir = makeRepo({ "docs/README.md": "# Docs\n", "src/a.rs": "", "src/b.rs": "" });
  const result = run(dir, ["docs/README.md", "src/a.rs", "src/b.rs", "docs/archive/x.md"]);
  assert.equal(result.status, 0);
  assert.match(result.stdout, /1 file\(s\) checked, no issues/);
  assert.match(result.stderr, /skipped 3 input line\(s\)/);
});

test("stdin mode stays quiet on stderr when nothing is skipped", () => {
  const dir = makeRepo({ "docs/README.md": "# Docs\n" });
  const result = run(dir, ["docs/README.md"]);
  assert.match(result.stdout, /1 file\(s\) checked, no issues/);
  assert.equal(result.stderr, "");
});

test("stdin mode reports a directory as an error", () => {
  const dir = makeRepo({ "docs/sub.md/inner.txt": "" });
  const result = run(dir, ["docs/sub.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /docs\/sub\.md: not a regular file/);
});

test("argv mode reports a missing path as an error", () => {
  const dir = makeRepo({ "docs/README.md": "# Docs\n" });
  const result = run(dir, [], ["docs/gone.md"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /docs\/gone\.md: file does not exist/);
});

const FRAGMENT = "docs/changes/issue-1.md";

function lintFragment(text, extra = {}) {
  const dir = makeRepo({ [FRAGMENT]: text, ...extra });
  return run(dir, [FRAGMENT]);
}

test("a path resolves against the repository root or the directory of the doc", () => {
  const dir = makeRepo({
    "docs/ci/a.md": "# A\n\nSee `../ci.md` and `docs/ci.md`.\n",
    "docs/ci.md": "# CI\n",
    "docs/README.md": "[a](ci/a.md)\n",
  });
  assert.equal(run(dir, ["docs/ci/a.md"]).status, 0);
});

test("a path with a line number needs that many lines", () => {
  const files = { "src/a.rs": "one\ntwo\nthree\n" };
  assert.equal(lintFragment("# N\n\n`src/a.rs:3`\n", files).status, 0);
  const result = lintFragment("# N\n\n`src/a.rs:4`\n", files);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /issue-1\.md:3: path 'src\/a\.rs:4' has only 3 lines/);
  const noNewline = lintFragment("# N\n\n`src/a.rs:3`\n", { "src/a.rs": "one\ntwo\nthree" });
  assert.equal(noNewline.status, 0, noNewline.stderr);
});

test("a token in a fence, a glob, a placeholder, a url or a bare name is not a path claim", () => {
  const text = [
    "# N",
    "",
    "```sh",
    "cat `core/src/missing.rs`",
    "```",
    "",
    "`core/src/read/*.rs` `core/<crate>/x.rs` `core/{a,b}.rs` `https://x.test/a.md` `missing.rs` `core/src/missing.exe` `a/b` `dir()/x.json` `origin/main:x/y.txt`",
    "",
  ].join("\n");
  const result = lintFragment(text);
  assert.equal(result.status, 0, result.stderr);
});

test("a doc outside docs/ is not checked for path claims", () => {
  const dir = makeRepo({ "NOTE.md": "# N\n\n`core/src/nope.rs`\n" });
  assert.equal(run(dir, ["NOTE.md"]).status, 0);
});

test("the table below needs a table after it", () => {
  const bare = lintFragment("# N\n\nThe table below lists them.\n\nNothing follows.\n");
  assert.equal(bare.status, 1);
  assert.match(bare.stderr, /issue-1\.md:3: 'the table below' is not followed by a table/);
  const fenced = lintFragment("# N\n\nThe table below lists them.\n\n```text\n| a | b |\n```\n");
  assert.equal(fenced.status, 1);
  const before = lintFragment("# N\n\n| a | b |\n|---|---|\n\nThe table below lists them.\n");
  assert.equal(before.status, 1);
  const ok = lintFragment("# N\n\nThe table below lists them.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
  assert.equal(ok.status, 0, ok.stderr);
  const quoted = lintFragment('# N\n\nA sentence that says "the table below" or `the table below` is checked.\n');
  assert.equal(quoted.status, 0, quoted.stderr);
});

test("a crate-relative path passes when a tracked file ends with it", () => {
  const dir = gitRepo({ [FRAGMENT]: "# N\n\n`read/mod.rs` `read/nope.rs` `read/mod.rs:2`\n", "core/src/read/mod.rs": "a\n" });
  const result = run(dir, [FRAGMENT]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /issue-1\.md:3: path 'read\/nope\.rs' does not exist/);
  assert.match(result.stderr, /issue-1\.md:3: path 'read\/mod\.rs:2' has only 1 lines/);
  assert.doesNotMatch(result.stderr, /'read\/mod\.rs'/);
});

test("every listed extension is a path claim and an unlisted one is not", () => {
  for (const ext of ["rs", "md", "mjs", "py", "ts", "tsx", "toml", "json", "yml", "txt"]) {
    const result = lintFragment(`# N\n\n\`a/gone.${ext}\`\n`);
    assert.match(result.stderr, new RegExp(`path 'a/gone\\.${ext}' does not exist`), ext);
  }
  assert.equal(lintFragment("# N\n\n`a/gone.exe` `a/gone.rsx` `a/gone.mdx`\n").status, 0);
});

test("a crate-relative path matches whole path segments only", () => {
  const dir = gitRepo({ [FRAGMENT]: "# N\n\n`ead/mod.rs`\n", "core/src/read/mod.rs": "a\n" });
  assert.match(run(dir, [FRAGMENT]).stderr, /path 'ead\/mod\.rs' does not exist/);
});

test("a path claim after a closed fence is still checked", () => {
  const result = lintFragment("# N\n\n```sh\nls\n```\n\n`a/gone.rs`\n\n```sh\nls\n```\n\n`b/gone.rs`\n");
  assert.match(result.stderr, /issue-1\.md:7: path 'a\/gone\.rs'/);
  assert.match(result.stderr, /issue-1\.md:13: path 'b\/gone\.rs'/);
});

test("a table row that mentions the table below does not count as the table below", () => {
  const result = lintFragment("# N\n\n| the table below | x |\n");
  assert.equal(result.status, 1);
  assert.match(result.stderr, /issue-1\.md:3: 'the table below' is not followed by a table/);
});

test("a path claim that resolves outside the repository is refused without being read", () => {
  const dir = makeRepo({ [FRAGMENT]: "# N\n" });
  const secret = `${dir}-secret.txt`;
  fs.writeFileSync(secret, "1\n2\n3\n");
  const absolute = secret.replace(/^[A-Za-z]:/, "").replaceAll("\\", "/");
  fs.writeFileSync(path.join(dir, FRAGMENT), `# N\n\n\`../../../${path.basename(secret)}:9\` \`${absolute}\` \`${absolute}:2\`\n`);
  const result = run(dir, [FRAGMENT]);
  fs.rmSync(secret);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /path '\.\.\/\.\.\/\.\.\/docs-lint-test-[^']*-secret\.txt:9' is outside the repository/);
  assert.match(result.stderr, /path '\/[^']*docs-lint-test-[^']*-secret\.txt' is outside the repository/);
  assert.doesNotMatch(result.stderr, /has only|does not exist/);
});

test("a directory named http is a path claim", () => {
  assert.match(lintFragment("# N\n\n`http/gone.rs`\n").stderr, /path 'http\/gone\.rs' does not exist/);
  assert.equal(lintFragment("# N\n\n`https://x.test/a.md` `http://x.test/a.md`\n").status, 0);
});

test("a fence indented under a list item masks its claims", () => {
  const result = lintFragment("# N\n\n- item\n\n  ```sh\n  `a/gone.rs`\n  ```\n");
  assert.equal(result.status, 0, result.stderr);
});

test("a line with a pipe that is not a table row is not the table below", () => {
  const result = lintFragment("# N\n\nThe table below lists them.\n\nUse a | b here.\n");
  assert.equal(result.status, 1);
  assert.match(result.stderr, /'the table below' is not followed by a table/);
});

test("a doc whose path merely starts with do is not checked for path claims", () => {
  const dir = makeRepo({ "donotes/a.md": "# N\n\n`a/gone.rs` The table below.\n" });
  assert.equal(run(dir, ["donotes/a.md"]).status, 0);
});

function gitRepo(files, links = {}) {
  const dir = makeRepo(files);
  for (const [name, target] of Object.entries(links)) fs.symlinkSync(target, path.join(dir, name));
  execFileSync("git", ["init", "-q"], { cwd: dir });
  execFileSync("git", ["add", "-A"], { cwd: dir });
  return dir;
}

test("a tracked symlink that points outside the repository is refused without being read", () => {
  const outside = fs.mkdtempSync(path.join(os.tmpdir(), "docs-lint-outside-"));
  fs.writeFileSync(path.join(outside, "outside.rs"), "1\n2\n3\n4\n5\n6\n");
  fs.writeFileSync(path.join(outside, "secret.txt"), "1\n2\n3\n4\n5\n6\n");
  fs.mkdirSync(path.join(outside, "dir"));
  fs.writeFileSync(path.join(outside, "dir", "x.rs"), "1\n2\n3\n4\n5\n6\n");
  const tokens = ["./link.rs:9", "./link_dir/x.rs:9", "./s.txt:9", "./dangling.rs"];
  const dir = gitRepo(
    { [FRAGMENT]: `# N\n\n${tokens.map((token) => `\`${token}\``).join(" ")}\n` },
    { "link.rs": path.join(outside, "outside.rs"), link_dir: path.join(outside, "dir"), "s.txt": path.join(outside, "secret.txt"), "dangling.rs": path.join(outside, "nowhere.rs") },
  );
  const result = run(dir, [FRAGMENT]);
  fs.rmSync(outside, { recursive: true });
  assert.equal(result.status, 1);
  for (const token of tokens.slice(0, 3)) assert.match(result.stderr, new RegExp(`path '${token.replace(/[.\/]/g, "\\$&")}' is outside the repository`));
  assert.match(result.stderr, /path '\.\/dangling\.rs' does not exist/);
  assert.doesNotMatch(result.stderr, /has only/);
});

test("a symlink inside the repository that points inside it is followed", () => {
  const dir = gitRepo({ [FRAGMENT]: "# N\n\n`./inner.rs:2`\n", "real.rs": "1\n2\n" }, { "inner.rs": "real.rs" });
  assert.equal(run(dir, [FRAGMENT]).status, 0);
});

test("a tilde fence masks path claims", () => {
  assert.equal(lintFragment("# N\n\n~~~sh\n`a/gone.rs`\n~~~\n").status, 0);
});

test("a longer fence is not closed by a shorter one inside it", () => {
  const result = lintFragment("# N\n\n````md\n```sh\n`a/gone.rs`\n```\n`b/gone.rs`\n````\n`c/gone.rs`\n");
  assert.equal(result.status, 1);
  assert.match(result.stderr, /issue-1\.md:9: path 'c\/gone\.rs'/);
  assert.doesNotMatch(result.stderr, /a\/gone|b\/gone/);
});

test("an unclosed fence masks the rest of the doc and a fence of the other character does not close it", () => {
  assert.equal(lintFragment("# N\n\n```sh\n`a/gone.rs`\n").status, 0);
  assert.equal(lintFragment("# N\n\n````\n```\n`a/gone.rs`\n").status, 0);
  const mixed = lintFragment("# N\n\n```\n~~~\n`a/gone.rs`\n```\n`b/gone.rs`\n");
  assert.doesNotMatch(mixed.stderr, /a\/gone/);
  assert.match(mixed.stderr, /issue-1\.md:7: path 'b\/gone\.rs'/);
});

test("a line indented four spaces or with a backtick in its info string does not open a fence", () => {
  assert.match(lintFragment("# N\n\n    ```\n`a/gone.rs`\n").stderr, /issue-1\.md:4: path 'a\/gone\.rs'/);
  assert.match(lintFragment("# N\n\n```a`b\n`a/gone.rs`\n").stderr, /issue-1\.md:4: path 'a\/gone\.rs'/);
});

test("the longest of several crate-relative matches decides the line count", () => {
  const dir = gitRepo({ [FRAGMENT]: "# N\n\n`src/m.rs:3`\n", "a/src/m.rs": "1\n", "b/src/m.rs": "1\n2\n3\n4\n5\n" });
  assert.equal(run(dir, [FRAGMENT]).status, 0);
});

test("a directory named like a file has no lines", () => {
  const dir = makeRepo({ [FRAGMENT]: "# N\n\n`a/d.rs:1`\n", "a/d.rs/x": "1\n" });
  const result = run(dir, [FRAGMENT]);
  assert.match(result.stderr, /path 'a\/d\.rs:1' has only 0 lines/);
});

test("a path outside the repository is refused the same way whether or not it exists", () => {
  const dir = makeRepo({ [FRAGMENT]: "# N\n" });
  const missing = `../../../docs-lint-missing-${path.basename(dir)}.txt`;
  fs.writeFileSync(path.join(dir, FRAGMENT), `# N\n\n\`${missing}\` \`/docs-lint-missing/${path.basename(dir)}.txt\`\n`);
  const result = run(dir, [FRAGMENT]);
  assert.equal((result.stderr.match(/is outside the repository/g) ?? []).length, 2, result.stderr);
  assert.doesNotMatch(result.stderr, /does not exist/);
});

test("a line of two backticks does not open a fence", () => {
  assert.match(lintFragment("# N\n\n``\n`a/gone.rs`\n").stderr, /issue-1\.md:4: path 'a\/gone\.rs'/);
});

test("a closing fence indented four spaces or followed by text does not close the fence", () => {
  assert.equal(lintFragment("# N\n\n```\nx\n    ```\n`a/gone.rs`\n").status, 0);
  assert.equal(lintFragment("# N\n\n```\n``` x\n`a/gone.rs`\n").status, 0);
});

test("a closing fence followed by spaces closes the fence", () => {
  assert.match(lintFragment("# N\n\n```\nx\n```  \n`a/gone.rs`\n").stderr, /issue-1\.md:6: path 'a\/gone\.rs'/);
});

function commitRepo(files, subjects) {
  const dir = makeRepo(files);
  const git = (...args) => spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: dir });
  git("init", "-q");
  git("add", "-A");
  for (const subject of subjects) git("commit", "-q", "--allow-empty", "-m", subject);
  return dir;
}

const DOC = "docs/a.md";

function lintDoc(text, subjects = ["start (#10)"], extra = {}) {
  return run(commitRepo({ [DOC]: text, "docs/README.md": "[a](a.md)\n", ...extra }, subjects), [], [DOC]);
}

test("a #N above the highest number in the git log is a finding", () => {
  const result = lintDoc("# A\n\nFixed in #999.\n");
  assert.equal(result.status, 1);
  assert.match(result.stderr, /docs\/a\.md:3: issue #999 is above the highest number in the git log \(#10\)/);
});

test("a #N above the git log but below a number in another doc is a REVIEW line, as in a repository with a short history", () => {
  const result = lintDoc("# A\n\nFixed in #50.\n", ["Merge pull request #1"], { "docs/other.md": "# o\n\nSee #60.\n" });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stderr, /REVIEW docs\/a\.md:3: issue #50 /);
});

test("a #0 is a finding", () => {
  assert.match(lintDoc("# A\n\nSee #0.\n").stderr, /docs\/a\.md:3: issue #0 /);
});

test("a #N that no source names but that is below the highest number is a REVIEW line, not a failure", () => {
  const result = lintDoc("# A\n\nSee #5.\n");
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stderr, /REVIEW docs\/a\.md:3: issue #5 /);
});

test("an unknown #N repeated across a doc is one REVIEW line that counts the other places", () => {
  const result = lintDoc("# A\n\nSee #5.\n\nAgain #5.\n\nAnd #5, plus #6.\n");
  assert.equal(result.status, 0, result.stderr);
  const reviews = result.stderr.split("\n").filter((line) => line.startsWith("REVIEW"));
  assert.equal(reviews.length, 2, result.stderr);
  assert.match(reviews[0], /REVIEW docs\/a\.md:3: issue #5 .*\(and 2 more places\)$/);
  assert.doesNotMatch(reviews[1], /more place/);
});

test("a #N named in the git log, in a docs/changes name or in another doc is silent", () => {
  const text = "# A\n\n#10 #11 #12 #13\n";
  const result = lintDoc(text, ["start (#10)", "body\n\nRefs #11"], {
    "docs/changes/issue-12.md": "# x\n",
    "docs/other.md": "# o\n\nSee #13.\n",
  });
  assert.equal(result.status, 0, result.stderr);
  assert.doesNotMatch(result.stderr, /#1[0-3]/);
});

test("a #N named only by a HEAD commit above origin/main's highest is silent", () => {
  const dir = commitRepo({ [DOC]: "# A\n\nFixed in #50.\n", "docs/README.md": "[a](a.md)\n" }, ["start (#10)"]);
  spawnSync("git", ["update-ref", "refs/remotes/origin/main", "HEAD"], { cwd: dir });
  spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "branch (#50)"], { cwd: dir });
  const result = run(dir, [], [DOC]);
  assert.equal(result.status, 0, result.stderr);
  assert.doesNotMatch(result.stderr, /#50/);
});

test("a #N in backticks, a fenced block, a link target or a URL is not checked", () => {
  const text = "# A\n\n`#999`\n\n```\n#999\n```\n\n[x](https://github.com/o/r/pull/1#999) [y](#a)\n\nhttps://example.com/#998\n";
  const result = lintDoc(text);
  assert.equal(result.status, 0, result.stderr);
  assert.doesNotMatch(result.stderr, /#99\d/);
});

test("a repository without git history never fails on an unknown #N", () => {
  const result = run(makeRepo({ [FRAGMENT]: "# N\n\nSee #999.\n" }), [], [FRAGMENT]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stderr, /REVIEW .*#999/);
});

test('see "<heading>" naming a missing heading is a finding', () => {
  const result = lintDoc('# A\n\n## Real one\n\nFor details see "Missing part" below.\n');
  assert.equal(result.status, 1);
  assert.match(result.stderr, /docs\/a\.md:5: 'see "Missing part"' names no heading in this doc or the changed docs/);
});

test('see "<heading>" naming a present heading is silent, in this doc or another changed doc', () => {
  const dir = commitRepo({ [DOC]: '# A\n\n## Real one\n\nsee "Real one" and see the "Other part" section and see `Real one` section\n', "docs/b.md": "# B\n\n## Other part\n", "docs/README.md": "[a](a.md) [b](b.md)\n" }, ["start (#10)"]);
  const result = run(dir, [], [DOC, "docs/b.md"]);
  assert.equal(result.status, 0, result.stderr);
});

test("see with a path on the line, in backticks or in a fenced block is not checked as a heading", () => {
  const text = '# A\n\nsee "Gone" in `docs/b.md`\n\n```\nsee "Gone"\n```\n';
  assert.equal(lintDoc(text, ["start (#10)"], { "docs/b.md": "# B\n" }).status, 0);
});

test("a changed code file that names a missing document is a finding on stdin", () => {
  const dir = makeRepo({ "docs/ci.md": "# CI\n", "xtask/tests/carry.rs": 'commit("docs/topic.md"); // see docs/ci.md, not docs/old.md.\n' });
  const result = run(dir, ["xtask/tests/carry.rs"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /xtask\/tests\/carry\.rs: names 'docs\/topic\.md', which does not exist/);
  assert.match(result.stderr, /names 'docs\/old\.md'/);
  assert.doesNotMatch(result.stderr, /docs\/ci\.md/);
});

test("a document path inside a longer path is checked too, as doc_path_refs.rs does", () => {
  const dir = makeRepo({ "docs/a/docs/gone.md": "# Gone\n", "a.rs": '"docs/a/docs/gone.md"' });
  const result = run(dir, ["a.rs"]);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /a\.rs: names 'docs\/gone\.md', which does not exist/);
});

test("a code file that names existing or allowed documents, or is deleted, has no finding", () => {
  const dir = makeRepo({ "docs/ci.md": "# CI\n", "scripts/ci/illustrative-doc-paths.txt": "docs/tools/mockdata/x.md\n", "scripts/a.mjs": 'const a = ["docs/ci.md", "docs/tools/mockdata/x.md", "docs/*.md"];\n' });
  const result = run(dir, ["scripts/a.mjs", "scripts/deleted.mjs"]);
  assert.equal(result.status, 0, result.stderr);
});

test("Markdown, files under docs, fixtures and the tests beside the CI scripts may name documents that do not exist", () => {
  const text = 'const a = "docs/topic.md";\n';
  const files = { "README.md": text, "docs/data.json": text, "scripts/ci/fixtures/a.txt": text, "scripts/ci/a.test.mjs": text };
  assert.equal(run(makeRepo(files), Object.keys(files)).status, 0);
  assert.equal(run(makeRepo({ "scripts/a.test.mjs": text }), ["scripts/a.test.mjs"]).status, 1);
});

test("a script that imports docs-lint loads where only the CI modules were copied, as in test fixtures", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "docs-lint-copy-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  for (const name of fs.readdirSync(import.meta.dirname).filter((name) => name.endsWith(".mjs") && !name.endsWith(".test.mjs"))) fs.copyFileSync(path.join(import.meta.dirname, name), path.join(dir, name));
  const result = spawnSync(process.execPath, ["--input-type=module", "-e", `await import(${JSON.stringify(pathToFileURL(path.join(dir, "pr-body-check.mjs")).href)})`], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 0, result.stderr);
});

test("a made-up document path is allowed by the checked repository's own list, and in that list", () => {
  const list = "scripts/ci/illustrative-doc-paths.txt";
  const dir = makeRepo({ [list]: "docs/made-up.md\n", "src/a.mjs": "read('docs/made-up.md');\n", "src/b.mjs": "read('docs/deny.toml.md');\n" });
  const result = run(dir, [list, "src/a.mjs", "src/b.mjs"]);
  assert.equal(result.status, 1);
  assert.deepEqual(result.stderr.match(/.*names '.*/g), ["  src/b.mjs: names 'docs/deny.toml.md', which does not exist"]);
});
