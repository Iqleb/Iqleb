import assert from "node:assert/strict";
import { test } from "node:test";
import vm from "node:vm";
import { devUrl, fillPlaceholders, installProblems, missingKeyText, newEntries, pageProblem, renameOnPage, settled, strayRequests } from "./checks.mjs";

const ORIGIN = "http://tauri.localhost";

test("requests to the app origin, the IPC host and host-less schemes stay inside", () => {
  assert.deepEqual(
    strayRequests(
      [`${ORIGIN}/`, `${ORIGIN}/assets/index.js`, "http://ipc.localhost/convert", "data:image/png;base64,AA", "blob:http://tauri.localhost/1", "about:blank"],
      ORIGIN,
    ),
    [],
  );
});

test("a request to any other host is reported once", () => {
  assert.deepEqual(
    strayRequests([`${ORIGIN}/`, "https://example.com/a", "https://example.com/a", "http://tauri.localhost:8080/", "http://localhost:1420/"], ORIGIN),
    ["https://example.com/a", "http://tauri.localhost:8080/", "http://localhost:1420/"],
  );
});

test("an unparsable URL counts as stray", () => {
  assert.deepEqual(strayRequests(["not a url"], ORIGIN), ["not a url"]);
});

const logged = (type, ...args) => pageProblem("Runtime.consoleAPICalled", { type, args });
const thrown = (text, exception) => pageProblem("Runtime.exceptionThrown", { exceptionDetails: { text, url: `${ORIGIN}/a.js`, lineNumber: 3, exception } });
const entry = (level, text, url) => pageProblem("Log.entryAdded", { entry: { level, text, url } });
const previewed = (...properties) => ({ type: "object", description: "Object", preview: { properties: properties.map(([name, value]) => ({ name, value })) } });

test("a console error and a failed assertion are page problems, a warning is not", () => {
  assert.equal(logged("error", { type: "string", value: "bad" }, previewed(["a", "1"])), "console.error: bad { a: 1 }");
  assert.equal(logged("assert", { type: "string", value: "an assertion" }), "console.assert: an assertion");
  assert.equal(logged("warning", { type: "string", value: "careful" }), null);
  assert.equal(logged("log", { type: "undefined" }), null);
});

test("an uncaught exception shows its stack, a rejected command its fields, and both the script", () => {
  const stack = "Error: boom\n    at http://tauri.localhost/a.js:4:26";
  assert.equal(
    thrown("Uncaught", { type: "object", subtype: "error", description: stack, preview: { properties: [{ name: "message", value: "boom" }] } }),
    `Uncaught at ${ORIGIN}/a.js:4: ${stack}`,
  );
  assert.equal(thrown("Uncaught (in promise)", previewed(["kind", "read-failed"], ["message", "x"])), `Uncaught (in promise) at ${ORIGIN}/a.js:4: { kind: read-failed, message: x }`);
  assert.equal(thrown("Uncaught (in promise)", { type: "string", value: "a string" }), `Uncaught (in promise) at ${ORIGIN}/a.js:4: a string`);
  assert.equal(thrown("Uncaught (in promise)", { type: "undefined" }), `Uncaught (in promise) at ${ORIGIN}/a.js:4: undefined`);
  assert.equal(pageProblem("Runtime.exceptionThrown", { exceptionDetails: { text: "Uncaught", lineNumber: 0 } }), "Uncaught: ");
});

test("a request that fails or is refused is a page problem with its address, a browser warning is not", () => {
  const answered = "Failed to load resource: the server responded with a status of 404 (Not Found)";
  assert.equal(entry("error", answered, `${ORIGIN}/missing.png`), `${answered} ${ORIGIN}/missing.png`);
  assert.equal(entry("error", "The action has been blocked."), "The action has been blocked.");
  assert.equal(entry("warning", "deprecated", ORIGIN), null);
  assert.equal(pageProblem("Network.responseReceived", { response: { status: 404 } }), null);
});

