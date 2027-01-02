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

test("builds without a release", () => {
  const { read, latest, out } = build("none");
  assert.deepEqual(latest, { schema: 1, status: "none", releases: [] });
  assert.equal(read("formats.json"), readFileSync(formats, "utf8"));
  assert.ok(existsSync(path.join(out, "fonts/Inter-OFL.txt")));
});

test("sends visitors of the front page to the main website", () => {
  const { read, out } = build("front");
  const page = read("index.html");
  assert.match(page, /<meta http-equiv="refresh" content="0; url=https:\/\/iqleb\.com\/">/);
  assert.match(page, /The Iqleb website is at <a href="https:\/\/iqleb\.com\/">iqleb\.com<\/a>/);
  assert.doesNotMatch(page, /noindex|name="robots"/);
  assert.ok(!existsSync(path.join(out, "robots.txt")));
});

test("keeps the update page in place and out of search results", () => {
  const page = build("update").read("update.html");
  assert.doesNotMatch(page, /http-equiv="refresh"/);
  assert.match(page, /<meta name="robots" content="noindex">/);
  for (const [, file] of page.matchAll(/href="(fonts\/[^"]+)"/g)) assert.ok(existsSync(path.join(work, "update", file)), file);
  assert.equal(page.match(/href="fonts\//g).length, 2);
});

test("describes a release from its assets and changelog", () => {
  const releaseFile = path.join(work, "release.json");
  const changelogFile = path.join(work, "CHANGELOG.md");
  writeFileSync(releaseFile, JSON.stringify(release));
  writeFileSync(changelogFile, changelog);
  const { latest } = build("released", { release: releaseFile, changelog: changelogFile });
  assert.equal(latest.version, "0.2.0");
  assert.equal(latest.checksumsUrl, "https://example.invalid/SHA256SUMS");
  assert.equal(latest.downloads["macos-arm64"].name, "Iqleb_0.2.0_universal.dmg");
  assert.equal(latest.downloads["linux-arm64"], null);
  assert.deepEqual(latest.releases.map(({ version, changes }) => [version, changes]), [
    ["0.2.0", { Added: 2, Fixed: 1 }],
    ["0.1.0", {}],
  ]);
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
    assert.doesNotMatch(read(file), /location\.(?:assign|replace)|location(?:\.href)?\s*=(?!=)/, file);
  }
});

test("runs from the command line", () => {
  const script = path.join(import.meta.dirname, "../build.mjs");
  const run = (...args) => spawnSync(process.execPath, [script, ...args], { encoding: "utf8" });
  assert.equal(run("--out", path.join(work, "cli"), "--formats", formats).status, 0);
  assert.equal(run().status, 1);
});
