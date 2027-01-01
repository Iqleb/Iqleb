import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import { analyse, normalise, tokenize } from "./move-proof-rust.mjs";

const SCRIPT = fileURLToPath(new URL("./move-proof.mjs", import.meta.url));

const OLD = `use std::fmt;

mod tests {
    use super::*;

    #[test]
    fn adds() {
        assert_eq!(add(1, 2), 3);
    }
}

pub fn add(a: u32, b: u32) -> u32 {
    a + b
}

fn double(a: u32) -> u32 {
    add(a, a)
}
`;

const PARENT = `mod parts;
mod tests;

use parts::add;

fn double(a: u32) -> u32 {
    add(a, a)
}
`;

const PARTS = `use std::fmt;

pub(super) fn add(a: u32, b: u32) -> u32 {
    a + b
}
`;

const TESTS = `use super::*;

#[test]
fn adds() {
    assert_eq!(add(1, 2), 3);
}
`;

function git(cwd, ...args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 0, `git ${args.join(" ")}: ${result.stderr}`);
  return result.stdout.trim();
}

function write(root, files) {
  for (const [file, content] of Object.entries(files)) {
    if (content === null) {
      fs.rmSync(path.join(root, file), { force: true });
      continue;
    }
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), content);
  }
}

function repo(t, base) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "move-proof-"));
  t.after(() => fs.promises.rm(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  git(root, "init", "-q");
  git(root, "config", "user.email", "test@example.com");
  git(root, "config", "user.name", "test");
  git(root, "config", "commit.gpgsign", "false");
  write(root, base);
  git(root, "add", "-A");
  git(root, "commit", "-q", "--no-verify", "-m", "base");
  return root;
}

function run(root, args) {
  const result = spawnSync(process.execPath, [SCRIPT, "--root", root, ...args], {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    timeout: 30000,
  });
  return { code: result.status, out: result.stdout, err: result.stderr };
}

function moved(t, head, extra = {}) {
  const root = repo(t, { "src/lib.rs": OLD, ...extra });
  write(root, head);
  return root;
}

const SPLIT_HEAD = { "src/lib.rs": PARENT, "src/parts.rs": PARTS, "src/tests.rs": TESTS };
const SPLIT_ARGS = ["--base", "HEAD", "--old", "src/lib.rs", "--new", "src/lib.rs", "--new", "src/parts.rs", "--new", "src/tests.rs"];
const summary = (out) => out.trim().split("\n").at(-1);

describe("move-proof", () => {
  test("an exact split with moved use, mod and visibility lines is identical", (t) => {
    const root = moved(t, SPLIT_HEAD);
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 0, out);
    assert.match(summary(out), /^MOVE PROOF: IDENTICAL \(units \d+ -> \d+, rewrapped 0, fns 3 -> 3, tests 1 -> 1\)$/);
    assert.doesNotMatch(out, /only in|rewrapped units|mod tests/);
    assert.match(out, /\| old \| 10 \| 9 \| 3 \| 1 \|/);
    assert.match(out, /\| new \| 10 \| 9 \| 3 \| 1 \|/);
  });

  test("a changed statement is different and both versions are listed", (t) => {
    const root = moved(t, { ...SPLIT_HEAD, "src/parts.rs": PARTS.replace("a + b", "a + b + 1") });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 1);
    assert.match(out, /units only in old \(1\)[^]*`a \+ b`/);
    assert.match(out, /units only in new \(1\)[^]*`a \+ b \+ 1`/);
    assert.match(summary(out), /^MOVE PROOF: DIFFERENT \(only-old 1, only-new 1, names 0;/);
  });

  test("a changed visibility alone is still identical", (t) => {
    const root = moved(t, {
      ...SPLIT_HEAD,
      "src/parts.rs": PARTS.replace("pub(super) fn", "pub(crate) fn"),
      "src/lib.rs": PARENT.replace("fn double", "pub(in crate::inner) fn double"),
    });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 0, out);
  });

  test("a tuple field type that follows pub is not mistaken for a visibility scope", (t) => {
    const root = repo(t, { "a.rs": "struct S(pub (u8, u8), u8);\n" });
    write(root, { "b.rs": "struct S((u8, u8), u8);\n" });
    const { code, out } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(code, 0, out);
  });

  test("a rustfmt rewrap is identical and reported as rewrapped", (t) => {
    const root = moved(t, {
      ...SPLIT_HEAD,
      "src/parts.rs": PARTS.replace(
        "pub(super) fn add(a: u32, b: u32) -> u32 {",
        "pub(super) fn add(\n    a: u32,\n    b: u32,\n) -> u32 {",
      ),
    });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 0, out);
    assert.match(out, /rewrapped units, same tokens in another layout \(1\)[^]*fn add \( a : u32 , b : u32 \)/);
    assert.match(summary(out), /rewrapped 1,/);
    assert.doesNotMatch(out, /only in/);
  });

  test("a trailing comma added by a rewrap does not count as a difference", (t) => {
    const root = repo(t, { "a.rs": "fn f() {\n    call(1, 2);\n    let s = S { a: 1, b: 2 };\n}\n" });
    write(root, { "b.rs": "fn f() {\n    call(\n        1,\n        2,\n    );\n    let s = S {\n        a: 1,\n        b: 2,\n    };\n}\n" });
    const { code, out } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(code, 0, out);
    assert.match(summary(out), /rewrapped 2,/);
  });

  test("a renamed test is different and named", (t) => {
    const root = moved(t, { ...SPLIT_HEAD, "src/tests.rs": TESTS.replace("fn adds", "fn sums") });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 1);
    assert.match(out, /fn names only in old \(1\)[^]*`adds`/);
    assert.match(out, /fn names only in new \(1\)[^]*`sums`/);
    assert.match(out, /test names only in old \(1\)[^]*`adds`/);
    assert.match(out, /test names only in new \(1\)[^]*`sums`/);
  });

  test("a lost test is different and the counts show it", (t) => {
    const root = moved(t, { ...SPLIT_HEAD, "src/tests.rs": "use super::*;\n" });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 1);
    assert.match(out, /test names only in old \(1\)[^]*`adds`/);
    assert.match(summary(out), /tests 1 -> 0\)$/);
  });

  test("a lost function is different", (t) => {
    const root = moved(t, { ...SPLIT_HEAD, "src/lib.rs": PARENT.replace(/fn double[^]*$/, "") });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 1);
    assert.match(out, /fn names only in old \(1\)[^]*`double`/);
  });

  test("a wrapper named like a tests module is stripped, other modules are not", (t) => {
    const root = repo(t, { "a.rs": "mod reopen_tests {\n    fn one() {}\n}\nmod inner {\n    fn two() {}\n}\n" });
    write(root, { "b.rs": "fn one() {}\nmod inner {\n    fn two() {}\n}\n" });
    const same = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(same.code, 0, same.out);
    write(root, { "b.rs": "fn one() {}\nfn two() {}\n" });
    const different = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(different.code, 1);
  });

  test("a duplicated item is different because lines are compared as a multiset", (t) => {
    const root = moved(t, { ...SPLIT_HEAD, "src/lib.rs": `${PARENT}\nfn double(a: u32) -> u32 {\n    add(a, a)\n}\n` });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 1);
    assert.match(out, /units only in new \(\d+\)/);
    assert.match(out, /fn names only in new \(1\)[^]*`double`/);
  });

  test("an item that exists in both ends but is duplicated only in old is different", (t) => {
    const root = repo(t, { "a.rs": "fn f() {}\nfn f() {}\n" });
    write(root, { "b.rs": "fn f() {}\n" });
    const { code, out } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(code, 1);
    assert.match(out, /units only in old \(2\)/);
  });

  test("a changed comment is a difference but an inner doc comment is not", (t) => {
    const root = repo(t, { "a.rs": "//! module docs\n// keep this\nfn f() {}\n" });
    write(root, { "b.rs": "// keep this\nfn f() {}\n" });
    const same = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(same.code, 0, same.out);
    write(root, { "b.rs": "// keep that\nfn f() {}\n" });
    const different = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(different.code, 1);
    assert.match(different.out, /`\/\/ keep this`/);
    assert.match(different.out, /`\/\/ keep that`/);
  });

  test("a removed comment line is a difference", (t) => {
    const root = repo(t, { "a.rs": "/// doc\nfn f() {}\n" });
    write(root, { "b.rs": "fn f() {}\n" });
    const { code, out } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(code, 1);
    assert.match(out, /units only in old \(1\)[^]*`\/\/\/ doc`/);
  });

  test("cfg attributes of dropped mod and use lines and path attributes are dropped with them", (t) => {
    const root = repo(t, { "a.rs": "fn f() {}\n" });
    write(root, {
      "b.rs": '#[cfg(test)]\nmod tests;\n#[path = "x.rs"]\nmod x;\n#[cfg(unix)]\nuse std::{\n    fmt,\n    io,\n};\npub use inner::g;\nfn f() {}\n',
    });
    const { code, out } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(code, 0, out);
  });

  test("an attribute on an item that stays is kept", (t) => {
    const root = repo(t, { "a.rs": "#[derive(Debug)]\nstruct S;\n" });
    write(root, { "b.rs": "struct S;\n" });
    const { code } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    assert.equal(code, 1);
  });

  test("several old files, a directory and a glob as new files", (t) => {
    const root = repo(t, { "t/one.rs": "#[test]\nfn one() {}\n", "t/two.rs": "#[tokio::test]\nasync fn two() {}\n" });
    write(root, { "t/one.rs": null, "t/two.rs": null, "n/a_one.rs": "#[test]\nfn one() {}\n", "n/deep/b.rs": "#[tokio::test]\nasync fn two() {}\n", "n/ignored.txt": "x" });
    const dir = run(root, ["--base", "HEAD", "--old", "t/one.rs", "--old", "t/two.rs", "--new", "n"]);
    assert.equal(dir.code, 0, dir.out);
    assert.match(summary(dir.out), /fns 2 -> 2, tests 2 -> 2/);
    const glob = run(root, ["--base", "HEAD", "--old", "t/one.rs", "--old", "t/two.rs", "--new", "n/**/*.rs"]);
    assert.equal(glob.code, 0, glob.out);
    const single = run(root, ["--base", "HEAD", "--old", "t/one.rs", "--old", "t/two.rs", "--new", "n/*.rs"]);
    assert.equal(single.code, 1);
    assert.match(single.out, /test names only in old \(1\)[^]*`two`/);
  });

  test("tokio test attributes with arguments and attributes between test and fn are tests", (t) => {
    const source = '#[tokio::test(flavor = "multi_thread")]\n#[ignore = "slow"]\nasync fn a() {}\n#[test]\n#[should_panic]\nfn b() {}\n#[cfg(test)]\nfn c() {}\n#[test]\nstruct NotATest;\nfn d() {}\n';
    const result = analyse(source);
    assert.deepEqual(result.tests, ["a", "b"]);
    assert.deepEqual(result.fns, ["a", "b", "c", "d"]);
  });

  test("a rename detected by git is handled by passing the old and new path", (t) => {
    const root = repo(t, { "a.rs": OLD });
    write(root, { "a.rs": null, "z/renamed.rs": OLD });
    const { code, out } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "z/renamed.rs"]);
    assert.equal(code, 0, out);
  });

  test("new files with the same bytes at base are skipped, changed ones are compared", (t) => {
    const root = moved(t, SPLIT_HEAD, { "src/sibling.rs": "fn untouched() {}\n" });
    const skipped = run(root, ["--base", "HEAD", "--old", "src/lib.rs", "--new", "src"]);
    assert.equal(skipped.code, 0, skipped.out);
    assert.match(skipped.out, /unchanged files skipped \(1\): `src\/sibling\.rs`/);
    write(root, { "src/sibling.rs": "fn untouched() {}\nfn extra() {}\n" });
    const changed = run(root, ["--base", "HEAD", "--old", "src/lib.rs", "--new", "src"]);
    assert.equal(changed.code, 1);
    assert.match(changed.out, /fn names only in new \(2\)[^]*`extra`[^]*`untouched`/);
  });

  test("keep names a file that is old at base and new at head", (t) => {
    const root = moved(t, SPLIT_HEAD);
    const { code, out } = run(root, ["--base", "HEAD", "--keep", "src/lib.rs", "--new", "src/parts.rs", "--new", "src/tests.rs"]);
    assert.equal(code, 0, out);
    assert.match(out, /old files \(1\): `src\/lib\.rs`/);
    assert.match(out, /new files \(3\)/);
  });

  test("a committed head ref gives the same verdict as the work tree", (t) => {
    const root = moved(t, SPLIT_HEAD);
    const first = git(root, "rev-parse", "HEAD");
    git(root, "add", "-A");
    git(root, "commit", "-q", "--no-verify", "-m", "head");
    write(root, { "src/parts.rs": PARTS.replace("a + b", "a - b") });
    const committed = run(root, ["--base", first, "--head", "HEAD", ...SPLIT_ARGS.slice(2)]);
    assert.equal(committed.code, 0, committed.out);
    const worktree = run(root, ["--base", first, ...SPLIT_ARGS.slice(2)]);
    assert.equal(worktree.code, 1);
  });

  test("crlf sources are compared like lf sources", (t) => {
    const root = moved(t, { ...SPLIT_HEAD, "src/parts.rs": PARTS.replace(/\n/g, "\r\n") });
    const { code, out } = run(root, SPLIT_ARGS);
    assert.equal(code, 0, out);
  });

  test("the output is deterministic", (t) => {
    const root = moved(t, { ...SPLIT_HEAD, "src/parts.rs": PARTS.replace("a + b", "a * b") });
    assert.equal(run(root, SPLIT_ARGS).out, run(root, SPLIT_ARGS).out);
  });

  test("residue lists are limited and say how many more there are", (t) => {
    const lines = Array.from({ length: 6 }, (_, at) => `fn f${at}() {}\n`).join("");
    const root = repo(t, { "a.rs": lines });
    write(root, { "b.rs": "" });
    const { out } = run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs", "--limit", "2"]);
    assert.match(out, /units only in old \(12\)/);
    assert.match(out, /- … 5 more/);
    assert.equal(out.match(/^- `/gm).length, 4);
  });

  describe("string continuations", () => {
    const compare = (t, before, after) => {
      const root = repo(t, { "a.rs": before });
      write(root, { "b.rs": after });
      return run(root, ["--base", "HEAD", "--old", "a.rs", "--new", "b.rs"]);
    };

    test("a reindented continuation line is identical", (t) => {
      const { code, out } = compare(t, 'fn f() -> &\'static str {\n    "lossy \\\n     by design"\n}\n', 'fn f() -> &\'static str {\n        "lossy \\\n            by design"\n}\n');
      assert.equal(code, 0, out);
    });

    test("a byte string continuation is joined too", (t) => {
      const { code, out } = compare(t, 'const A: &[u8] = b"ab \\\n    cd";\n', 'const A: &[u8] = b"ab \\\n\t\t\tcd";\n');
      assert.equal(code, 0, out);
    });

    test("a continuation against a changed word is different", (t) => {
      const { code } = compare(t, 'const A: &str = "lossy \\\n    by design";\n', 'const A: &str = "lossy \\\n    by accident";\n');
      assert.equal(code, 1);
    });

    test("a continuation against the joined text is identical and against a missing space is different", (t) => {
      assert.equal(compare(t, 'const A: &str = "a \\\n    b";\n', 'const A: &str = "a b";\n').code, 0);
      assert.equal(compare(t, 'const A: &str = "a \\\n    b";\n', 'const A: &str = "ab";\n').code, 1);
    });

    test("a raw string with reindented content is different", (t) => {
      const { code } = compare(t, 'const A: &str = r#"x \\\n    y"#;\n', 'const A: &str = r#"x \\\n        y"#;\n');
      assert.equal(code, 1);
    });

    test("an escaped backslash at the end of a line is not a continuation", (t) => {
      const { code } = compare(t, 'const A: &str = "x\\\\\n    y";\n', 'const A: &str = "x\\\\\n        y";\n');
      assert.equal(code, 1);
    });

    test("a backslash before spaces and a line break is not a continuation", () => {
      const tokens = tokenize('"a\\ \n  b"');
      assert.equal(tokens[0].text, '"a\\ \n  b"');
    });

    test("the joined token keeps its line span", () => {
      const [token] = tokenize('"a \\\n   b"');
      assert.equal(token.text, '"a b"');
      assert.deepEqual([token.line, token.endLine], [1, 2]);
    });
  });

  describe("test list comparison", () => {
    const listing = (names) => `${names.map((name) => `${name}: test`).join("\n")}\n\n${names.length} tests, 0 benchmarks\n`;

    test("lists that differ only in module path are identical with --strip-module-segments", (t) => {
      const root = moved(t, SPLIT_HEAD);
      fs.writeFileSync(path.join(root, "old.txt"), listing(["tests::admission::a", "tests::b"]));
      fs.writeFileSync(path.join(root, "new.txt"), listing(["tests::b", "tests::metadata::admission::a"]));
      const args = [...SPLIT_ARGS, "--list-old", path.join(root, "old.txt"), "--list-new", path.join(root, "new.txt")];
      const stripped = run(root, [...args, "--strip-module-segments"]);
      assert.equal(stripped.code, 0, stripped.out);
      assert.match(stripped.out, /TEST LISTS: LISTS-IDENTICAL \(2 before, 2 after\)/);
      const exact = run(root, args);
      assert.equal(exact.code, 1);
      assert.match(exact.out, /TEST LISTS: DIFFERENT \(2 before, 2 after\)/);
      assert.match(summary(exact.out), /^MOVE PROOF: DIFFERENT \(only-old 0, only-new 0, names 0, listed 2;/);
      assert.match(exact.out, /listed tests only in old \(1\)[^]*`tests::admission::a: test`/);
    });

    test("a lost or added listed test is different", (t) => {
      const root = moved(t, SPLIT_HEAD);
      fs.writeFileSync(path.join(root, "old.txt"), listing(["m::a", "m::b"]));
      fs.writeFileSync(path.join(root, "new.txt"), listing(["m::a", "n::a"]));
      const { code, out } = run(root, [...SPLIT_ARGS, "--list-old", path.join(root, "old.txt"), "--list-new", path.join(root, "new.txt"), "--strip-module-segments"]);
      assert.equal(code, 1);
      assert.match(out, /listed tests only in old \(1\)[^]*`b: test`/);
      assert.match(out, /listed tests only in new \(1\)[^]*`a: test`/);
    });

    test("cargo noise lines are ignored and a duplicate counts twice", (t) => {
      const root = moved(t, SPLIT_HEAD);
      fs.writeFileSync(path.join(root, "old.txt"), `     Running unittests src/lib.rs\n${listing(["a", "a"])}`);
      fs.writeFileSync(path.join(root, "new.txt"), listing(["a"]));
      const { code, out } = run(root, [...SPLIT_ARGS, "--list-old", path.join(root, "old.txt"), "--list-new", path.join(root, "new.txt")]);
      assert.equal(code, 1);
      assert.match(out, /TEST LISTS: DIFFERENT \(2 before, 1 after\)/);
    });
  });

  describe("usage errors exit 2", () => {
    const cases = [
      ["no base", ["--old", "src/lib.rs", "--new", "src"]],
      ["no old files", ["--base", "HEAD", "--new", "src"]],
      ["no new files", ["--base", "HEAD", "--old", "src/lib.rs"]],
      ["an old file missing at base", ["--base", "HEAD", "--old", "nope.rs", "--new", "src"]],
      ["a new path that matches nothing", ["--base", "HEAD", "--old", "src/lib.rs", "--new", "nothing/here"]],
      ["an unknown ref", ["--base", "no-such-ref", "--old", "src/lib.rs", "--new", "src"]],
      ["a list without its pair", ["--base", "HEAD", "--old", "src/lib.rs", "--new", "src", "--list-old", "x.txt"]],
      ["a bad limit", ["--base", "HEAD", "--old", "src/lib.rs", "--new", "src", "--limit", "0"]],
      ["an unknown option", ["--base", "HEAD", "--bogus"]],
    ];
    for (const [name, args] of cases) {
      test(name, (t) => {
        const root = moved(t, SPLIT_HEAD);
        const { code, out, err } = run(root, args);
        assert.equal(code, 2, `${out}${err}`);
        assert.match(err, /^move-proof: /);
        assert.match(err, /usage: node scripts\/move-proof\.mjs/);
        assert.equal(out, "");
      });
    }

    test("--help prints the usage and exits 0", (t) => {
      const root = moved(t, SPLIT_HEAD);
      const { code, out } = run(root, ["--help"]);
      assert.equal(code, 0);
      assert.match(out, /^usage: node scripts\/move-proof\.mjs/);
    });
  });
});

describe("rust normaliser", () => {
  const keys = (source) => analyse(source).units.map((unit) => unit.key);

  test("braces and semicolons inside strings, raw strings, chars and comments do not cut units", () => {
    const source = 'fn f() {\n    let a = "};{";\n    let b = r#"};"#;\n    let c = \'{\';\n    let d = b"}";\n    /* } ; { */\n}\n';
    assert.deepEqual(keys(source), [
      "fn f ( ) {",
      'let a = "};{" ;',
      'let b = r#"};"# ;',
      "let c = '{' ;",
      'let d = b"}" ;',
      "/* } ; { */",
      "}",
    ]);
  });

  test("lifetimes are not char literals and escaped chars are", () => {
    const tokens = tokenize("fn f<'a>(x: &'a str) -> char { '\\'' }");
    assert.deepEqual(
      tokens.filter((token) => token.kind === "lifetime" || token.kind === "char").map((token) => `${token.kind}:${token.text}`),
      ["lifetime:'a", "lifetime:'a", "char:'\\''"],
    );
  });

  test("nested block comments and multi-line strings keep their line spans", () => {
    const tokens = tokenize('/* a /* b */\n c */ let s = "x\ny"; z');
    assert.deepEqual(
      tokens.map((token) => [token.kind, token.line, token.endLine]),
      [["comment", 1, 2], ["ident", 2, 2], ["ident", 2, 2], ["punct", 2, 2], ["string", 2, 3], ["punct", 3, 3], ["ident", 3, 3]],
    );
  });

  test("block comment text ignores the indentation of its lines", () => {
    const left = tokenize("/* a\n   b */")[0].text;
    const right = tokenize("/* a\n b */")[0].text;
    assert.equal(left, right);
  });

  test("use statements with nested braces are dropped through their semicolon", () => {
    assert.deepEqual(keys("use a::{b, c::{d, e}};\nfn f() {}\n"), ["fn f ( ) {", "}"]);
  });

  test("the use inside a precise-capturing bound is not a use statement", () => {
    assert.deepEqual(keys("fn f() -> impl Sized + use<> {}\n"), ["fn f ( ) - > impl Sized + use < > {", "}"]);
  });

  test("a mod with a body that is not a tests module is kept", () => {
    assert.deepEqual(keys("mod inner {\n}\n"), ["mod inner {", "}"]);
    assert.deepEqual(keys("mod tests {\n}\n"), []);
    assert.deepEqual(keys("#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n"), ["fn t ( ) {", "}"]);
  });

  test("trailing commas before closers vanish and interior commas stay", () => {
    assert.equal(normalise("f(a, b,)").map((token) => token.text).join(" "), "f ( a , b )");
    assert.equal(normalise("[1, 2,]").map((token) => token.text).join(" "), "[ 1 , 2 ]");
    assert.equal(normalise("S { a, }").map((token) => token.text).join(" "), "S { a }");
  });

  test("pub with a scope is removed with its parentheses and plain pub alone", () => {
    assert.equal(normalise("pub(super) fn a() {} pub fn b() {} pub(in crate::x::y) fn c() {} pub(self) fn d() {}").map((token) => token.text).join(" "), "fn a ( ) { } fn b ( ) { } fn c ( ) { } fn d ( ) { }");
  });

  test("the line count is the number of distinct source lines holding kept tokens", () => {
    assert.equal(analyse("use a;\n\nfn f() {\n    let s = \"a\nb\";\n}\n").lineCount, 4);
  });
});
