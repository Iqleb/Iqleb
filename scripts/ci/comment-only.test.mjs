import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { classifyCommentOnly } from "./comment-only.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "comment-only.mjs");

function git(root, args, options = {}) {
  return execFileSync("git", args, { cwd: root, encoding: "utf8", windowsHide: true, ...options });
}

function write(root, file, content) {
  const target = path.join(root, ...file.split("/"));
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, content);
}

function makeRepo(t, files = { "src/lib.rs": "// original\npub fn value() -> u8 {\n    1\n}\n" }) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-comment-only-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  git(root, ["init", "-q"]);
  git(root, ["config", "user.email", "test@example.invalid"]);
  git(root, ["config", "user.name", "Test User"]);
  git(root, ["config", "core.autocrlf", "false"]);
  for (const [file, content] of Object.entries(files)) write(root, file, content);
  git(root, ["add", "."]);
  git(root, ["commit", "-qm", "base"]);
  return root;
}

function makeCrate(t, librarySource, files = {}) {
  const root = makeRepo(t, {
    ".gitignore": "target\n",
    "Cargo.toml": '[package]\nname = "fixture"\nversion = "0.1.0"\nedition = "2021"\n',
    "src/lib.rs": librarySource,
    ...files,
  });
  execFileSync("cargo", ["generate-lockfile", "--offline"], { cwd: root, stdio: "ignore", windowsHide: true });
  git(root, ["add", "Cargo.lock"]);
  git(root, ["commit", "-qm", "lock"]);
  return root;
}

function stage(root, file, content) {
  write(root, file, content);
  git(root, ["add", "--", file]);
}

function commit(root, message = "change") {
  git(root, ["commit", "-qm", message]);
}

function expectRejected(result, pattern) {
  assert.equal(result.commentOnly, false, JSON.stringify(result));
  assert.match(result.reason, pattern);
}

test("accepts staged full-line ordinary comments and resolves a subdirectory root", (t) => {
  const root = makeRepo(t);
  stage(root, "src/lib.rs", "// replacement\npub fn value() -> u8 {\n    1\n}\n");
  const result = classifyCommentOnly(path.join(root, "src"), { staged: true });
  assert.equal(result.commentOnly, true, result.reason);
  assert.deepEqual(result.files, ["src/lib.rs"]);
  assert.match(result.head, /^[0-9a-f]{40}$/);
});

test("accepts a comment edit in a worktree checked out with CRLF line endings", (t) => {
  const root = makeRepo(t);
  write(root, "src/lib.rs", "// replacement\r\npub fn value() -> u8 {\r\n    1\r\n}\r\n");
  const result = classifyCommentOnly(root, { base: "HEAD" });
  assert.equal(result.commentOnly, true, result.reason);
});

test("reads the index rather than a worktree version that hides staged code", (t) => {
  const root = makeRepo(t);
  stage(root, "src/lib.rs", "// original\npub fn value() -> u8 {\n    2\n}\n");
  write(root, "src/lib.rs", "// replacement\npub fn value() -> u8 {\n    1\n}\n");
  expectRejected(classifyCommentOnly(root, { staged: true }), /comment-line change|code/);
  expectRejected(classifyCommentOnly(root, { base: "HEAD" }), /comment-line change|code/);
});

test("rejects additions, mode changes, and untracked paths", (t) => {
  const root = makeRepo(t);
  stage(root, "src/new.rs", "// new\npub fn new_value() {}\n");
  expectRejected(classifyCommentOnly(root, { staged: true }), /status A/);
  git(root, ["reset", "--hard", "HEAD"]);
  git(root, ["update-index", "--chmod=+x", "src/lib.rs"]);
  expectRejected(classifyCommentOnly(root, { staged: true }), /file mode/);
  git(root, ["reset", "--hard", "HEAD"]);
  write(root, "scratch.rs", "// untracked\n");
  expectRejected(classifyCommentOnly(root, { base: "HEAD" }), /untracked/);
});

