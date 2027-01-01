import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { rows, runSweep as sweep, workspace } from "./mutation-sweep-fixture.mjs";

const lines = (...rows) => `${rows.join("\n")}\n`;
const BASE = lines(
  "fn a(x: i32) -> bool {",
  "    x == 1",
  "}",
  "fn b(x: i32) -> bool {",
  "    x == 2",
  "}",
  "fn c(x: i32) -> bool {",
  "    x == 3",
  "}",
  "fn d(x: i32) -> bool {",
  "    x == 4",
  "}",
);

function repo(t) {
  const { dir, root, tmp } = workspace(t, {});
  const git = (...args) => {
    const result = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", ...args], { cwd: root, encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
    return result.stdout.trim();
  };
  git("init", "-q");
  const write = (name, text) => {
    fs.mkdirSync(path.dirname(path.join(root, name)), { recursive: true });
    fs.writeFileSync(path.join(root, name), text);
  };
  const commit = (message) => {
    git("add", "-A");
    git("commit", "-q", "-m", message);
  };
  write("pass.mjs", "process.exit(0);\n");
  write("src/lib.rs", BASE);
  commit("base");
  git("tag", "base");
  return { dir, root, tmp, git, write, commit };
}

const changed = (ws, extra = []) => sweep(ws, ["--changed-since", "base", "--cmd", "node pass.mjs", ...extra]);
const files = (stdout) => rows(stdout).map((line) => line.split(" | ")[1]);

describe("mutation-sweep --changed-since", () => {
  test("mutates only the lines of the changed hunks", async (t) => {
    const ws = repo(t);
    const edited = BASE.replace("x == 2", "x == 20").replace("x == 4", "x == 40");
    ws.write("src/lib.rs", edited);
    ws.commit("two hunks");
    const result = await changed(ws);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(files(result.stdout), ["src/lib.rs:5", "src/lib.rs:11"]);
    assert.match(result.stdout, /` == ` → ` != `/);
    assert.match(result.stderr, /src\/lib\.rs/);
    assert.equal(fs.readFileSync(path.join(ws.root, "src/lib.rs"), "utf8"), edited);
  });

  test("applies the mutation on its own line when the text repeats", async (t) => {
    const ws = repo(t);
    ws.write("src/lib.rs", BASE.replace("x == 2", "x == 1"));
    ws.commit("duplicate line");
    const result = await changed(ws, ["--fail-on-survivor"]);
    assert.equal(result.code, 1, result.stderr);
    assert.deepEqual(files(result.stdout), ["src/lib.rs:5"]);
    assert.equal(fs.readFileSync(path.join(ws.root, "src/lib.rs"), "utf8"), BASE.replace("x == 2", "x == 1"));
  });

  test("selects nothing from test-only, doc-only and comment-only changes and exits 0", async (t) => {
    const ws = repo(t);
    ws.write("tests/it.rs", "fn t() { assert!(1 == 1); }\n");
    ws.write("src/foo_tests.rs", "fn t() { assert!(1 == 1); }\n");
    ws.write("src/tests.rs", "fn t() { assert!(1 == 1); }\n");
    ws.write("src/schema.generated.rs", "fn g() -> bool { 1 == 1 }\n");
    ws.write("README.md", "a == b\n");
    ws.write("src/lib.rs", BASE.replace("fn a(", "// x == 1 note\n/*\n * x == 1\n */\nfn a("));
    ws.commit("non-source");
    const result = await changed(ws);
    assert.equal(result.code, 0, result.stderr);
    assert.match(result.stdout, /no changed Rust source lines/);
    assert.equal(files(result.stdout).length, 0);
  });

  test("skips deleted files, follows renames and handles non-ASCII names", async (t) => {
    const ws = repo(t);
    ws.write("src/gone.rs", BASE);
    ws.write("src/old.rs", BASE);
    ws.commit("more files");
    ws.git("tag", "second");
    ws.git("rm", "-q", "src/gone.rs");
    ws.git("mv", "src/old.rs", "src/ünï 名.rs");
    ws.write("src/ünï 名.rs", BASE.replace("x == 3", "x == 30"));
    ws.write("src/ça.rs", "fn n(x: i32) -> bool {\n    x != 5\n}\n");
    ws.commit("rename delete add");
    const result = await sweep(ws, ["--changed-since", "second", "--cmd", "node pass.mjs"]);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(files(result.stdout), ["src/ça.rs:2", "src/ünï 名.rs:8"]);
  });

  test("treats a path with glob characters literally", async (t) => {
    const ws = repo(t);
    const glob = process.platform === "win32" ? "src/a[b].rs" : "src/a*.rs";
    ws.write(glob, BASE);
    ws.write("src/ab.rs", BASE);
    ws.commit("globs");
    ws.git("tag", "globs");
    ws.write(glob, BASE.replace("x == 1", "x == 10"));
    ws.write("src/ab.rs", BASE.replace("x == 3", "x == 30"));
    ws.commit("edit");
    const result = await sweep(ws, ["--changed-since", "globs", "--cmd", "node pass.mjs"]);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(files(result.stdout), [`${glob}:2`, "src/ab.rs:8"]);
  });

  test("skips an operator that occurs twice on a line but keeps the others", async (t) => {
    const ws = repo(t);
    ws.write("src/lib.rs", BASE.replace("x == 2", "x == 2 || x == 3"));
    ws.commit("repeat");
    const result = await changed(ws);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(files(result.stdout), ["src/lib.rs:5"]);
    assert.match(result.stdout, /` \\\|\\\| ` → ` && `/);
  });

  test("exits 2 when the ref does not resolve", async (t) => {
    const ws = repo(t);
    const result = await sweep(ws, ["--changed-since", "no-such-ref", "--cmd", "node pass.mjs"]);
    assert.equal(result.code, 2);
    assert.match(result.stderr, /no-such-ref/);
    assert.match(result.stderr, /does not resolve/);
  });

  test("requires --cmd and refuses --list", async (t) => {
    const ws = repo(t);
    assert.equal((await sweep(ws, ["--changed-since", "base"])).code, 2);
    assert.equal((await sweep(ws, ["--changed-since", "base", "--cmd", "true", "--list", "x.json"])).code, 2);
  });

  test("--only keeps selecting by id", async (t) => {
    const ws = repo(t);
    ws.write("src/lib.rs", BASE.replace("x == 2", "x == 20").replace("x == 4", "x == 40"));
    ws.commit("two hunks");
    const result = await changed(ws, ["--only", "m2"]);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(files(result.stdout), ["src/lib.rs:11"]);
  });
});

