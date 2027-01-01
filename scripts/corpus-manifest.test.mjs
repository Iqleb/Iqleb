import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { fetchCorpus, pinDraft } from "./corpus/fetch.mjs";
import { cachePath, defaultCache, entries, insideRepo, rawUrl, readManifest, selectSources, sha256, stagedName, targetsFor, validateManifest } from "./corpus/lib.mjs";

const root = fs.mkdtempSync(path.join(os.tmpdir(), "corpus-manifest-test-"));
after(() => fs.rmSync(root, { recursive: true, force: true }));

const COMMIT = "a".repeat(40);
const FILES = { "data/a.parquet": "alpha", "data/sub/b stream": "beta-long-body", "c.xls": "gamma" };

function remote() {
  const base = path.join(root, `remote-${fs.readdirSync(root).length}`);
  for (const [name, body] of Object.entries(FILES)) {
    const file = path.join(base, "o", "r", COMMIT, ...name.split("/"));
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, body);
  }
  return pathToFileURL(base).href;
}

function manifestFor(files = FILES) {
  return {
    version: 1,
    sources: [{ id: "src", repo: "o/r", commit: COMMIT, license: "MIT", files: Object.entries(files).map(([p, body]) => ({ path: p, size: body.length, sha256: sha256(body) })) }],
  };
}

function cacheDir() {
  return fs.mkdtempSync(path.join(root, "cache-"));
}

test("fetchCorpus downloads, verifies and caches every pinned file", async () => {
  const cache = cacheDir();
  const summary = await fetchCorpus({ manifest: manifestFor(), cache, base: remote() });
  assert.deepEqual({ cached: summary.cached, fetched: summary.fetched, failures: summary.failures }, { cached: 0, fetched: 3, failures: [] });
  assert.equal(fs.readFileSync(path.join(cache, "src", "data", "sub", "b stream"), "utf8"), "beta-long-body");
  const again = await fetchCorpus({ manifest: manifestFor(), cache, base: "file:///nonexistent" });
  assert.deepEqual({ cached: again.cached, fetched: again.fetched }, { cached: 3, fetched: 0 });
});

test("fetchCorpus refuses a hash mismatch and leaves nothing behind", async () => {
  const cache = cacheDir();
  const manifest = manifestFor();
  manifest.sources[0].files[0].sha256 = sha256("other");
  const summary = await fetchCorpus({ manifest, cache, base: remote() });
  assert.equal(summary.failures.length, 1);
  assert.match(summary.failures[0], /src\/c\.xls|src\/data\/a\.parquet/);
  assert.match(summary.failures[0], /differs from pinned/);
  assert.equal(fs.existsSync(path.join(cache, "src", manifest.sources[0].files[0].path)), false);
  assert.equal(fs.existsSync(path.join(cache, "src", `${manifest.sources[0].files[0].path}.part`)), false);
  assert.equal(summary.fetched, 2);
});

test("fetchCorpus replaces a tampered cache file and reports a missing remote", async () => {
  const cache = cacheDir();
  const base = remote();
  await fetchCorpus({ manifest: manifestFor(), cache, base });
  fs.writeFileSync(path.join(cache, "src", "c.xls"), "tampered");
  const repaired = await fetchCorpus({ manifest: manifestFor(), cache, base });
  assert.equal(repaired.fetched, 1);
  assert.equal(fs.readFileSync(path.join(cache, "src", "c.xls"), "utf8"), "gamma");
  const missing = await fetchCorpus({ manifest: manifestFor({ "absent.bin": "x" }), cache: cacheDir(), base });
  assert.match(missing.failures[0], /src\/absent\.bin: download of/);
});

