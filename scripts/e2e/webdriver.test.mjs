import assert from "node:assert/strict";
import { test } from "node:test";
import vm from "node:vm";
import { closeWindow } from "./steps.mjs";
import { asyncScript, clickActions, createClient, createWebDriver, dragActions, exitWrapper, hoverActions, keyActions, sessionCapabilities, watchPage } from "./webdriver.mjs";

function runScript(script) {
  return new Promise((resolve) => new Function(script)(resolve));
}

test("a chord becomes key actions that press modifiers first and release them last", () => {
  assert.deepEqual(keyActions("Control+,")[0].actions, [
    { type: "keyDown", value: "" },
    { type: "keyDown", value: "," },
    { type: "keyUp", value: "," },
    { type: "keyUp", value: "" },
  ]);
  assert.deepEqual(keyActions("Control+Shift+k")[0].actions.map((action) => `${action.type} ${action.value}`), [
    "keyDown ",
    "keyDown ",
    "keyDown k",
    "keyUp k",
    "keyUp ",
    "keyUp ",
  ]);
  assert.deepEqual(keyActions("Escape")[0].actions.map((action) => action.value), ["", ""]);
  assert.throws(() => keyActions("Hyper+k"), /unknown modifier 'Hyper'/);
});

test("the help and region keys, the row and column keys and the terminal chord are sent as WebDriver key values", () => {
  assert.deepEqual(
    ["F1", "F6", "Home", "End", "ArrowLeft", "ArrowRight"].map((chord) => keyActions(chord)[0].actions[0].value),
    ["\uE031", "\uE036", "\uE011", "\uE010", "\uE012", "\uE014"],
  );
  assert.deepEqual(keyActions("Control+`")[0].actions.map((action) => action.value), ["\uE009", "`", "`", "\uE009"]);
});

test("a click is a mouse move to whole viewport pixels, a press and a release", () => {
  const [pointer] = clickActions({ x: 10.6, y: 20.2 });
  assert.equal(pointer.parameters.pointerType, "mouse");
  assert.deepEqual(pointer.actions.map((action) => action.type), ["pointerMove", "pointerDown", "pointerUp"]);
  assert.deepEqual([pointer.actions[0].x, pointer.actions[0].y, pointer.actions[0].origin], [11, 20, "viewport"]);
});

test("hovering is one mouse move and no press", () => {
  const [pointer] = hoverActions({ x: 10.6, y: 20.2 });
  assert.equal(pointer.parameters.pointerType, "mouse");
  assert.deepEqual(pointer.actions.map(({ type, x, y }) => [type, x, y]), [["pointerMove", 11, 20]]);
});

test("a drag holds the button through every move and releases where it ends", () => {
  const [pointer] = dragActions({ x: 100.4, y: 40 }, [{ x: 60, y: 40 }, { x: 20.2, y: 48 }]);
  assert.equal(pointer.parameters.pointerType, "mouse");
  assert.deepEqual(pointer.actions.map(({ type, x, y }) => (type === "pointerMove" ? `${x},${y}` : type)), ["100,40", "pointerDown", "60,40", "20,48", "pointerUp"]);
});

test("the async script returns a function's value, undefined as null, and a thrown error", async () => {
  assert.deepEqual(await runScript(asyncScript((a, b) => a + b, [40, 2])), { ok: true, value: 42, problems: [] });
  assert.deepEqual(await runScript(asyncScript(() => undefined, [])), { ok: true, value: null, problems: [] });
  assert.deepEqual(await runScript(asyncScript(async () => "later", [])), { ok: true, value: "later", problems: [] });
  assert.deepEqual(await runScript(asyncScript("1 + 2", [])), { ok: true, value: 3, problems: [] });
  const thrown = await runScript(asyncScript(() => {
    throw new Error("boom");
  }, []));
  assert.equal(thrown.ok, false);
  assert.match(thrown.thrown, /boom/);
});

test("a watched page notes console errors, uncaught exceptions, unhandled rejections and files that did not load", () => {
  const heard = {};
  const printed = [];
  const page = vm.createContext({ console: { error: (...parts) => printed.push(parts) }, addEventListener: (type, listener) => (heard[type] = listener) });
  vm.runInContext(`(${watchPage})(); console.error("bad", 7);`, page);
  heard.error({ message: "Error: boom", filename: "a.js", lineno: 4 });
  heard.error({ target: { src: "http://h/missing.png" } });
  heard.unhandledrejection({ reason: { kind: "read-failed", message: "x" } });
  heard.unhandledrejection({ reason: new Error("late") });
  const seen = vm.runInContext("__PROBLEMS__.splice(0)", page);
  assert.deepEqual([...seen.slice(0, 3)], ["console.error: bad 7", "Uncaught at a.js:4: Error: boom", "Failed to load http://h/missing.png"]);
  assert.equal(seen[3], 'Unhandled rejection: {"kind":"read-failed","message":"x"}');
  assert.match(seen[4], /^Unhandled rejection: Error: late/);
  assert.deepEqual(printed, [["bad", 7]]);
});

