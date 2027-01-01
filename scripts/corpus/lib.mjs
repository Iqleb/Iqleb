import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const CORPUS_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.dirname(path.dirname(CORPUS_DIR));
export const MANIFEST = path.join(CORPUS_DIR, "manifest.json");
export const EXPECTED = path.join(CORPUS_DIR, "expected.json");
export const RAW_BASE = "https://raw.githubusercontent.com";

export const SIZE = String.raw`[\d.]+ [KMGTP]?i?B`;
export const MEMORY_DERIVED = [
  [/\b(limit is|requires) \d+ MiB/g, "$1 <N> MiB"],
  [/requires more than the \d+ MiB limit/g, "requires more than the <N> MiB limit"],
  [/IQLEB_MEMORY_BUDGET_MB to \d+ or more/g, "IQLEB_MEMORY_BUDGET_MB to <N> or more"],
  [/to about \d+ column chunks/g, "to about <N> column chunks"],
  [/column chunks; about \d+ fit/g, "column chunks; about <N> fit"],
  [/above the \d+ MiB that can be decoded at once/g, "above the <N> MiB that can be decoded at once"],
  [new RegExp(`above the ${SIZE} safety limit`, "g"), "above the <N> safety limit"],
  [new RegExp(`expands to (over|more than) ${SIZE} when decompressed`, "g"), "expands to $1 <N> when decompressed"],
  [/above the limit of [\d,]+ cells/g, "above the limit of <N> cells"],
];

const SHA256 = /^[0-9a-f]{64}$/;
const COMMIT = /^[0-9a-f]{40}$/;
const SOURCE_ID = /^[a-z0-9][a-z0-9-]*$/;

export function defaultCache(env = process.env, platform = process.platform, home = os.homedir()) {
  if (env.IQLEB_CORPUS_CACHE) return path.resolve(env.IQLEB_CORPUS_CACHE);
  if (platform === "win32") return path.join(env.LOCALAPPDATA ?? path.join(home, "AppData", "Local"), "iqleb-corpus");
  if (platform === "darwin") return path.join(home, "Library", "Caches", "iqleb-corpus");
  return path.join(env.XDG_CACHE_HOME ?? path.join(home, ".cache"), "iqleb-corpus");
}

export function insideRepo(dir, repo = REPO) {
  const relative = path.relative(fs.realpathSync(repo), path.resolve(dir));
  return relative === "" || (!relative.startsWith("..") && !path.isAbsolute(relative));
}

export function sha256(buffer) {
  return crypto.createHash("sha256").update(buffer).digest("hex");
}

export function readManifest(file = MANIFEST) {
  return validateManifest(JSON.parse(fs.readFileSync(file, "utf8")));
}

export function validateManifest(manifest) {
  const fail = (message) => {
    throw new Error(`invalid corpus manifest: ${message}`);
  };
  if (manifest?.version !== 1 || !Array.isArray(manifest.sources) || manifest.sources.length === 0) fail("needs version 1 and a non-empty sources array");
  const ids = new Set();
  for (const source of manifest.sources) {
    if (!SOURCE_ID.test(source.id ?? "")) fail(`source id ${JSON.stringify(source.id)} must be lowercase letters, digits and dashes`);
    if (ids.has(source.id)) fail(`duplicate source ${source.id}`);
    ids.add(source.id);
    if (!/^[\w.-]+\/[\w.-]+$/.test(source.repo ?? "")) fail(`${source.id}: repo must be owner/name`);
    if (!COMMIT.test(source.commit ?? "")) fail(`${source.id}: commit must be a full 40-digit sha`);
    if (!source.license || typeof source.license !== "string") fail(`${source.id}: license is required`);
    if (!Array.isArray(source.files) || source.files.length === 0) fail(`${source.id}: files must be non-empty`);
    const paths = new Set();
    for (const file of source.files) {
      const parts = (file.path ?? "").split("/");
      if (!file.path || file.path.startsWith("/") || parts.includes("..") || parts.includes("") || file.path.includes("\\")) fail(`${source.id}: unsafe path ${JSON.stringify(file.path)}`);
      if (paths.has(file.path)) fail(`${source.id}: duplicate path ${file.path}`);
      paths.add(file.path);
      if (!SHA256.test(file.sha256 ?? "")) fail(`${source.id}/${file.path}: sha256 must be 64 hex digits`);
      if (!Number.isInteger(file.size) || file.size < 0) fail(`${source.id}/${file.path}: size must be a non-negative integer`);
      if (file.ext !== undefined && !/^[a-z0-9]+$/.test(file.ext)) fail(`${source.id}/${file.path}: ext must be lowercase letters and digits`);
    }
  }
  return manifest;
}