test("verify mode downloads nothing and reports missing and changed files", async () => {
  const cache = cacheDir();
  fs.mkdirSync(path.join(cache, "src"), { recursive: true });
  fs.writeFileSync(path.join(cache, "src", "c.xls"), "wrong");
  const summary = await fetchCorpus({ manifest: manifestFor(), cache, base: "file:///nonexistent", verifyOnly: true });
  assert.equal(summary.fetched, 0);
  assert.deepEqual(summary.failures.map((line) => line.split(":")[0]).sort(), ["src/c.xls", "src/data/a.parquet", "src/data/sub/b stream"]);
});

test("pinDraft hashes each file and drops oversized or missing ones", async () => {
  const base = remote();
  const draft = { sources: [{ id: "src", repo: "o/r", commit: COMMIT, license: "MIT", licenseFile: "LICENSE", maxBytes: 5, files: [{ path: "c.xls" }, { path: "data/a.parquet", ext: "parquet" }, { path: "data/sub/b stream" }, { path: "nope" }] }] };
  const { manifest, dropped } = await pinDraft({ draft, base });
  assert.deepEqual(manifest.sources[0].files.map((file) => file.path), ["c.xls", "data/a.parquet"]);
  assert.equal(manifest.sources[0].files[0].sha256, sha256("gamma"));
  assert.equal(manifest.sources[0].files[1].ext, "parquet");
  assert.equal(manifest.sources[0].licenseUrl, `https://github.com/o/r/blob/${COMMIT}/LICENSE`);
  assert.equal(dropped.length, 2);
  assert.match(dropped.find((line) => line.includes("data/sub")), /exceeds 5/);
  validateManifest(manifest);
});

test("pinDraft fails when two downloads hash differently", async () => {
  let calls = 0;
  const download = async (_url, destination) => fs.writeFileSync(destination, `body ${calls++}`);
  await assert.rejects(pinDraft({ draft: { sources: [{ id: "src", repo: "o/r", commit: COMMIT, license: "MIT", licenseFile: "L", files: [{ path: "x" }] }] }, download }), /hashed differently/);
});

test("validateManifest rejects each malformed field", () => {
  const mutate = (change) => {
    const manifest = structuredClone(manifestFor());
    change(manifest.sources[0], manifest);
    return manifest;
  };
  validateManifest(manifestFor());
  const bad = {
    "short commit": mutate((source) => (source.commit = "abc123")),
    "branch commit": mutate((source) => (source.commit = "main")),
    "missing license": mutate((source) => delete source.license),
    "bad repo": mutate((source) => (source.repo = "justname")),
    "bad id": mutate((source) => (source.id = "Bad_Id")),
    "empty files": mutate((source) => (source.files = [])),
    "bad sha": mutate((source) => (source.files[0].sha256 = "xyz")),
    "uppercase sha": mutate((source) => (source.files[0].sha256 = source.files[0].sha256.toUpperCase())),
    "negative size": mutate((source) => (source.files[0].size = -1)),
    "dotdot path": mutate((source) => (source.files[0].path = "../escape")),
    "absolute path": mutate((source) => (source.files[0].path = "/etc/passwd")),
    "backslash path": mutate((source) => (source.files[0].path = "a\\b")),
    "empty segment": mutate((source) => (source.files[0].path = "a//b")),
    "duplicate path": mutate((source) => source.files.push({ ...source.files[0] })),
    "bad ext": mutate((source) => (source.files[0].ext = ".arrow")),
    "duplicate source": mutate((source, manifest) => manifest.sources.push(structuredClone(source))),
    "wrong version": mutate((_source, manifest) => (manifest.version = 2)),
  };
  for (const [name, manifest] of Object.entries(bad)) assert.throws(() => validateManifest(manifest), /invalid corpus manifest/, name);
});

