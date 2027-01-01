import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), "api-surface.mjs");

function item(id, name, inner, extra = {}) {
  return { id, crate_id: 0, name, visibility: "public", attrs: [], inner, ...extra };
}

function fixture() {
  const index = {
    0: item(0, "iqleb_core", { module: { items: [1, 2, 3, 4] } }),
    1: item(1, "convert", { function: { sig: { inputs: [["options", { resolved_path: { path: "Options", id: 5 } }]], output: null } } }),
    2: item(2, "helper", { function: { sig: { inputs: [], output: null } } }, { attrs: [{ other: "#[doc(hidden)]" }] }),
    3: item(3, null, { use: { source: "inner::Options", name: "Options", id: 5, is_glob: false } }),
    4: item(4, "private_one", { function: { sig: { inputs: [], output: null } } }, { visibility: "crate" }),
    5: item(5, "Options", { struct: { kind: { plain: { fields: [6, 7] } }, impls: [] } }),
    6: item(6, "to", { struct_field: { resolved_path: { path: "Format", id: 8 } } }),
    7: item(7, "secret", { struct_field: { primitive: "u8" } }, { visibility: "default" }),
    8: item(8, "Format", { enum: { variants: [], impls: [] } }),
  };
  return { root: 0, index, paths: {}, format_version: 57 };
}

function run(args, doc, readBack) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "api-surface-"));
  const file = path.join(dir, "doc.json");
  fs.writeFileSync(file, JSON.stringify(doc));
  const result = spawnSync("node", [SCRIPT, file, ...args(dir)], { encoding: "utf8", input: "" });
  if (readBack) result.written = fs.readFileSync(path.join(dir, readBack), "utf8");
  fs.rmSync(dir, { recursive: true, force: true });
  return result;
}

test("lists public paths with kind, hidden flag and public members only", () => {
  const result = run(() => [], fixture());
  assert.equal(result.status, 0, result.stderr);
  const lines = result.stdout.trim().split("\n");
  assert.equal(lines[0], "# rustdoc JSON format_version 57, toolchain not recorded");
  const rows = lines.slice(2).map((line) => line.split("\t"));
  const byPath = Object.fromEntries(rows.map((row) => [row[0], row]));
  assert.deepEqual(Object.keys(byPath).sort(), ["iqleb_core::Options", "iqleb_core::convert", "iqleb_core::helper"]);
  assert.equal(byPath["iqleb_core::helper"][3], "doc-hidden");
  assert.equal(byPath["iqleb_core::convert"][3], "-");
  assert.equal(byPath["iqleb_core::Options"][6], "to");
  assert.deepEqual(byPath["iqleb_core::convert"].slice(6), ["-", "-"]);
  assert.equal(byPath["iqleb_core::Options"][2], "untagged");
});

test("copies tags and computes the closure of keep-tagged items", () => {
  const doc = fixture();
  const listed = run(() => [], doc).stdout;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "api-surface-tags-"));
  const tags = path.join(dir, "tags.tsv");
  fs.writeFileSync(tags, listed.replace("iqleb_core::convert\tfunction\tuntagged", "iqleb_core::convert\tfunction\tkeep"));
  const tagged = run(() => ["--tags", tags], doc).stdout;
  assert.match(tagged, /iqleb_core::convert\tfunction\tkeep/);
  const closure = run(() => ["--tags", tags, "--closure"], doc).stdout;
  assert.match(closure, /keep-tagged paths: 1/);
  assert.match(closure, /iqleb_core::Options\tiqleb_core::convert/);
  assert.match(closure, /\(not nameable\)/);
  fs.rmSync(dir, { recursive: true, force: true });
});