test("rejects code-looking comments inside literals and inline or block comments", (t) => {
  const root = makeRepo(t, {
    "src/lib.rs": [
      "const RAW: &str = r#\"",
      "// literal",
      "\"#;",
      "const QUOTE: char = '\"';",
      "pub fn value() { let value = 1; /* original */ }",
      "",
    ].join("\n"),
  });
  stage(
    root,
    "src/lib.rs",
    [
      "const RAW: &str = r#\"",
      "// changed literal",
      "\"#;",
      "const QUOTE: char = '\"';",
      "pub fn value() { let value = 1; /* original */ }",
      "",
    ].join("\n"),
  );
  expectRejected(classifyCommentOnly(root, { staged: true }), /comment-line change|code/);
  git(root, ["reset", "--hard", "HEAD"]);
  stage(
    root,
    "src/lib.rs",
    [
      "const RAW: &str = r#\"",
      "// literal",
      "\"#;",
      "const QUOTE: char = '\"';",
      "pub fn value() { let value = 1; /* changed */ }",
      "",
    ].join("\n"),
  );
  expectRejected(classifyCommentOnly(root, { staged: true }), /comment-line change|inline comments, block comments/);
});

test("reads a string that follows a lifetime as a string rather than a raw string", (t) => {
  const source = [
    "macro_rules! m {",
    "    ($l:lifetime $s:literal) => {",
    "        $s",
    "    };",
    "}",
    "",
    "fn main() {",
    '    let s = m!(\'r"a\\"',
    "// aaaa",
    '\\"z");',
    "    // Prints the length.",
    '    println!("{}", s.len());',
    "}",
    "",
  ].join("\n");
  const root = makeRepo(t, { "src/main.rs": source });
  stage(root, "src/main.rs", source.replace("// Prints the length.", "// Prints the byte length."));
  const accepted = classifyCommentOnly(root, { staged: true });
  assert.equal(accepted.commentOnly, true, accepted.reason);
  stage(root, "src/main.rs", source.replace("// aaaa", "// a"));
  expectRejected(classifyCommentOnly(root, { staged: true }), /comment-line change|code/);
});

test("rejects bidirectional text controls in a changed comment", (t) => {
  const source = "pub fn value() -> u8 {\n    1\n}\n";
  const root = makeRepo(t, { "src/lib.rs": source });
  for (const control of "\u202A\u202B\u202C\u202D\u202E\u2066\u2067\u2068\u2069") {
    stage(root, "src/lib.rs", source.replace("    1\n", `    // Wraps the file name in ${control} for the Arabic UI.\n    1\n`));
    expectRejected(classifyCommentOnly(root, { staged: true }), /bidirectional/);
  }
});

test("rejects documentation comment changes in every crate", (t) => {
  const deny = [
    "//! Runs the supply-chain checks.",
    "",
    "use std::path::Path;",
    "",
    "pub(crate) fn run(root: &Path) -> bool {",
    "    let parent = root.parent();",
    "    parent.is_some()",
    "}",
    "",
  ].join("\n");
  const core = "//! Converts data files offline.\n\npub fn convert() {}\n";
  const root = makeRepo(t, { "xtask/src/deny.rs": deny, "core/src/lib.rs": core });
  for (const [file, changed] of [
    ["xtask/src/deny.rs", `${deny}/// End of module.\n`],
    ["xtask/src/deny.rs", deny.replace("use std::path::Path;\n", "use std::path::Path;\n//! Uses cargo-deny from PATH.\n")],
    ["xtask/src/deny.rs", deny.replace("    let parent", "    /// Resolve the repository root above xtask.\n    let parent")],
    ["xtask/src/deny.rs", deny.replace("pub(crate) fn run", "////\npub(crate) fn run")],
    ["xtask/src/deny.rs", deny.replace("Runs the supply-chain checks.", "Runs the cargo-deny checks.")],
    ["core/src/lib.rs", core.replace("Converts data files offline.", "Converts files offline.")],
  ]) {
    git(root, ["reset", "-q", "--hard", "HEAD"]);
    stage(root, file, changed);
    expectRejected(classifyCommentOnly(root, { staged: true }), /documentation comments/);
  }
});

