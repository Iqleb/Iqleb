import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { freePort, isAlive, killTree, launchEnv, ownedLeftovers, ownedPids, procEntry, readDialog, removeDir, waitForPage } from "./launch.mjs";

test("the launch environment opens the debug port and isolates WebView2 and the config", () => {
  const env = launchEnv({ PATH: "p" }, { port: 9333, userDataDir: "C:\\t\\wv", configDir: "C:\\t\\cfg" });
  assert.deepEqual(env, {
    PATH: "p",
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9333",
    WEBVIEW2_USER_DATA_FOLDER: "C:\\t\\wv",
    IQLEB_CONFIG_DIR: "C:\\t\\cfg",
  });
});

test("freePort returns a port nothing listens on", async () => {
  const port = await freePort();
  assert.ok(port > 0 && port < 65536);
});

test("waitForPage skips blank and non-page targets until the app page appears", async () => {
  const answers = [
    () => {
      throw new Error("ECONNREFUSED");
    },
    () => [{ type: "page", url: "about:blank" }],
    () => [{ type: "service_worker", url: "http://tauri.localhost/sw.js" }, { type: "page", url: "http://tauri.localhost/" }],
  ];
  const page = await waitForPage(1, { get: async () => answers.shift()(), intervalMs: 1 });
  assert.equal(page.url, "http://tauri.localhost/");
});

test("waitForPage stops at once when the app exits", async () => {
  await assert.rejects(waitForPage(1, { alive: () => "exit 1", get: async () => [] }), /exited before DevTools came up \(exit 1\)/);
});

test("waitForPage gives up after its timeout", async () => {
  await assert.rejects(waitForPage(1, { get: async () => [], timeoutMs: 20, intervalMs: 5 }), /no DevTools page on port 1 after 20ms/);
});

test("leftovers are the harness's own app pids and WebView2 processes under its temp root", () => {
  const processes = [
    { ProcessId: 10, Name: "iqleb-app.exe", CommandLine: "C:\\elsewhere\\iqleb-app.exe" },
    { ProcessId: 11, Name: "iqleb-app.exe", CommandLine: "C:\\mine\\iqleb-app.exe" },
    { ProcessId: 12, Name: "msedgewebview2.exe", CommandLine: '--user-data-dir="C:\\TEMP\\IQLEB-E2E-1\\x\\EBWebView"' },
    { ProcessId: 13, Name: "msedgewebview2.exe", CommandLine: '--user-data-dir="C:\\Other\\EBWebView"' },
    { ProcessId: 14, Name: "node.exe", CommandLine: "C:\\temp\\iqleb-e2e-1" },
    { ProcessId: 15, Name: "node.exe", CommandLine: "C:\\another program with the number of an ended app" },
  ];
  assert.deepEqual(
    ownedLeftovers(processes, { roots: ["C:\\temp\\iqleb-e2e-1"], pids: [11, 15] }).map((proc) => proc.ProcessId),
    [11, 12],
  );
});

test("an app that could not start has no process id, so no process of another program is its leftover", () => {
  const others = [
    { ProcessId: 10, Name: "iqleb-app.exe", CommandLine: "C:\\elsewhere\\iqleb-app.exe" },
    { ProcessId: 13, Name: "msedgewebview2.exe", CommandLine: '--user-data-dir="C:\\Other\\EBWebView"' },
  ];
  const started = { ProcessId: 11, Name: "iqleb-app.exe", CommandLine: "C:\\mine\\iqleb-app.exe" };
  const roots = ["C:\\temp\\iqleb-e2e-1"];
  assert.deepEqual(ownedLeftovers(others, { roots, pids: [undefined] }), []);
  assert.deepEqual(ownedLeftovers([...others, started], { roots, pids: [undefined, 11] }), [started]);
});

