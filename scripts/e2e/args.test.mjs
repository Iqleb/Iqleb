import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { BUILD_COMMAND, parseArgs } from "./args.mjs";

const SCENARIOS = ["launch", "stop"];

test("every flag is read with a separate or an inline value", () => {
  assert.deepEqual(parseArgs(["--exe", "a.exe", "--cli=b.exe", "--shots", "out", "--only", "stop"], SCENARIOS, "win32"), {
    exe: "a.exe",
    cli: "b.exe",
    shots: "out",
    only: "stop",
    transport: "cdp",
    installKind: null,
    help: false,
  });
});

test("every scenario file is in the list that a run goes through", () => {
  const [, list] = /SCENARIOS = \[([^\]]*)\]/.exec(fs.readFileSync(new URL("run.mjs", import.meta.url), "utf8"));
  const files = fs.readdirSync(new URL("scenarios", import.meta.url)).map((file) => path.parse(file).name);
  assert.deepEqual([...list.matchAll(/"([^"]+)"/g)].map(([, name]) => name).sort(), files.sort());
});

test("--install-kind takes one of the app_info install kinds", () => {
  assert.equal(parseArgs(["--exe", "a", "--install-kind", "windows-installer"], SCENARIOS, "win32").installKind, "windows-installer");
  assert.equal(parseArgs(["--exe", "a", "--install-kind=windows-zip"], SCENARIOS, "win32").installKind, "windows-zip");
  assert.equal(parseArgs(["--exe", "a", "--install-kind", "microsoft-store"], SCENARIOS, "win32").installKind, "microsoft-store");
  assert.throws(() => parseArgs(["--exe", "a", "--install-kind", "msi"], SCENARIOS, "win32"), /unknown install kind 'msi'; one of: windows-installer, windows-zip, microsoft-store, deb, other/);
});

test("the transport defaults to CDP on Windows and WebDriver on Linux", () => {
  assert.equal(parseArgs(["--exe", "a"], SCENARIOS, "win32").transport, "cdp");
  assert.equal(parseArgs(["--exe", "a"], SCENARIOS, "linux").transport, "webdriver");
  assert.equal(parseArgs(["--exe", "a", "--transport", "webdriver"], SCENARIOS, "linux").transport, "webdriver");
});

test("a transport is refused on the other platform, and an unknown one or platform anywhere", () => {
  assert.throws(() => parseArgs(["--exe", "a", "--transport", "webdriver"], SCENARIOS, "win32"), /the webdriver transport runs on linux only, not win32/);
  assert.throws(() => parseArgs(["--exe", "a", "--transport", "cdp"], SCENARIOS, "linux"), /the cdp transport runs on win32 only, not linux/);
  assert.throws(() => parseArgs(["--exe", "a", "--transport", "marionette"], SCENARIOS, "linux"), /unknown transport 'marionette'/);
  assert.throws(() => parseArgs(["--exe", "a"], SCENARIOS, "darwin"), /runs on Windows \(cdp\) or Linux \(webdriver\), not darwin/);
});

test("a missing --exe is refused with the build command", () => {
  assert.throws(() => parseArgs(["--cli", "b.exe"], SCENARIOS, "win32"), (error) => error.message.includes(BUILD_COMMAND));
});

test("the build command enables the custom protocol so the exe loads the bundled frontend", () => {
  assert.match(BUILD_COMMAND, /--features iqleb\/custom-protocol/);
  assert.match(BUILD_COMMAND, /^pnpm build && /);
});

test("an unknown scenario, an unknown flag and a flag without a value are refused", () => {
  assert.throws(() => parseArgs(["--exe", "a", "--only", "nope"], SCENARIOS, "win32"), /unknown scenario 'nope'; one of: launch, stop/);
  assert.throws(() => parseArgs(["--exe", "a", "--fast"], SCENARIOS, "win32"), /unknown argument '--fast'/);
  assert.throws(() => parseArgs(["--exe"], SCENARIOS, "win32"), /--exe needs a value/);
  assert.throws(() => parseArgs(["--exe", "--cli", "b"], SCENARIOS, "win32"), /--exe needs a value/);
});

test("--help needs no --exe", () => {
  assert.equal(parseArgs(["--help"], SCENARIOS, "win32").help, true);
});
