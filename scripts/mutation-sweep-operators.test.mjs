import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { SCRIPT, workspace } from "./mutation-sweep-fixture.mjs";

const lines = (...rows) => `${rows.join("\n")}\n`;

function repo(t) {
  const { root: dir } = workspace(t, {});
  const git = (...args) => {
    const result = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", ...args], { cwd: dir, encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
  };
  const edit = (body) => {
    fs.mkdirSync(path.join(dir, "src"), { recursive: true });
    fs.writeFileSync(path.join(dir, "src/lib.rs"), lines("fn a() {", ...body, "}"));
    git("add", "-A");
    git("commit", "-q", "-m", "edit");
  };
  git("init", "-q");
  edit(["    // base"]);
  return { dir, edit };
}

function generate(ws, body, extra = []) {
  ws.edit(body);
  const result = spawnSync(process.execPath, [SCRIPT, "--root", ws.dir, "--changed-since", "HEAD~1", "--cmd", "false", "--dry-run", ...extra], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 0, result.stderr);
  const match = /```mutation-sweep-v1\n(.*)\n```/s.exec(result.stdout);
  return { rows: match ? JSON.parse(match[1]) : [], stdout: result.stdout, stderr: result.stderr };
}

const pairs = (generated) => generated.rows.map((row) => [row.from, row.to]);