test("--out may overwrite the --tags file and keeps its tags", () => {
  const doc = fixture();
  const result = run((dir) => {
    const list = path.join(dir, "list.tsv");
    fs.writeFileSync(list, "iqleb_core::convert\tfunction\tkeep\n");
    return ["--tags", list, "--toolchain", "rustc 9.9.9", "--out", list];
  }, doc, "list.tsv");
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, "");
  assert.match(result.written, /^# rustdoc JSON format_version 57, rustc 9\.9\.9\npath\tkind\ttag/);
  assert.match(result.written, /iqleb_core::convert\tfunction\tkeep/);
  assert.match(result.written, /iqleb_core::helper\tfunction\tuntagged/);
  assert.ok(result.written.endsWith("\n"));
});

test("--check passes on the generated list, fails on drift and refuses another format version", () => {
  const doc = fixture();
  const listed = run(() => ["--toolchain", "rustc 9.9.9"], doc).stdout;
  const check = (text, input) =>
    run((dir) => {
      const list = path.join(dir, "list.tsv");
      fs.writeFileSync(list, text);
      return ["--check", list];
    }, input);
  const same = check(listed, doc);
  assert.equal(same.status, 0, same.stderr);
  assert.match(same.stdout, /api-surface: ok \(3 paths\)/);
  const tagged = check(listed.replace("convert\tfunction\tuntagged", "convert\tfunction\tkeep"), doc);
  assert.equal(tagged.status, 0, tagged.stderr);
  const grown = fixture();
  grown.index[0].inner.module.items.push(9);
  grown.index[9] = item(9, "added", { function: { sig: { inputs: [], output: null } } });
  const drift = check(listed, grown);
  assert.equal(drift.status, 1);
  assert.match(drift.stdout, /^\+ iqleb_core::added\tfunction\tuntagged/m);
  const removed = check(listed, { ...doc, index: { ...doc.index, 2: undefined } });
  assert.equal(removed.status, 1);
  assert.match(removed.stdout, /^- iqleb_core::helper\t/m);
  const other = check(listed, { ...doc, format_version: 58 });
  assert.equal(other.status, 3);
  assert.match(other.stderr, /format_version 58; regenerate/);
});

test("refuses a missing input path and --preview without --check", () => {
  const result = spawnSync("node", [SCRIPT], { encoding: "utf8", input: "" });
  assert.equal(result.status, 2);
  assert.match(result.stderr, /usage:/);
  const alone = run((dir) => ["--preview", path.join(dir, "doc.json")], fixture());
  assert.equal(alone.status, 2);
  assert.match(alone.stderr, /usage:/);
});

function impl(id, trait, extra = {}) {
  return item(id, null, { impl: { is_synthetic: false, blanket_impl: null, trait: trait && { path: trait }, items: [], ...extra } });
}

function reexportFixture() {
  const index = {
    0: item(0, "iqleb_core", { module: { items: [1, 2, 3, 4] } }),
    1: item(1, "zeta", { function: { sig: { inputs: [], output: null } } }, { attrs: [{ other: "#[attr = CfgTrace([NameValue { name: \"feature\" }])]" }] }),
    2: item(2, null, { use: { source: "inner::Plan", name: "Plan", id: 5, is_glob: false } }),
    3: item(3, null, { use: { source: "inner::prelude", name: "prelude", id: null, is_glob: true } }),
    4: item(4, "alpha", { function: { sig: { inputs: [], output: null } } }),
    5: item(5, "Plan", { struct: { kind: { plain: { fields: [] } }, impls: [6, 7, 8, 9] } }, { attrs: [{ other: "#[doc(hidden)]" }, { other: "#[attr = CfgTrace([NameValue { name: \"feature\" }])]" }] }),
    6: impl(6, "core::fmt::Debug"),
    7: impl(7, "core::marker::Send", { is_synthetic: true }),
    8: impl(8, "core::convert::From", { blanket_impl: { generic: "T" } }),
    9: impl(9, null),
  };
  return { root: 0, index, paths: {}, format_version: 57 };
}

