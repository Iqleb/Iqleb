import assert from "node:assert/strict";
import { test } from "node:test";
import vm from "node:vm";
import {
  FANOUT_ROW_REFLOW_SCRIPT,
  DEFAULT_WAIT_MS,
  DOCK_FLUSH_SCRIPT,
  ERROR_REFLOW_SCRIPT,
  FOCUS_UNDER_DOCK_SCRIPT,
  HINT_DIRECTION_SCRIPT,
  READABLE_META_SCRIPT,
  isDockFlush,
  languageScript,
  loadReady,
  middayZone,
  openFileReady,
  readSettled,
  resolveWaitMs,
  waitUntil,
  waitWhile,
} from "./gui-smoke-wait.mjs";

function emptyDomContext() {
  return {
    document: {
      activeElement: null,
      body: {},
      documentElement: { lang: "en", dir: "ltr" },
      querySelector() {
        return null;
      },
      querySelectorAll() {
        return [];
      },
      getElementById() {
        return null;
      },
      createElement() {
        return {
          style: {},
          getBoundingClientRect: () => ({ left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0 }),
          remove() {},
        };
      },
    },
    getComputedStyle(target) {
      if (!target || typeof target !== "object") {
        throw new TypeError("Failed to execute 'getComputedStyle' on 'Window': parameter 1 is not of type 'Element'.");
      }
      return { direction: "ltr", lineHeight: "16px", position: "static" };
    },
  };
}

test("waitUntil polls until probe becomes truthy", async () => {
  let calls = 0;
  const ok = await waitUntil(() => {
    calls += 1;
    return calls >= 3;
  }, 500, 1, async () => {});
  assert.equal(ok, true);
  assert.equal(calls, 3);
});

test("waitWhile returns false when predicate clears", async () => {
  let calls = 0;
  const still = await waitWhile(() => {
    calls += 1;
    return calls < 3;
  }, 500, 1, async () => {});
  assert.equal(still, false);
  assert.equal(calls, 3);
});

test("default wait budget is load-resilient and configurable via GUI_SMOKE_WAIT_MS", () => {
  assert.ok(DEFAULT_WAIT_MS >= 12000);
  assert.equal(resolveWaitMs({}), DEFAULT_WAIT_MS);
  assert.equal(resolveWaitMs({ GUI_SMOKE_WAIT_MS: "25000" }), 25000);
  assert.equal(resolveWaitMs({ GUI_SMOKE_WAIT_MS: "0" }), DEFAULT_WAIT_MS);
  assert.equal(resolveWaitMs({ GUI_SMOKE_WAIT_MS: "abc" }), DEFAULT_WAIT_MS);
});

test("loadReady fails when initial screen never mounts and waits for target language", async () => {
  await assert.rejects(
    () =>
      loadReady({
        applySeed: async () => {},
        collectCsp: async () => {},
        navigate: async () => {},
        waitFor: async () => false,
        evalJs: async () => true,
      }),
    /timed out/i,
  );

  let langChecks = 0;
  await loadReady({
    applySeed: async () => {},
    collectCsp: async () => {},
    navigate: async () => {},
    waitFor: async () => true,
    evalJs: async (expr) => {
      assert.equal(expr, languageScript("ar"));
      langChecks += 1;
      return langChecks >= 2;
    },
    waitFn: async () => {},
    next: { settings: { language: "ar" } },
    timeoutMs: 500,
  });
  assert.equal(langChecks, 2);
});

test("openFileReady rejects failed primary click, timed-out transition, missing post-open panel, and unsettled ar lang", async () => {
  const baseDeps = () => ({
    loadPage: async () => {},
    resetCalls: async () => {},
    clickPrimary: async () => true,
    wait: async () => {},
    waitGone: async () => false,
    waitFor: async () => true,
    waitLang: async () => true,
    openAllSettings: async () => {},
    timeoutMs: 500,
  });

  await assert.rejects(
    () => openFileReady({ ...baseDeps(), clickPrimary: async () => false }),
    /\.start \.primary/,
  );

  await assert.rejects(
    () => openFileReady({ ...baseDeps(), waitGone: async () => true }),
    /timed out/i,
  );

  await assert.rejects(
    () => openFileReady({ ...baseDeps(), waitFor: async () => false }),
    /post-open/i,
  );

  await assert.rejects(
    () => openFileReady({ ...baseDeps(), waitLang: async () => false, next: { settings: { language: "ar" } } }),
    /language ar/,
  );

  const steps = [];
  await openFileReady({
    loadPage: async () => steps.push("load"),
    resetCalls: async () => steps.push("reset"),
    clickPrimary: async () => {
      steps.push("click");
      return true;
    },
    wait: async () => steps.push("wait"),
    waitGone: async () => {
      steps.push("gone");
      return false;
    },
    waitFor: async (sel) => {
      assert.match(sel, /\.panel > \.bar/);
      assert.match(sel, /\.plan__table/);
      assert.match(sel, /\.error/);
      steps.push("ready");
      return true;
    },
    waitLang: async (lang) => {
      steps.push(`lang:${lang}`);
      return true;
    },
    openAllSettings: async () => steps.push("allsettings"),
    next: { settings: { language: "ar" } },
    timeoutMs: 500,
  });
  assert.deepEqual(steps, ["load", "reset", "click", "wait", "gone", "ready", "lang:ar", "allsettings"]);
});

