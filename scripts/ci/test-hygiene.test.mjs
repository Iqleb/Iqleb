import { describe, test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "../..");
const SCRIPT = path.join(ROOT, "scripts/ci/test-hygiene.mjs");
const ALLOWLIST = ".agents/policy/test-hygiene-allowlist.txt";
const CPU_PROBE = `data:text/javascript,${encodeURIComponent('import fs from "node:fs"; process.on("exit", () => fs.writeSync(2, "cpu-ms " + Math.round((process.cpuUsage().user + process.cpuUsage().system) / 1000) + "\\n"));')}`;
let dir;
let counter = 0;

function run(command, args, cwd) {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, { cwd, stdio: ["ignore", "pipe", "pipe"] });
    const output = { stdout: "", stderr: "" };
    for (const stream of ["stdout", "stderr"]) child[stream].setEncoding("utf8").on("data", (chunk) => (output[stream] += chunk));
    child.on("error", reject).on("close", (status) => resolve({ status, ...output }));
  });
}

async function git(cwd, args) {
  const result = await run("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", ...args], cwd);
  assert.equal(result.status, 0, `git ${args.join(" ")} exited ${result.status}\nstdout: ${result.stdout}\nstderr: ${result.stderr}`);
  return result.stdout;
}

function write(repo, files) {
  for (const [file, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(repo, file)), { recursive: true });
    fs.writeFileSync(path.join(repo, file), text);
  }
}

async function commit(repo, files) {
  write(repo, files);
  await git(repo, ["add", "-A"]);
  await git(repo, ["commit", "-q", "--no-verify", "-m", "c"]);
}

async function scan(head, base = {}, args = ["--base", "main"], nodeArgs = []) {
  const repo = path.join(dir, `repo${counter++}`);
  fs.mkdirSync(repo);
  await git(repo, ["init", "-q", "-b", "main"]);
  await commit(repo, { "README.md": "readme\n", ...base });
  await git(repo, ["checkout", "-q", "-b", "feature"]);
  await commit(repo, head);
  const result = await run(process.execPath, [...nodeArgs, SCRIPT, ...args], repo);
  return { status: result.status, out: result.stdout, lines: result.stdout.split("\n").filter((line) => line && !line.startsWith("test-hygiene: ")), stderr: result.stderr, repo };
}

async function flagged(source, file = "core/tests/t.rs", base = {}) {
  const { status, lines, stderr } = await scan({ [file]: source }, base);
  assert.equal(status, lines.length > 0 ? 1 : 0, stderr);
  return lines;
}

async function rules(source, file) {
  return (await flagged(source, file)).map((line) => line.split(": ")[1]);
}

const unit = (body, attributes = "") => `${attributes}#[test]\nfn a_test() {\n${body}\n}\n`;

before(() => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), "test-hygiene-"));
});

after(() => {
  fs.rmSync(dir, { recursive: true, force: true });
});

