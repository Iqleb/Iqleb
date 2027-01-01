import assert from "node:assert/strict";
import { test } from "node:test";
import { CLASSES, casesFor, classify, compareExpected, digestOf, firstFailure, isCrash, normalise, observe, renderReport, singleRecord, summarise } from "./corpus/runner.mjs";

const run = (over = {}) => ({ exit: 0, signal: null, timedOut: false, stdout: "", stderr: "", files: new Map(), ...over });
const seen = (over = {}) => observe(run(over));

test("identical runs are same", () => {
  assert.equal(classify(seen(), seen()), "same");
});

test("a differing exit code is exit code changed even when messages differ too", () => {
  assert.equal(classify(seen({ exit: 0 }), seen({ exit: 1, stderr: "boom" })), "exit code changed");
});

test("same exit code with a different stderr line is message changed", () => {
  assert.equal(classify(seen({ exit: 1, stderr: "a" }), seen({ exit: 1, stderr: "b" })), "message changed");
});

test("same exit code with a different error kind is message changed", () => {
  const failed = (kind) => run({ exit: 1, stdout: JSON.stringify({ results: [{ status: "failed", error: "x", errorKind: kind }] }) });
  assert.equal(classify(observe(failed("a")), observe(failed("b"))), "message changed");
});

test("same exit and message with different output files or stdout is output changed", () => {
  assert.equal(classify(seen({ files: new Map([["o.csv", "1"]]) }), seen({ files: new Map([["o.csv", "2"]]) })), "output changed");
  assert.equal(classify(seen({ files: new Map([["o.csv", "1"]]) }), seen()), "output changed");
  assert.equal(classify(seen({ stdout: "a" }), seen({ stdout: "b" })), "output changed");
});

test("a signal, a timeout, exit 101 or a panic on either side is crash or timeout", () => {
  assert.equal(classify(seen(), seen({ exit: null, signal: "SIGSEGV" })), "crash or timeout");
  assert.equal(classify(seen({ timedOut: true, exit: null, signal: "SIGKILL" }), seen()), "crash or timeout");
  assert.equal(classify(seen(), seen({ exit: 101 })), "crash or timeout");
  assert.equal(classify(seen({ exit: 1, stderr: "thread 'main' panicked at x" }), seen({ exit: 1, stderr: "thread 'main' panicked at x" })), "crash or timeout");
  assert.equal(isCrash(run({ exit: 1, stderr: "plain refusal" })), false);
});

test("observe names the exit, the first non-empty stderr line and the failing entry", () => {
  assert.equal(seen({ exit: 1, stderr: "\n  first line \nsecond" }).message, "first line");
  const failed = observe(run({ exit: 1, stdout: JSON.stringify({ results: [{ status: "converted" }, { status: "failed", error: "bad", errorKind: "k" }] }) }));
  assert.deepEqual({ kind: failed.kind, message: failed.message }, { kind: "k", message: "bad" });
  assert.equal(seen({ timedOut: true, exit: null }).exit, "timeout");
  assert.equal(seen({ signal: "SIGABRT", exit: null }).exit, "signal SIGABRT");
});

test("a failed entry without an error kind and a kind without a status both count as failures", () => {
  assert.equal(firstFailure(JSON.stringify({ results: [{ status: "failed", error: "refused" }] })).error, "refused");
  assert.equal(firstFailure(JSON.stringify({ results: [{ errorKind: "k", error: "kinded" }] })).error, "kinded");
  assert.equal(observe(run({ exit: 1, stdout: JSON.stringify({ results: [{ status: "failed", error: "refused" }] }) })).message, "refused");
  assert.equal(firstFailure(JSON.stringify({ results: [{ errorKind: "k" }] })).errorKind, "k");
  assert.equal(firstFailure(JSON.stringify({ results: [{ status: "failed" }] })).status, "failed");
  assert.equal(firstFailure(JSON.stringify({ results: [{ status: "converted" }] })), null);
});

test("firstFailure reads arrays and objects and ignores non-JSON", () => {
  assert.equal(firstFailure("not json"), null);
  assert.equal(firstFailure("[]"), null);
  assert.equal(firstFailure(JSON.stringify([{ status: "failed", error: "e" }])).error, "e");
});