describe("mutation-sweep generated operators", () => {
  const applies = [
    ["removes a negation", ["    let ok = !done;"], [["!", ""]]],
    ["swaps min for max", ["    x.min(y)"], [[".min(", ".max("]]],
    ["swaps max for min", ["    x.max(y)"], [[".max(", ".min("]]],
    ["moves a limit up and down", ["    n.take(4)"], [["4", "5"], ["4", "3"]]],
    ["moves a limit of one only up", ["    n.take(1)"], [["1", "2"]]],
    ["keeps an integer suffix out of the change", ["    n.take(4usize)"], [["4", "5"], ["4", "3"]]],
    ["turns an if guard into false", ["    if ready {"], [["ready", "false"]]],
    ["turns an else-if guard into false", ["    } else if ready {"], [["ready", "false"]]],
    ["deletes a call statement", ["    check(budget);"], [["check(budget);", ""]]],
    ["deletes a method call with a question mark", ["    self.charge(n)?;"], [["self.charge(n)?;", ""]]],
    ["deletes a call statement before a comment", ["    check(x); // note"], [["check(x);", ""]]],
    ["guards an if line before a comment", ["    if ready { // note"], [["ready", "false"]]],
    ["swaps break for continue", ["    break;"], [["break;", "continue;"]]],
    ["turns saturating_add into wrapping_add", ["    a.saturating_add(b)"], [["saturating_add", "wrapping_add"]]],
    ["turns saturating_sub into wrapping_sub", ["    a.saturating_sub(b)"], [["saturating_sub", "wrapping_sub"]]],
    ["turns saturating_mul into wrapping_mul and saturating_add", ["    a.saturating_mul(b)"], [["saturating_mul", "wrapping_mul"], ["saturating_mul", "saturating_add"]]],
    ["deletes a single-line match arm", ["    match k {", "        A => 1,", "        B => 2,", "    }"], [["A => 1,", ""]]],
    ["drops each alternative of an arm", ["        A | B => 1,", "        _ => 2,"], [["A | B => 1,", ""], ["A | ", ""], [" | B", ""]]],
    ["drops three of four alternatives at most", ["        A | B | C | D => x,", "        _ => 2,"], [["A | B | C | D => x,", ""], ["A | ", ""], ["B | ", ""], [" | D", ""]]],
    ["drops an alternative of matches!", ["    let m = matches!(t, A | B);"], [["A | ", ""], [" | B", ""]]],
    ["turns div_ceil into division", ["    let n = len.div_ceil(8);"], [["len.div_ceil(8)", "len / 8"]]],
    ["parenthesizes div_ceil inside a product", ["    let n = 3 * len.div_ceil(8);"], [["len.div_ceil(8)", "(len / 8)"]]],
    ["removes a max literal", ["    let n = x.max(1);"], [[".max(", ".min("], ["1", "2"], [".max(1)", ""]]],
    ["turns div_ceil with a cast operand into division", ["    bytes.div_ceil(MIB as u64),"], [["bytes.div_ceil(MIB as u64)", "bytes / MIB as u64"]]],
    ["turns div_ceil with a call operand into division", ["    let a = t.div_ceil(v.len().max(1) as u128);"], [[".max(", ".min("], ["(1)", "(2)"], ["t.div_ceil(v.len().max(1) as u128)", "t / v.len().max(1) as u128"], [".max(1)", ""]]],
    ["removes at most three max literals", ["    x.max(1).max(2).max(3).max(4)"], [[".max(1)", ""], [".max(2)", ""], [".max(3)", ""]]],
    ["keeps a let guard of an arm", ["        A if let Some(x) = y => 1,", "        B => 2,"], [["A if let Some(x) = y => 1,", ""]]],
    ["removes a min literal", ["    let n = x.min(4_096usize);"], [[".min(", ".max("], [".min(4_096usize)", ""]]],
    ["turns an arm guard into false", ["        A if ready => 1,", "        _ => 2,"], [["A if ready => 1,", ""], ["ready", "false"]]],
    ["lists the old operators first", ["    if big > limit {"], [[" > ", " >= "], ["big > limit", "false"]]],
  ];
  for (const [name, body, expected] of applies) {
    test(name, (t) => {
      assert.deepEqual(pairs(generate(repo(t), body)), expected);
    });
  }

  const skipped = [
    ["not-equal is not a negation", ["    let same = a != b;"], [[" != ", " == "]]],
    ["a macro name is not a negation", ["    let v = vec![0, 1];"], []],
    ["a format macro line", ["    format!(\"{}\", a == b);"], []],
    ["a println line", ["    println!(\"{}\", a == b);"], []],
    ["an assert line", ["    assert!(a == b);"], []],
    ["string text", ["    let s = \"a == b !c .min(1) true\";"], []],
    ["a url in a string", ["    let u = \"http://x == y\";"], []],
    ["a comment tail", ["    let a = 1; // x == y !z"], []],
    ["a use line", ["    use self::x::{true, y};"], []],
    ["a str constant", ["    const NAME: &str = if true { \"a\" } else { \"b\" };"], []],
    ["if let", ["    if let Some(x) = y {"], []],
    ["a let-chain guard", ["    if ready && let Some(x) = y {"], [[" && ", " || "]]],
    ["a let statement call", ["    let v = push(x);"], []],
    ["a returned call", ["    return check(x);"], []],
    ["a call without semicolon", ["    check(x)"], []],
    ["an assignment call", ["    a = check(x);"], []],
    ["a call with an extra closing parenthesis", ["    foo(a)(b));"], []],
    ["a call with an extra opening parenthesis", ["    foo((a);"], []],
    ["a float", ["    take(1.5)"], []],
    ["a number without a limit word", ["    let a = 5;"], []],
    ["two literals", ["    n.take(4 + 5)"], [[" + ", " - "]]],
    ["saturating twice on a line", ["    a.saturating_add(b).saturating_add(c)"], []],
    ["saturating in a string", ["    let s = \"x.saturating_add(1)\";"], []],
    ["saturating in a comment", ["    let a = 1; // x.saturating_add(y)"], []],
    ["the last arm", ["        A => 1,", "    }"], []],
    ["an arm without a trailing comma", ["        A => 1", "        B => 2,", "    }"], []],
    ["an arm whose braces continue on the next line", ["        A => S { a,", "          b },", "    }"], []],
    ["alternatives that start with a wildcard", ["        _ | A => 1,", "        B => 2,", "    }"], []],
    ["alternatives inside parentheses", ["        Some(A | B) => 1,", "        C => 2,", "    }"], [["Some(A | B) => 1,", ""]]],
    ["a bar with a space on one side only", ["        A |B => 1,", "        C => 2,", "    }"], [["A |B => 1,", ""]]],
    ["a pattern with a leading bar", ["        | A | B => 1,", "        C => 2,", "    }"], []],
    ["an arm guard that is already false", ["        A if false => 1,", "        C => 2,", "    }"], [["false", "true"], ["A if false => 1,", ""]]],
    ["a return line with an arrow", ["        return a => b,", "        C => 2,", "    }"], []],
    ["matches! without a pattern after a bar", ["    let m = a | matches!(x);"], []],
    ["a wildcard arm", ["        _ => 1,", "        B => 2,"], []],
    ["a multi-line arm", ["        A => {", "        }"], []],
    ["alternatives in a string", ["    let s = \"A | B => 1,\";"], []],
    ["alternatives in a comment", ["    let a = 1; // A | B => 1,"], []],
    ["a closure", ["    let f = |a| a;"], []],
    ["div_ceil twice on a line", ["    a.div_ceil(2) + b.div_ceil(3)"], [[" + ", " - "]]],
    ["div_ceil with a complex operand", ["    (a + b).div_ceil(2)"], [[" + ", " - "]]],
    ["div_ceil in a string", ["    let s = \"a.div_ceil(2)\";"], []],
    ["max of a variable", ["    x.max(y)"], [[".max(", ".min("]]],
    ["two max literals", ["    x.max(1).max(2)"], [[".max(1)", ""], [".max(2)", ""]]],
    ["a return type", ["    fn f() -> [u8; 4] {"], []],
  ];
  for (const [name, body, expected] of skipped) {
    test(`does not mutate ${name}`, (t) => {
      assert.deepEqual(pairs(generate(repo(t), body)), expected);
    });
  }

  test("dry run prints the same block fields without running the command", (t) => {
    const generated = generate(repo(t), ["    n.take(4)"]);
    assert.deepEqual(Object.keys(generated.rows[0]), ["id", "file", "line", "from", "to", "command", "verdict"]);
    assert.equal(generated.rows[0].verdict, "not run");
    assert.equal(generated.rows[0].command, "false");
  });

  test("--max-mutants keeps the old operators before the new ones", (t) => {
    const body = ["    n.take(4)", "    a == b"];
    const generated = generate(repo(t), body, ["--max-mutants", "1"]);
    assert.deepEqual(pairs(generated), [[" == ", " != "]]);
    assert.match(generated.stderr, /capped at 1 of 3/);
  });

  test("--max-mutants keeps earlier operators of the new list first", (t) => {
    const body = ["    n.take(4)", "    x.min(y)"];
    assert.deepEqual(pairs(generate(repo(t), body, ["--max-mutants", "1"])), [[".min(", ".max("]]);
  });

  test("--max-mutants at the mutation count keeps all and stays silent", (t) => {
    const ws = repo(t);
    const exact = generate(ws, ["    n.take(4)", "    a == b"], ["--max-mutants", "3"]);
    assert.equal(exact.rows.length, 3);
    assert.doesNotMatch(exact.stderr, /capped/);
  });

  test("--max-per-100 allows a share of the changed lines", (t) => {
    const body = ["    n.take(4)", "    n.take(5)", "    n.take(6)", "    n.take(7)"];
    assert.equal(generate(repo(t), body, ["--max-per-100", "50"]).rows.length, 2);
    assert.equal(generate(repo(t), body).rows.length, 8);
  });

  test("--max-per-100 counts only non-blank changed lines", (t) => {
    assert.equal(generate(repo(t), ["    n.take(4)", "", "", ""], ["--max-per-100", "50"]).rows.length, 1);
  });

  test("rejects a cap that is not a positive number", (t) => {
    const ws = repo(t);
    for (const flag of ["--max-mutants", "--max-per-100"]) {
      for (const value of ["0", "-1", "x"]) {
        const result = spawnSync(process.execPath, [SCRIPT, "--root", ws.dir, "--changed-since", "HEAD", "--cmd", "false", flag, value], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
        assert.equal(result.status, 2, `${flag} ${value}`);
      }
    }
  });
});
