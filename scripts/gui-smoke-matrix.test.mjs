import assert from "node:assert/strict";
import { test } from "node:test";
import vm from "node:vm";
import { compareStops, MATRIX_SCRIPT } from "./gui-smoke-matrix.mjs";

test("late Tab focus cannot enter the F6 order, but a wrong first region still fails", () => {
  const events = new Map();
  const window = {
    addEventListener: (type, listen) => events.set(type, listen),
    removeEventListener: (type) => events.delete(type),
  };
  const regions = ["topbar", "stage"].map((region) => ({
    dataset: { region },
    tabIndex: 0,
    checkVisibility: () => true,
    matches: () => false,
    closest(selector) { return selector === "[data-region]" ? this : null; },
    focus() {
      if (document.activeElement === this) return;
      document.activeElement = this;
      this.focusIn();
    },
    focusIn() {
      events.get("focusin")({ type: "focusin", target: this, stopImmediatePropagation() {} });
    },
  }));
  const document = {
    body: { querySelectorAll: () => regions },
    addEventListener() {},
    createRange() {},
    querySelector: () => null,
    querySelectorAll: () => [],
  };
  vm.runInNewContext(MATRIX_SCRIPT, { window, document });
  const matrix = window.__matrix__;
  const [bar, stage] = regions;
  for (const first of [stage, bar, null]) {
    matrix.startWalk();
    stage.focus();
    bar.focus();
    assert.equal(matrix.tabbed().length, 0);
    if (first) {
      bar.focusIn();
      events.get("keydown")?.({ key: "F6" });
      first.focus();
      events.get("keydown")?.({ key: "F6" });
    } else {
      stage.focus();
    }
    bar.focus();
    const failures = matrix.cycled();
    assert.equal(failures.length, first === stage ? 0 : 1);
    if (first === bar) assert.match(failures[0][2], /after the first F6 found the focus in topbar$/);
  }
});

test("a Tab stop that only one theme has is named", () => {
  assert.deepEqual(compareStops(["a", "b"], ["a", "b"]), []);
  assert.match(compareStops(["a", "b", "b"], ["a", "b", "c"])[0][2], /only in light: b, only in dark: c$/);
});

test("speak waits for React settings.lang, document lang/dir, fonts.ready, and two settled passes", async () => {
  const events = [];
  let releaseFonts;
  const fontsReady = new Promise((resolve) => {
    releaseFonts = resolve;
  });
  const settings = {
    lang: "en",
    setLang(next) {
      events.push(`setLang:${next}`);
      setTimeout(() => {
        document.documentElement.lang = next;
        events.push("domLang");
      }, 5);
      setTimeout(() => {
        document.documentElement.dir = next === "ar" ? "rtl" : "ltr";
        events.push("domDir");
      }, 15);
      setTimeout(() => {
        rootFiber.memoizedProps.settings = { ...settings, lang: next };
        events.push("reactLang");
        releaseFonts();
      }, 25);
    },
  };
  const rootFiber = { memoizedProps: { settings }, child: null, sibling: null };
  const frameEl = { __reactFiber$test: { return: rootFiber } };
  const rootEl = { __reactContainer$test: { stateNode: { current: rootFiber } } };
  const window = {
    __CALLS__: [{ cmd: "inspect_file" }],
    addEventListener() {},
    removeEventListener() {},
  };
  const document = {
    documentElement: { lang: "en", dir: "ltr" },
    fonts: {
      get ready() {
        events.push("fontsReadyRead");
        return fontsReady.then(() => {
          events.push("fontsReadyDone");
        });
      },
    },
    body: { querySelectorAll: () => [] },
    addEventListener() {},
    createRange() {},
    getElementById: (id) => (id === "root" ? rootEl : null),
    querySelector: (selector) => (selector === ".frame" ? frameEl : null),
    querySelectorAll: () => [],
  };
  let settledFrames = 0;
  const requestAnimationFrame = (fn) => {
    settledFrames++;
    setTimeout(fn, 0);
  };
  vm.runInNewContext(MATRIX_SCRIPT, { window, document, requestAnimationFrame, setTimeout });
  const speakPromise = window.__matrix__.speak("ar").then(() => {
    window.__CALLS__.push({ cmd: "save_settings" });
  });
  await new Promise((resolve) => setTimeout(resolve, 12));
  assert.equal(events.includes("fontsReadyRead"), false);
  window.__CALLS__.push({ cmd: "save_settings" });
  await speakPromise;
  assert.ok(events.indexOf("reactLang") < events.indexOf("fontsReadyRead"));
  assert.ok(events.indexOf("fontsReadyDone") < events.length);
  assert.equal(settledFrames, 4);
  assert.deepEqual(window.__CALLS__.map((call) => call.cmd), ["inspect_file", "save_settings"]);
});