export function selectSources(manifest, ids) {
  if (!ids || ids.length === 0) return manifest.sources;
  const known = new Set(manifest.sources.map((source) => source.id));
  const unknown = ids.filter((id) => !known.has(id));
  if (unknown.length > 0) throw new Error(`unknown source ${unknown.join(", ")}; known: ${[...known].join(", ")}`);
  return manifest.sources.filter((source) => ids.includes(source.id));
}

export function entries(manifest, ids) {
  return selectSources(manifest, ids).flatMap((source) => source.files.map((file) => ({ source: source.id, ...file, id: `${source.id}/${file.path}` })));
}

export function cachePath(cache, entry) {
  return path.join(cache, entry.source, ...entry.path.split("/"));
}

export function rawUrl(base, repo, commit, filePath) {
  return `${base.replace(/\/$/, "")}/${repo}/${commit}/${filePath.split("/").map(encodeURIComponent).join("/")}`;
}

export function curlDownload(url, destination) {
  return new Promise((resolve, reject) => {
    const child = spawn("curl", ["--fail", "--silent", "--show-error", "--location", "--retry", "3", "--max-time", "120", "--output", destination, url], { stdio: ["ignore", "ignore", "pipe"] });
    let stderr = "";
    child.stderr.on("data", (chunk) => (stderr += chunk));
    child.on("error", reject);
    child.on("close", (code) => (code === 0 ? resolve() : reject(new Error(`download of ${url} failed: ${stderr.trim() || `curl exited ${code}`}`))));
  });
}

export async function pool(items, jobs, work) {
  const results = new Array(items.length);
  let next = 0;
  const lane = async () => {
    while (next < items.length) {
      const index = next++;
      results[index] = await work(items[index], index);
    }
  };
  await Promise.all(Array.from({ length: Math.min(jobs, items.length) }, lane));
  return results;
}

export function stagedName(entry) {
  const base = path.basename(entry.path);
  if (!entry.ext) return base;
  const dot = base.lastIndexOf(".");
  return `${dot > 0 ? base.slice(0, dot) : base}.${entry.ext}`;
}

export function readFormats(bin) {
  const result = spawnSync(bin, ["formats", "--json"], { encoding: "utf8", input: "", maxBuffer: 1 << 26 });
  if (result.status !== 0) throw new Error(`${bin} formats --json exited ${result.status}`);
  const catalog = JSON.parse(result.stdout);
  const byExtension = new Map();
  for (const format of catalog.formats) {
    for (const extension of format.acceptedExtensions) {
      const key = extension.replace(/^\./, "").toLowerCase();
      byExtension.set(key, [...new Set([...(byExtension.get(key) ?? []), ...format.allowedOutputs])]);
    }
  }
  return { byExtension, compression: new Set(catalog.compressionExtensions ?? []) };
}

export function targetsFor(table, name) {
  const parts = name.toLowerCase().split(".");
  if (parts.length > 2 && table.compression.has(parts.at(-1))) parts.pop();
  return table.byExtension.get(parts.length > 1 ? parts.at(-1) : "") ?? null;
}
