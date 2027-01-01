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

const PAGES = ["index.html", "update.html"];
const SOURCES = ["style.css", "resolve.mjs", "update.mjs", "filter.mjs"];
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

const COMPRESSOR_EXTENSIONS = { gzip: ["gz"], zstd: ["zst", "zstd"], bzip2: ["bz2"], xz: ["xz"] };

const escape = (value) =>
  String(value).replace(/[&<>"']/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[character]);

const code = (value) => `<code>${escape(value)}</code>`;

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

function catalogRows(formats) {
  const rows = new Map(Object.keys(formats.formats).map((key) => [key, { extensions: [], notes: [] }]));
  for (const [format, extensions] of Object.entries(COMPRESSOR_EXTENSIONS)) {
    rows.get(format)?.extensions.push(...extensions.filter((extension) => formats.wrappers?.extensions[extension]?.standalone && !formats.extensions[extension]));
  }
  rows.get("plaintext")?.extensions.push("txt");
  for (const [extension, { format, option }] of Object.entries(formats.extensions)) {
    rows.get(format)?.extensions.push(extension);
    if (option) rows.get(format)?.notes.push(`.${extension} needs ${option}`);
  }
  for (const { format, option, appliesTo } of Object.values(formats.optionInputs ?? {})) {
    rows.get(format)?.notes.push(`Read ${appliesTo.map((extension) => `.${extension}`).join(", ")} with ${option}`);
  }
  return [...rows]
    .filter(([, row]) => row.extensions.length || row.notes.length)
    .map(([key, row]) => ({ key, ...formats.formats[key], ...row }));
}

function writtenTargets(formats) {
  return new Set(Object.values(formats.formats).flatMap(({ routes }) => routes.map(({ to }) => to)));
}

function isWritten(targets, { key, extensions }) {
  const aliases = { txt: ["delimitedtext", "delimited-text"], plaintext: ["plain-text"] };
  return [key, ...extensions, ...(aliases[key] ?? [])].some((name) => targets.has(name));
}

const beta = ' <span class="mark beta">beta</span>';

function catalogItem(formats, targets, row) {
  const allBeta = row.routes.length > 0 && row.routes.every(({ maturity }) => maturity === "beta");
  const extensions = row.extensions.map((extension) => code(`.${extension}`)).join(" ");
  const routes = row.routes
    .map(({ to, maturity }) => `<li>${escape(formats.outputs[to] ?? to)}${maturity === "beta" ? beta : ""}</li>`)
    .join("");
  const search = [row.label, row.key, ...row.extensions].join(" ").toLowerCase();
  const readOnly = isWritten(targets, row) ? "" : ' <span class="mark">read-only</span>';
  const notes = row.notes.map((note) => `<p class="note">${escape(note)}</p>`).join("");
  return `<li data-family="${escape(row.family)}" data-search="${escape(search)}"><h3>${escape(row.label)}${allBeta ? beta : ""}${readOnly}</h3><p class="extensions">${extensions}</p>${notes}<ul class="routes">${routes}</ul></li>`;
}

const title = (word) => word.charAt(0).toUpperCase() + word.slice(1);

function addonSection(formats) {
  const addons = Object.entries(formats.addons ?? {});
  if (!addons.length) return "";
  const groups = new Map();
  for (const addon of addons) groups.set(addon[1].name, [...(groups.get(addon[1].name) ?? []), addon]);
  const items = [...groups]
    .map(([name, entries]) => {
      const extensions = entries.map(([extension]) => code(`.${extension}`)).join(", ");
      return `<li>${escape(name)} (${extensions}) to ${entries[0][1].to.map((target) => escape(target)).join(", ")}</li>`;
    })
    .join("");
  const released = addons.every(([, { since }]) => since !== null);
  return `<p>Some inputs Iqleb leaves out are open to add-ons${released ? "" : " (not in a release yet)"}:</p><ul>${items}</ul>`;
}

function wrapperSection(formats) {
  if (!formats.wrappers) return "";
  const { reads, extensions } = formats.wrappers;
  const list = (names) => names.map((name) => code(`.${name}`)).join(" ");
  return `<p>Compressed text is decompressed on the fly: ${list(reads)} inside ${list(Object.keys(extensions))}.</p>`;
}

function installSection(latest) {
  if (latest.status === "none") {
    return `<p><strong>There is no release yet</strong>, so there is no installer, package or archive to download. Releases will be published on <a href="${REPOSITORY}/releases">GitHub Releases</a> for Windows x64 as an installer and a command-line program, for Linux x64 as a Debian/Ubuntu <code>.deb</code> and a command-line tarball, and for macOS 13 or later as a disk image and a command-line tarball. The Windows files of version 0.1.0 will not be signed, so Windows may warn you before it runs them, and a PC with Smart App Control turned on may refuse to run them.</p>`;
  }
  const links = [...new Map(Object.values(latest.downloads).filter(Boolean).map((asset) => [asset.url, asset])).values()]
    .map(({ name, url }) => `<li><a href="${escape(url)}">${escape(name)}</a></li>`)
    .join("");
  return `<p>The latest release is <a href="${escape(latest.releaseUrl)}">${escape(latest.version)}</a>. The command-line downloads are on the same page.</p><ul>${links}</ul>`;
}

function verificationStatus(latest) {
  if (latest.status === "none") {
    return "<p><strong>There is no release yet, and Windows code signing is not set up yet.</strong> The steps below are how to check a release once one exists. Version 0.1.0 will have unsigned Windows files. The release workflow is written to refuse unsigned Windows files of any later version.</p>";
  }
  const sums = latest.checksumsUrl ? ` Its checksum list is <a href="${escape(latest.checksumsUrl)}">SHA256SUMS</a>.` : "";
  return `<p>Check the files of release ${escape(latest.version)} before you run them.${sums}</p>`;
}

export function renderPage(template, formats, latest) {
  const rows = catalogRows(formats);
  const targets = writtenTargets(formats);
  const values = {
    "format-count": rows.length,
    "extension-count": new Set(rows.flatMap(({ extensions }) => extensions)).size,
    "output-count": targets.size,
    wrappers: wrapperSection(formats),
    families: [...new Set(rows.map(({ family }) => family))].map((family) => `<option value="${escape(family)}">${escape(title(family))}</option>`).join(""),
    catalog: rows.map((row) => catalogItem(formats, targets, row)).join("\n"),
    addons: addonSection(formats),
    install: installSection(latest),
    verification: verificationStatus(latest),
  };
  return template.replace(/\{\{([a-z-]+)\}\}/g, (_, name) => {
    if (!Object.hasOwn(values, name)) throw new Error(`unknown placeholder: ${name}`);
    return String(values[name]);
  });
}

export function buildSite({ out, release, changelog, formats = path.join(SITE, "data/formats.json") }) {
  const data = JSON.parse(readFileSync(formats, "utf8"));
  if (data.schema !== 1) throw new Error(`${formats}: unknown schema ${data.schema}`);
  const latest = latestRelease(
    release && JSON.parse(readFileSync(release, "utf8")),
    changelog && readFileSync(changelog, "utf8"),
  );
  mkdirSync(path.join(out, "fonts"), { recursive: true });
  for (const page of PAGES) {
    writeFileSync(path.join(out, page), renderPage(readFileSync(path.join(SITE, "src", page), "utf8"), data, latest));
  }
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
