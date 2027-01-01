import assert from "node:assert/strict";
import { test } from "node:test";
import { EXPLAINED, classify, decodeTest } from "./corpus/wpt-webvtt.mjs";

test("a .test file is decoded with its escapes and its expected cue count", () => {
  const source = "title\n<link>\n\nassert_equals(cues.length, 2, cues);\n\n===\nWEBVTT\\r\\\n\\r\\\nid\\n\\x00\\f\\t\\\\x\n";
  const { cues, vtt } = decodeTest(source);
  assert.equal(cues, 2);
  assert.equal(vtt, "WEBVTT\r\rid\n\0\f\t\\x\n");
});

test("a .test file without a cue count asserts nothing about it", () => {
  assert.equal(decodeTest("t\n\nassert_equals(document.styleSheets.length, 0);\n\n===\nWEBVTT\n").cues, null);
  assert.throws(() => decodeTest("no separator"), /no === line/);
});

test("a difference must be explained, and an explanation must still apply", () => {
  const same = { name: "ids", signature: false, expected: 5, cues: 5, crashed: false };
  const refused = { name: "arrows", signature: false, expected: 6, cues: null, crashed: false };
  assert.deepEqual(classify([same, refused], { arrows: "why" }), []);
  assert.match(classify([same, refused], {})[0], /arrows: unexplained difference/);
  assert.match(classify([same, refused], { arrows: "why", ids: "stale" })[0], /ids: listed as different but no longer differs/);
  assert.match(classify([same], { arrows: "why" })[0], /arrows: listed as different but not in the corpus/);
});

test("a signature test must be refused and a crash is always a problem", () => {
  const accepted = { name: "signature-x.vtt", signature: true, expected: null, cues: 1, crashed: false };
  const refused = { ...accepted, cues: null };
  assert.match(classify([accepted], {})[0], /unexplained difference/);
  assert.deepEqual(classify([refused], {}), []);
  assert.match(classify([{ ...refused, crashed: true }], {})[0], /signal, timed out or panicked/);
});

test("every explanation names the browser behaviour it differs from", () => {
  for (const [name, reason] of Object.entries(EXPLAINED)) assert.match(reason, /refused/, name);
});