test("rejects comment changes that rustfmt would reformat or cannot parse", (t) => {
  const source = ["fn main() {", "    app();", "}", "", "// Starts the application.", "", "fn app() {}", ""].join("\n");
  const root = makeRepo(t, { "cli/src/main.rs": source });
  const comment = "// Hands control to the application layer.";
  stage(root, "cli/src/main.rs", source.replace("    app();\n", `    ${comment}\n    app();\n`));
  const accepted = classifyCommentOnly(root, { staged: true });
  assert.equal(accepted.commentOnly, true, accepted.reason);
  for (const changed of [
    source.replace("    app();\n", `        ${comment}   \n    app();\n`),
    source.replace("    app();\n", `\u00a0   ${comment}\n    app();\n`),
    source.replace("// Starts the application.\n", ""),
  ]) {
    stage(root, "cli/src/main.rs", changed);
    expectRejected(classifyCommentOnly(root, { staged: true }), /rustfmt/);
  }
  const base = git(root, ["rev-parse", "HEAD"]).trim();
  stage(root, "cli/src/main.rs", source.replace("    app();\n", `        ${comment}   \n    app();\n`));
  commit(root);
  const merged = spawnSync("node", [SCRIPT, "--base", base, "--merged"], { cwd: root, encoding: "utf8", windowsHide: true });
  assert.equal(merged.status, 1, merged.stdout);
  assert.match(merged.stderr, /COMMENT-ONLY INELIGIBLE: .*rustfmt/);
});

test("checks formatting on the snapshot each mode classifies", (t) => {
  const root = makeRepo(t);
  const formatted = "// replacement\npub fn value() -> u8 {\n    1\n}\n";
  const misindented = "    // replacement\npub fn value() -> u8 {\n    1\n}\n";
  stage(root, "src/lib.rs", misindented);
  write(root, "src/lib.rs", formatted);
  expectRejected(classifyCommentOnly(root, { staged: true }), /rustfmt would reformat src\/lib\.rs/);
  stage(root, "src/lib.rs", formatted);
  write(root, "src/lib.rs", misindented);
  const staged = classifyCommentOnly(root, { staged: true });
  assert.equal(staged.commentOnly, true, staged.reason);
  expectRejected(classifyCommentOnly(root, { base: "HEAD" }), /rustfmt would reformat src\/lib\.rs/);
});

test("fails closed when rustfmt cannot run", (t) => {
  const root = makeRepo(t);
  stage(root, "src/lib.rs", "// replacement\npub fn value() -> u8 {\n    1\n}\n");
  const result = spawnSync("node", [SCRIPT, "--staged"], {
    cwd: root,
    encoding: "utf8",
    env: { ...process.env, RUSTFMT: path.join(root, "missing-rustfmt") },
    windowsHide: true,
  });
  assert.equal(result.status, 1, result.stdout);
  assert.match(result.stderr, /COMMENT-ONLY INELIGIBLE: rustfmt cannot format src\/lib\.rs/);
});

test("rejects compiler-visible contexts and directive headers", (t) => {
  const root = makeRepo(t, {
    "xtask/src/example.rs": "fn value() {}\n",
  });
  write(root, "xtask/src/example.rs", ["// replacement", "fn value() { let _ = stringify!(value); }", ""].join("\n"));
  git(root, ["add", "xtask/src/example.rs"]);
  expectRejected(classifyCommentOnly(root, { staged: true }), /compiler-visible/);
  git(root, ["reset", "--hard", "HEAD"]);
  write(root, "xtask/src/example.rs", ["// @generated original", "fn value() {}", ""].join("\n"));
  git(root, ["add", "xtask/src/example.rs"]);
  commit(root, "generated base");
  stage(root, "xtask/src/example.rs", ["// @generated original", "// replacement", "fn value() {}", ""].join("\n"));
  expectRejected(classifyCommentOnly(root, { staged: true }), /compiler-visible/);
});

test("rejects source consumed by another file's include macro", (t) => {
  for (const expression of ['include_str!("included.rs")', 'include_bytes!("included.rs")', 'include!("included.rs")', 'include_str!(concat!("included", ".rs"))']) {
    const root = makeRepo(t, {
      "src/lib.rs": `const SOURCE: &str = ${expression};\n`,
      "src/included.rs": "// original\npub fn value() {}\n",
    });
    stage(root, "src/included.rs", "// replacement\npub fn value() {}\n");
    expectRejected(classifyCommentOnly(root, { staged: true }), /source inclusion/);
    expectRejected(classifyCommentOnly(root, { base: "HEAD" }), /source inclusion/);
    const base = git(root, ["rev-parse", "HEAD"]).trim();
    commit(root);
    expectRejected(classifyCommentOnly(root, { base, merged: true }), /source inclusion/);
  }
});