test("normalise masks memory figures, paths and line endings", () => {
  assert.equal(normalise("limit is 512 MiB\r\nat /tmp/x/in", [["/tmp/x", "<tmp>"], ["", "never"]]), "limit is <N> MiB\nat <tmp>/in");
  assert.equal(normalise("above the 1.5 GiB safety limit"), "above the <N> safety limit");
});

test("normalise masks the JSON-escaped form of Windows paths", () => {
  const root = String.raw`C:\Temp\corpus-run-example`;
  const stdout = JSON.stringify({ input: `${root}\\in\\a.csv`, output: `${root}\\out\\a.json` });
  const replacements = [[`${root}\\in`, "{in}"], [`${root}\\out`, "{out}"], [root, "<tmp>"]];
  assert.equal(normalise(stdout, replacements), JSON.stringify({ input: "{in}\\a.csv", output: "{out}\\a.json" }));
  assert.equal(normalise(`at ${root}\\x`, replacements), "at <tmp>\\x");
});

test("casesFor builds one convert per allowed target plus inspect, honouring the staged extension", () => {
  const table = { byExtension: new Map([["arrow", ["csv", "json"]]]), compression: new Set() };
  const cases = casesFor(table, { id: "s/d/x.stream", path: "d/x.stream", ext: "arrow", source: "s" });
  assert.deepEqual(cases.map((spec) => spec.id), ["convert|s/d/x.stream|csv", "convert|s/d/x.stream|json", "inspect|s/d/x.stream"]);
  assert.deepEqual(cases[2].args, ["inspect", "{in}", "--json"]);
  assert.deepEqual(cases[0].args, ["convert", "{in}", "--to", "csv", "--output-dir", "{out}", "--json"]);
  assert.deepEqual(casesFor(table, { id: "s/x.bin", path: "x.bin", source: "s" }), []);
});

test("summarise counts every class and the digest depends on every outcome", () => {
  const results = [
    { id: "a", class: "same", base: { exit: 0 }, head: { exit: 0 } },
    { id: "b", class: "exit code changed", base: { exit: 0 }, head: { exit: 1 } },
  ];
  const counts = summarise(results);
  assert.deepEqual(Object.keys(counts), CLASSES);
  assert.equal(counts.same, 1);
  assert.equal(counts["exit code changed"], 1);
  const digest = digestOf(results);
  assert.match(digest, /^[0-9a-f]{64}$/);
  assert.equal(digestOf([...results].reverse()), digest);
  assert.notEqual(digestOf([results[0], { ...results[1], head: { exit: 2 } }]), digest);
  assert.notEqual(digestOf([results[0], { ...results[1], class: "message changed" }]), digest);
});

test("the report lists counts, the digest and only differing cases, worst class first", () => {
  const side = (exit, message = "") => ({ exit, kind: null, message });
  const results = [
    { id: "same-case", class: "same", base: side(0), head: side(0) },
    { id: "msg", class: "message changed", base: side(1, "a|b"), head: side(1, "c") },
    { id: "crash", class: "crash or timeout", base: side(0), head: side("timeout") },
  ];
  const report = renderReport({ results, counts: summarise(results), digest: "d".repeat(64) });
  assert.match(report, /- cases: 3/);
  assert.match(report, /- crash or timeout: 1/);
  assert.match(report, /- digest: d{64}/);
  assert.ok(!report.includes("same-case"));
  assert.ok(report.indexOf("| crash or timeout | crash") < report.indexOf("| message changed | msg"));
  assert.ok(report.includes("a\\|b"));
});

test("compareExpected reports missing cases and each differing field", () => {
  const want = { exit: 1, kind: "k", message: "m" };
  assert.deepEqual(compareExpected({ a: want }, { a: want }), []);
  assert.equal(compareExpected({}, { a: want }).length, 1);
  assert.equal(compareExpected({ a: { ...want, exit: 0 } }, { a: want }).length, 1);
  assert.equal(compareExpected({ a: { ...want, kind: "z" } }, { a: want }).length, 1);
  assert.equal(compareExpected({ a: { ...want, message: "z" } }, { a: want }).length, 1);
});

test("singleRecord keeps only exit, kind and message", () => {
  assert.deepEqual(singleRecord(run({ exit: 1, stderr: "x\ny", stdout: "ignored" })), { exit: 1, kind: null, message: "x" });
});
