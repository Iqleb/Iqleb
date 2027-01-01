#!/usr/bin/env node
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { compareVersions, parseVersion } from "./src/resolve.mjs";

const SITE = import.meta.dirname;
const ROOT = path.resolve(SITE, "..");
const REPOSITORY = "https://github.com/Iqleb/Iqleb";
const USAGE = "usage: node website/build.mjs --out <dir> [--release <release.json>] [--changelog <CHANGELOG.md>] [--formats <formats.json>]";

const SOURCES = ["index.html", "update.html", "style.css", "resolve.mjs", "update.mjs"];
const COPIES = {
  "tokens.css": "src/styles/brand-tokens.css",
  "icon.svg": "app-icon.svg",
  "fonts/inter-latin.woff2": "src/assets/fonts/inter-latin-wght-normal.woff2",
  "fonts/inter-latin-ext.woff2": "src/assets/fonts/inter-latin-ext-wght-normal.woff2",
  "fonts/roboto-mono-latin.woff2": "src/assets/fonts/roboto-mono-latin-wght-normal.woff2",
  "fonts/roboto-mono-latin-ext.woff2": "src/assets/fonts/roboto-mono-latin-ext-wght-normal.woff2",
  "fonts/Inter-OFL.txt": "public/licenses/Inter-OFL.txt",
  "fonts/RobotoMono-OFL.txt": "public/licenses/RobotoMono-OFL.txt",
};
const ASSETS = {
  "windows-x64": { pattern: /^Iqleb_.+_x64-setup\.exe$/, required: true },
  "windows-arm64": null,
  "linux-x64": { pattern: /^Iqleb_.+_amd64\.deb$/, required: true },
  "linux-arm64": null,
  "macos-x64": { pattern: /^Iqleb_.+_universal\.dmg$/ },
  "macos-arm64": { pattern: /^Iqleb_.+_universal\.dmg$/ },
};

export function changelogReleases(text) {
  const releases = [];
  let release = null;
  let category = null;
  for (const line of text.split(/\r?\n/)) {
    if (line.startsWith("## ")) {
      const match = /^## \[([^\]]+)\](?:\s*-\s*(\d{4}-\d{2}-\d{2}))?/.exec(line);
      category = null;
      release = match && parseVersion(match[1]) ? { version: match[1], date: match[2] ?? null, url: `${REPOSITORY}/releases/tag/v${match[1]}`, changes: {} } : null;
      if (release) releases.push(release);
    } else if (line.startsWith("### ")) {
      category = line.slice(4).trim();
    } else if (release && category && /^[-*] /.test(line)) {
      release.changes[category] = (release.changes[category] ?? 0) + 1;
    }
  }
  return releases.sort((a, b) => compareVersions(b.version, a.version));
}

export function latestRelease(release, changelog) {
  if (!release) return { schema: 1, status: "none", releases: [] };
  const version = parseVersion(release.tagName)?.text;
  if (!version) throw new Error(`release tag is not a version: ${release.tagName}`);
  const downloads = {};
  for (const [platform, rule] of Object.entries(ASSETS)) {
    const asset = rule && release.assets.find(({ name }) => rule.pattern.test(name));
    if (rule?.required && !asset) throw new Error(`release ${release.tagName} has no asset for ${platform}`);
    downloads[platform] = asset ? { name: asset.name, url: asset.url, size: asset.size } : null;
  }
  return {
    schema: 1,
    status: "released",
    version,
    tag: release.tagName,
    publishedAt: release.publishedAt,
    releaseUrl: release.url,
    checksumsUrl: release.assets.find(({ name }) => name === "SHA256SUMS")?.url ?? null,
    downloads,
    releases: changelog ? changelogReleases(changelog).filter((entry) => compareVersions(entry.version, version) <= 0) : [],
  };
}

export function buildSite({ out, release, changelog, formats = path.join(SITE, "data/formats.json") }) {
  const data = JSON.parse(readFileSync(formats, "utf8"));
  if (data.schema !== 1) throw new Error(`${formats}: unknown schema ${data.schema}`);
  const latest = latestRelease(
    release && JSON.parse(readFileSync(release, "utf8")),
    changelog && readFileSync(changelog, "utf8"),
  );
  mkdirSync(path.join(out, "fonts"), { recursive: true });
  for (const file of SOURCES) copyFileSync(path.join(SITE, "src", file), path.join(out, file));
  for (const [name, source] of Object.entries(COPIES)) copyFileSync(path.join(ROOT, source), path.join(out, name));
  writeFileSync(path.join(out, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
  writeFileSync(path.join(out, "formats.json"), readFileSync(formats));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const options = Object.fromEntries(["out", "release", "changelog", "formats"].map((name) => [name, { type: "string" }]));
    const { values } = parseArgs({ options });
    if (!values.out) throw new Error(USAGE);
    buildSite(values);
  } catch (error) {
    console.error(`website build: ${error.message}`);
    process.exitCode = 1;
  }
}