test("accepts a comment edit beside a Rust file that another file includes", (t) => {
  const root = makeCrate(t, 'pub const SOURCE: &str = include_str!("included.rs");\n', {
    "src/included.rs": "pub fn value() {}\n",
    "src/other.rs": "// original\npub fn value() {}\n",
  });
  stage(root, "src/other.rs", "// replacement\npub fn value() {}\n");
  for (const options of [{ staged: true }, { base: "HEAD" }]) {
    const result = classifyCommentOnly(root, options);
    assert.equal(result.commentOnly, true, result.reason);
  }
  const base = git(root, ["rev-parse", "HEAD"]).trim();
  commit(root);
  const merged = classifyCommentOnly(root, { base, merged: true });
  assert.equal(merged.commentOnly, true, merged.reason);
});

test("rejects a comment edit to any Rust file named like an included one", (t) => {
  const root = makeRepo(t, {
    "src/lib.rs": 'const SOURCE: &str = include_str!("included.rs");\n',
    "src/included.rs": "pub fn value() {}\n",
    "macros/Included.rs": "// original\npub fn value() {}\n",
  });
  stage(root, "macros/Included.rs", "// replacement\npub fn value() {}\n");
  expectRejected(classifyCommentOnly(root, { staged: true }), /^macros\/Included\.rs may be consumed by a source inclusion in src\/lib\.rs$/);
});

test("allows static non-source fixture inclusions", (t) => {
  const root = makeRepo(t, {
    "src/lib.rs": 'const FIXTURE: &str = include_str!("fixture.xml");\n',
    "src/fixture.xml": "<root/>\n",
    "src/other.rs": "// original\npub fn value() {}\n",
  });
  stage(root, "src/other.rs", "// replacement\npub fn value() {}\n");
  assert.equal(classifyCommentOnly(root, { staged: true }).commentOnly, true);
});

test("allows a binary include_bytes fixture in working-tree mode and rejects a non-file target", (t) => {
  const root = makeRepo(t, {
    "src/lib.rs": 'const PDF: &[u8] = include_bytes!("fixture.pdf");\n',
    "src/fixture.pdf": Buffer.from([0x25, 0x50, 0x44, 0x46, 0x00, 0xff, 0xfe]),
    "src/other.rs": "// original\npub fn value() {}\n",
  });
  write(root, "src/other.rs", "// replacement\npub fn value() {}\n");
  const result = classifyCommentOnly(root, { base: "HEAD" });
  assert.equal(result.commentOnly, true, result.reason);
  git(root, ["update-index", "--assume-unchanged", "src/fixture.pdf"]);
  fs.rmSync(path.join(root, "src", "fixture.pdf"));
  fs.mkdirSync(path.join(root, "src", "fixture.pdf"));
  expectRejected(classifyCommentOnly(root, { base: "HEAD" }), /source inclusion target src\/fixture\.pdf/);
});

test("supports a clean merged ancestor comparison and rejects dirty merged trees", (t) => {
  const root = makeCrate(t, "// original\npub fn value() -> u8 {\n    1\n}\n");
  const base = git(root, ["rev-parse", "HEAD"]).trim();
  stage(root, "src/lib.rs", "// merged\npub fn value() -> u8 {\n    1\n}\n");
  commit(root);
  const result = classifyCommentOnly(root, { base, merged: true });
  assert.equal(result.commentOnly, true, result.reason);
  assert.equal(result.head, git(root, ["rev-parse", "HEAD"]).trim());
  const cli = spawnSync("node", [SCRIPT, "--base", base, "--merged"], { cwd: root, encoding: "utf8", windowsHide: true });
  assert.equal(cli.status, 0, cli.stderr);
  assert.match(cli.stdout, /^PASS cargo clippy --workspace --all-targets --locked -- -D warnings$/m);
  assert.match(cli.stdout, /^SKIP other code checks$/m);
  write(root, "scratch.txt", "untracked\n");
  expectRejected(classifyCommentOnly(root, { base, merged: true }), /clean worktree/);
});