test("rows are sorted by path and carry cfg, re-export, glob and trait facts", () => {
  const rows = run(() => [], reexportFixture()).stdout.trim().split("\n").slice(2).map((line) => line.split("\t"));
  assert.deepEqual(rows, [
    ["iqleb_core::*", "glob-reexport", "untagged", "-", "-", "inner::prelude", "-", "-"],
    ["iqleb_core::Plan", "struct", "untagged", "doc-hidden", "cfg", "inner::Plan", "-", "Debug"],
    ["iqleb_core::alpha", "function", "untagged", "-", "-", "defined", "-", "-"],
    ["iqleb_core::zeta", "function", "untagged", "-", "cfg", "defined", "-", "-"],
  ]);
});

test("the closure skips the standard library and re-exports already tagged keep", () => {
  const doc = fixture();
  doc.index[1].inner.function.sig.output = { resolved_path: { path: "PathBuf", id: 20 } };
  doc.index[1].inner.function.sig.inputs.push(["other", { resolved_path: { path: "Thing", id: 21 } }]);
  doc.index[1].inner.function.sig.inputs.push(["loose", { resolved_path: { path: "Loose", id: 22 } }]);
  doc.index[0].inner.module.items.push(9);
  doc.index[9] = item(9, null, { use: { source: "other_crate::Thing", name: "Thing", id: 21, is_glob: false } });
  doc.paths = {
    20: { path: ["std", "path", "PathBuf"], kind: "struct" },
    21: { path: ["other_crate", "Thing"], kind: "struct" },
    22: { path: ["other_crate", "Loose"], kind: "struct" },
  };
  const listed = run(() => [], doc).stdout;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "api-surface-closure-"));
  const tags = path.join(dir, "tags.tsv");
  fs.writeFileSync(tags, listed.replace("convert\tfunction\tuntagged", "convert\tfunction\tkeep").replace("Options\tstruct\tuntagged", "Options\tstruct\tkeep").replace("Thing\tstruct\tuntagged", "Thing\tstruct\tkeep"));
  const closure = run(() => ["--tags", tags, "--closure"], doc).stdout;
  fs.rmSync(dir, { recursive: true, force: true });
  assert.equal(closure, "keep-tagged paths: 3\n8 (not nameable)\tiqleb_core::Options\nother_crate::Loose (not nameable)\tiqleb_core::convert\n");
});

test("--preview compares the default-features surface with the keep-tagged paths", () => {
  const full = fixture();
  const listed = run(() => ["--toolchain", "rustc 9.9.9"], full).stdout;
  const kept = listed.replace("convert\tfunction\tuntagged", "convert\tfunction\tkeep").replace("Options\tstruct\tuntagged", "Options\tstruct\tkeep");
  const check = (text, previewDoc) =>
    run((dir) => {
      const list = path.join(dir, "list.tsv");
      const preview = path.join(dir, "preview.json");
      fs.writeFileSync(list, text);
      fs.writeFileSync(preview, JSON.stringify(previewDoc));
      return ["--check", list, "--preview", preview];
    }, full);
  const narrow = fixture();
  narrow.index[0].inner.module.items = [1, 3];

  const same = check(kept, narrow);
  assert.equal(same.status, 0, same.stderr);
  assert.match(same.stdout, /api-surface: ok \(3 paths, 2 with default features\)/);

  const exposed = check(kept, full);
  assert.equal(exposed.status, 1);
  assert.equal(exposed.stdout, "+ iqleb_core::helper is reachable with default features and is not tagged keep\n");
  assert.match(exposed.stderr, /default-features surface differs/);

  const gated = fixture();
  gated.index[0].inner.module.items = [1];
  const missing = check(kept, gated);
  assert.equal(missing.status, 1);
  assert.equal(missing.stdout, "- iqleb_core::Options is tagged keep and is not reachable with default features\n");

  const both = check(kept.split("\n").filter((line) => !line.startsWith("iqleb_core::helper")).join("\n"), gated);
  assert.equal(both.status, 1);
  assert.match(both.stdout, /^\+ iqleb_core::helper\tfunction\tuntagged/m);
  assert.match(both.stdout, /^- iqleb_core::Options is tagged keep/m);

  const other = check(kept, { ...narrow, format_version: 58 });
  assert.equal(other.status, 3);
  assert.match(other.stderr, /format_version 58 and .* has 57/);
});