describe("test-hygiene", { concurrency: os.availableParallelism() }, () => {
  test("a failed git setup command reports its arguments, stdout and stderr", async () => {
    const repo = path.join(dir, `repo${counter++}`);
    fs.mkdirSync(repo);
    await git(repo, ["init", "-q", "-b", "main"]);
    await assert.rejects(git(repo, ["commit", "-m", "c"]), /git commit -m c exited 1\nstdout: [\s\S]*\S[\s\S]*\nstderr: /);
  });

  test("a wall-clock assertion is flagged with its line number", async () => {
    const source = `#[test]\nfn composite_fonts_scan_stays_linear() {\n    let started = std::time::Instant::now();\n    scan();\n    assert!(started.elapsed() < std::time::Duration::from_secs(20));\n}\n`;
    const result = await scan({ "core/src/rich_content/pdf/composite_fonts_tests.rs": source });
    assert.equal(result.status, 1);
    assert.deepEqual(result.lines, [
      "core/src/rich_content/pdf/composite_fonts_tests.rs:3: wall-clock: let started = std::time::Instant::now();",
      "core/src/rich_content/pdf/composite_fonts_tests.rs:5: wall-clock: assert!(started.elapsed() < std::time::Duration::from_secs(20));",
    ]);
  });

  test("a clean change prints the checked count and exits 0", async () => {
    const result = await scan({ "core/tests/t.rs": unit("    assert_eq!(1, 1);") });
    assert.equal(result.status, 0);
    assert.equal(result.out, "test-hygiene: 1 changed Rust file(s) checked\n");
  });

  test("Instant::now and SystemTime::now beside an assertion are flagged, a deadline loop is not", async () => {
    assert.deepEqual(await rules(unit("    let t = SystemTime::now();\n    assert!(ok(t));"), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(unit("    let t = Instant::now();\n    assert!(ok(t));"), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(unit("    let t = Instant::now();\n    while t.elapsed().as_secs() < 1 {\n        spin();\n    }"), "core/tests/t.rs"), []);
  });

  test("the assertion window is three lines either side", async () => {
    const pad = (before, after) => unit(`    assert!(done());\n${"    work();\n".repeat(before)}    let t = x.elapsed();\n${"    work();\n".repeat(after)}`);
    assert.deepEqual(await rules(pad(2, 0), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(pad(3, 0), "core/tests/t.rs"), []);
    const after = (gap) => unit(`    let t = x.elapsed();\n${"    work();\n".repeat(gap)}    assert!(done());`);
    assert.deepEqual(await rules(after(2), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(after(3), "core/tests/t.rs"), []);
  });

  test("a measurement inside a long multi-line assertion is flagged", async () => {
    const body = `    assert!(\n        check(\n            a,\n            b,\n            c,\n            d,\n            started.elapsed(),\n        ),\n    );`;
    assert.deepEqual(await rules(unit(body), "core/tests/t.rs"), ["wall-clock"]);
  });

  test("the debug_assert and assert_eq forms count as assertions", async () => {
    assert.deepEqual(await rules(unit("    debug_assert!(started.elapsed().as_secs() < 99);"), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(unit("    assert_eq!(started.elapsed().as_secs(), 0);"), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(unit("    let counted = counter.load();\n    assert_ne!(counted, 0);"), "core/tests/t.rs"), []);
  });

  test("a step counter scaling assertion and a Duration constant are accepted", async () => {
    const scaling = unit("    let (small, large) = (steps(1000), steps(8000));\n    assert!(large <= 8 * small + 16);");
    assert.deepEqual(await flagged(scaling), []);
    assert.deepEqual(await flagged("const BOUND: std::time::Duration = std::time::Duration::from_secs(20);\n#[test]\nfn a() {\n    assert!(BOUND.as_secs() > 10);\n}\n"), []);
  });

  test("only added lines are read, so an old wall-clock assertion stays quiet", async () => {
    const old = unit("    let t = Instant::now();\n    assert!(t.elapsed().as_secs() < 30);");
    const result = await scan({ "core/tests/t.rs": `${old}\n#[test]\nfn b() {\n    assert_eq!(1, 1);\n}\n` }, { "core/tests/t.rs": old });
    assert.equal(result.status, 0);
  });

  test("a wall-clock assertion in a production file outside a test item is not read", async () => {
    assert.deepEqual(await flagged("pub fn run() {\n    let t = Instant::now();\n    assert!(t.elapsed().as_secs() < 5);\n}\n", "core/src/run.rs"), []);
  });

  test("an sh -c ulimit test is flagged on its Command::new and ulimit lines", async () => {
    const source = `#[test]\nfn the_decoder_refuses_under_an_address_space_cap() {\n    let output = std::process::Command::new("sh")\n        .arg("-c")\n        .arg(format!("ulimit -v {kilobytes}; exec \\"$0\\" \\"$@\\""))\n        .output()\n        .unwrap();\n}\n`;
    const result = await scan({ "cli/tests/image_decoder_budget_bounds.rs": source });
    assert.equal(result.status, 1);
    assert.deepEqual(result.lines, [
      'cli/tests/image_decoder_budget_bounds.rs:3: platform: let output = std::process::Command::new("sh")',
      'cli/tests/image_decoder_budget_bounds.rs:5: platform: .arg(format!("ulimit -v {kilobytes}; exec \\"$0\\" \\"$@\\""))',
    ]);
  });

  const PLATFORM_LINES = [
    'let s = run("sh -c true");',
    'let c = Command::new("bash");',
    'let c = Command::new("/bin/sh");',
    'let c = Command::new("/bin/bash");',
    'let c = Command::new( "sh" );',
    'let l = "ulimit -v 1";',
    'let m = std::fs::read("/proc/self/status");',
    'let f = File::create("/dev/full");',
    "let r = RLIMIT_AS;",
    "let r = libc::getpid();",
    "let q = mkfifo(path);",
    "use std::os::unix::fs::symlink;",
    "use std::os::windows::fs::symlink_file;",
  ];

  test("every platform pattern is flagged in an unguarded test", async () => {
    for (const line of PLATFORM_LINES) assert.deepEqual(await rules(unit(`    ${line}`), "core/tests/t.rs"), ["platform"], line);
  });

  test("a line that merely resembles a platform pattern is accepted", async () => {
    for (const line of ['let a = "ash -c";', 'let p = "<< /Unix (/bin/sh) >>";', 'let c = Command::new("/usr/bin/ssh");', "let b = Command::new(\"cargo\");", "let c = emulimit(1);", 'let d = "/process/x";', "let e = libcrate::x();"]) assert.deepEqual(await rules(unit(`    ${line}`), "core/tests/t.rs"), [], line);
  });

  test("a cfg guard on the item, a nested block, the module or the file accepts the platform use", async () => {
    const body = '    let c = Command::new("sh");';
    assert.deepEqual(await flagged(unit(body, "#[cfg(unix)]\n")), []);
    assert.deepEqual(await flagged(unit(body, '#[cfg(target_os = "linux")]\n')), []);
    assert.deepEqual(await flagged(unit(body, "#[cfg(windows)]\n")), []);
    assert.deepEqual(await flagged(unit(body, "#[cfg(any(unix, windows))]\n")), []);
    assert.deepEqual(await flagged(unit(body, '#[cfg(target_family = "unix")]\n')), []);
    assert.deepEqual(await flagged(`#[cfg(unix)]\nmod unix_only {\n${unit(body)}}\n`), []);
    assert.deepEqual(await flagged(`#![cfg(unix)]\n\n${unit(body)}`), []);
    assert.deepEqual(await flagged(`#[test]\nfn a() {\n    #[cfg(unix)]\n    {\n        let c = Command::new("sh");\n    }\n}\n`), []);
    assert.deepEqual(await flagged("#[cfg(unix)] use std::os::unix::fs::symlink;\n"), []);
    assert.deepEqual(await flagged("#[cfg(unix)]\nuse std::os::unix::fs::symlink;\n"), []);
  });

  test("a cfg that names no platform does not guard", async () => {
    const body = '    let c = Command::new("sh");';
    assert.deepEqual(await rules(unit(body, '#[cfg(feature = "unix-tools")]\n'), "core/tests/t.rs"), ["platform"]);
    assert.deepEqual(await rules(unit(body, "#[cfg(debug_assertions)]\n"), "core/tests/t.rs"), ["platform"]);
    assert.deepEqual(await rules(`#[cfg(test)]\nmod unix_only {\n${unit(body)}}\n`, "core/tests/t.rs"), ["platform"]);
  });

  test("a guard on a sibling test does not guard the next one", async () => {
    const source = `#[cfg(unix)]\n#[test]\nfn a() {\n    let c = Command::new("sh");\n}\n\n#[test]\nfn b() {\n    let c = Command::new("sh");\n}\n`;
    assert.deepEqual(await flagged(source), ["core/tests/t.rs:9: platform: let c = Command::new(\"sh\");"]);
  });

  test("a guard on the parent module declaration accepts a child tests file, and an unguarded one does not", async () => {
    const child = unit('    let c = Command::new("sh");');
    const guarded = await scan({ "core/src/image.rs": "#[cfg(unix)]\nmod address_space;\n", "core/src/image/address_space.rs": "#[cfg(test)]\nmod tests;\n", "core/src/image/address_space/tests.rs": child });
    assert.equal(guarded.status, 0);
    const open = await scan({ "core/src/image.rs": "mod address_space;\n", "core/src/image/address_space.rs": "#[cfg(test)]\nmod tests;\n", "core/src/image/address_space/tests.rs": child });
    assert.equal(open.status, 1);
  });

  test("a guard on the declaration of a test file in an integration aggregator accepts it", async () => {
    const child = "use std::os::unix::fs::symlink;\n";
    const aggregator = "#[cfg(unix)]\nmod glob_symlink_cycles;\nmod other;\n";
    assert.equal((await scan({ "cli/tests/integration.rs": aggregator, "cli/tests/glob_symlink_cycles.rs": child })).status, 0);
    assert.equal((await scan({ "cli/tests/integration.rs": "mod glob_symlink_cycles;\n", "cli/tests/glob_symlink_cycles.rs": child })).status, 1);
  });

  test("a guard on a mod.rs declaration and a pub mod declaration are honoured", async () => {
    const child = unit('    let c = Command::new("sh");');
    assert.equal((await scan({ "core/src/lib.rs": "#[cfg(unix)]\npub(crate) mod platform;\n", "core/src/platform/mod.rs": "mod tests;\n", "core/src/platform/tests.rs": child })).status, 0);
    assert.equal((await scan({ "core/src/lib.rs": "pub mod platform;\n", "core/src/platform/mod.rs": "mod tests;\n", "core/src/platform/tests.rs": child })).status, 1);
  });

  const SIZE_BODY = (line) => `    let dir = tempfile::tempdir().unwrap();\n    ${line}`;

  test("declared-size lines are flagged in a test that writes files", async () => {
    const source = `#[test]\nfn ods_declaring_more_than_deflate_can_expand_is_refused_as_damaged() {\n    let dir = tempfile::tempdir().unwrap();\n    let mut bytes = write_workbook(dir.path(), OutputFormat::Ods, "ok.ods");\n    for declared in [3 * 1024 * MIB] {\n        declare_uncompressed(&mut bytes, &fields, declared as u32);\n    }\n}\n`;
    const result = await scan({ "core/tests/zip_declared_size.rs": source });
    assert.equal(result.status, 1);
    assert.deepEqual(result.lines, ["core/tests/zip_declared_size.rs:5: host-memory: for declared in [3 * 1024 * MIB] {"]);
  });

  test("each size at or above 256 MiB is flagged and each below is not", async () => {
    for (const line of ["let n = 1 << 28;", "let n = 1 << 34;", "let n = 256 * MIB;", "let n = 4096 * MIB;", "let n = MIB * 512;", "let n = MIB * 256;", "let n = 256 * 1024 * 1024;", "let n = GIB;", "let n = 1_024 * MIB;", "let n = 16 * 1024 * 1024 * 1024;", "let n = 4 * 1024 * 1024 * 1024;", "let n = 1u64 << 31;", "let n = 1usize << 32;", "let n = 8_589_934_592;", "let n = 0x2_0000_0000;", "let n = 1_073_741_824_u64;", "let n = 2 * 1024 * 1024 * 128;", "let n = 256 * 1024 * KIB;", "let n = KIB * 1024 * 256;", "let n = 3 * (1 << 30);", "let n = 2 * (1u64 << 30) * 2;", "let n = (1 << 30) * 2;"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), ["host-memory"], line);
    for (const line of ["let n = 1 << 27;", "let n = 255 * MIB;", "let n = 255 * 1024 * 1024;", "let n = MIB * 128;", "let n = 1 << 35;", "let n = 1 << 64;", 'let n = "256 * MIB";', "let n = 1_000_000_000;", "let n = 345_600_000;", "let n = 3_000_000_000;", "let n = 3_240_000_000;", "let n = 0x7fff_ffff;", "let n = 8_589_934_593;", "let n = 34_359_738_368;", "let n = 0x3fff_ffff;", "let n = 1u64 << 27;", "let n = 0x_;", "let n = 0x_u8 * 2;", "let n = 0x__ << 3;", "let n = 5 * (1 << 70);"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), [], line);
  });

  test("a size is a build only in a test that touches files or processes", async () => {
    assert.deepEqual(await flagged(unit("    assert_eq!(ceiling(4096 * MIB), 1024 * MIB);")), []);
    for (const builder of ["File::create(p)", "std::fs::write(p, b)", "f.set_len(n)", "Command::new(exe)", "NamedTempFile::new()", "cargo_bin(\"x\")", "TempDir::new()"]) assert.deepEqual(await rules(unit(`    let b = ${builder};\n    let n = 1 << 30;`), "core/tests/t.rs"), ["host-memory"], builder);
  });

  test("a size passed directly as a call argument is an explicit parameter, a binding or a cast is a declaration", async () => {
    for (const line of ["check(&path, 4096 * MIB).unwrap();", "ceiling(4096 * MIB);", "go(a, 1 << 30);", "go(a, 3 * 1024 * MIB, b);", "assert!(check(&path, 1 << 30).is_ok());", "go(a, GIB + 1);", "go(a,\t512 * MIB )", "go(a, 1 + 4096 * MIB);", "go(a, 1 << 4096 * MIB);", "go(4096 * MIB * 2, b);", "go(4096 * MIB << 1, b);", "go(4096 * MIB + 1, b);"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), [], line);
    for (const line of ["for declared in [3 * 1024 * MIB] {", "let declared = (3000 * MIB) as u32;", "go(&a, (3 * 1024 * MIB) as u32);", "let n = 1 << 30;", "let n = [4096 * MIB];", "let n = 2 * (4096 * MIB);", "go(a, 1 << 30 | 1, 4096 * MIB as u32);"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), ["host-memory"], line);
  });

  const HOSTILE = "    let s = 2 * GIB;";
  const inTest = (...lines) => unit(`    let d = tempdir();\n${lines.join("\n")}`);

  test("a size argument of a budget parameter makes the test an explicit-budget test", async () => {
    const declared = "    let declared = (3000 * MIB) as u32;";
    for (const call of ["check_with_budget(&path, 64 * MIB);", "set_memory_budget(4096 * MIB);", "with_budget(1 << 30);", "Budget::new(64 * MIB);", "MemoryBudget::new(64 * MIB);", "check(&path, memory_budget(64 * MIB));", "set_Memory_BUDGET(1u64 << 30);", "with_budget(\n        4096 * MIB,\n    );", "set_memory_budget(\n        4096 * MIB,\n    );", "check(\n        &path,\n        MemoryBudget::new(\n            64 * MIB,\n        ),\n    );"]) assert.deepEqual(await flagged(inTest(`    ${call}`, declared)), [], call);
    assert.deepEqual(await flagged(inTest("    set_memory_budget(1 << 20);", declared)), []);
    assert.deepEqual(await rules(inTest("    set_memory_budget(1023 * KIB);", declared), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(inTest("    let amount_budget = 64 * MIB;", declared), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(inTest(declared), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(`#[test]\nfn a() {\n    let d = tempdir();\n${declared}\n}\n#[test]\nfn b() {\n    set_memory_budget(64 * MIB);\n}\n`, "core/tests/t.rs"), ["host-memory"]);
  });

  test("a size argument of an unrelated call does not make the test an explicit-budget test", async () => {
    const variants = ["read(&mut buf, 1 << 30);", "set_limit(1 << 30);", "sleep_ms(1048576);", "std::cmp::max(5, 3 << 20);", "gen(s, 1 << 20);", "gen(s, &mut x, 1 << 20);", "foo(x, 100 * MIB);", "f.set_len(3 * GIB);", "assert_eq!(x.len(), 5_000_000);", "check(&path, 64 * MIB);", "Mmap::len(\n        1 << 30\n    );"];
    for (const variant of variants) assert.deepEqual(await rules(inTest(`    ${variant}`, HOSTILE), "core/tests/t.rs"), ["host-memory"], variant);
    assert.deepEqual(await rules(inTest("    Vec::with_capacity(1 << 30);", "    let n = 1usize << 30;"), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(inTest("    f.set_len(1 << 30);", "    let n = 2 * 1024 * 1024 * 1024;"), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(inTest("    let t = (1u64 << 20);", HOSTILE), "core/tests/t.rs"), ["host-memory"]);
  });

  test("a fixture that declares a size beside an unnamed 64 MiB argument is flagged, a known false alarm", async () => {
    const source = '#[test]\nfn a_stored_entry_with_differing_sizes_is_damaged_only_past_the_ceiling() {\n    let dir = tempfile::tempdir().unwrap();\n    write_stored_ods(&path);\n    declare_sizes(&path, None, (3000 * MIB) as u32);\n    let error = check_ods_document(&path, 64 * MIB).unwrap_err();\n}\n';
    assert.deepEqual(await flagged(source, "core/src/read/dimensions/tests/ods_ceiling.rs"), ["core/src/read/dimensions/tests/ods_ceiling.rs:5: host-memory: declare_sizes(&path, None, (3000 * MIB) as u32);"]);
  });

  test("an inner cfg after another inner attribute guards the file, and a commented or quoted one does not", async () => {
    const body = unit('    let c = Command::new("sh");');
    assert.deepEqual(await flagged(`#![allow(dead_code)]\n#![cfg(unix)]\n\n${body}`), []);
    assert.deepEqual(await flagged(`#[allow(dead_code)]\n#[cfg(unix)]\n${body}`), []);
    assert.deepEqual(await rules("// #[cfg(unix)]\nuse std::os::unix::fs::PermissionsExt;\n", "core/tests/t.rs"), ["platform"]);
    assert.deepEqual(await rules("// #![cfg(unix)]\nuse std::os::unix::fs::PermissionsExt;\n", "core/tests/t.rs"), ["platform"]);
    assert.deepEqual(await rules('let note = "#![cfg(unix)]";\nuse std::os::unix::fs::PermissionsExt;\n', "core/tests/t.rs"), ["platform"]);
  });

  test("a size 150 characters from the start of its line is judged by its whole prefix", async () => {
    const line = `let n = Foo { a:${" ".repeat(150)}1 << 30, b: 1 };`;
    assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), ["host-memory"]);
  });

  test("a bare literal below 1 GiB is not a size and the 1 GiB bound is exact", async () => {
    for (const line of ["let n = 536_870_912;", "let n = 0x2000_0000;", "let n = 268_435_456;"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), [], line);
    for (const line of ["let n = 1_073_741_824;", "let n = 0x4000_0000;"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), ["host-memory"], line);
  });

  test("a size far from the start of its line is still judged by its whole prefix", async () => {
    const spaced = `let size =${" ".repeat(30)}1 << 30`;
    assert.deepEqual(await rules(unit(SIZE_BODY(spaced)), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(unit(SIZE_BODY(`${" ".repeat(30)}1 << 30`)), "core/tests/t.rs"), []);
  });

  test("a wasm target_family guards a whole file like a unix one", async () => {
    const body = unit('    let c = Command::new("sh");');
    assert.deepEqual(await flagged(`#![cfg(target_family = "wasm")]\n\n${body}`), []);
    assert.deepEqual(await flagged(`#![cfg(target_family = "unix")]\n\n${body}`), []);
    assert.deepEqual(await flagged(`#![cfg(windows)]\n\n${body}`), []);
    assert.deepEqual(await flagged(`#![cfg(target_os = "linux")]\n\n${body}`), []);
    assert.deepEqual((await flagged(`#![cfg(feature = "x")]\n\n${body}`)).length, 1);
  });

  test("ulimit as a command is flagged and ulimit in a message is not", async () => {
    for (const line of ['run("ulimit -v 1000");', 'run(format!("ulimit -v {kb}"));', 'run("ulimit -n $N");']) assert.deepEqual(await rules(unit(`    ${line}`), "core/tests/t.rs"), ["platform"], line);
    for (const line of ['let m = "raising the address-space limit (ulimit -v) to 5 KiB or more";', 'let m = "ulimit";', 'let m = "ulimit -v) of 1";']) assert.deepEqual(await rules(unit(`    ${line}`), "core/tests/t.rs"), [], line);
  });

  test("a size outside any function is not a test that builds", async () => {
    assert.deepEqual(await flagged("const BIG: u64 = 4096 * MIB;\n"), []);
  });

  test("reading the host memory is flagged even without a builder", async () => {
    for (const call of ["memory_share()", "available_memory()", "process_resources()", 'std::fs::read_to_string("/proc/meminfo")']) assert.deepEqual(await rules(unit(`    let m = ${call};`, "#[cfg(unix)]\n"), "core/tests/t.rs"), ["host-memory"], call);
  });

  test("a call with arguments or an import of a memory function is not a live read", async () => {
    for (const line of ['let m = available_memory(root.path(), "0::/a");', "use iqleb_core::{convert, process_resources};", "let f = memory_share;", "let m = memory_share(1);"]) assert.deepEqual(await rules(unit(`    ${line}`), "core/tests/t.rs"), [], line);
    for (const line of ["let m = memory_share ( );", "let m = available_memory(\t);", "let m = x.process_resources();"]) assert.deepEqual(await rules(unit(`    ${line}`), "core/tests/t.rs"), ["host-memory"], line);
  });

  test("an explicit memory budget, an ignore attribute or a budget variable accepts the size", async () => {
    const big = "    let n = 4096 * MIB;";
    assert.deepEqual(await flagged(unit(`    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "512");\n    let d = tempdir();\n${big}`)), []);
    assert.deepEqual(await flagged(unit(`    let d = tempdir();\n${big}`, "#[ignore]\n")), []);
    assert.deepEqual(await flagged(unit(`    let d = tempdir();\n    let m = Budget::new(1 << 30);`)), []);
    assert.deepEqual(await flagged(unit(`    let d = tempdir();\n    let c = Config { memory_budget: 1 << 30 };`)), []);
    assert.deepEqual(await flagged(unit(`    let d = tempdir();\n    let m = memory_share();`, "#[ignore = \"slow\"]\n")), []);
    assert.deepEqual(await rules(unit(`    let d = tempdir();\n${big}`, "#[test_budget_note]\n"), "core/tests/t.rs"), ["host-memory"]);
  });

  test("a budget word outside the callee or field of the call that carries the size does not accept it", async () => {
    const variants = ["    // budget", "    // stays within budget", "    /* budget */", '    foo("budget", 1 << 30);', "    let budget = 3;\n    foo(1 << 30);", "    let budgetary_note = 1;\n    foo(1 << 30);", "    run(budget_note, 1 << 30);", "    set_budget(name);\n    big(1 << 30);", "    let BUDGET = 3;\n    run(BUDGET, 1 << 30);", "    let f = |n| budget_check(n);\n    big(1 << 30);", "    for budget in [1, 2] {\n    }\n    foo(1 << 30);", "    let m = memory_budget();\n    foo(1 << 30);", "    foo(budget_check(n), 1 << 30);", '    let note = "budget";\n    foo(1 << 30);', "    foo(1 << 30); // budget", "    let budget_note = 1 << 30;"];
    for (const variant of variants) assert.ok((await rules(inTest(variant, HOSTILE), "core/tests/t.rs")).includes("host-memory"), variant);
    assert.deepEqual(await flagged(inTest('    let s = "IQLEB_MEMORY_BUDGET_MB";', HOSTILE)), []);
    for (const note of ["// IQLEB_MEMORY_BUDGET_MB", "/* IQLEB_MEMORY_BUDGET_MB */", "/* a\n IQLEB_MEMORY_BUDGET_MB */", "/* #[ignore] */"]) assert.deepEqual(await rules(inTest(`    ${note}`, HOSTILE), "core/tests/t.rs"), ["host-memory"], note);
  });

  test("the context of a size reaches exactly 200 characters", async () => {
    const padded = (head, gap, tail) => rules(inTest(`    ${head}${" ".repeat(gap)}${tail}`), "core/tests/t.rs");
    for (const [head, tail] of [["let n =", "4096 * MIB"], ["f(4096 * MIB", ".max(1));"]]) {
      assert.deepEqual(await padded(head, 199, tail), ["host-memory"]);
      assert.deepEqual(await padded(head, 200, tail), []);
      assert.deepEqual(await padded(head, 201, tail), []);
    }
  });

  test("the budget callee is found through nesting, literals and comments of the same call", async () => {
    const accepted = ["with_budget(arr[0], 1 << 30);", "with_budget(f(x), 1 << 30);", "with_budget(S { a: 1 }, 1 << 30);", "with_budget(g(h(1)), 1 << 30);", "with_budget(\n        1 << 30,\n    );", "let q = '\"'; with_budget(1 << 30);", "let q = '\\''; with_budget(1 << 30);", 'let r = r#"a"b"#; with_budget(1 << 30);', 'let r = "a\\"b"; with_budget(1 << 30);', "/* with_budget( */ with_budget(1 << 30);", "// with_budget(\n    with_budget(1 << 30);", "with_budget('\\u{41}', 1 << 30);"];
    for (const call of accepted) assert.deepEqual(await flagged(inTest(`    ${call}`, HOSTILE)), [], call);
    const hostile = ['foo("with_budget(", 1 << 30);', 'foo(r"with_budget(", 1 << 30);', "foo(// with_budget(\n        1 << 30,\n    );", "foo(/* with_budget( */ 1 << 30);", "budgetary_check(1 << 30);", "with_budget(x, [\n        0,\n        1 << 30,\n    ]);", "with_budget(x, S {\n        a: 1 << 30,\n    });", "with_budget(y, z);\n    let v = [\n        0,\n        1 << 30,\n    ];", "with_budget(y, z);\n    let v = V {\n        0,\n        1 << 30,\n    };", "let c = Config { memory_budget: 4096 * MIB / 2 };", 'foo("budget");\n    bar(1 << 30);'];
    for (const call of hostile) assert.ok((await rules(inTest(`    ${call}`, HOSTILE), "core/tests/t.rs")).includes("host-memory"), call);
    assert.ok((await rules(inTest(`    let s = "#[ignore]";`, HOSTILE), "core/tests/t.rs")).includes("host-memory"));
  });

  test("the call that carries a budget size is found up to 4000 characters back", async () => {
    const padded = (gap) => rules(inTest(`    with_budget(${" ".repeat(gap)}1 << 30);`, HOSTILE), "core/tests/t.rs");
    assert.deepEqual(await padded(3999), []);
    assert.deepEqual(await padded(4000), ["host-memory"]);
    assert.deepEqual(await padded(4001), ["host-memory"]);
  });

  test("a budget word in the test name alone does not accept the size", async () => {
    const source = "#[test]\nfn the_budget_holds_it() {\n    let d = tempdir();\n    let n = 4096 * MIB;\n}\n";
    assert.deepEqual(await rules(source, "core/tests/t.rs"), ["host-memory"]);
  });

  test("the test path forms select the files that are read", async () => {
    const body = 'pub fn x() {\n    let c = Command::new("sh");\n}\n';
    for (const file of ["core/tests/t.rs", "tests/t.rs", "core/src/x/tests.rs", "tests.rs", "core/src/x_tests.rs", "core/src/tests/deep/y.rs"]) assert.equal((await scan({ [file]: body })).status, 1, file);
    for (const file of ["core/src/x.rs", "core/src/contests/y.rs", "core/src/tests_helper.rs", "docs/tests.md"]) assert.equal((await scan({ [file]: body })).status, 0, file);
  });

  test("an inline cfg(test) module in a source file is read, the production code beside it is not", async () => {
    const source = `pub fn production() {\n    let c = Command::new("sh");\n}\n\n#[cfg(test)]\nfn gated_helper() {\n    let c = Command::new("sh");\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {\n        let c = Command::new("sh");\n    }\n}\n`;
    assert.deepEqual(await flagged(source, "core/src/image.rs"), ['core/src/image.rs:7: platform: let c = Command::new("sh");', 'core/src/image.rs:14: platform: let c = Command::new("sh");']);
    assert.deepEqual(await flagged("pub fn production() {\n    let c = Command::new(\"sh\");\n}\n#[test]\nfn t() {}\n", "core/src/image.rs"), []);
  });

  test("a source file with an inline test attribute but no module reads only that test", async () => {
    const source = "pub fn production() {\n    let c = Command::new(\"sh\");\n}\n\n#[test]\nfn t() {\n    let c = Command::new(\"sh\");\n}\n";
    assert.deepEqual(await flagged(source, "core/src/image.rs"), ['core/src/image.rs:7: platform: let c = Command::new("sh");']);
  });

  test("strings, comments, raw strings and char literals do not confuse the block structure", async () => {
    const source = `#[cfg(unix)]\nmod unix_only {\n    #[test]\n    fn a() {\n        let braces = "} } {";\n        let raw = r#"}"#;\n        let quote = '"';\n        let brace = '}';\n        let escaped = '\\'';\n        /* } */\n        let life: &'static str = "x"; // }\n        let c = Command::new("sh");\n    }\n}\n#[test]\nfn b() {\n    let c = Command::new("sh");\n}\n`;
    assert.deepEqual(await flagged(source), ['core/tests/t.rs:17: platform: let c = Command::new("sh");']);
  });

  test("a block comment, a raw string with a quote and an escaped quote keep the item guard", async () => {
    const source = `#[cfg(unix)]\n#[test]\nfn a() {\n    /* } */\n    let raw = r#"a"}b"#;\n    let quote = '\\'';\n    let c = Command::new("sh");\n}\n#[test]\nfn b() {\n    let c = Command::new("sh");\n}\n`;
    assert.deepEqual(await flagged(source), ['core/tests/t.rs:11: platform: let c = Command::new("sh");']);
  });

  test("a statement end inside a closure body in call parentheses resets the header", async () => {
    const source = `#[test]\nfn a() {\n    run(|| {\n        #[cfg(unix)]\n        let y = 1;\n        if go {\n            let c = Command::new("sh");\n        }\n    });\n}\n`;
    assert.deepEqual(await flagged(source), ['core/tests/t.rs:7: platform: let c = Command::new("sh");']);
  });

  test("a closure inside a multi-line assertion does not end the assertion early", async () => {
    const body = "    assert!(\n        run(|| {\n            go(1)\n        }),\n        a,\n        b,\n        c,\n        started.elapsed(),\n    );";
    assert.deepEqual(await rules(unit(body), "core/tests/t.rs"), ["wall-clock"]);
  });

  test("a measurement on the closing line of a long assertion is flagged", async () => {
    assert.deepEqual(await rules(unit("    assert!(\n        a,\n        b,\n        c,\n        d, started.elapsed());"), "core/tests/t.rs"), ["wall-clock"]);
  });

  test("debug_assert and brace or bracket forms within the window count", async () => {
    assert.deepEqual(await rules(unit("    debug_assert!(done());\n    let t = x.elapsed();"), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(unit("    assert_eq!{ 1, 1 };\n    let t = x.elapsed();"), "core/tests/t.rs"), ["wall-clock"]);
    assert.deepEqual(await rules(unit("    assert_eq![1, 1];\n    let t = x.elapsed();"), "core/tests/t.rs"), ["wall-clock"]);
  });

  test("a stack of attributes above a platform use ends the walk once a guard is found", async () => {
    assert.deepEqual(await flagged("#[allow(a)]\n#[cfg(unix)]\n#[allow(b)]\nuse std::os::unix::fs::symlink;\n"), []);
    assert.deepEqual(await flagged("#[allow(a)]\n#[cfg(unix)] use std::os::unix::fs::symlink;\n"), []);
    assert.deepEqual(await rules("#[allow(a)]\n#[allow(b)]\nuse std::os::unix::fs::symlink;\n", "core/tests/t.rs"), ["platform"]);
  });

  test("--staged keeps line numbers right when the added line lands among unchanged lines", async () => {
    const before = Array.from({ length: 10 }, (_, index) => `    work(${index});`);
    const fn = (lines) => `#[test]\nfn a() {\n${lines.join("\n")}\n}\n`;
    const result = await scan({ "core/tests/t.rs": fn(before) }, {}, ["--staged"]);
    write(result.repo, { "core/tests/t.rs": fn([...before.slice(0, 5), '    let c = Command::new("sh");', ...before.slice(5)]) });
    await git(result.repo, ["add", "-A"]);
    const staged = spawnSync(process.execPath, [SCRIPT, "--staged"], { cwd: result.repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(staged.stdout.trim(), 'core/tests/t.rs:8: platform: let c = Command::new("sh");');
  });

  test("a cfg_attr on a platform guards the item", async () => {
    assert.deepEqual(await flagged(unit('    let c = Command::new("sh");', "#[cfg_attr(windows, ignore)]\n")), []);
  });

  test("a main.rs is never looked up in a sibling declaration, and a file never guards itself", async () => {
    const body = 'pub fn x() {\n    let c = Command::new("sh");\n}\n';
    assert.equal((await scan({ "core/tests/main.rs": body, "core/tests/other.rs": "#[cfg(unix)]\nmod main;\n" })).status, 1);
    assert.equal((await scan({ "core/tests/foo.rs": `#[cfg(unix)]\nmod foo;\n${body}` })).status, 1);
  });

  test("an exemption in an earlier test does not accept a later one", async () => {
    const source = "#[ignore]\n#[test]\nfn first() {\n    let budget = 1;\n}\n\n#[test]\nfn second() {\n    let d = tempdir();\n    let n = 4096 * MIB;\n}\n";
    assert.deepEqual(await flagged(source), ["core/tests/t.rs:10: host-memory: let n = 4096 * MIB;"]);
  });

  test("line numbers stay right when the added line lands among unchanged lines", async () => {
    const before = Array.from({ length: 10 }, (_, index) => `    work(${index});`);
    const after = [...before.slice(0, 5), '    let c = Command::new("sh");', ...before.slice(5)];
    const fn = (lines) => `#[test]\nfn a() {\n${lines.join("\n")}\n}\n`;
    const result = await scan({ "core/tests/t.rs": fn(after) }, { "core/tests/t.rs": fn(before) });
    assert.deepEqual(result.lines, ['core/tests/t.rs:8: platform: let c = Command::new("sh");']);
  });

  test("comment lines that mention a pattern are skipped", async () => {
    assert.deepEqual(await flagged(unit("    // Command::new(\"sh\") is avoided")), []);
  });

  test("a deleted file, a renamed file and a non-Rust file are not read", async () => {
    const body = unit('    let c = Command::new("sh");');
    assert.equal((await scan({ "core/tests/t.js": body })).status, 0);
    const result = await scan({ "core/tests/moved.rs": body }, { "core/tests/old.rs": body });
    assert.equal(result.status, 1);
    assert.ok(result.lines[0].startsWith("core/tests/moved.rs:"));
    const removed = await scan({ "core/tests/other.rs": "fn x() {}\n" }, { "core/tests/gone.rs": body });
    assert.equal(removed.status, 0);
  });

  test("findings are listed by path then line", async () => {
    const second = unit('    let c = Command::new("sh");');
    const result = await scan({ "core/tests/b.rs": second, "core/tests/a.rs": `${second}${second}` });
    assert.deepEqual(result.lines.map((line) => line.split(": ")[0]), ["core/tests/a.rs:3", "core/tests/a.rs:7", "core/tests/b.rs:3"]);
  });

  test("--staged reads the index and ignores the committed head", async () => {
    const body = unit('    let c = Command::new("sh");');
    const result = await scan({ "core/tests/a.rs": "fn x() {}\n" }, {}, ["--staged"]);
    assert.equal(result.status, 0);
    write(result.repo, { "core/tests/a.rs": body });
    await git(result.repo, ["add", "core/tests/a.rs"]);
    const staged = spawnSync(process.execPath, [SCRIPT, "--staged"], { cwd: result.repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(staged.status, 1);
    assert.equal(staged.stdout.trim(), 'core/tests/a.rs:3: platform: let c = Command::new("sh");');
  });

  test("--staged guards a child tests file through the index declaration", async () => {
    const result = await scan({ "core/src/a.rs": "mod tests;\n", "core/src/a/tests.rs": "fn x() {}\n" }, {}, ["--staged"]);
    write(result.repo, { "core/src/a.rs": "#[cfg(unix)]\nmod tests;\n", "core/src/a/tests.rs": unit('    let c = Command::new("sh");') });
    await git(result.repo, ["add", "-A"]);
    const staged = spawnSync(process.execPath, [SCRIPT, "--staged"], { cwd: result.repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(staged.status, 0, staged.stdout);
  });

  test("--staged in a merge judges only the lines that differ from both parents", async () => {
    const offender = unit('    let c = Command::new("sh");');
    const repo = path.join(dir, `repo${counter++}`);
    fs.mkdirSync(repo);
    await git(repo, ["init", "-q", "-b", "main"]);
    await commit(repo, { "README.md": "readme\n", "core/tests/shared.rs": "fn x() {}\n" });
    await git(repo, ["checkout", "-q", "-b", "feature"]);
    await commit(repo, { "core/tests/ours.rs": offender });
    await git(repo, ["checkout", "-q", "main"]);
    await commit(repo, { "core/tests/theirs.rs": offender });
    await git(repo, ["checkout", "-q", "feature"]);
    await git(repo, ["merge", "-q", "--no-commit", "--no-ff", "main"]);
    const staged = () => spawnSync(process.execPath, [SCRIPT, "--staged"], { cwd: repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(staged().status, 0, staged().stdout);
    write(repo, { "core/tests/shared.rs": offender });
    await git(repo, ["add", "-A"]);
    const added = staged();
    assert.equal(added.status, 1);
    assert.equal(added.stdout.trim(), 'core/tests/shared.rs:3: platform: let c = Command::new("sh");');
  });

  test("--staged in a merge keeps a line only the merged branch added, in a file this branch also changed", async () => {
    const offender = unit('    let c = Command::new("sh");');
    const base = `${Array.from({ length: 20 }, (_, index) => `// ${index}`).join("\n")}\n`;
    const repo = path.join(dir, `repo${counter++}`);
    fs.mkdirSync(repo);
    await git(repo, ["init", "-q", "-b", "main"]);
    await commit(repo, { "README.md": "readme\n", "core/tests/shared.rs": base });
    await git(repo, ["checkout", "-q", "-b", "feature"]);
    await commit(repo, { "core/tests/shared.rs": `fn mine() {}\n${base}` });
    await git(repo, ["checkout", "-q", "main"]);
    await commit(repo, { "core/tests/shared.rs": `${base}${offender}` });
    await git(repo, ["checkout", "-q", "feature"]);
    await git(repo, ["merge", "-q", "--no-commit", "--no-ff", "main"]);
    const staged = spawnSync(process.execPath, [SCRIPT, "--staged"], { cwd: repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(staged.status, 0, staged.stdout);
  });

  async function timed(files, limit = 15000) {
    const result = await scan(files, {}, ["--base", "main"], ["--import", CPU_PROBE]);
    const cpu = /^cpu-ms (\d+)$/m.exec(result.stderr);
    assert.ok(cpu, result.stderr);
    assert.ok(Number(cpu[1]) < limit, `took ${cpu[1]} ms of CPU time`);
    return result;
  }

  test("the parent-declaration chain is followed nine levels up and no further", async () => {
    const modules = (count, guardedLevel) => {
      const files = {};
      const location = (level) => ["core/src/r", ...Array.from({ length: count - 1 - level }, (_, index) => `m${count - 1 - index}`)].join("/");
      for (let level = 0; level < count; level += 1) {
        const file = level === count - 1 ? "core/src/r/m" + level + ".rs" : `${location(level)}/m${level}.rs`;
        const child = level === 0 ? "" : `${level === guardedLevel + 1 ? "#[cfg(unix)]\n" : ""}mod m${level - 1};\n`;
        files[file] = level === 0 ? '#[test]\nfn x() {\n    let c = Command::new("sh");\n}\n' : child;
      }
      return files;
    };
    assert.equal((await scan(modules(10, 8))).status, 0);
    assert.equal((await scan(modules(11, 9))).status, 1);
  });

  test("a file that starts with the assertion and the clock read right after it is flagged", async () => {
    assert.deepEqual(await flagged("assert!(done());\nlet t = x.elapsed();\n", "core/tests/t.rs"), ["core/tests/t.rs:2: wall-clock: let t = x.elapsed();"]);
  });

  test("a C raw string and a byte raw string with a brace do not end the guarded item", async () => {
    const source = '#[cfg(unix)]\\n#[test]\\nfn a() {\\n    let raw = cr#"a}b"#;\\n    let bytes = br#"}"#;\\n    let c = Command::new("sh");\\n}\\n#[test]\\nfn b() {\\n    let c = Command::new("sh");\\n}\\n'.replace(/\\n/g, "\n");
    assert.deepEqual(await flagged(source), ['core/tests/t.rs:10: platform: let c = Command::new("sh");']);
  });

  test("a long escaped character literal with a brace keeps the guarded item open", async () => {
    const source = `#[cfg(unix)]\n#[test]\nfn a() {\n    let c = '\\u{10FFFF}';\n    let d = Command::new("sh");\n}\n#[test]\nfn b() {\n    let d = Command::new("sh");\n}\n`;
    assert.deepEqual(await flagged(source), ['core/tests/t.rs:9: platform: let d = Command::new("sh");']);
  });

  test("attribute stacks above a mod declaration are read whole and stop at a non-attribute line", async () => {
    const child = unit('    let c = Command::new("sh");');
    const parent = (declaration) => ({ "core/src/a.rs": declaration, "core/src/a/tests.rs": child });
    assert.equal((await scan(parent("#[cfg(unix)]\n#[allow(dead_code)]\nmod tests;\n"))).status, 0);
    assert.equal((await scan(parent("#[cfg(unix)]\n#[allow(x)]\n#[allow(y)]\n#[allow(z)]\nmod tests;\n"))).status, 0);
    assert.equal((await scan(parent("#[cfg(unix)]\nmod other;\nmod tests;\n"))).status, 1);
    assert.equal((await scan(parent("#[cfg(unix)]\nuse std::fs;\n#[allow(x)]\nmod tests;\n"))).status, 1);
  });

  test("--staged reads the declaration from the index, not the work tree", async () => {
    const result = await scan({ "core/src/a.rs": "mod tests;\n", "core/src/a/tests.rs": "fn x() {}\n" }, {}, ["--staged"]);
    write(result.repo, { "core/src/a.rs": "#[cfg(unix)]\nmod tests;\n", "core/src/a/tests.rs": unit('    let c = Command::new("sh");') });
    await git(result.repo, ["add", "-A"]);
    write(result.repo, { "core/src/a.rs": "mod tests;\n" });
    const staged = spawnSync(process.execPath, [SCRIPT, "--staged"], { cwd: result.repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(staged.status, 0, staged.stdout);
  });

  test("operators around a size chain are stripped before the argument check", async () => {
    for (const line of ["go(a, n * 4096 * MIB);", "go(a, n << 4096 * MIB);", "go(a, 4096 * MIB * n, b);", "go(4096 * MIB << n, b);", "go(a, n + 4096 * MIB);", "go(4096 * MIB + n, b);", "go(a,\n        4096 * MIB,\n        b);", "go(\n        &mut (1 << 30)\n    );", "go(\n        &4096 * MIB,\n    );", "go(a,\n    4096 * MIB\n);"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), [], line);
    for (const line of ["let n = 4096 * MIB,", "go(\n        (3000 * MIB) as u32,\n    );", "go(\n        x = 4096 * MIB,\n    );", "go(\n        a & 4096 * MIB,\n    );"]) assert.deepEqual(await rules(unit(SIZE_BODY(line)), "core/tests/t.rs"), ["host-memory"], line);
  });

  test("a parenthesised shift is a factor of a chain and a named size scales it", async () => {
    assert.deepEqual(await rules(unit(SIZE_BODY("let n = (1 << 20) * 4096;")), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(unit(SIZE_BODY("let n = 16 * GIB;")), "core/tests/t.rs"), ["host-memory"]);
    assert.deepEqual(await rules(unit(SIZE_BODY("let n = 32 * GIB;")), "core/tests/t.rs"), []);
  });

  test("a multi-line assertion at the first line of the file and a debug_assert span cover a far clock read", async () => {
    const far = "        a,\n        b,\n        c,\n        d,\n        e,\n        started.elapsed(),\n    );";
    assert.deepEqual(await flagged(`assert!(\n${far}\n`), ["core/tests/t.rs:7: wall-clock: started.elapsed(),"]);
    assert.deepEqual(await rules(unit(`    debug_assert!(\n${far}`), "core/tests/t.rs"), ["wall-clock"]);
  });

  test("a guard written over several lines and a block opened on the platform line both guard it", async () => {
    assert.deepEqual(await flagged('#[cfg(\n    unix\n)]\nfn a() { let c = Command::new("sh"); }\n'), []);
    assert.deepEqual(await rules('fn a() { let c = Command::new("sh"); }\n', "core/tests/t.rs"), ["platform"]);
  });

  test("a test item is inherited by its nested blocks and by a block opened on the line", async () => {
    const nested = '#[test]\nfn a() {\n    for i in 0..2 {\n        let c = Command::new("sh");\n    }\n}\n';
    assert.deepEqual(await flagged(nested, "core/src/x.rs"), ['core/src/x.rs:4: platform: let c = Command::new("sh");']);
    assert.deepEqual(await flagged('#[test]\nfn a() { let c = Command::new("sh"); }\n', "core/src/x.rs"), ['core/src/x.rs:2: platform: fn a() { let c = Command::new("sh"); }']);
    assert.deepEqual(await flagged('fn a() {\n    for i in 0..2 {\n        let c = Command::new("sh");\n    }\n}\n', "core/src/x.rs"), []);
  });

  test("a path with a space is reported with the space", async () => {
    assert.deepEqual(await flagged(unit('    let c = Command::new("sh");'), "core/tests/my test.rs"), ['core/tests/my test.rs:3: platform: let c = Command::new("sh");']);
  });

  test("CRLF line endings give the same findings and no carriage return in the output", async () => {
    const source = unit('    let c = Command::new("sh");\n    let t = x.elapsed();\n    assert!(ok(t));').replace(/\n/g, "\r\n");
    const result = await scan({ "core/tests/t.rs": source });
    assert.deepEqual(result.lines, ['core/tests/t.rs:3: platform: let c = Command::new("sh");', "core/tests/t.rs:4: wall-clock: let t = x.elapsed();"]);
    assert.ok(!result.out.includes("\r"));
  });

  test("a non-UTF-8 byte, a NUL file and a very long line do not crash the scan", async () => {
    const offender = Buffer.concat([Buffer.from("#[test]\nfn a() {\n    let c = Command::new(\"sh\"); // "), Buffer.from([0xff, 0xfe, 0x80]), Buffer.from("\n}\n")]);
    assert.equal((await scan({ "core/tests/t.rs": offender })).status, 1);
    assert.equal((await scan({ "core/tests/t.rs": Buffer.concat([Buffer.from('let c = Command::new("sh");\n'), Buffer.alloc(16), Buffer.from([1, 2, 3])]) })).status, 0);
    const long = `#[test]\nfn a() {\n    let n = ${"1 * ".repeat(200000)}4096 * MIB;\n    let c = Command::new("sh");\n}\n`;
    assert.equal((await timed({ "core/tests/t.rs": long })).status, 1);
  });

  test("forty thousand test functions are lexed in linear time", async () => {
    const source = Array.from({ length: 40000 }, (_, index) => `#[test]\nfn t${index}() {\n    let x = ${index};\n}\n`).join("");
    assert.equal((await timed({ "core/tests/t.rs": source })).status, 0);
  });

  test("fifty thousand added lines inside one unterminated function are read in linear time", async () => {
    const source = `#[test]\nfn a() {\n${Array.from({ length: 50000 }, (_, index) => `    let y${index} = ${index};`).join("\n")}\n    let c = Command::new("sh");\n`;
    assert.equal((await timed({ "core/tests/t.rs": source })).status, 1);
  });

  test("a hundred thousand attribute lines that each name a platform path are read in linear time", async () => {
    const source = `${'#[doc = "std::os::unix"]\n'.repeat(100000)}fn a() {}\n`;
    assert.equal((await timed({ "core/tests/t.rs": source })).status, 1);
  });

  test("two hundred thousand nested parentheses inside an assertion are read in linear time", async () => {
    const source = `#[test]\nfn a() {\n    assert!(${"(".repeat(200000)}x.elapsed()${")".repeat(200000)});\n}\n`;
    assert.equal((await timed({ "core/tests/t.rs": source })).status, 1);
  });

  test("deep brace nesting, an unterminated comment, an unterminated raw string and many char-literal starts stay fast", async () => {
    assert.equal((await timed({ "core/tests/t.rs": `fn a() ${"{".repeat(100000)}\nlet c = Command::new("sh");\n` })).status, 1);
    assert.equal((await timed({ "core/tests/t.rs": `/* ${"x\n".repeat(200000)}\nlet c = Command::new("sh");\n` })).status, 1);
    assert.equal((await timed({ "core/tests/t.rs": `let r = r#"${"x\n".repeat(200000)}\nlet c = Command::new("sh");\n` })).status, 1);
    assert.equal((await timed({ "core/tests/t.rs": `${"'\\\n".repeat(100000)}let c = Command::new("sh");\n` })).status, 1);
  });

  test("usage errors exit 2 and print the usage", async () => {
    for (const args of [["--bogus"], ["--staged", "--base", "main"], ["--base"]]) {
      const result = await scan({ "core/tests/a.rs": "fn x() {}\n" }, {}, args);
      assert.equal(result.status, 2, args.join(" "));
      assert.match(result.stderr, /usage: node scripts\/ci\/test-hygiene\.mjs/);
    }
  });

  test("a base that does not resolve exits 2 with a fix", async () => {
    const result = await scan({ "core/tests/a.rs": "fn x() {}\n" }, {}, ["--base", "origin/nowhere"]);
    assert.equal(result.status, 2);
    assert.match(result.stderr, /test-hygiene: cannot read the diff against origin\/nowhere: .*fetch the base ref or unshallow the clone/);
  });

  test("a git cat-file that fails exits 2 instead of passing the changed files unread", async () => {
    const failingCatFile = `data:text/javascript,${encodeURIComponent('import cp from "node:child_process"; import { syncBuiltinESMExports } from "node:module"; const real = cp.spawnSync; cp.spawnSync = (command, args, options) => real(command, args[0] === "cat-file" ? ["cat-file", "--no-such-option"] : args, options); syncBuiltinESMExports();')}`;
    const result = await scan({ "core/tests/t.rs": inTest("    let n = 4096 * MIB;") }, {}, ["--base", "main"], ["--import", failingCatFile]);
    assert.equal(result.status, 2, result.stdout);
    assert.match(result.stderr, /^test-hygiene: cannot read the changed files with git cat-file: \S/m);
  });

  const OFFENDER = unit('    let c = Command::new("sh");');
  const OFFENDER_LINE = 'let c = Command::new("sh");';

  function withAllowlist(entries, header = entries.length) {
    const text = `# entries: ${header}\n# note\n${entries.join("\n")}${entries.length ? "\n" : ""}`;
    return { [ALLOWLIST]: text };
  }

  test("an allowlist entry silences exactly that line", async () => {
    const entry = `core/tests/t.rs:${OFFENDER_LINE}  # runs only where sh exists`;
    const result = await scan({ "core/tests/t.rs": OFFENDER, ...withAllowlist([entry]) });
    assert.equal(result.status, 0, result.lines.join("\n"));
    const other = await scan({ "core/tests/u.rs": OFFENDER, ...withAllowlist([entry]) });
    assert.equal(other.status, 1);
    assert.ok(other.lines.some((line) => line.startsWith("core/tests/u.rs:3: platform")));
  });

  test("allowlist entries are a multiset", async () => {
    const two = `${OFFENDER}${OFFENDER}`;
    const entry = `core/tests/t.rs:${OFFENDER_LINE}  # reason`;
    const one = await scan({ "core/tests/t.rs": two, ...withAllowlist([entry]) });
    assert.equal(one.status, 1);
    assert.deepEqual(one.lines, [`core/tests/t.rs:7: platform: ${OFFENDER_LINE}`]);
    assert.equal((await scan({ "core/tests/t.rs": two, ...withAllowlist([entry, entry]) })).status, 0);
  });

  test("an allowlist entry covers every rule on its line", async () => {
    const line = "let m = std::fs::read_to_string(\"/proc/meminfo\");";
    const source = unit(`    ${line}`);
    assert.equal((await scan({ "core/tests/t.rs": source })).lines.length, 2);
    assert.equal((await scan({ "core/tests/t.rs": source, ...withAllowlist([`core/tests/t.rs:${line}  # reason`]) })).status, 0);
  });

  test("an allowlist snippet is compared with whitespace collapsed", async () => {
    const entry = `core/tests/t.rs:let   c =  Command::new("sh");  # reason`;
    assert.equal((await scan({ "core/tests/t.rs": OFFENDER, ...withAllowlist([entry]) })).status, 0);
  });

  test("a stale allowlist entry fails and names its line", async () => {
    const stale = "core/tests/t.rs:let gone = 1;  # reason";
    const result = await scan({ "core/tests/t.rs": "fn x() {}\n", ...withAllowlist([stale]) });
    assert.equal(result.status, 1);
    assert.deepEqual(result.lines, [`${ALLOWLIST}:3: stale-allowlist: core/tests/t.rs:let gone = 1;`]);
    const missing = await scan({ ...withAllowlist(["core/tests/none.rs:let x = 1;  # reason"]) });
    assert.equal(missing.status, 1);
  });

  test("a duplicate entry with one matching line is stale once", async () => {
    const entry = `core/tests/t.rs:${OFFENDER_LINE}  # reason`;
    const result = await scan({ "core/tests/t.rs": OFFENDER, ...withAllowlist([entry, entry]) });
    assert.equal(result.status, 1);
    assert.deepEqual(result.lines, [`${ALLOWLIST}:4: stale-allowlist: core/tests/t.rs:${OFFENDER_LINE}`]);
  });

  test("an entry whose line is unchanged on the base is still valid", async () => {
    const entry = `core/tests/t.rs:${OFFENDER_LINE}  # reason`;
    const result = await scan({ "core/tests/other.rs": "fn x() {}\n", ...withAllowlist([entry]) }, { "core/tests/t.rs": OFFENDER });
    assert.equal(result.status, 0, result.lines.join("\n"));
  });

  test("the entry-count header is required and must match", async () => {
    const entry = `core/tests/t.rs:${OFFENDER_LINE}  # reason`;
    const wrong = await scan({ "core/tests/t.rs": OFFENDER, ...withAllowlist([entry], 2) });
    assert.deepEqual(wrong.lines, [`${ALLOWLIST}:1: allowlist: first line must be \`# entries: 1\``]);
    const missing = await scan({ "core/tests/t.rs": OFFENDER, [ALLOWLIST]: `# note\n${entry}\n` });
    assert.equal(missing.status, 1);
    assert.match(missing.lines[0], /first line must be `# entries: 1`/);
    assert.equal((await scan({ [ALLOWLIST]: "# entries: 0\n" })).status, 0);
  });

  test("an allowlist checked out with CRLF line endings is read like one with LF", async () => {
    const entry = `core/tests/t.rs:${OFFENDER_LINE}  # reason`;
    const crlf = (files) => Object.fromEntries(Object.entries(files).map(([file, text]) => [file, text.replaceAll("\n", "\r\n")]));
    const accepted = await scan({ "core/tests/t.rs": OFFENDER, ...crlf(withAllowlist([entry])) });
    assert.equal(accepted.status, 0, accepted.lines.join("\n"));
    const wrong = await scan({ "core/tests/t.rs": OFFENDER, ...crlf(withAllowlist([entry], 2)) });
    assert.deepEqual(wrong.lines, [`${ALLOWLIST}:1: allowlist: first line must be \`# entries: 1\``]);
  });

  test("an entry without a reason or without a path is refused", async () => {
    const noReason = await scan({ "core/tests/t.rs": OFFENDER, [ALLOWLIST]: `# entries: 0\ncore/tests/t.rs:${OFFENDER_LINE}\n` });
    assert.equal(noReason.status, 1);
    assert.ok(noReason.lines.includes(`${ALLOWLIST}:2: allowlist: entry needs \`path:snippet  # reason\``));
    const noPath = await scan({ [ALLOWLIST]: "# entries: 0\nno colon here  # reason\n" });
    assert.ok(noPath.lines.includes(`${ALLOWLIST}:2: allowlist: entry needs \`path:snippet  # reason\``));
  });

  test("an allowlist entry still resolves in --staged mode", async () => {
    const entry = `core/tests/t.rs:${OFFENDER_LINE}  # reason`;
    const result = await scan({ "core/tests/t.rs": "fn x() {}\n", ...withAllowlist([entry]) }, {}, ["--staged"]);
    assert.equal(result.status, 1);
    assert.match(result.lines[0], /stale-allowlist/);
    write(result.repo, { "core/tests/t.rs": OFFENDER });
    await git(result.repo, ["add", "-A"]);
    const staged = spawnSync(process.execPath, [SCRIPT, "--staged"], { cwd: result.repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.equal(staged.status, 0, staged.stdout);
  });
});
