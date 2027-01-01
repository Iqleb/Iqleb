import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { generatedFileSources } from "../../.agents/policy/changed-files.mjs";
import { RUSTFMT_EDITION, requireSafeSourceInclusions } from "./comment-only.mjs";
import { DECLARED_INPUTS, INTEGRITY, PRODUCT, RUN_ALL, selectNodeSuites, trackedFiles } from "./node-suites.mjs";

const ROOT = path.resolve(import.meta.dirname, "../..");
const git = (...args) => execFileSync("git", args, { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28, windowsHide: true }).trim();

test("formats with the edition and rustfmt configuration that cargo fmt uses", () => {
  for (const manifest of git("ls-files", "*Cargo.toml").split("\n")) {
    const source = fs.readFileSync(path.join(ROOT, manifest), "utf8");
    assert.match(source, new RegExp(`^edition(?:\\.workspace = true| = "${RUSTFMT_EDITION}")$`, "m"), manifest);
  }
  assert.equal(git("ls-files", "*rustfmt.toml"), "", "the classifier forces LF output and reads rustfmt config from the root");
});

test("the repository's own source inclusions keep the comment-only route open", () => {
  assert.doesNotThrow(() => requireSafeSourceInclusions(ROOT, [git("rev-parse", "HEAD")], []));
});

test("the repository allowlist is well formed", () => {
  const result = spawnSync(process.execPath, [path.join(ROOT, "scripts/ci/test-hygiene.mjs"), "--base", "HEAD"], { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 0, result.stdout + result.stderr);
});

test("the real integrity list, declarations and product folders all exist", () => {
  const files = trackedFiles();
  const suites = files.filter((file) => file.endsWith(".test.mjs"));
  for (const suite of [...INTEGRITY, ...Object.keys(DECLARED_INPUTS)]) assert.ok(suites.includes(suite), suite);
  for (const pattern of [...PRODUCT, ...RUN_ALL, ...Object.values(DECLARED_INPUTS).flat()]) {
    assert.ok(files.some((file) => (pattern.startsWith("*") ? file.endsWith(pattern.slice(1)) : file.startsWith(pattern))), pattern);
  }
});

test("the real tree keeps a Rust or frontend change off the slow suites and a shared helper on all its users", () => {
  for (const file of ["core/src/read/csv.rs", "src/App.tsx"]) assert.deepEqual(selectNodeSuites([file]).suites, INTEGRITY, file);
  const { suites } = selectNodeSuites([".agents/policy/changed-files.mjs"]);
  for (const suite of ["locked-tests", "staged-guard", "protected-paths", "comment-gates", "conflict-markers"]) assert.ok(suites.includes(`scripts/ci/${suite}.test.mjs`), suite);
});

const runs = (command, ...args) => spawnSync(command, args, { stdio: "ignore", windowsHide: true }).status === 0;

test("the hosted benchmark report lists a job that never started and fails when jq fails", { skip: process.platform === "win32" || !runs("jq", "--version") }, () => {
  const lines = fs.readFileSync(path.join(ROOT, ".github/workflows/benchmark-hosted.yml"), "utf8").split("\n");
  const from = lines.findIndex((line, index) => index > lines.indexOf("      - name: Time every job and step") && line === "        run: |") + 1;
  const to = lines.findIndex((line, index) => index > from && /^ {0,9}\S/.test(line));
  const script = lines.slice(from, to).map((line) => line.slice(10)).join("\n");
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "bench-report-"));
  try {
    const write = (name, text) => fs.writeFileSync(path.join(dir, name), text, { mode: 0o755 });
    const report = (jobs) => {
      write("jobs-api.json", JSON.stringify(jobs));
      return spawnSync("bash", ["-e", "script.sh"], { cwd: dir, encoding: "utf8", env: { ...process.env, PATH: `${dir}${path.delimiter}${process.env.PATH}`, GH_REPO: "o/r", GITHUB_RUN_ID: "1", GITHUB_RUN_ATTEMPT: "1", GITHUB_STEP_SUMMARY: path.join(dir, "summary.md") } });
    };
    write("script.sh", script);
    write("gh", "#!/bin/sh\ncase \"$2\" in */jobs*) cat jobs-api.json ;; *) echo '{\"run_started_at\":\"2026-12-22T10:00:00Z\",\"run_attempt\":1}' ;; esac\n");
    const job = { name: "Warm", labels: ["ubuntu-latest"], status: "completed", conclusion: "success", created_at: "2026-12-22T10:00:00Z", started_at: "2026-12-22T10:00:10Z", completed_at: "2026-12-22T10:01:20Z", steps: [{ name: "Build", conclusion: "success", started_at: "2026-12-22T10:00:10Z", completed_at: "2026-12-22T10:01:10Z" }] };
    const { status, stdout, stderr } = report({ jobs: [{ ...job, name: "Never started", labels: [], conclusion: "cancelled", started_at: null, steps: [] }, job] });
    assert.equal(status, 0, stderr);
    assert.match(stdout, /^\| Never started \|  \| cancelled \| null \| null \| null \|$/m);
    assert.match(stdout, /^\| Warm \| ubuntu-latest \| success \| 10 \| 70 \| 2 \|$/m);
    assert.match(stdout, /^\| Warm \| Build \| 60 \|$/m);
    assert.notEqual(report({ jobs: [{ ...job, started_at: "not a time" }] }).status, 0);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("every type and constant the contract names is defined in one of its listed sources", () => {
  const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
  const contract = read("src-tauri/src/ipc_contract.rs");
  const imported = [...contract.matchAll(/^use (?:iqleb_core|iqleb_formats|crate)::([^;]+);/gm)].flatMap(([, names]) => names.match(/\b[A-Z]\w+/g) ?? []);
  const inline = [...contract.matchAll(/\biqleb_core::([A-Z][A-Z_]+)\b/g)].map(([, name]) => name);
  const names = new Set([...imported, ...inline]);
  assert.ok(names.size > 90, String(names.size));
  const sources = generatedFileSources("src/ipc.generated.ts");
  const files = git("ls-files", "core/src/*.rs", "core-formats/src/*.rs", "iqleb-image/src/*.rs", "src-tauri/src/*.rs").split("\n");
  const listed = files.filter((file) => sources.some((source) => (source.endsWith("/") ? file.startsWith(source) : file === source)));
  const defined = listed.map(read).join("\n");
  const reexports = read("core/src/convert.rs");
  const original = (name) => new RegExp(`\\b(\\w+) as ${name}\\b`).exec(reexports)?.[1] ?? name;
  const missing = [...names].filter((name) => !new RegExp(`^\\s*pub(?:\\([^)]*\\))? (?:struct|enum|const|static) ${original(name)}\\b`, "m").test(defined));
  assert.deepEqual(missing, [], "add the file that defines each name to GENERATED_FILE_SOURCES in .agents/policy/changed-files.mjs");
});