test("every answer hands over what the page noted since the last one", async () => {
  const problems = [];
  const answer = (value, ...noted) => ({ value: { ok: true, value, problems: noted } });
  const { fetchImpl } = fakeFetch([answer(1, "first"), answer(2), { value: { ok: false, thrown: "Error: bad", problems: ["second"] } }]);
  const driver = createWebDriver(createClient("http://h", { fetchImpl }), "abc", problems);
  await driver.evaluate("1");
  await driver.evaluate("2");
  await assert.rejects(driver.evaluate("x"), /page threw/);
  assert.deepEqual(problems, ["first", "second"]);
  globalThis.__PROBLEMS__ = ["noted"];
  assert.deepEqual((await runScript(asyncScript("1", []))).problems, ["noted"]);
  assert.deepEqual((await runScript(asyncScript("1", []))).problems, []);
  delete globalThis.__PROBLEMS__;
});

test("the session asks WebKitWebDriver to start the given binary with the files", () => {
  assert.deepEqual(sessionCapabilities("/tmp/x/iqleb-app", ["/w/a.csv"]), {
    capabilities: { alwaysMatch: { "webkitgtk:browserOptions": { binary: "/tmp/x/iqleb-app", args: ["/w/a.csv"] } } },
  });
});

test("the wrapper runs the app with its arguments and records its exit code", () => {
  assert.equal(exitWrapper("/usr/bin/iqleb-app", "/tmp/x/exit-code"), '#!/bin/sh\n"/usr/bin/iqleb-app" "$@"\necho "$?" > "/tmp/x/exit-code"\n');
});

function fakeFetch(answers) {
  const calls = [];
  const fetchImpl = async (url, init) => {
    calls.push({ url, method: init.method, body: init.body && JSON.parse(init.body) });
    const { status = 200, value } = answers.shift();
    return { ok: status < 400, status, json: async () => ({ value }) };
  };
  return { calls, fetchImpl };
}

test("the client returns the value and names a WebDriver error", async () => {
  const { calls, fetchImpl } = fakeFetch([{ value: { ready: true } }, { status: 404, value: { error: "no such element", message: "none" } }]);
  const call = createClient("http://127.0.0.1:1", { fetchImpl });
  assert.deepEqual(await call("GET", "/status"), { ready: true });
  await assert.rejects(call("POST", "/session/s/element", { using: "css selector" }), /WebDriver POST \/session\/s\/element: no such element: none/);
  assert.equal(calls[1].url, "http://127.0.0.1:1/session/s/element");
  assert.deepEqual(calls[1].body, { using: "css selector" });
});

test("evaluate and press go to the session's routes", async () => {
  const { calls, fetchImpl } = fakeFetch([{ value: { ok: true, value: 7 } }, { value: { ok: false, thrown: "Error: bad" } }, { value: null }]);
  const driver = createWebDriver(createClient("http://h", { fetchImpl }), "abc");
  assert.equal(await driver.evaluate((n) => n, 7), 7);
  assert.equal(calls[0].url, "http://h/session/abc/execute/async");
  assert.deepEqual(calls[0].body.args, []);
  await assert.rejects(driver.evaluate("x"), /page threw: Error: bad/);
  await driver.press("Enter");
  assert.equal(calls[2].url, "http://h/session/abc/actions");
  assert.equal(calls[2].body.actions[0].actions[0].value, "");
});

test("drag measures the element after the pointer guard and sends one pointer sequence", async () => {
  const at = { value: { ok: true, value: { x: 10, y: 20 } } };
  const { calls, fetchImpl } = fakeFetch([at, at, { value: null }]);
  await createWebDriver(createClient("http://h", { fetchImpl }), "abc").drag(".handle", 40);
  const { actions } = calls[2].body.actions[0];
  assert.equal(calls[2].url, "http://h/session/abc/actions");
  assert.deepEqual([actions[0].x, actions.at(-2).x, actions.at(-2).y, actions.at(-1).type], [10, 50, 20, "pointerUp"]);
});

test("Close accepts an app that is gone before WebKitWebDriver answers, but not one that was gone before the press or that failed", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const gone = () => Promise.reject(new Error("Session terminated without a reply"));
  const app = (exit, answer, found = async () => {}) => ({ driver: { waitFor: found, click: answer, evaluate: answer }, exit: Promise.resolve(exit), disconnect: () => {} });
  await closeWindow(app(0, gone));
  await closeWindow(app(0, gone), { click: false });
  await assert.rejects(closeWindow(app(0, gone, gone)), /Session terminated without a reply/);
  await assert.rejects(closeWindow(app(1, async () => {})), /exit: 1\)/);
  await assert.rejects(closeWindow(app("SIGSEGV", gone)), /exit: SIGSEGV; Session terminated without a reply\)/);
});
