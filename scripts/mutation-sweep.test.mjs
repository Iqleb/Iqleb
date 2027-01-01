import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { describe, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { ORIGINAL, rows, sweep, workspace as files } from "./mutation-sweep-fixture.mjs";

function workspace(t) {
  const ws = files(t);
  fs.writeFileSync(
    path.join(ws.root, "check.mjs"),
    `import fs from "node:fs";
if (fs.readFileSync("a.txt", "utf8").includes(process.argv[2])) process.exit(0);
console.log("test result: FAILED. 3 passed; 2 failed; 0 ignored");
process.exit(1);
`,
  );
  fs.writeFileSync(
    path.join(ws.root, "slow.mjs"),
    `import fs from "node:fs";
if (fs.readFileSync("a.txt", "utf8").includes("MUTANT")) {
  const fd = fs.openSync("slow.pid", "w");
  setTimeout(() => fs.writeSync(fd, String(process.pid)), 400);
  console.log("test slow ... FAILED");
  setTimeout(() => {}, 30000);
}
`,
  );
  return ws;
}

const mutation = (id, from, to, command = "node check.mjs alpha") => ({ id, file: "a.txt", from, to, command });

const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

const stateDir = (ws) => path.join(ws.tmp, "iqleb-mutation-sweep");

const HOLD = `import fs from "node:fs";
const mutated = fs.readFileSync("a.txt", "utf8").includes("ALPHA");
if (mutated) {
  fs.writeFileSync("held.flag", "");
  await new Promise((resolve) => setTimeout(resolve, 1500));
}
process.exit(fs.readFileSync("a.txt", "utf8").includes("alpha") ? 0 : 1);
`;

async function waitFor(condition) {
  for (let attempt = 0; attempt < 200 && !condition(); attempt++) await new Promise((resolve) => setTimeout(resolve, 50));
  assert.ok(condition(), "condition not reached in 10 s");
}

function startTimeOf(pid) {
  if (process.platform === "win32") return "";
  try {
    const stat = fs.readFileSync(`/proc/${pid}/stat`, "utf8");
    return stat.slice(stat.lastIndexOf(")") + 2).split(" ")[19];
  } catch {
    return spawnSync("ps", ["-o", "lstart=", "-p", String(pid)], { encoding: "utf8" }).stdout.trim().replace(/\W+/g, "_");
  }
}

function deadPid() {
  const child = spawn(process.execPath, ["-e", ""], { stdio: "ignore" });
  return new Promise((resolve) => child.on("close", () => resolve(child.pid)));
}

function plantBackup(ws, pid, start) {
  const owner = path.join(stateDir(ws), `deadbeef-${pid}-${start}`);
  fs.mkdirSync(owner, { recursive: true });
  fs.writeFileSync(path.join(owner, "M9.orig"), ORIGINAL);
  fs.writeFileSync(path.join(owner, "M9.path"), ws.file);
  return owner;
}

describe("mutation-sweep", () => {
  test("reports killed and survived rows and fails on a survivor", async (t) => {
    const ws = workspace(t);
    const out = path.join(ws.dir, "table.md");
    const result = await sweep(
      ws,
      [mutation("M1", "alpha", "ALPHA"), mutation("M2", "gamma", "GAMMA")],
      ["--fail-on-survivor", "--out", out],
    );
    assert.equal(result.code, 1, result.stderr);
    const table = rows(result.stdout);
    assert.equal(table.length, 2);
    assert.match(table[0], /^\| M1 \| a\.txt \| `alpha` → `ALPHA` \| killed \| 2 \|$/);
    assert.match(table[1], /^\| M2 \| a\.txt \| `gamma` → `GAMMA` \| survived \| - \|$/);
    assert.match(result.stdout, /^\| id \| file \| change \| verdict \| failing tests \|$/m);
    assert.equal(fs.readFileSync(out, "utf8"), result.stdout);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
  });

  test("a run whose watch-command ends without a .done file names its exit and stderr", async (t) => {
    const ws = workspace(t);
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node check.mjs alpha")], ["--timeout", "0.0001"]);
    assert.equal(result.code, 2, result.stderr);
    assert.match(result.stderr, /baseline failed \(exit watch-command exited 2 without baseline\.done: .*--follow-wait <sec> .*\(default 60\)\)/);
  });

  test("a long watch-command stderr keeps its tail", async (t) => {
    const ws = workspace(t);
    const preload = path.join(ws.dir, "crash.mjs");
    fs.writeFileSync(preload, 'if (process.argv[1].endsWith("watch-command.mjs")) {\n  process.stderr.write(`first line\\n${"event line\\n".repeat(300)}the crash trace\\n`);\n  process.exit(7);\n}\n');
    const before = process.env.NODE_OPTIONS;
    process.env.NODE_OPTIONS = `--import ${pathToFileURL(preload).href}`;
    t.after(() => (before === undefined ? delete process.env.NODE_OPTIONS : (process.env.NODE_OPTIONS = before)));
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node check.mjs alpha")]);
    assert.equal(result.code, 2, result.stderr);
    assert.match(result.stderr, /exited 7 without baseline\.done: .*event line the crash trace\)/);
    assert.doesNotMatch(result.stderr, /first line/);
  });

  for (const [name, printed, exit, row] of [
    ["counts failing tests from cargo-style lines", ["test a ... FAILED", "test b ... FAILED", "test c ... ok"], 101, "killed | 2"],
    ["sums failing tests across test binaries", ["test result: FAILED. 1 passed; 2 failed; 0 ignored", "test result: ok. 4 passed; 0 failed; 0 ignored", "test result: FAILED. 0 passed; 3 failed; 0 ignored"], 101, "killed | 5"],
    ["reports a mutant whose build fails as compile-error and fails on it", ["error[E0308]: mismatched types"], 101, "compile-error | -"],
    ["reports a failed build with no failing test id after a Compiling line as compile-error", ["   Compiling iqleb-core v0.1.0"], 101, "compile-error | -"],
    ["keeps killed when a test fails although no test run was printed", ["   Compiling iqleb-core v0.1.0", "test only_one ... FAILED"], 101, "killed | 1"],
    ["keeps killed when tests ran and the exit is non-zero without a failing test id", ["   Compiling iqleb-core v0.1.0", "     Running unittests src/lib.rs"], 134, "killed | -"],
    ["reports could not compile without an error code as compile-error even after a test run line", ["     Running unittests src/lib.rs", "error: could not compile `iqleb-core` (lib) due to 1 previous error"], 101, "compile-error | -"],
    ["reports an error code line as compile-error even after a test run line", ["     Running unittests src/lib.rs", "error[E0425]: cannot find value"], 101, "compile-error | -"],
    ["keeps killed when a failing test only quotes an error code mid-line", ["     Running unittests src/lib.rs", "test only_one ... FAILED", "  left: error[E0308] right: ok"], 101, "killed | 1"],
    ["keeps killed when a passing test name only mentions could not compile", ["     Running unittests src/lib.rs", "    not ok 1 - reports could not compile as a verdict"], 1, "killed | -"],
    ["keeps killed when a test fails after the crates compiled", ["   Compiling iqleb-core v0.1.0", "     Running unittests src/lib.rs", "test only_one ... FAILED"], 101, "killed | 1"],
  ]) {
    test(name, async (t) => {
      const ws = workspace(t);
      fs.writeFileSync(path.join(ws.root, "print.mjs"), `import fs from "node:fs";\nif (fs.readFileSync("a.txt", "utf8").includes("alpha")) process.exit(0);\nconsole.log(${JSON.stringify(printed.join("\n"))});\nprocess.exit(${exit});\n`);
      const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node print.mjs")], ["--fail-on-survivor"]);
      const verdict = row.split(" ")[0];
      assert.equal(result.code, verdict === "killed" ? 0 : 1, result.stderr);
      assert.ok(rows(result.stdout)[0].endsWith(`| ${row} |`), result.stdout);
      assert.ok(result.stdout.includes(`"verdict":"${verdict}"`));
      assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
    });
  }

  test("kills a command at the timeout and restores the file", async (t) => {
    const ws = workspace(t);
    const result = await sweep(ws, [mutation("M1", "alpha", "MUTANT", "node slow.mjs")], ["--timeout", "1"]);
    assert.equal(result.code, 0, result.stderr);
    assert.match(rows(result.stdout)[0], /\| timeout \| - \|$/);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
  });

  test("a hanging mutant ends near the limit derived from its baseline, not at --timeout", async (t) => {
    const ws = workspace(t);
    const started = performance.now();
    const result = await sweep(ws, [mutation("M1", "alpha", "MUTANT", "node slow.mjs")], ["--timeout", "120", "--margin", "1"]);
    assert.equal(result.code, 0, result.stderr);
    assert.match(rows(result.stdout)[0], /\| timeout \| - \|$/);
    assert.ok(performance.now() - started < 60000);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
  });

  for (const [signal, status] of [["SIGTERM", 143], ["SIGINT", 130]]) {
    test(`restores the file when sent ${signal} mid-run`, { skip: process.platform === "win32" && "Windows child.kill() terminates the process without running signal handlers" }, async (t) => {
      const ws = workspace(t);
      const result = await sweep(ws, [mutation("M1", "alpha", "MUTANT", "node slow.mjs")], ["--timeout", "60"], (child) => {
        const poll = setInterval(() => {
          if (fs.existsSync(path.join(ws.root, "slow.pid")) && fs.readFileSync(path.join(ws.root, "slow.pid"), "utf8") !== "") {
            clearInterval(poll);
            child.kill(signal);
          }
        }, 50);
        child.on("close", () => clearInterval(poll));
      });
      assert.equal(result.code, status);
      assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
      const pid = Number(fs.readFileSync(path.join(ws.root, "slow.pid"), "utf8"));
      for (let attempt = 0; attempt < 100 && alive(pid); attempt++) await new Promise((resolve) => setTimeout(resolve, 100));
      assert.equal(alive(pid), false);
      assert.deepEqual(fs.readdirSync(stateDir(ws)), []);
    });
  }

  test("keeps uncommitted edits in a dirty git repository", async (t) => {
    const ws = workspace(t);
    const git = (...args) => spawnSync("git", args, { cwd: ws.root, stdio: "ignore" });
    git("init", "-q");
    git("add", ".");
    git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "init");
    const dirty = `${ORIGINAL}uncommitted edit\n`;
    fs.writeFileSync(ws.file, dirty);
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA"), mutation("M2", "edit", "EDIT")]);
    assert.equal(result.code, 0, result.stderr);
    assert.equal(fs.readFileSync(ws.file, "utf8"), dirty);
    const status = spawnSync("git", ["status", "--porcelain", "a.txt"], { cwd: ws.root, encoding: "utf8" });
    assert.match(status.stdout, /^ M a\.txt/);
  });

  test("restores a stale original of a dead sweep at the next start", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(ws.file, "mutant left behind\n");
    const owner = plantBackup(ws, await deadPid(), "1");
    const result = await sweep(ws, [mutation("M1", "gamma", "GAMMA")]);
    assert.match(result.stderr, /restored .*a\.txt.* stale M9\.orig/);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
    assert.equal(fs.existsSync(owner), false);
    assert.match(rows(result.stdout)[0], /survived/);
  });

  test("restores a backup whose pid was reused by another process", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(ws.file, "mutant left behind\n");
    plantBackup(ws, process.pid, "not-the-start-time");
    const result = await sweep(ws, [mutation("M1", "gamma", "GAMMA")]);
    assert.match(result.stderr, /restored .*a\.txt.* stale M9\.orig/);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
  });

  test("leaves the backup of a live sweep alone", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(ws.file, "mutant of a live sweep\n");
    const owner = plantBackup(ws, process.pid, startTimeOf(process.pid));
    const other = workspace(t);
    const result = await sweep({ ...other, tmp: ws.tmp }, [mutation("M1", "gamma", "GAMMA")]);
    assert.equal(result.code, 0, result.stderr);
    assert.doesNotMatch(result.stderr, /restored/);
    assert.equal(fs.readFileSync(ws.file, "utf8"), "mutant of a live sweep\n");
    assert.equal(fs.existsSync(path.join(owner, "M9.orig")), true);
  });

  test("drops an orphan original without a path and still sweeps", async (t) => {
    const ws = workspace(t);
    const owner = plantBackup(ws, await deadPid(), "1");
    fs.rmSync(path.join(owner, "M9.path"));
    const result = await sweep(ws, [mutation("M1", "gamma", "GAMMA")]);
    assert.equal(result.code, 0, result.stderr);
    assert.match(result.stderr, /dropped unrestorable M9\.orig/);
    assert.equal(fs.existsSync(owner), false);
    assert.match(rows(result.stdout)[0], /survived/);
  });

  test("drops a stale original whose target directory is gone", async (t) => {
    const ws = workspace(t);
    const owner = plantBackup(ws, await deadPid(), "1");
    fs.writeFileSync(path.join(owner, "M9.path"), path.join(ws.dir, "gone", "a.txt"));
    const result = await sweep(ws, [mutation("M1", "gamma", "GAMMA")]);
    assert.equal(result.code, 0, result.stderr);
    assert.match(result.stderr, /dropped unrestorable M9\.orig/);
    assert.equal(fs.existsSync(owner), false);
  });

  test("two sweeps with the same id in different roots do not disturb each other", async (t) => {
    const first = workspace(t);
    const second = { ...workspace(t), tmp: first.tmp };
    fs.writeFileSync(second.file, "other original\n");
    fs.writeFileSync(path.join(first.root, "hold.mjs"), HOLD);
    const running = sweep(first, [mutation("M1", "alpha", "ALPHA", "node hold.mjs")]);
    await waitFor(() => fs.existsSync(path.join(first.root, "held.flag")));
    const overlap = await sweep(second, [{ ...mutation("M1", "other", "OTHER"), command: "node check.mjs other" }]);
    const result = await running;
    assert.equal(result.code, 0, result.stderr);
    assert.match(rows(result.stdout)[0], /\| killed \|/);
    assert.match(rows(overlap.stdout)[0], /\| killed \|/);
    assert.doesNotMatch(overlap.stderr, /restored/);
    assert.equal(fs.readFileSync(first.file, "utf8"), ORIGINAL);
    assert.equal(fs.readFileSync(second.file, "utf8"), "other original\n");
  });

  test("two sweeps with the same id in one root do not disturb each other", async (t) => {
    const first = workspace(t);
    const second = { ...first, list: path.join(first.dir, "second.json") };
    fs.writeFileSync(path.join(first.root, "b.txt"), "other original\n");
    fs.writeFileSync(path.join(first.root, "hold.mjs"), HOLD);
    fs.writeFileSync(path.join(first.root, "checkb.mjs"), `import fs from "node:fs";\nprocess.exit(fs.readFileSync("b.txt", "utf8").includes("other") ? 0 : 1);\n`);
    const running = sweep(first, [mutation("M1", "alpha", "ALPHA", "node hold.mjs")]);
    await waitFor(() => fs.existsSync(path.join(first.root, "held.flag")));
    const overlap = await sweep(second, [{ ...mutation("M1", "other", "OTHER", "node checkb.mjs"), file: "b.txt" }]);
    const result = await running;
    assert.match(rows(result.stdout)[0], /\| killed \|/);
    assert.match(rows(overlap.stdout)[0], /\| killed \|/);
    assert.equal(fs.readFileSync(first.file, "utf8"), ORIGINAL);
    assert.equal(fs.readFileSync(path.join(first.root, "b.txt"), "utf8"), "other original\n");
  });

  test("prints the table byte for byte", async (t) => {
    const ws = workspace(t);
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA"), mutation("M2", "gamma", "GAMMA"), mutation("M3", "zzz", "y")]);
    assert.equal(
      result.stdout,
      [
        "| id | file | change | verdict | failing tests |",
        "| --- | --- | --- | --- | --- |",
        "| M1 | a.txt | `alpha` → `ALPHA` | killed | 2 |",
        "| M2 | a.txt | `gamma` → `GAMMA` | survived | - |",
        "| M3 | a.txt | `zzz` → `y` | invalid | - |",
        "",
        "```mutation-sweep-v1",
        JSON.stringify([
          { id: "M1", file: "a.txt", from: "alpha", to: "ALPHA", command: "node check.mjs alpha", verdict: "killed" },
          { id: "M2", file: "a.txt", from: "gamma", to: "GAMMA", command: "node check.mjs alpha", verdict: "survived" },
          { id: "M3", file: "a.txt", from: "zzz", to: "y", command: "node check.mjs alpha", verdict: "invalid" },
        ]),
        "```",
        "",
      ].join("\n"),
    );
  });

  test("marks an absent or ambiguous from as invalid without touching the file", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(ws.file, "aa bb aa\n");
    const before = fs.statSync(ws.file).mtimeMs;
    const result = await sweep(ws, [
      mutation("M1", "zzz", "y", "node check.mjs aa"),
      mutation("M2", "aa", "y", "node check.mjs aa"),
      { ...mutation("M3", "aa", "y", "node check.mjs aa"), file: "missing.txt" },
    ]);
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(
      rows(result.stdout).map((line) => line.split(" | ")[3]),
      ["invalid", "invalid", "invalid"],
    );
    assert.equal(fs.readFileSync(ws.file, "utf8"), "aa bb aa\n");
    assert.equal(fs.statSync(ws.file).mtimeMs, before);
  });

  test("aborts on a failing baseline before any mutation", async (t) => {
    const ws = workspace(t);
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node check.mjs absent")]);
    assert.equal(result.code, 2);
    assert.match(result.stderr, /baseline failed/);
    assert.equal(result.stdout, "");
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
  });

  test("names the failing tests of a baseline", async (t) => {
    const ws = workspace(t);
    const print = (lines) => {
      fs.writeFileSync(path.join(ws.root, "red.mjs"), `console.log(${JSON.stringify(lines.join("\n"))}); process.exitCode = 1;\n`);
      return sweep(ws, [mutation("M1", "alpha", "ALPHA", "node red.mjs")]);
    };
    const named = await print(["running 3 tests", "test a::good ... ok", "test a::bad ... FAILED", "test b::worse ... FAILED", "noise", "    not ok 1 - nested leaf", "\u001b[31m✖ node case (1.5ms)\u001b[39m", " FAIL  src/a.test.ts > group > breaks here", "✖ 1 problem (1 error, 0 warnings)"]);
    assert.equal(named.code, 2);
    for (const name of ["a::bad", "b::worse", "nested leaf", "src/a.test.ts > group > breaks here", "node case"]) assert.ok(named.stderr.includes(name), name);
    assert.doesNotMatch(named.stderr, /good|noise|problem/);
    const long = await print(["test a::early ... FAILED", ...Array.from({ length: 4000 }, (_, index) => `test a::passing_${index} ... ok`), "---- a::early stdout ----", ...Array(30).fill("panic output")]);
    assert.match(long.stderr, /a::early/);
    const unnamed = await print(Array.from({ length: 30 }, (_, index) => `line ${index}.`));
    assert.match(unnamed.stderr, /baseline failed \(exit 1\): node red\.mjs\nline 10\.\n[^]*line 29\.\n$/);
  });

  test("runs each distinct command once as a baseline", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(
      path.join(ws.root, "count.mjs"),
      `import fs from "node:fs";
if (!fs.readFileSync("a.txt", "utf8").includes("alpha beta gamma")) process.exit(1);
fs.appendFileSync("runs.log", "x");
`,
    );
    const result = await sweep(ws, [
      mutation("M1", "alpha", "ALPHA", "node count.mjs"),
      mutation("M2", "gamma", "GAMMA", "node count.mjs"),
    ]);
    assert.equal(result.code, 0, result.stderr);
    assert.equal(fs.readFileSync(path.join(ws.root, "runs.log"), "utf8"), "x");
  });

  test("runs only the ids named by --only", async (t) => {
    const ws = workspace(t);
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA"), mutation("M2", "gamma", "GAMMA")], ["--only", "M2"]);
    assert.equal(rows(result.stdout).length, 1);
    assert.match(rows(result.stdout)[0], /^\| M2 /);
    const unknown = await sweep(ws, [mutation("M1", "alpha", "ALPHA")], ["--only", "M7"]);
    assert.equal(unknown.code, 2);
  });

  test("rejects an invalid list", async (t) => {
    const ws = workspace(t);
    const duplicate = await sweep(ws, [mutation("M1", "alpha", "ALPHA"), mutation("M1", "gamma", "GAMMA")]);
    assert.equal(duplicate.code, 2);
    assert.match(duplicate.stderr, /duplicate id/);
    const missing = await sweep(ws, [{ id: "M1", file: "a.txt", from: "alpha", to: "x" }]);
    assert.equal(missing.code, 2);
    const unsafe = await sweep(ws, [mutation("../M1", "alpha", "ALPHA")]);
    assert.equal(unsafe.code, 2);
  });

  test("applies the replacement literally and accepts an empty to", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(path.join(ws.root, "dump.mjs"), `import fs from "node:fs";\nfs.writeFileSync("seen.txt", fs.readFileSync("a.txt"));\n`);
    await sweep(ws, [mutation("M-1.a", "beta", "$&$&", "node dump.mjs")]);
    assert.equal(fs.readFileSync(path.join(ws.root, "seen.txt"), "utf8"), "alpha $&$& gamma\n");
    const deletion = await sweep(ws, [mutation("M2", "beta ", "", "node dump.mjs")]);
    assert.equal(deletion.code, 0, deletion.stderr);
    assert.equal(fs.readFileSync(path.join(ws.root, "seen.txt"), "utf8"), "alpha gamma\n");
  });

  test("escapes pipes and shortens long changes in the table", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(ws.file, `a | b ${"x".repeat(80)}\n`);
    const ok = await sweep(ws, [mutation("M1", "a | b", "a || b", "node check.mjs a")]);
    assert.match(ok.stdout, /\| `a \\\| b` → `a \\\|\\\| b` \| survived/);
    const long = await sweep(ws, [mutation("M2", "x".repeat(80), "y", "node check.mjs a")]);
    assert.match(long.stdout, new RegExp(`\`${"x".repeat(50)}…\` → \`y\``));
  });

  test("prints a mutation-sweep-v1 block with the full strings, command, line and verdict after the table", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(ws.file, `${"x".repeat(80)}\nalpha beta gamma\n`);
    const out = path.join(ws.dir, "table.md");
    const long = { ...mutation("M1", "x".repeat(80), "y", `node check.mjs ${"x".repeat(80)}`), line: 1 };
    const result = await sweep(ws, [long, mutation("M2", "alpha", "ALPHA", "node check.mjs beta")], ["--out", out]);
    assert.equal(result.code, 0, result.stderr);
    const [table, fenced] = result.stdout.split("\n```mutation-sweep-v1\n");
    assert.match(table, /^\| id \|/);
    assert.equal(fenced.split("\n")[1], "```");
    assert.equal(fenced.split("\n").length, 3);
    assert.deepEqual(JSON.parse(fenced.split("\n")[0]), [
      { id: "M1", file: "a.txt", line: 1, from: "x".repeat(80), to: "y", command: `node check.mjs ${"x".repeat(80)}`, verdict: "killed" },
      { id: "M2", file: "a.txt", from: "alpha", to: "ALPHA", command: "node check.mjs beta", verdict: "survived" },
    ]);
    assert.equal(fs.readFileSync(out, "utf8"), result.stdout);
  });

  test("the block runs again unchanged as a list", async (t) => {
    const ws = workspace(t);
    const first = await sweep(ws, [mutation("M1", "alpha", "ALPHA"), mutation("M2", "beta", "BETA", "node check.mjs gamma")]);
    const block = JSON.parse(first.stdout.split("```mutation-sweep-v1\n")[1].split("\n")[0]);
    const again = await sweep(ws, block);
    assert.deepEqual(rows(again.stdout), rows(first.stdout));
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
  });

  test("rejects a zero timeout and an empty command", async (t) => {
    const ws = workspace(t);
    const zero = await sweep(ws, [mutation("M1", "alpha", "ALPHA")], ["--timeout", "0"]);
    assert.equal(zero.code, 2);
    const empty = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "")]);
    assert.equal(empty.code, 2);
  });

  test("rejects a zero or non-numeric --margin", async (t) => {
    const ws = workspace(t);
    for (const margin of ["0", "soon"]) {
      const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA")], ["--margin", margin]);
      assert.equal(result.code, 2);
      assert.match(result.stderr, /--margin must be a positive number/);
    }
  });
});