test("rejects a merged comment deletion that re-enables a clippy lint", (t) => {
  const collapsibleIf = [
    "pub fn report(verbose: bool, detailed: bool) {",
    "    if verbose {",
    "        // Detail is only shown when verbose output is on.",
    "        if detailed {",
    '            println!("details");',
    "        }",
    "    }",
    "}",
    "",
  ].join("\n");
  const needlessElse = [
    "pub fn check(ready: bool) {",
    "    if ready {",
    '        println!("ready");',
    "    } else {",
    "        // Nothing to do.",
    "    }",
    "}",
    "",
  ].join("\n");
  for (const [source, comment] of [
    [collapsibleIf, "        // Detail is only shown when verbose output is on.\n"],
    [needlessElse, "        // Nothing to do.\n"],
  ]) {
    const root = makeCrate(t, source);
    const base = git(root, ["rev-parse", "HEAD"]).trim();
    stage(root, "src/lib.rs", source.replace(comment, ""));
    commit(root);
    expectRejected(classifyCommentOnly(root, { base, merged: true }), /cargo clippy/);
  }
});

test("the command line reports usage errors and an eligible staged change", (t) => {
  const root = makeRepo(t);
  const invalid = spawnSync("node", [SCRIPT, "--nonsense"], { cwd: root, encoding: "utf8", windowsHide: true });
  assert.equal(invalid.status, 2);
  stage(root, "src/lib.rs", "// cli\npub fn value() -> u8 {\n    1\n}\n");
  const valid = spawnSync("node", [SCRIPT, "--staged"], { cwd: root, encoding: "utf8", windowsHide: true });
  assert.equal(valid.status, 0, valid.stderr);
  assert.match(valid.stdout, /COMMENT-ONLY PASS: src\/lib\.rs/);
  assert.match(valid.stdout, /SKIP code checks/);
});

test("rejects aliased and commented guarded macros but still accepts plain prose edits", (t) => {
  const bases = [
    "use core::line as ll;\n// original\nconst L: u32 = ll!();\n",
    "use core::{column, line as ll};\n// original\n",
    "use core::\n    line\n    as ll;\n// original\n",
    "// original\nconst L: u32 = line!/*k*/();\n",
    "// original\nconst L: u32 = line!/* a /* b */ c */();\n",
    "// original\nconst L: u32 = line! // k\n();\n",
    "// original\nconst L: u32 = line!();\n",
    "// original\nconst L: u32 = core::line!();\n",
    "// original\nconst L: u32 = line! ();\n",
  ];
  for (const source of bases) {
    const root = makeRepo(t, { "xtask/src/example.rs": source });
    stage(root, "xtask/src/example.rs", source.replace("// original", "// replacement"));
    expectRejected(classifyCommentOnly(root, { staged: true }), /compiler-visible/);
  }
  for (const source of [
    "use std::fs::File;\n// original\nfn value() -> &'static str {\n    \"/* not a comment\"\n}\n",
    "// original\nfn value() -> char {\n    '\"'\n}\nconst A: &str = r#\"line!/*\"#;\nconst B: &str = \"*/\";\n",
    "// original\nuse crate::file::Thing;\n",
    "use custom::attr as inline;\n// original\n",
  ]) {
    const root = makeRepo(t, { "xtask/src/example.rs": source });
    stage(root, "xtask/src/example.rs", source.replace("// original", "// replacement"));
    const result = classifyCommentOnly(root, { staged: true });
    assert.equal(result.commentOnly, true, `${source}: ${result.reason}`);
  }
});

test("rejects source consumed through an include macro with a comment inside the call", (t) => {
  const root = makeRepo(t, {
    "src/lib.rs": 'const SOURCE: &str = include_str!/*k*/("included.rs");\n',
    "src/included.rs": "// original\npub fn value() {}\n",
  });
  stage(root, "src/included.rs", "// replacement\npub fn value() {}\n");
  expectRejected(classifyCommentOnly(root, { staged: true }), /source inclusion/);
});