test("DOCK_FLUSH_SCRIPT and HINT_DIRECTION_SCRIPT return diagnostics without throwing when elements are null", () => {
  const dockResult = vm.runInNewContext(DOCK_FLUSH_SCRIPT, emptyDomContext());
  assert.equal(dockResult, "missing dock");
  assert.equal(isDockFlush(dockResult), false);
  assert.equal(isDockFlush("flush"), true);
  assert.equal(isDockFlush("static"), true);
  assert.equal(isDockFlush("100 vs 200"), false);

  const hintResult = vm.runInNewContext(HINT_DIRECTION_SCRIPT, emptyDomContext());
  assert.equal(hintResult, null);
});

test("DOCK_FLUSH_SCRIPT reports missing app and HINT_DIRECTION_SCRIPT reads rtl help direction", () => {
  const dockEl = {
    style: { position: "" },
    getBoundingClientRect: () => ({ bottom: 200 }),
  };
  const missingAppCtx = {
    document: {
      querySelector(sel) {
        return sel.includes(".bar") ? dockEl : null;
      },
    },
    getComputedStyle() {
      return { position: "sticky" };
    },
  };
  assert.equal(vm.runInNewContext(DOCK_FLUSH_SCRIPT, missingAppCtx), "missing app");

  const helpEl = {};
  const rtlHintCtx = (describedBy) => ({
    document: {
      querySelector(sel) {
        return sel.includes(".inspect__settings input[type=text]")
          ? { getAttribute: (name) => (name === "aria-describedby" ? describedBy : null) }
          : null;
      },
      getElementById(id) {
        return id === "hint-1" ? helpEl : null;
      },
    },
    getComputedStyle(target) {
      return target === helpEl ? { direction: "rtl" } : { direction: "ltr" };
    },
  });
  for (const ids of ["hint-1", "hint-1 extra-id"]) assert.equal(vm.runInNewContext(HINT_DIRECTION_SCRIPT, rtlHintCtx(ids)), "rtl", ids);
});

test("reflow and focus probe scripts return null instead of throwing when queried elements are absent", () => {
  for (const script of [
    FOCUS_UNDER_DOCK_SCRIPT,
    READABLE_META_SCRIPT,
    ERROR_REFLOW_SCRIPT,
    FANOUT_ROW_REFLOW_SCRIPT,
  ]) {
    assert.equal(vm.runInNewContext(script, emptyDomContext()), null);
  }
});

test("a style is read only after the transitions that draw it have finished", async () => {
  class CSSTransition {
    constructor(playState) {
      this.playState = playState;
    }
  }
  const page = (frames) => {
    const spinner = { playState: "running" };
    const getAnimations = () => [spinner, new CSSTransition(frames[0])];
    return {
      evalJs: async (script) => vm.runInNewContext(script, { CSSTransition, document: { getAnimations } }),
      read: async () => frames[0],
    };
  };
  const slow = ["running", "running", "finished"];
  const drawn = page(slow);
  assert.deepEqual(await readSettled(drawn.evalJs, drawn.read, 1000, async () => slow.shift()), { moving: false, seen: "finished" });
  const stuck = page(["running"]);
  assert.deepEqual(await readSettled(stuck.evalJs, stuck.read, 5), { moving: true, seen: "running" });
});

test("the smoke test starts at midday whatever the hour is", () => {
  for (let hour = 0; hour < 24; hour += 1) {
    const now = new Date(Date.UTC(2027, 0, 1, hour, 55));
    const zone = middayZone(now);
    assert.equal(now.toLocaleTimeString("en-GB", { timeZone: zone }), "12:55:00", `${hour} ${zone}`);
  }
});