describe("Stop gate during a sweep", { skip: process.platform === "win32" && "the fake cargo is a POSIX shell script" }, () => {
  const GATES = {
    claude: fileURLToPath(new URL("../.claude/hooks/gate-changed.mjs", import.meta.url)),
    codex: fileURLToPath(new URL("../.codex/hooks/gate-changed.mjs", import.meta.url)),
  };

  function gitWorkspace(t) {
    const ws = workspace(t);
    fs.writeFileSync(path.join(ws.root, "held.mjs"), HOLD);
    const git = (...args) => spawnSync("git", args, { cwd: ws.root, stdio: "ignore" });
    git("init", "-q");
    git("add", ".");
    git("-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "init");
    fs.writeFileSync(path.join(ws.root, "x.rs"), "fn x() { let unused = 1; }\n");
    const bin = path.join(ws.dir, "bin");
    fs.mkdirSync(bin);
    const ran = path.join(ws.dir, "cargo.ran");
    fs.writeFileSync(
      path.join(bin, "cargo"),
      `#!/bin/sh\ntouch '${ran}'\nif [ -n "$SWEEP_STARTS_IN" ]; then mkdir -p "$SWEEP_STARTS_IN" && touch "$SWEEP_STARTS_IN/$PPID"; fi\necho 'error: unused variable'\nexit 1\n`,
      { mode: 0o755 },
    );
    return { ...ws, ran, env: { ...process.env, PATH: `${bin}${path.delimiter}${process.env.PATH}` } };
  }

  function markerDir(ws) {
    const raw = spawnSync("git", ["rev-parse", "--git-path", "iqleb-mutation-sweep"], { cwd: ws.root, encoding: "utf8" }).stdout.trim();
    return path.resolve(ws.root, raw);
  }

  function gate(ws, hook, preload = [], env = {}) {
    return spawnSync(process.execPath, [...preload, GATES[hook]], {
      cwd: ws.root,
      env: { ...ws.env, ...env },
      input: JSON.stringify({ cwd: ws.root, session_id: `sweep-${process.pid}`, stop_hook_active: false }),
      encoding: "utf8",
    });
  }

  for (const hook of Object.keys(GATES)) {
    describe(`${hook} hook`, () => {
      test("does not block while a mutant is applied and blocks on the failure once the sweep ends", async (t) => {
        const ws = gitWorkspace(t);
        let during;
        let cargoRanDuring;
        let markersDuring;
        const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node held.mjs")], [], () => {
          waitFor(() => fs.existsSync(path.join(ws.root, "held.flag"))).then(() => {
            markersDuring = fs.readdirSync(markerDir(ws));
            during = gate(ws, hook);
            cargoRanDuring = fs.existsSync(ws.ran);
          });
        });
        assert.equal(result.code, 0, result.stderr);
        assert.equal(markersDuring.length, 1);
        assert.equal(during.status, 0, during.stderr);
        assert.match(during.stderr, /mutation sweep .* is running/);
        assert.equal(cargoRanDuring, false);
        assert.deepEqual(fs.readdirSync(markerDir(ws)), []);
        const after = gate(ws, hook);
        assert.equal(after.status, 2, after.stderr);
        assert.match(after.stderr, /unused variable/);
        assert.equal(fs.existsSync(ws.ran), true);
      });

      test("treats a marker whose pid it may not signal as a running sweep", async (t) => {
        const ws = gitWorkspace(t);
        fs.mkdirSync(markerDir(ws), { recursive: true });
        fs.writeFileSync(path.join(markerDir(ws), String(await deadPid())), "");
        const preload = path.join(ws.dir, "eperm.mjs");
        fs.writeFileSync(preload, 'process.kill = () => { throw Object.assign(new Error("kill EPERM"), { code: "EPERM" }); };\n');
        const result = gate(ws, hook, ["--import", pathToFileURL(preload).href]);
        assert.equal(result.status, 0, result.stderr);
        assert.match(result.stderr, /mutation sweep .* is running/);
        assert.equal(fs.existsSync(ws.ran), false);
      });

      test("does not block when a sweep starts while the checks run", (t) => {
        const ws = gitWorkspace(t);
        const result = gate(ws, hook, [], { SWEEP_STARTS_IN: markerDir(ws) });
        assert.equal(fs.existsSync(ws.ran), true);
        assert.equal(result.status, 0, result.stderr);
        assert.match(result.stderr, /mutation sweep .* is running/);
      });

      test("ignores marker names that are not a positive pid", (t) => {
        const ws = gitWorkspace(t);
        fs.mkdirSync(markerDir(ws), { recursive: true });
        for (const name of ["0", "-1", "01"]) fs.writeFileSync(path.join(markerDir(ws), name), "");
        const result = gate(ws, hook);
        assert.equal(result.status, 2, result.stderr);
        assert.match(result.stderr, /unused variable/);
      });

      test("blocks on the failure when the marker belongs to a sweep that died", async (t) => {
        const ws = gitWorkspace(t);
        const markers = markerDir(ws);
        fs.mkdirSync(markers, { recursive: true });
        fs.writeFileSync(path.join(markers, String(await deadPid())), "");
        const result = gate(ws, hook);
        assert.equal(result.status, 2, result.stderr);
        assert.match(result.stderr, /unused variable/);
      });
    });
  }

  test("removes its marker when the baseline fails", async (t) => {
    const ws = gitWorkspace(t);
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node check.mjs absent")]);
    assert.equal(result.code, 2, result.stderr);
    assert.match(result.stderr, /baseline failed/);
    assert.deepEqual(fs.readdirSync(markerDir(ws)), []);
  });

  for (const signal of ["SIGINT", "SIGTERM"]) {
    test(`removes its marker when sent ${signal} mid-run`, async (t) => {
      const ws = gitWorkspace(t);
      let markersDuring;
      await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node held.mjs")], [], (child) => {
        waitFor(() => fs.existsSync(path.join(ws.root, "held.flag"))).then(() => {
          markersDuring = fs.readdirSync(markerDir(ws));
          child.kill(signal);
        });
      });
      assert.equal(markersDuring.length, 1);
      assert.deepEqual(fs.readdirSync(markerDir(ws)), []);
      assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
    });
  }

  test("writes no marker into a root that is not a git checkout", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(path.join(ws.root, "held.mjs"), HOLD);
    const before = fs.readdirSync(ws.root).sort();
    let during;
    const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA", "node held.mjs")], [], () => {
      waitFor(() => fs.existsSync(path.join(ws.root, "held.flag"))).then(() => {
        during = fs.readdirSync(ws.root).sort();
      });
    });
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(during, [...before, "held.flag"].sort());
  });
});

