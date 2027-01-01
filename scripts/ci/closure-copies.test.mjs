import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { EXIT, bare, check, count, crateOf, main, namesClosureOf, nmSymbols } from "./closure-copies.mjs";

const CLOSURE = "integration::csv::writes_rows::{closure#0}";
const COPIES = [
  `iqleb_core::convert::entry::convert::<${CLOSURE}>`,
  "iqleb_core::convert::entry::convert::<integration::json::reads::{closure#1}>",
  `iqleb_core::convert::guarded::convert_guarded::<${CLOSURE}>::{closure#5}`,
  `<iqleb_core::convert::resources::ResourceArbiter>::progress::<iqleb_core::progress::Progress, ${CLOSURE}>`,
  `<iqleb_core::write::Sink<&mut ${CLOSURE}> as std::io::Write>::write`,
];
const OTHERS = [
  "iqleb_core::read::csv::sniff",
  "iqleb_core::convert::entry::convert::<iqleb_core::convert::scan::declared::{closure#0}>",
  `<bool>::then::<alloc::string::String, ${CLOSURE}>`,
  `core::ptr::drop_in_place::<${CLOSURE}>`,
  CLOSURE,
];

function scratch(t, name, bytes) {
  const dir = mkdtempSync(path.join(os.tmpdir(), "closure-copies-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, name);
  writeFileSync(file, bytes);
  return file;
}

function sink() {
  let text = "";
  return { out: { write: (chunk) => (text += chunk) }, text: () => text };
}

function listing(names, seen = []) {
  return async function* (binary) {
    seen.push(binary);
    yield* names;
  };
}

async function collect(iterable) {
  const items = [];
  for await (const item of iterable) items.push(item);
  return items;
}

test("bare drops generic arguments and keeps the path, its closures and qualified self types", () => {
  assert.equal(bare(COPIES[0]), "iqleb_core::convert::entry::convert");
  assert.equal(bare(COPIES[2]), "iqleb_core::convert::guarded::convert_guarded::{closure#5}");
  assert.equal(bare(COPIES[3]), "<iqleb_core::convert::resources::ResourceArbiter>::progress");
  assert.equal(bare(COPIES[4]), "<iqleb_core::write::Sink as std::io::Write>::write");
  assert.equal(bare("<[iqleb_core::model::Page]>::sort_by_key::<u32, F>"), "<[iqleb_core::model::Page]>::sort_by_key");
  assert.equal(bare("iqleb_core::batch::run::<fn(u8) -> u8, A<B<C>>>::{closure#1}"), "iqleb_core::batch::run::{closure#1}");
  assert.equal(bare("iqleb_core::write::Rows<T>::push"), "iqleb_core::write::Rows::push");
  assert.equal(bare("iqleb_core::open::<A"), "iqleb_core::open");
});

test("a closure of the test crate is found at any depth, after generic arguments of its parent", () => {
  assert.equal(namesClosureOf(COPIES[0], "integration"), true);
  assert.equal(namesClosureOf(`iqleb_core::a::<integration::single_pass::check<${CLOSURE}>::{closure#0}>`, "integration"), true);
  assert.equal(namesClosureOf("iqleb_core::a::<integration::support::run<u8, fn() -> u8>::{closure#2}>", "integration"), true);
  assert.equal(namesClosureOf("iqleb_core::a::<integration::{closure#0}>", "integration"), true);
  assert.equal(namesClosureOf("iqleb_core::a::<integration::a::{closure#0}::{closure#13}>", "integration"), true);
  assert.equal(namesClosureOf("integration::a::{closure#0}", "integration"), true);
  assert.equal(namesClosureOf("iqleb_core::a::<&integration::support::Recorder, integration::a::{closure#0}>", "integration"), true);
});

test("only a closure rooted at the test crate counts", () => {
  for (const name of [
    "iqleb_core::a::<integration::support::Recorder>",
    "iqleb_core::a::<integration::support::Recorder>::{closure#0}",
    "iqleb_core::a::<integration::support::Recorder<integration_media::a::{closure#0}>>",
    "iqleb_core::a::<my_integration::a::{closure#0}>",
    "iqleb_core::a::<iqleb_core::integration::a::{closure#0}>",
    "iqleb_core::a::<iqleb_core::convert::scan::declared::{closure#0}>",
    "iqleb_core::a::<integration::a::{closure#x}>",
    "iqleb_core::a::<integration::a::{shim:vtable#0}>",
    "iqleb_core::a::<integration::a::closure#0>",
    "iqleb_core::a::<integration::a::{closure#0}::Helper>",
  ]) {
    assert.equal(namesClosureOf(name, "integration"), false, name);
  }
  assert.equal(namesClosureOf("iqleb_core::a::<integration_media::a::{closure#0}>", "integration_media"), true);
});

test("count keeps one entry per iqleb_core function and counts every iqleb_core symbol", async () => {
  const { core, functions } = await count([...COPIES, ...OTHERS, COPIES[0], COPIES[1]], "integration");
  assert.equal(core, 9);
  assert.deepEqual(functions, [
    "<iqleb_core::convert::resources::ResourceArbiter>::progress",
    "<iqleb_core::write::Sink as std::io::Write>::write",
    "iqleb_core::convert::entry::convert",
    "iqleb_core::convert::guarded::convert_guarded::{closure#5}",
  ]);
  assert.deepEqual(await count(OTHERS, "integration"), { core: 2, functions: [] });
});

test("the crate is the binary name without its cargo hash", () => {
  assert.equal(crateOf("/t/debug/deps/integration-378e757a11a41564"), "integration");
  assert.equal(crateOf("t/integration_media-0123456789abcdef"), "integration_media");
  assert.equal(crateOf("integration_columnar"), "integration_columnar");
  assert.equal(crateOf("/t/integration-0123abc"), "integration-0123abc");
});

test("nm runs demangled over defined symbols and only symbol lines are read", async (t) => {
  const fake = scratch(
    t,
    "nm.mjs",
    [
      'process.stdout.write(`0000000000001000 T args:${process.argv.slice(2).join("|")}\\n`);',
      'process.stdout.write("0000000000002000 t iqleb_core::a::<integration::t::{closure#0}>\\n");',
      'process.stdout.write("                 U undefined_symbol\\n\\n");',
      'process.stdout.write("00000000000030A0 W <iqleb_core::b::C>::d\\n");',
    ].join("\n"),
  );
  assert.deepEqual(await collect(nmSymbols("/t/integration-0123456789abcdef", [process.execPath, fake])), [
    "args:-C|--defined-only|/t/integration-0123456789abcdef",
    "iqleb_core::a::<integration::t::{closure#0}>",
    "<iqleb_core::b::C>::d",
  ]);
});

test("a failing or missing nm is an error that names it", async (t) => {
  const fake = scratch(t, "nm.mjs", 'process.stderr.write("nm: bad: file format not recognized\\nmore\\n"); process.exit(1);');
  await assert.rejects(collect(nmSymbols("/t/bin", [process.execPath, fake])), (error) => {
    assert.match(error.message, / exited with 1: nm: bad: file format not recognized$/);
    return true;
  });
  await assert.rejects(collect(nmSymbols("/t/bin", ["closure-copies-no-such-nm"])), /^Error: cannot run closure-copies-no-such-nm: /);
});

test("a count above the maximum fails and lists the functions; at the maximum it passes", async (t) => {
  const binary = scratch(t, "integration-0123456789abcdef", "\x7fELF");
  const seen = [];
  const above = sink();
  assert.equal(await check(binary, 3, { out: above.out, symbols: listing([...COPIES, ...OTHERS], seen) }), EXIT.FAIL);
  assert.deepEqual(seen, [binary]);
  assert.equal(
    above.text(),
    [
      "  <iqleb_core::convert::resources::ResourceArbiter>::progress",
      "  <iqleb_core::write::Sink as std::io::Write>::write",
      "  iqleb_core::convert::entry::convert",
      "  iqleb_core::convert::guarded::convert_guarded::{closure#5}",
      `closure-copies: FAIL 4 iqleb_core functions instantiated with a closure of integration (max 3) in ${binary}`,
      "",
    ].join("\n"),
  );
  const at = sink();
  assert.equal(await check(binary, 4, { out: at.out, symbols: listing(COPIES) }), EXIT.PASS);
  assert.equal(at.text(), `closure-copies: PASS 4 iqleb_core functions instantiated with a closure of integration (max 4) in ${binary}\n`);
});

test("a binary with no iqleb_core symbol fails, even under the maximum", async (t) => {
  const binary = scratch(t, "integration-0123456789abcdef", "\x7fELF");
  for (const names of [[], [CLOSURE, `core::ptr::drop_in_place::<${CLOSURE}>`]]) {
    const s = sink();
    assert.equal(await check(binary, 10, { out: s.out, symbols: listing(names) }), EXIT.FAIL);
    assert.equal(s.text(), `closure-copies: FAIL no iqleb_core symbol in ${binary}; pass an iqleb-core test binary that keeps its symbols\n`);
  }
});

test("a Windows executable is a skip that says why and lists no symbols", async (t) => {
  const binary = scratch(t, "integration-0123456789abcdef.exe", "MZ\x90\x00");
  const s = sink();
  const seen = [];
  assert.equal(await check(binary, 0, { out: s.out, symbols: listing(COPIES, seen) }), EXIT.SKIP);
  assert.equal(EXIT.SKIP, 3);
  assert.deepEqual(seen, []);
  assert.equal(
    s.text(),
    `closure-copies: SKIP ${binary} is a Windows executable without symbol names (they are in its PDB, which this check does not read); run it on a Linux build\n`,
  );
  const short = scratch(t, "integration-0123456789abcdef", "M");
  assert.equal(await check(short, 10, { out: sink().out, symbols: listing(COPIES) }), EXIT.PASS);
});

test("an unreadable binary or a failing symbol listing fails with its message", async (t) => {
  const missing = sink();
  assert.equal(await check(path.join(os.tmpdir(), "closure-copies-missing", "integration"), 10, { out: missing.out, symbols: listing(COPIES) }), EXIT.FAIL);
  assert.match(missing.text(), /^closure-copies: FAIL ENOENT/);
  const binary = scratch(t, "integration-0123456789abcdef", "\x7fELF");
  const failing = sink();
  const symbols = async function* () {
    yield COPIES[0];
    throw new Error("nm exited with 1: truncated");
  };
  assert.equal(await check(binary, 10, { out: failing.out, symbols }), EXIT.FAIL);
  assert.equal(failing.text(), "closure-copies: FAIL nm exited with 1: truncated\n");
});

test("main checks the named binary against --max and prints the usage on a usage error", async (t) => {
  const binary = scratch(t, "integration-0123456789abcdef", "\x7fELF");
  const s = sink();
  assert.equal(await main(["--binary", binary, "--max", "4"], { out: s.out, symbols: listing(COPIES) }), EXIT.PASS);
  assert.match(s.text(), /\(max 4\)/);
  const over = sink();
  assert.equal(await main(["--max", "3", "--binary", binary], { out: over.out, symbols: listing(COPIES) }), EXIT.FAIL);
  for (const argv of [[], ["--binary", "b"], ["--max", "1"], ["--binary", "b", "--max", "x"], ["--binary", "b", "--max=-1"], ["--binary", "b", "--max", "1x"], ["--binary", "b", "--max", "1", "--other"], ["--binary", "b", "--max", "1", "extra"]]) {
    const s = sink();
    assert.equal(await main(argv, { out: s.out, symbols: listing(COPIES) }), 2, argv.join(" "));
    assert.match(s.text(), /^usage: node scripts\/ci\/closure-copies\.mjs --binary <test executable> --max <count>\n/);
  }
});
