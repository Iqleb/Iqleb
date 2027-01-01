import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { buildSite, changelogReleases, latestRelease } from "../build.mjs";

const fixtures = path.join(import.meta.dirname, "fixtures");
const formats = path.join(fixtures, "formats.json");
const work = mkdtempSync(path.join(tmpdir(), "iqleb-site-"));
after(() => rmSync(work, { recursive: true, force: true }));

const asset = (name) => ({ name, url: `https://example.invalid/${name}`, size: 1 });
const release = {
  tagName: "v0.2.0",
  publishedAt: "2027-01-02T00:00:00Z",
  url: "https://example.invalid/release",
  assets: ["Iqleb_0.2.0_x64-setup.exe", "Iqleb_0.2.0_amd64.deb", "Iqleb_0.2.0_universal.dmg", "SHA256SUMS"].map(asset),
};
const changelog = `# Changelog

## [Unreleased]

### Added

- Not released.

## [0.2.0] - 2027-01-02

### Added

- One.
  - nested
- Two.

### Fixed

- Three.

## [0.1.0] - 2027-01-01

_No user-facing changes._
`;

function build(name, inputs = {}) {
  const out = path.join(work, name);
  buildSite({ out, formats, ...inputs });
  const read = (file) => readFileSync(path.join(out, file), "utf8");
  return { out, read, latest: JSON.parse(read("latest.json")) };
}

test("builds an honest page before the first release", () => {
  const { read, latest, out } = build("none");
  assert.deepEqual(latest, { schema: 1, status: "none", releases: [] });
  const page = read("index.html");
  assert.match(page, /There is no release yet/);
  assert.match(page, /Windows code signing is not set up yet/);
  assert.match(page, /Version 0\.1\.0 will have unsigned Windows files/);
  assert.match(page, /macOS 13 or later as a disk image/);
  assert.doesNotMatch(page, /\{\{/);
  assert.equal(read("formats.json"), readFileSync(formats, "utf8"));
  assert.ok(existsSync(path.join(out, "fonts/Inter-OFL.txt")));
});

test("renders the catalog and counts without JavaScript", () => {
  const page = build("catalog").read("index.html");
  assert.match(page, /reads 5 formats through 4 file extensions and writes 3 output formats/);
  assert.match(page, /HTML &lt;document&gt; <span class="mark beta">beta<\/span>/);
  assert.match(page, /HTML tables <span class="mark">read-only<\/span>/);
  assert.match(page, /<h3>CSV<\/h3>/);
  assert.match(page, /\.dat needs --fixed-widths &lt;LAYOUT&gt;/);
  assert.match(page, /HEIC \(<code>\.heic<\/code>\) to png, jpg/);
});

test("lists a plain text document although its extension belongs to delimited text", () => {
  const data = JSON.parse(readFileSync(formats, "utf8"));
  data.outputs["plain-text"] = "to plain text";
  data.formats.csv.routes.push({ to: "plain-text", maturity: "stable" });
  data.formats.plaintext = { label: "plain text document", family: "document", routes: [{ to: "markdown", maturity: "stable" }] };
  const file = path.join(work, "plaintext.json");
  writeFileSync(file, JSON.stringify(data));
  const page = build("plaintext", { formats: file }).read("index.html");
  assert.match(page, /reads 6 formats/);
  assert.match(page, /<h3>plain text document<\/h3><p class="extensions"><code>\.txt<\/code>/);
});

test("describes a release from its assets and changelog", () => {
  const releaseFile = path.join(work, "release.json");
  const changelogFile = path.join(work, "CHANGELOG.md");
  writeFileSync(releaseFile, JSON.stringify(release));
  writeFileSync(changelogFile, changelog);
  const { latest, read } = build("released", { release: releaseFile, changelog: changelogFile });
  assert.equal(latest.version, "0.2.0");
  assert.equal(latest.checksumsUrl, "https://example.invalid/SHA256SUMS");
  assert.equal(latest.downloads["macos-arm64"].name, "Iqleb_0.2.0_universal.dmg");
  assert.equal(latest.downloads["linux-arm64"], null);
  assert.deepEqual(latest.releases.map(({ version, changes }) => [version, changes]), [
    ["0.2.0", { Added: 2, Fixed: 1 }],
    ["0.1.0", {}],
  ]);
  assert.match(read("index.html"), /The latest release is/);
});

test("allows a release without macOS but not without Windows or Linux", () => {
  const without = (pattern) => ({ ...release, assets: release.assets.filter(({ name }) => !pattern.test(name)) });
  assert.equal(latestRelease(without(/dmg/)).downloads["macos-x64"], null);
  assert.throws(() => latestRelease(without(/setup/)), /windows-x64/);
  assert.throws(() => latestRelease(without(/deb/)), /linux-x64/);
});

test("ignores the unreleased section of a changelog", () => {
  assert.deepEqual(changelogReleases(changelog).map(({ version }) => version), ["0.2.0", "0.1.0"]);
});

test("publishes pages with a strict policy, no inline code and only local resources", () => {
  const { out, read } = build("policy");
  for (const page of ["index.html", "update.html"]) {
    const html = read(page);
    assert.match(html, /Content-Security-Policy" content="default-src 'self';/);
    assert.doesNotMatch(html, /<style|\sstyle=|\son[a-z]+=|<script(?![^>]*\ssrc=)/);
    assert.doesNotMatch(html, /(?:src=|<link[^>]*href=)"(?:https?:)?\/\//);
    assert.doesNotMatch(html, /(?:src|href)="\//);
  }
  for (const file of readdirSync(out).filter((name) => /\.(mjs|css)$/.test(name))) {
    assert.doesNotMatch(read(file), /location\.search|localStorage|sessionStorage|document\.cookie|innerHTML|url\(["']?https?:/, file);
  }
});

test("runs from the command line", () => {
  const script = path.join(import.meta.dirname, "../build.mjs");
  const run = (...args) => spawnSync(process.execPath, [script, ...args], { encoding: "utf8" });
  assert.equal(run("--out", path.join(work, "cli"), "--formats", formats).status, 0);
  assert.equal(run().status, 1);
});