test("killTree ends a live process tree and ignores a dead pid", { skip: process.platform !== "win32" && "taskkill is Windows-only" }, async () => {
  const child = spawn(process.execPath, ["-e", "require('child_process').spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { stdio: 'inherit' }); setInterval(() => {}, 1000)"], { stdio: "ignore" });
  const exited = new Promise((resolve) => child.on("exit", resolve));
  await new Promise((resolve) => setTimeout(resolve, 500));
  assert.equal(isAlive(child.pid), true);
  killTree(child.pid);
  await exited;
  assert.equal(isAlive(child.pid), false);
  killTree(child.pid);
});

test("removeDir deletes a populated directory and reports success", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-e2e-test-"));
  fs.mkdirSync(path.join(dir, "a", "b"), { recursive: true });
  fs.writeFileSync(path.join(dir, "a", "b", "c.txt"), "x");
  assert.equal(removeDir(dir), true);
  assert.equal(fs.existsSync(dir), false);
});

test("on Linux every process in a launch's process group is a leftover, whatever its name", () => {
  const processes = [
    { ProcessId: 20, Name: "WebKitWebDriver", Group: 20, CommandLine: "WebKitWebDriver --port=4444" },
    { ProcessId: 21, Name: "iqleb-app", Group: 20, CommandLine: "/usr/bin/iqleb-app" },
    { ProcessId: 22, Name: "WebKitWebProces", Group: 20, CommandLine: "/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/WebKitWebProcess 7 30" },
    { ProcessId: 23, Name: "iqleb-app", Group: 23, CommandLine: "/usr/bin/iqleb-app" },
  ];
  assert.deepEqual(
    ownedLeftovers(processes, { roots: ["/tmp/iqleb-e2e-1"], pids: [20] }).map((proc) => proc.ProcessId),
    [20, 21, 22],
  );
});

test("on Windows a program that got the process id of an app that has ended is no leftover", () => {
  const apps = [
    { pid: 11, exitCode: undefined },
    { pid: 13, exitCode: 0 },
    { pid: 14, exitCode: 1 },
  ];
  const processes = [
    { ProcessId: 11, Name: "iqleb-app.exe", CommandLine: "C:\\mine\\iqleb-app.exe" },
    { ProcessId: 12, Name: "msedgewebview2.exe", CommandLine: '--user-data-dir="C:\\Temp\\iqleb-e2e-1\\x\\EBWebView"' },
    { ProcessId: 13, Name: "msedgewebview2.exe", CommandLine: '--user-data-dir="C:\\Other\\EBWebView"' },
    { ProcessId: 14, Name: "iqleb-app.exe", CommandLine: "C:\\elsewhere\\iqleb-app.exe" },
  ];
  assert.deepEqual(
    ownedLeftovers(processes, { roots: ["C:\\temp\\iqleb-e2e-1"], pids: ownedPids(apps, "win32") }).map((proc) => proc.ProcessId),
    [11, 12],
  );
});

test("on Linux the process group of a launch stays with the run after its app has ended", () => {
  assert.deepEqual(ownedPids([{ pid: 20, exitCode: 0 }], "linux"), [20]);
});

test("a /proc entry gives the name, the process group and the command line", () => {
  assert.deepEqual(procEntry(31, "31 (Web Process) S 1 30 30 0 -1", "/usr/bin/x\0--flag\0"), {
    ProcessId: 31,
    Name: "Web Process",
    Group: 30,
    CommandLine: "/usr/bin/x --flag",
  });
});

test("readDialog waits for the message and returns its title and text", async () => {
  const answers = ["", '{"title":"t","text":"b"}'];
  const app = { pid: 7, exitCode: undefined };
  assert.deepEqual(await readDialog(app, { read: (pid) => (assert.equal(pid, 7), answers.shift()) }), { title: "t", text: "b" });
});

test("readDialog reports an app that exits without a message, and one that shows none", async () => {
  await assert.rejects(readDialog({ pid: 7, exitCode: 101 }, { read: () => "" }), /exited with 101 and showed no message/);
  await assert.rejects(readDialog({ pid: 7, exitCode: undefined }, { read: () => "", timeoutMs: 0 }), /no message after 0ms/);
});