test("a page renamed for a screenshot shows another profile folder and is otherwise untouched", () => {
  const written = [];
  const nodes = ["iqleb convert C:\\Users\\kim\\a.csv --to json", "Convert"].map((text) => ({
    get nodeValue() {
      return text;
    },
    set nodeValue(value) {
      written.push(value);
    },
  }));
  let at = -1;
  const walker = {
    nextNode: () => ++at < nodes.length,
    get currentNode() {
      return nodes[at];
    },
  };
  const page = vm.createContext({ document: { createTreeWalker: () => walker }, NodeFilter: { SHOW_TEXT: 4 } });
  vm.runInContext(`(${renameOnPage})(...${JSON.stringify(["C:\\Users\\kim", "C:\\Users\\user"])})`, page);
  assert.deepEqual(written, ["iqleb convert C:\\Users\\user\\a.csv --to json"]);
});

test("a screenshot waits for the fades that are running and the frame after them, not for endless or paused animations", async () => {
  const never = new Promise(() => {});
  const animation = (playState, endTime, finished) => ({ playState, finished, effect: { getComputedTiming: () => ({ endTime }) } });
  let end;
  const fade = new Promise((resolve) => (end = resolve));
  const animations = [animation("running", 160, fade), animation("running", 90, Promise.reject(new Error("cancelled"))), animation("running", Infinity, never), animation("paused", 160, never)];
  const steps = [];
  const requestAnimationFrame = (run) => setTimeout(() => (steps.push("frame"), run()));
  const waiting = vm.runInNewContext(`(${settled})()`, { document: { getAnimations: () => animations }, requestAnimationFrame }).then(() => steps.push("ready"));
  await new Promise((resolve) => setTimeout(resolve, 5));
  steps.push("end");
  end();
  await waiting;
  assert.deepEqual(steps, ["end", "frame", "frame", "ready"]);
});

test("key names, unfilled placeholders and raw plural sources are missing-key text", () => {
  assert.deepEqual(
    missingKeyText(["convertAnother", "Saved in {folder}", "one file|other {count} files", " Convert another ", "data.csv", "GeoJSON", "تحويل", "a | b"]),
    ["convertAnother", "Saved in {folder}", "one file|other {count} files"],
  );
});

test("only the dev server address is the dev URL", () => {
  assert.equal(devUrl("http://localhost:1420/"), true);
  assert.equal(devUrl("http://tauri.localhost/"), false);
  assert.equal(devUrl("http://localhost:1421/"), false);
});

test("new entries are the names absent before", () => {
  assert.deepEqual(newEntries(["a.csv"], ["a.csv", "a.json"]), ["a.json"]);
});

test("placeholders are filled and unknown ones are kept", () => {
  assert.equal(fillPlaceholders("Opens {folder} in {app}", { folder: "/tmp/w" }), "Opens /tmp/w in {app}");
});

test("an expected install kind must match app_info, and an installed copy must carry the CLI", () => {
  assert.deepEqual(installProblems({ installKind: "windows-zip", cliInstalled: false }, null), []);
  assert.deepEqual(installProblems({ installKind: "windows-zip", cliInstalled: false }, "windows-zip"), []);
  assert.deepEqual(installProblems({ installKind: "windows-installer", cliInstalled: true }, "windows-installer"), []);
  assert.deepEqual(installProblems({ installKind: "microsoft-store", cliInstalled: true }, "microsoft-store"), []);
  assert.deepEqual(installProblems({ installKind: "microsoft-store", cliInstalled: false }, "microsoft-store"), [
    "app_info cliInstalled is false, not true, for a microsoft-store install",
  ]);
  assert.deepEqual(installProblems({ installKind: "windows-zip", cliInstalled: false }, "windows-installer"), [
    "app_info installKind is windows-zip, not windows-installer",
    "app_info cliInstalled is false, not true, for a windows-installer install",
  ]);
  assert.deepEqual(installProblems({ installKind: "windows-installer", cliInstalled: true }, "windows-zip"), ["app_info installKind is windows-installer, not windows-zip"]);
});