describe("mutation-sweep --changed-since test-only code", () => {
  const CODE = lines("fn f(x: i32) -> bool {", "    x == 1", "}");
  const sweepRepo = async (t, parent, extra = {}) => {
    const ws = repo(t);
    ws.write("src/lib.rs", "fn root() {}\n");
    ws.commit("root");
    ws.git("tag", "root");
    ws.write("src/lib.rs", `${parent}\n`);
    for (const [name, text] of Object.entries(extra)) ws.write(name, text);
    ws.commit("change");
    return { ws, result: await sweep(ws, ["--changed-since", "root", "--cmd", "node pass.mjs"]) };
  };
  const mutated = (result) => files(result.stdout);
  const PRODUCTION = lines("fn p(x: i32) -> bool {", "    x == 2", "}");

  const declared = [
    ["cfg(test)", "#[cfg(test)]\nmod m;", false],
    ["cfg(all(test, ...))", '#[cfg(all(test, feature = "a"))]\nmod m;', false],
    ["cfg(any(test, ...)) with an unknown arm", "#[cfg(any(test, unix))]\nmod m;", true],
    ["cfg(not(test))", "#[cfg(not(test))]\nmod m;", true],
    ["cfg(unix)", "#[cfg(unix)]\nmod m;", true],
    ["cfg(not(unix))", "#[cfg(not(unix))]\nmod m;", true],
    ["no attribute", "mod m;", true],
    ["a multi-line attribute", "#[cfg(\n    test\n)]\nmod m;", false],
    ["a second attribute", "#[cfg(test)]\n#[allow(dead_code)]\nmod m;", false],
    ["a visibility", "#[cfg(test)]\npub(crate) mod m;", false],
    ["cfg(not(all(not(test))))", "#[cfg(not(all(not(test))))]\nmod m;", false],
    ["cfg(not(any(not(test))))", "#[cfg(not(any(not(test))))]\nmod m;", false],
    ["a commented-out attribute", "// #[cfg(test)]\nmod m;", true],
  ];
  for (const [label, parent, expectMutants] of declared) {
    test(`a module declared with ${label} ${expectMutants ? "is mutated" : "is skipped"}`, async (t) => {
      const { result } = await sweepRepo(t, parent, { "src/m.rs": CODE });
      assert.equal(result.code, 0, result.stderr);
      assert.deepEqual(mutated(result), expectMutants ? ["src/m.rs:2"] : []);
    });
  }

  test("a module found through mod.rs, #[path] and a nested test-only parent is skipped", async (t) => {
    const { result } = await sweepRepo(t, "#[cfg(test)]\nmod a;\n#[path = \"elsewhere/x.rs\"]\n#[cfg(test)]\nmod b;\n#[cfg(test)]\nmod c;", {
      "src/a/mod.rs": "mod inner;\n",
      "src/a/inner.rs": CODE,
      "src/elsewhere/x.rs": CODE,
      "src/c.rs": "mod deep;\n",
      "src/c/deep.rs": CODE,
    });
    assert.deepEqual(mutated(result), []);
  });

  test("a child of a production module is still mutated", async (t) => {
    const { result } = await sweepRepo(t, "mod a;\n#[cfg(test)]\nmod t;", { "src/a.rs": "mod child;\n", "src/a/child.rs": CODE, "src/t.rs": CODE });
    assert.deepEqual(mutated(result), ["src/a/child.rs:2"]);
  });

  test("a file with an inner #![cfg(test)] is skipped", async (t) => {
    const { result } = await sweepRepo(t, "mod m;", { "src/m.rs": `#![cfg(test)]\n${CODE}` });
    assert.deepEqual(mutated(result), []);
  });

  test("a child of a module whose file has an inner #![cfg(test)] is skipped", async (t) => {
    const { result } = await sweepRepo(t, "mod m;", { "src/m.rs": "#![cfg(test)]\nmod child;\n", "src/m/child.rs": CODE });
    assert.deepEqual(mutated(result), []);
  });

  test("an inner attribute does not gate the item that follows it", async (t) => {
    const { result } = await sweepRepo(t, "mod m;", { "src/m.rs": `#![allow(dead_code)]\n#[cfg(test)]\nfn t() {}\n${CODE}` });
    assert.deepEqual(mutated(result), ["src/m.rs:5"]);
  });

  test("lines of an inline test module and a #[test] function are skipped, the rest is mutated", async (t) => {
    const source = lines(
      PRODUCTION.trimEnd(),
      "#[cfg(test)]",
      "mod tests {",
      "    fn helper(x: i32) -> bool {",
      "        x == 3",
      "    }",
      "    #[test]",
      "    fn t() {",
      '        let s = "}";',
      '        let r = r#"} "q" {"#;',
      "        assert!(1 == 1);",
      "    }",
      "}",
      "#[cfg(test)]",
      "fn arr(a: [u8; 2]) -> bool {",
      "    a[0] == 1",
      "}",
      "#[cfg(not(test))]",
      "fn q(x: i32) -> bool {",
      "    x == 4",
      "}",
      "#[test]",
      "fn lone() {",
      "    let _ = 5 == 5;",
      "}",
      "fn after(x: i32) -> bool {",
      "    x == 6",
      "}",
    );
    const { result } = await sweepRepo(t, source);
    assert.deepEqual(mutated(result), ["src/lib.rs:2", "src/lib.rs:22", "src/lib.rs:29"]);
  });

  test("a brace in a comment or a string does not end an inline test module early", async (t) => {
    const source = lines("#[cfg(test)]", "mod tests {", "    // }", '    const S: &str = "}";', "    fn h(x: i32) -> bool {", "        x == 1", "    }", "}", PRODUCTION.trimEnd());
    const { result } = await sweepRepo(t, source);
    assert.deepEqual(mutated(result), ["src/lib.rs:10"]);
  });

  const inline = [
    ["cfg(test)", "#[cfg(test)]", false],
    ["test", "#[test]", false],
    ["tokio::test", "#[tokio::test]", false],
    ["async_std::test", "#[async_std::test]", false],
    ["a name that only starts with test", "#[test_data]", true],
    ["a name that ends in test", "#[attest]", true],
    ["a path that ends in a longer name", "#[testing::helper]", true],
    ["cfg(not(feature))", '#[cfg(not(feature = "x"))]', true],
    ["cfg(not(all(unix, feature)))", '#[cfg(not(all(unix, feature = "x")))]', true],
    ["cfg(any(not(feature), test))", '#[cfg(any(not(feature = "x"), test))]', true],
    ["cfg(not(not(feature)))", '#[cfg(not(not(feature = "x")))]', true],
    ["cfg(not(all(test, feature)))", '#[cfg(not(all(test, feature = "x")))]', true],
    ["cfg(not(all(not(test), feature)))", '#[cfg(not(all(not(test), feature = "x")))]', true],
    ["cfg(all(feature = \"test\", unix))", '#[cfg(all(feature = "test", unix))]', true],
    ["cfg_attr(test, ...)", "#[cfg_attr(test, derive(Debug))]", true],
  ];
  for (const [label, attribute, expectMutants] of inline) {
    test(`an inline item with ${label} ${expectMutants ? "is mutated" : "is skipped"}`, async (t) => {
      const { result } = await sweepRepo(t, `${attribute}\nfn f(a: i32, b: i32) -> bool {\n    a == b\n}`);
      assert.equal(result.code, 0, result.stderr);
      assert.deepEqual(mutated(result), expectMutants ? ["src/lib.rs:3"] : []);
    });
  }

  test("a one-line and a two-line cfg(test) item are skipped", async (t) => {
    const { result } = await sweepRepo(t, lines("#[cfg(test)] const A: bool = 1 == 1;", "#[cfg(test)]", "const B: bool = 2 == 2;", PRODUCTION.trimEnd()));
    assert.deepEqual(mutated(result), ["src/lib.rs:5"]);
  });

  test("a brace inside the parameters does not start the body of a test function", async (t) => {
    const { result } = await sweepRepo(t, lines("#[test]", "fn f(", "    x: [u8; { 3 }],", ") {", "    let _ = 1 == 1;", "}"));
    assert.deepEqual(mutated(result), []);
  });

  test("char and raw string literals do not unbalance an inline test module", async (t) => {
    const source = lines(
      "#[cfg(test)]",
      "mod tests {",
      "    fn c() {",
      "        let _ = ('\\'', '\\\\', '\"', '{', '}', '\\u{7B}');",
      '        let _ = r#"a"b"#;',
      '        let _ = "}";',
      "    }",
      "    fn h(x: i32) -> bool {",
      "        x == 3",
      "    }",
      "}",
      PRODUCTION.trimEnd(),
    );
    const { result } = await sweepRepo(t, source);
    assert.deepEqual(mutated(result), ["src/lib.rs:13"]);
  });

  test("a path attribute behind cfg_attr is not a module path", async (t) => {
    const { result } = await sweepRepo(t, '#[cfg(test)]\n#[cfg_attr(unix, path = "x.rs")]\nmod m;', { "src/m.rs": CODE, "src/x.rs": CODE });
    assert.deepEqual(mutated(result), ["src/x.rs:2"]);
  });

  test("an inner #![cfg(test)] marks the file whatever other inner attributes surround it", async (t) => {
    const { result } = await sweepRepo(t, "mod m;\nmod n;", { "src/m.rs": `#![cfg(test)]\n#![allow(dead_code)]\n${CODE}`, "src/n.rs": `#![allow(dead_code)]\n#![cfg(test)]\n${CODE}` });
    assert.deepEqual(mutated(result), []);
  });

  test("modules that declare each other terminate and are mutated", async (t) => {
    const { result } = await sweepRepo(t, "mod x;\nmod y;", {
      "src/x.rs": `#[path = "y.rs"]\nmod y;\n${CODE}`,
      "src/y.rs": `#[path = "x.rs"]\nmod x;\n${CODE}`,
      "src/z.rs": `#[path = "z.rs"]\nmod z;\n${CODE}`,
    });
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(mutated(result), ["src/x.rs:4", "src/y.rs:4", "src/z.rs:4"]);
  });

  test("a changed file missing from the working tree is skipped without a crash", async (t) => {
    const ws = repo(t);
    ws.write("src/m.rs", CODE);
    ws.commit("add");
    fs.rmSync(path.join(ws.root, "src/m.rs"));
    const result = await sweep(ws, ["--changed-since", "base", "--cmd", "node pass.mjs"]);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(mutated(result), []);
  });
});