test("the committed manifest is valid, pinned by full sha and licensed", () => {
  const manifest = readManifest();
  assert.ok(manifest.sources.length >= 10);
  for (const source of manifest.sources) {
    assert.match(source.licenseUrl, /^https:\/\/github\.com\/.+\/blob\/[0-9a-f]{40}\//, source.id);
    assert.ok(source.files.length > 0, source.id);
  }
  const total = entries(manifest).reduce((sum, entry) => sum + entry.size, 0);
  assert.ok(total < 300 * 1024 * 1024);
});

test("selectSources and entries filter by id and refuse unknown ids", () => {
  const manifest = manifestFor();
  assert.equal(selectSources(manifest, []).length, 1);
  assert.throws(() => selectSources(manifest, ["nope"]), /unknown source nope/);
  assert.deepEqual(entries(manifest, ["src"]).map((entry) => entry.id), ["src/data/a.parquet", "src/data/sub/b stream", "src/c.xls"]);
});

test("path helpers", () => {
  assert.equal(rawUrl("https://h/", "o/r", COMMIT, "a b/c#d"), `https://h/o/r/${COMMIT}/a%20b/c%23d`);
  assert.equal(cachePath("/c", { source: "s", path: "a/b.xls" }), path.join("/c", "s", "a", "b.xls"));
  assert.equal(stagedName({ path: "d/x.stream", ext: "arrow" }), "x.arrow");
  assert.equal(stagedName({ path: "d/clusterfuzz-1", ext: "arrow" }), "clusterfuzz-1.arrow");
  assert.equal(stagedName({ path: "d/x.xls" }), "x.xls");
  const table = { byExtension: new Map([["csv", ["json"]]]), compression: new Set(["gz"]) };
  assert.deepEqual(targetsFor(table, "a.csv.gz"), ["json"]);
  assert.deepEqual(targetsFor(table, "a.csv"), ["json"]);
  assert.equal(targetsFor(table, "gz"), null);
  assert.equal(targetsFor(table, "a.bin"), null);
});

test("defaultCache honours the override and the platform conventions", () => {
  assert.equal(defaultCache({ IQLEB_CORPUS_CACHE: "/x/y" }, "linux", "/u"), path.resolve("/x/y"));
  assert.equal(defaultCache({}, "linux", "/u"), path.join("/u", ".cache", "iqleb-corpus"));
  assert.equal(defaultCache({ XDG_CACHE_HOME: "/xdg" }, "linux", "/u"), path.join("/xdg", "iqleb-corpus"));
  assert.equal(defaultCache({}, "darwin", "/mac-u"), path.join("/mac-u", "Library", "Caches", "iqleb-corpus"));
  assert.equal(defaultCache({ LOCALAPPDATA: "C:\\L" }, "win32", "C:\\u"), path.join("C:\\L", "iqleb-corpus"));
});

test("insideRepo flags the repository and its subdirectories only", () => {
  const repo = fs.mkdtempSync(path.join(root, "repo-"));
  assert.equal(insideRepo(repo, repo), true);
  assert.equal(insideRepo(path.join(repo, "a", "b"), repo), true);
  assert.equal(insideRepo(path.join(root, "elsewhere"), repo), false);
});

test("the fetch CLI refuses a cache inside the repository and unknown sources", () => {
  const script = path.join(path.dirname(fileURLToPath(import.meta.url)), "corpus", "fetch.mjs");
  const run = (...args) => spawnSync(process.execPath, [script, ...args], { encoding: "utf8", input: "" });
  const inside = run("--cache", path.join(path.dirname(script), "cache-test"));
  assert.equal(inside.status, 2);
  assert.match(inside.stderr, /inside the repository/);
  const unknown = run("--cache", cacheDir(), "--source", "nope");
  assert.equal(unknown.status, 1);
  assert.match(unknown.stderr, /unknown source nope/);
  const listed = run("--list");
  assert.equal(listed.status, 0);
  assert.match(listed.stdout, /^parquet-testing\tapache\/parquet-testing@[0-9a-f]{40}\tApache-2\.0\t\d+ files/m);
  assert.equal(run("--bogus").status, 2);
  assert.equal(run("--jobs", "0").status, 2);
  assert.equal(run("--pin", "x").status, 2);
});
