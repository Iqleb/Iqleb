import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { test } from "node:test";
import {
  compareVersions,
  downloadFor,
  extensionStatus,
  extensionText,
  normalizeExtension,
  parseHash,
  updateStatus,
} from "../src/resolve.mjs";

const formats = JSON.parse(readFileSync(path.join(import.meta.dirname, "fixtures/formats.json"), "utf8"));
const released = {
  status: "released",
  version: "0.2.0",
  downloads: { "windows-x64": { url: "w" }, "windows-arm64": null },
  releases: [{ version: "0.2.0" }, { version: "0.1.0" }],
};

test("orders versions by semantic version precedence", () => {
  const ordered = ["0.1.0-alpha", "0.1.0-alpha.1", "0.1.0-alpha.beta", "0.1.0-beta.2", "0.1.0-beta.11", "0.1.0-rc.1", "0.1.0", "0.2.0", "0.10.0", "1.0.0"];
  for (let i = 1; i < ordered.length; i += 1) {
    assert.equal(compareVersions(ordered[i - 1], ordered[i]), -1, `${ordered[i - 1]} < ${ordered[i]}`);
    assert.equal(compareVersions(ordered[i], ordered[i - 1]), 1);
  }
  assert.equal(compareVersions("v0.1.0+build.5", "0.1.0"), 0);
});

test("reads version, platform and extension from the hash", () => {
  assert.deepEqual(parseHash("#v=0.1.0&os=linux-x64&ext=.CSV.GZ"), { v: "0.1.0", os: "linux-x64", ext: "csv.gz" });
  assert.deepEqual(parseHash("#v=1.0.0+a.b"), { v: "1.0.0+a.b", os: null, ext: null });
});

test("treats an empty or malformed hash as no information", () => {
  const nothing = { v: null, os: null, ext: null };
  for (const hash of ["", "#", "#main", "#v=abc&os=beos-x64&ext=a%2Fb", "#v=%E0%A4%A&ext=%", "#=1&&&"]) {
    assert.deepEqual(parseHash(hash), nothing, hash);
  }
  assert.equal(normalizeExtension("a".repeat(65)), null);
});

const status = (ext, version = "0.1.0") => extensionStatus(formats, ext, version);

test("finds an extension that is supported, newer, optional or unreleased", () => {
  assert.equal(status("csv").status, "supported");
  assert.equal(status("parquet").status, "added");
  assert.equal(status("parquet", "0.2.0").status, "supported");
  assert.equal(status("parquet", null).status, "supported");
  assert.equal(status("dat").status, "option");
  assert.equal(status("html").status, "unreleased");
  assert.deepEqual(status("html").extras, []);
  const shipped = { ...formats, optionInputs: { "html-tables": { ...formats.optionInputs["html-tables"], since: "0.1.0" } } };
  assert.deepEqual(extensionStatus(shipped, "html", "0.1.0").extras, ["--from html-tables"]);
});

test("applies wrappers after exact extensions", () => {
  assert.equal(status("csv.gz").type, "wrapped");
  assert.equal(status("csv.gz").status, "supported");
  assert.equal(status("csv.lzma").status, "added");
  assert.equal(status("tar.gz").type, "wrapper");
  assert.equal(status("gz").status, "supported");
  assert.equal(status("lzma").status, "unknown");
  assert.equal(status("html.lzma").status, "unknown");
});

test("prefers an add-on over an unsupported entry and reports the rest", () => {
  assert.equal(status("heic").status, "addon");
  assert.equal(status("avif").status, "unsupported");
  assert.equal(status("avif").reason, "patent");
  for (const ext of ["xyz", "constructor", "__proto__", "toString"]) assert.equal(status(ext).status, "unknown", ext);
});

test("describes the installed version against the latest release", () => {
  assert.equal(updateStatus({ status: "none", releases: [] }, formats, "0.1.0").state, "none");
  assert.equal(updateStatus(released, formats, null).state, "latest");
  assert.equal(updateStatus(released, formats, "0.2.0").state, "current");
  assert.equal(updateStatus(released, formats, "0.3.0").state, "newer");
  assert.equal(updateStatus(released, formats, "0.2.0-rc.1").state, "outdated");
  const outdated = updateStatus(released, formats, "0.1.0");
  assert.deepEqual(outdated.added, ["parquet"]);
  assert.deepEqual(outdated.releases, [{ version: "0.2.0" }]);
});

test("offers a download only for a platform the release has", () => {
  assert.equal(downloadFor(released, "windows-x64").state, "available");
  assert.equal(downloadFor(released, "windows-arm64").state, "missing");
  assert.equal(downloadFor(released, null).state, "unselected");
  assert.equal(downloadFor({ status: "none" }, "windows-x64").state, "unselected");
});

test("never claims that a compressed non-text file is read", () => {
  for (const version of [null, "0.1.0"]) {
    const found = extensionStatus(formats, "parquet.gz", version);
    assert.match(extensionText(found, "parquet.gz"), /does not decompress \.parquet\.gz/);
  }
  assert.match(extensionText(extensionStatus(formats, "gz", "0.2.0"), "gz"), /supported already/);
});

test("tells an older version to update before using an add-on", () => {
  const released = { ...formats, addons: { heic: { ...formats.addons.heic, since: "0.2.0" } } };
  assert.match(extensionText(extensionStatus(released, "heic", "0.1.0"), "heic"), /starts in version 0\.2\.0/);
  assert.doesNotMatch(extensionText(extensionStatus(released, "heic", "0.2.0"), "heic"), /Update first/);
});

test("names the option of a newly added extension", () => {
  assert.match(extensionText(extensionStatus(formats, "dat", "0.0.1"), "dat"), /from version 0\.1\.0.*--fixed-widths/);
});

test("does not claim that an unsupported format is patented", () => {
  const text = extensionText({ type: "unsupported", status: "unsupported", name: "JPEG XL", reason: "patent" }, "jxl");
  assert.equal(text, "JPEG XL (.jxl) is not supported because it isn't confirmed free of patent claims.");
});

test("explains the inputs that are recognised but not converted", () => {
  const camera = { type: "unsupported", status: "unsupported", name: "Camera RAW", reason: "would-edit-content" };
  assert.match(extensionText(camera, "arw"), /turning its sensor data into a picture would mean editing it/);
  assert.match(extensionText(extensionStatus(formats, "lzma", null), "lzma"), /only around a text file/);
  assert.match(extensionText({ status: "supported" }, "pptm"), /recognises \.pptm but refuses it/);
});