describe("incremental builds", () => {
  const BUILD = `import fs from "node:fs";
fs.appendFileSync("incremental.log", \`\${process.env.CARGO_INCREMENTAL ?? "unset"}\\n\`);
fs.mkdirSync("target/debug/incremental/from_sweep", { recursive: true });
process.exit(fs.readFileSync("a.txt", "utf8") === ${JSON.stringify(ORIGINAL)} ? 0 : 1);
`;
  const three = (command) => [mutation("M1", "alpha", "ALPHA", command), mutation("M2", "beta", "BETA", command), mutation("M3", "gamma", "GAMMA", command)];

  async function builds(t, mutations) {
    const ws = workspace(t);
    fs.writeFileSync(path.join(ws.root, "build.mjs"), BUILD);
    fs.mkdirSync(path.join(ws.root, "target/debug/incremental/older"), { recursive: true });
    const saved = process.env.CARGO_INCREMENTAL;
    process.env.CARGO_INCREMENTAL = "0";
    t.after(() => (saved === undefined ? delete process.env.CARGO_INCREMENTAL : (process.env.CARGO_INCREMENTAL = saved)));
    const result = await sweep(ws, mutations);
    assert.equal(result.code, 0, result.stderr);
    assert.ok(rows(result.stdout).every((row) => row.includes("| killed |")), result.stdout);
    return { seen: fs.readFileSync(path.join(ws.root, "incremental.log"), "utf8").trim().split("\n"), caches: fs.readdirSync(path.join(ws.root, "target/debug/incremental")) };
  }

  test("three mutants build incrementally although the environment says no, and only the new cache is deleted", async (t) => {
    assert.deepEqual(await builds(t, three("node build.mjs cargo")), { seen: ["1", "1", "1", "1"], caches: ["older"] });
  });

  async function afterKilledSweep(t, record) {
    const ws = workspace(t);
    const caches = path.join(ws.root, "target/debug/incremental");
    for (const dir of ["older", "left_over/s-3-finished", "killed/s-1-working", "busy/s-2-working"]) fs.mkdirSync(path.join(caches, dir), { recursive: true });
    fs.utimesSync(path.join(caches, "killed/s-1-working"), 1, 1);
    const dead = `00000000-${await deadPid()}-1`;
    const state = path.join(stateDir(ws), dead);
    const recorded = path.join(stateDir(ws), "caches", `${dead}.json`);
    fs.mkdirSync(state, { recursive: true });
    fs.mkdirSync(path.dirname(recorded), { recursive: true });
    fs.writeFileSync(recorded, record ?? JSON.stringify({ target: path.join(ws.root, "target"), kept: [path.join(caches, "older")] }));
    const next = async () => {
      const result = await sweep(ws, [mutation("M1", "alpha", "ALPHA")]);
      assert.equal(result.code, 0, result.stderr);
      return fs.readdirSync(caches);
    };
    return { caches, state, recorded, next };
  }

  test("later sweeps delete the caches of a killed sweep, once no compiler can still write to them", async (t) => {
    const { caches, recorded, next } = await afterKilledSweep(t);
    assert.deepEqual(await next(), ["busy", "older"]);
    fs.utimesSync(path.join(caches, "busy/s-2-working"), 1, 1);
    assert.deepEqual(await next(), ["older"]);
    assert.ok(!fs.existsSync(recorded));
  });

  test("a file of a killed sweep is restored once, also while its caches are kept", async (t) => {
    const { caches, state, recorded, next } = await afterKilledSweep(t);
    const source = path.join(caches, "../../../source.txt");
    fs.writeFileSync(source, "mutated");
    fs.writeFileSync(path.join(state, "M1.orig"), ORIGINAL);
    fs.writeFileSync(path.join(state, "M1.path"), source);
    await next();
    assert.equal(fs.readFileSync(source, "utf8"), ORIGINAL);
    fs.writeFileSync(source, "edited later");
    await next();
    assert.equal(fs.readFileSync(source, "utf8"), "edited later");
    assert.ok(!fs.existsSync(state));
    assert.ok(fs.existsSync(recorded));
  });

  test("a damaged cache record stops no later sweep", async (t) => {
    const { recorded, next } = await afterKilledSweep(t, '{"target":');
    assert.deepEqual(await next(), ["busy", "killed", "left_over", "older"]);
    assert.ok(!fs.existsSync(recorded));
  });

  test("a target that is no directory stops no sweep", async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(path.join(ws.root, "target"), "");
    const result = await sweep(ws, three("node check.mjs alpha # cargo"));
    assert.equal(result.code, 0, result.stderr);
    assert.deepEqual(fs.readdirSync(path.join(stateDir(ws), "caches")), []);
  });

  test("a sweep that is stopped deletes its cache and restores the file", { skip: process.platform === "win32" && "Windows child.kill() terminates the process without running signal handlers" }, async (t) => {
    const ws = workspace(t);
    fs.writeFileSync(path.join(ws.root, "build.mjs"), `import fs from "node:fs";\nfs.mkdirSync("target/debug/incremental/from_sweep", { recursive: true });\n${HOLD.replace('import fs from "node:fs";\n', "")}`);
    await sweep(ws, three("node build.mjs cargo"), [], (child) => {
      waitFor(() => fs.existsSync(path.join(ws.root, "held.flag"))).then(() => child.kill("SIGTERM"));
    });
    assert.deepEqual(fs.readdirSync(path.join(ws.root, "target/debug/incremental")), []);
    assert.deepEqual(fs.readdirSync(path.join(stateDir(ws), "caches")), []);
    assert.equal(fs.readFileSync(ws.file, "utf8"), ORIGINAL);
  });

  test("two mutants keep the environment's setting", async (t) => {
    assert.deepEqual(await builds(t, three("node build.mjs cargo").slice(1)), { seen: ["0", "0", "0"], caches: ["from_sweep", "older"] });
  });

  test("a command that sets the variable keeps its value", async (t) => {
    assert.deepEqual((await builds(t, three("CARGO_INCREMENTAL=0 node build.mjs cargo"))).seen, ["0", "0", "0", "0"]);
  });
});
