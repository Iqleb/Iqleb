import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { EXIT, classify, format, scan } from "./frontend-audit.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "frontend-audit.mjs");
const clean = { status: 0, stdout: JSON.stringify({ advisories: {}, metadata: { vulnerabilities: { info: 0, low: 0, moderate: 0, high: 0, critical: 0 } } }), stderr: "" };
const dirty = {
  status: 1,
  stdout: JSON.stringify({
    advisories: { 7: { github_advisory_id: "GHSA-aaaa-bbbb-cccc", module_name: "undici", severity: "high", vulnerable_versions: "<8.10.2", patched_versions: ">=8.10.2", created: "2026-10-01T00:00:00Z", updated: "2026-10-02T00:00:00Z", findings: [{ paths: [".>jsdom>undici", ".>jsdom>undici"] }] } },
    metadata: { vulnerabilities: { info: 0, low: 0, moderate: 0, high: 1, critical: 0 } },
  }),
  stderr: "",
};

function fakeRun(audit, calls = []) {
  return (args) => {
    calls.push(args);
    return args[0] === "--version" ? { status: 0, stdout: "10.33.0\n", stderr: "" } : audit;
  };
}

const lockfile = () => {
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "frontend-audit-")), "pnpm-lock.yaml");
  fs.writeFileSync(file, "lock\n");
  return file;
};

test("an empty report is a pass", () => {
  assert.equal(classify(clean).verdict, "PASS");
});

test("a report with advisories fails and keeps their timestamps and paths", () => {
  const result = classify(dirty);
  assert.equal(result.verdict, "FAIL");
  assert.deepEqual(result.advisories[0].paths, [".>jsdom>undici"]);
  assert.equal(result.advisories[0].published, "2026-10-01T00:00:00Z");
  assert.equal(result.advisories[0].updated, "2026-10-02T00:00:00Z");
});

test("a count above zero fails even when the advisory map is empty", () => {
  const output = { status: 1, stdout: JSON.stringify({ advisories: {}, metadata: { vulnerabilities: { low: 1 } } }), stderr: "" };
  assert.equal(classify(output).verdict, "FAIL");
});

test("registry and network errors are a skip, never a pass", () => {
  const registry = { status: 1, stdout: JSON.stringify({ error: { code: "ERR_PNPM_AUDIT_BAD_RESPONSE", message: "The audit endpoint responded with 503" } }), stderr: "" };
  const network = { status: 1, stdout: "", stderr: "ERR_PNPM_FETCH_503 getaddrinfo ENOTFOUND registry.npmjs.org\n" };
  const garbage = { status: 0, stdout: "{}", stderr: "" };
  for (const output of [registry, network, garbage]) assert.equal(classify(output).verdict, "SKIP");
});

test("an exit zero with unreadable output is a skip", () => {
  assert.equal(classify({ status: 0, stdout: "not json", stderr: "" }).verdict, "SKIP");
});

test("scope prod passes --prod and scope all does not", () => {
  const prodCalls = [];
  const allCalls = [];
  scan({ scope: "prod", run: fakeRun(clean, prodCalls), lockfile: lockfile() });
  scan({ scope: "all", run: fakeRun(clean, allCalls), lockfile: lockfile() });
  assert.deepEqual(prodCalls.at(-1), ["audit", "--prod", "--json"]);
  assert.deepEqual(allCalls.at(-1), ["audit", "--json"]);
});

test("a missing pnpm is a skip", () => {
  const run = () => ({ status: null, stdout: "", stderr: "spawn pnpm ENOENT" });
  const result = scan({ scope: "prod", run, lockfile: lockfile() });
  assert.equal(result.verdict, "SKIP");
  assert.equal(result.pnpmVersion, "unavailable");
});

test("the report names the pnpm version, lockfile hash and scan time", () => {
  const result = scan({ scope: "prod", run: fakeRun(dirty), lockfile: lockfile(), now: () => new Date("2026-11-05T12:00:00Z") });
  const text = format(result);
  assert.match(text, /^pnpm: 10\.33\.0$/m);
  assert.match(text, /^pnpm-lock\.yaml sha256: [0-9a-f]{64}$/m);
  assert.match(text, /^scanned at \(UTC\): 2026-11-05T12:00:00\.000Z$/m);
  assert.match(text, /^advisory GHSA-aaaa-bbbb-cccc undici high .* via \.>jsdom>undici$/m);
  assert.match(text, /^FAIL: 1 vulnerabilities$/m);
});

test("exit codes keep a skip distinct from a pass", () => {
  assert.deepEqual(EXIT, { PASS: 0, FAIL: 1, SKIP: 3 });
});

test("an unknown scope is a usage error", () => {
  const result = spawnSync(process.execPath, [SCRIPT, "--scope", "dev"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 2);
});
