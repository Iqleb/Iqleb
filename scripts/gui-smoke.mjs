#!/usr/bin/env node
// Runtime smoke test for desktop UI in headless Chromium.

import http from "node:http";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { findChrome } from "./gui-smoke-chrome.mjs";
import { pageProblem } from "./e2e/checks.mjs";
import { killChromeTree, removeProfileDir } from "./gui-smoke-cleanup.mjs";
import { coordinate, partClaimer } from "./gui-smoke-parallel.mjs";
import {
  DOCK_FLUSH_SCRIPT,
  ERROR_REFLOW_SCRIPT,
  FOCUS_UNDER_DOCK_SCRIPT,
  HINT_DIRECTION_SCRIPT,
  FANOUT_ROW_REFLOW_SCRIPT,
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
import { createMatrix, MATRIX_SCRIPT } from "./gui-smoke-matrix.mjs";
import { DEFAULT_MAX_RATIO, DEFAULT_TOLERANCE, decodePng, diffPng, encodePng } from "./png-diff.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const DIST = path.join(ROOT, "dist", "frontend");
process.env.TZ = middayZone(new Date());

// Ephemeral port allocation.
async function freePort() {
  return new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.on("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

// ---------------------------------------------------------------- chromium --
const CHROME = findChrome();
if (!CHROME) {
  if (process.env.CI) {
    console.error(
      "gui-smoke: no Chromium found. CI runners are expected to provide one — " +
        "a silent skip here would report success without exercising anything.",
    );
    process.exit(1);
  }
  console.log("gui-smoke: no Chromium found (set $CHROME to run this check) — skipping.");
  process.exit(0);
}
if (!fs.existsSync(path.join(DIST, "index.html"))) {
  console.error("gui-smoke: dist/frontend/ is missing. Run `pnpm build` first.");
  process.exit(1);
}
const BASELINE = process.env.GUI_SMOKE_BASELINE;
const UPDATE_BASELINE = process.env.GUI_SMOKE_UPDATE_BASELINE === "1";
const DIFFS = process.env.GUI_SMOKE_DIFFS || path.join("target", "shots-diff");
const DIFF_TOLERANCE = Number(process.env.GUI_SMOKE_DIFF_TOLERANCE ?? DEFAULT_TOLERANCE);
const DIFF_MAX_RATIO = Number(process.env.GUI_SMOKE_DIFF_MAX_RATIO ?? DEFAULT_MAX_RATIO);
if (UPDATE_BASELINE && !BASELINE) {
  console.error("gui-smoke: GUI_SMOKE_UPDATE_BASELINE=1 needs GUI_SMOKE_BASELINE=<dir>.");
  process.exit(1);
}
if (!(DIFF_TOLERANCE >= 0) || !(DIFF_MAX_RATIO >= 0)) {
  console.error("gui-smoke: GUI_SMOKE_DIFF_TOLERANCE and GUI_SMOKE_DIFF_MAX_RATIO must be non-negative numbers.");
  process.exit(1);
}
const COMPARE = Boolean(BASELINE) && !UPDATE_BASELINE;
if (!process.env.GUI_SMOKE_RESULT) process.exit(await coordinate(fileURLToPath(import.meta.url), { compare: COMPARE, baseline: BASELINE }));

// ----------------------------------------------------------- static server --
const TYPES = {
  ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml",
  ".woff2": "font/woff2", ".png": "image/png",
};
const CSP = JSON.parse(fs.readFileSync(path.join(ROOT, "src-tauri", "tauri.conf.json"), "utf8")).app.security.csp;
const server = http.createServer((req, res) => {
  const rel = req.url.split("?")[0] === "/" ? "/index.html" : req.url.split("?")[0];
  const file = path.join(DIST, rel);
  if (rel === "/favicon.ico") return res.writeHead(204).end();
  if (!file.startsWith(DIST) || !fs.existsSync(file)) {
    res.writeHead(404, { "content-security-policy": CSP });
    return res.end();
  }
  res.writeHead(200, {
    "content-type": TYPES[path.extname(file)] ?? "application/octet-stream",
    "content-security-policy": CSP,
  });
  fs.createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const origin = `http://127.0.0.1:${server.address().port}`;

// -------------------------------------------------------------------- CDP ---
const CDP_PORT = await freePort();
const profileDir = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-gui-smoke-"));

// Detach so cleanup signals Chromium's entire process group. Keep stderr so a
// launch failure (missing shared library, sandbox rejection, unknown flag)
// lands in the thrown error instead of a bare "never exposed a CDP endpoint".
let chromeStderr = "";
let chromeSpawnError = null;
const chrome = spawn(CHROME, [
  "--headless=new", "--accept-lang=en-US", `--remote-debugging-port=${CDP_PORT}`, "--no-sandbox",
  "--disable-gpu", "--disable-dev-shm-usage", "--enable-blink-features=ComputedAccessibilityInfo", `--user-data-dir=${profileDir}`,
  "--blink-settings=primaryHoverType=2,availableHoverTypes=2,primaryPointerType=4,availablePointerTypes=4", "about:blank",
], { stdio: ["ignore", "ignore", "pipe"], detached: true });
chrome.stderr.on("data", (chunk) => { chromeStderr += chunk; });
chrome.on("error", (error) => { chromeSpawnError = error; });

// Clean up Chromium, static server, and temporary profile on exit.
process.on("exit", () => {
  killChromeTree(chrome);
  server.close();
  removeProfileDir(profileDir);
});

const wsUrl = await (async () => {
  for (let i = 0; i < 160; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${CDP_PORT}/json/version`);
      return (await r.json()).webSocketDebuggerUrl;
    } catch { await new Promise((r) => setTimeout(r, 250)); }
  }
  const detail = [
    chromeSpawnError && `spawn failed: ${chromeSpawnError.message}`,
    chromeStderr.trim() && `chromium stderr:\n${chromeStderr.trim().split("\n").slice(-20).join("\n")}`,
  ].filter(Boolean).join("\n");
  throw new Error(`chromium never exposed a CDP endpoint after 40s${detail ? `\n${detail}` : ""}`);
})();

const ws = new WebSocket(wsUrl);
await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
let nextId = 1;
const pending = new Map();
const results = [];
const pageProblems = [];
let screen = "";
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); }
  const problem = pageProblem(msg.method, msg.params);
  if (problem) pageProblems.push([problem, `after "${results.at(-1)?.name ?? "the start"}" on the screen ${screen}`]);
};
// Bound CDP round trips with a timeout.
const send = (method, params = {}, sessionId, timeoutMs = 60000) =>
  new Promise((resolve, reject) => {
    const id = nextId++;
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`CDP call '${method}' timed out after ${timeoutMs}ms`));
    }, timeoutMs);
    pending.set(id, (msg) => { clearTimeout(timer); resolve(msg); });
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });

const { result: target } = await send("Target.createTarget", { url: "about:blank" });
const { result: attached } = await send("Target.attachToTarget", { targetId: target.targetId, flatten: true });
const session = attached.sessionId;
await send("Runtime.enable", {}, session);
await send("Log.enable", {}, session);
await send("Page.enable", {}, session);
await send("Emulation.setFocusEmulationEnabled", { enabled: true }, session);
await send("Emulation.setTimezoneOverride", { timezoneId: process.env.TZ }, session);
const hostNeutralMedia = [
  { name: "forced-colors", value: "none" },
  { name: "prefers-contrast", value: "no-preference" },
];
await send("Emulation.setEmulatedMedia", { features: hostNeutralMedia }, session);

// Stubbed Tauri host.
const STUB = `
localStorage.removeItem("iqleb.language");
window.__CALLS__ = [];
window.__H__ = {};
window.__LT__ = [];
new PerformanceObserver((list) => list.getEntries().forEach((e) => window.__LT__.push(e.duration))).observe({ entryTypes: ["longtask"] });
window.__emit = (event, payload) => window["_cb" + window.__H__[event]]({ event, id: 0, payload });
window.__CSP__ = [];
document.addEventListener('securitypolicyviolation', (e) => window.__CSP__.push(e.violatedDirective + ' ' + e.blockedURI));
// Seeded by a second init script that is registered per-navigation, so read it
// lazily: this script runs first and must not capture an unset value.
const next = () => window.__SEED__ || {};
// Every column the engine returns carries statistics, so a check that
// overrides \`columns\` gets them filled in rather than having to spell them out.
const STATS = { nullCount: 0, min: "1", max: "2", distinct: 2, distinctExact: true };
const inspection = (over) => {
  const info = Object.assign({
    format: "csv",
    columns: [{ name: "a", type: "integer" }, { name: "b", type: "string" }],
    rowCount: 2, sample: [["1","x"],["2","y"]],
    sheetNames: [], looksNonTabular: false, suggestedDelimiter: null, notes: [],
    statsScope: { source: "scan", rows: 2, complete: true },
    fileBytes: 48213,
    noteDetails: [],
    previewBlocks: [],
    // The engine always sends both; \`image\` is null for tabular.
    family: "tabular", image: null, document: null, pdf: null,
  }, over || {});
  info.columns = info.columns.map((c) => Object.assign({ stats: STATS }, c));
  return info;
};
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
window.__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
  transformCallback(cb) { const id = Math.random(); window["_cb" + id] = cb; return id; },
  unregisterCallback() {},
  convertFileSrc(p) { return p; },
  async invoke(cmd, args) {
    window.__CALLS__.push({ cmd, args: JSON.parse(JSON.stringify(args || {})) });
    // A seeded command failure, rejected the way a real Tauri command
    // rejects: the AppError object itself (kind + message + fields). Nothing
    // else here can drive the error surface, since the stub never reaches an
    // engine that could fail on its own.
    const fail = next().fail;
    if (fail && fail.cmd === cmd && !(fail.fixedBy && args.dialect && args.dialect[fail.fixedBy])) {
      if (fail.afterMs) await new Promise((resolve) => setTimeout(resolve, fail.afterMs));
      throw fail.error;
    }
    switch (cmd) {
      case "plugin:dialog|open": return next().pick || ["/tmp/data.csv"];
      case "plugin:event|listen": window.__H__[args.event] = args.handler; return 0;
      case "plugin:event|unlisten": return null;
      case "plugin:app|version": return "0.1.0";
      case "app_info": return { version: "0.1.0", arch: "x64", commit: "1a2b3c4d5", platform: next().platform || "windows", installKind: "other", updatePageUrl: "https://github.com/Iqleb/Iqleb/releases", ...next().appInfo };
      case "third_party_notices": return (await fetch("/licenses/THIRD-PARTY-NOTICES.md")).text();
      case "finder_menu_status": return { enabled: true, state: "installed" };
      case "set_finder_menu": return { enabled: args.enabled, state: args.enabled ? "installed" : "absent" };
      case "take_launch_paths": return next().handed || null;
      case "plugin:window|is_maximized": return next().maximized === true;
      case "load_settings": return { firstLightSeen: true, lastSeenVersion: "0.1.0", ...(next().settings?.target ? {} : { routes: { csv: { to: "parquet", updatedAt: 1 } } }), ...next().settings };
      case "save_settings": return null;
      case "load_history": return next().history || [];
      case "clear_history": return true;
      case "remove_history_entries": return true;
      case "inspect_file":
        if (next().deferInspect) return new Promise(() => {});
        if (next().inspectMs) await new Promise((resolve) => setTimeout(resolve, next().inspectMs));
        if (args.path === ((next().outcome || {}).outputPath || "/tmp/data.parquet") && window.__CALLS__.some((c) => c.cmd === "convert_file")) {
          if (!next().readBack) throw { kind: "read-failed", message: "x", fields: { path: args.path } };
          return inspection(next().readBack);
        }
        if (args.dialect && args.dialect.allStrings && next().written) return inspection(Object.assign({}, next().inspection, next().written));
        return inspection(next().inspection);
      case "convert_combined_pdf":
      case "convert_file":
        if (next().deferConvert) return new Promise((resolve) => { window.__finishConvert = resolve; });
        return { durationMs: 400, ...(next().outcome ||
          { rows: 2, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/data.parquet" }) };
      case "cancel_conversion": return true;
      case "plan_output": return next().planned || [{ path: "/tmp/data.parquet", replaces: false, renamed: false }];
      case "choose_output_folder": return next().folder || null;
      case "file_sizes": return next().fileSizes || (args.paths || []).map(() => 48213);
      case "path_kinds": return (args.paths || []).map((path) => (path.split("/").pop().includes(".") ? "file" : "folder"));
      case "image_thumbnail": {
        const [width, height] = next().thumbnail || [480, 320];
        const canvas = new OffscreenCanvas(width, height);
        const paint = canvas.getContext("2d");
        paint.fillStyle = "#008000";
        paint.fillRect(0, 0, width, height);
        paint.fillStyle = "#F2C94C";
        paint.fillRect(0, height - 120, width, 120);
        return (await canvas.convertToBlob({ type: "image/png" })).arrayBuffer();
      }
      case "estimate_pdf_pages":
        return next().estimate || { pages: 12, maxPages: 5000 };
      case "plan_pdf_pages":
        return next().pagePlan || { pages: [], totalPages: 0 };
      case "plan_split":
        if (next().deferCount) return new Promise(() => {});
        return next().splitPlans?.[args.split.column ?? "rows"] || { rows: 2, values: null, sheetLimit: 200, tooManySheets: false, sheets: [{ name: "Sheet1", rows: 2, followOn: false }] };
      case "plan_folder":
        return next().folderPlan || { files: [] };
      case "convert_plan":
        if (next().deferPlan) return new Promise((resolve) => { window.__finishPlan = resolve; });
        return next().planResults || [];
      case "convert_sheets":
        if (next().deferFanout) return new Promise((resolve) => { window.__finishFanout = resolve; });
        return (next().sheets || []).map((s, i) =>
          ({ index: i, input: s, ok: true, outputPath: "/tmp/book-" + s + ".parquet" }));
      case "convert_frames":
        return (next().frames || []).map((f, i) =>
          ({ index: i, input: f, ok: true, outputPath: "/tmp/anim-" + f + ".png" }));
      case "convert_slides":
        return (next().slides || []).map((f, i) =>
          ({ index: i, input: f, ok: true, outputPath: "/tmp/deck-" + f + ".png" }));
      case "convert_members":
        return (next().members || []).map((f, i) =>
          ({ index: i, input: f, ok: true, outputPath: "/tmp/family-" + f + ".woff2" }));
      default: return null;
    }
  },
};`;
await send("Page.addScriptToEvaluateOnNewDocument", { source: STUB }, session);
await send("Page.addScriptToEvaluateOnNewDocument", { source: MATRIX_SCRIPT }, session);

// ---------------------------------------------------------------- helpers ---
const START_RHYTHM = `(() => {
  const box = (sel) => document.querySelector(sel)?.getBoundingClientRect() ?? null;
  const boxes = [".start__icon", ".start__title", ".start__lead", ".start__actions", ".start__formats"].map(box);
  if (boxes.some((b) => !b)) return "";
  const [icon, title, lead, actions, link] = boxes;
  const spare = parseFloat(getComputedStyle(document.querySelector(".start__formats")).marginTop);
  return [title.top - icon.bottom, lead.top - title.bottom, actions.top - lead.bottom, link.top - spare - actions.bottom].map(Math.round).join();
})()`;
const evalJs = async (expression) => {
  const { result } = await send("Runtime.evaluate",
    { expression, awaitPromise: true, returnByValue: true }, session);
  if (result.exceptionDetails) {
    throw new Error("page threw: " + JSON.stringify(result.exceptionDetails.exception?.description ?? result.exceptionDetails));
  }
  return result.result.value;
};
const wait = (ms = 500) => new Promise((r) => setTimeout(r, ms));
const matrix = createMatrix({
  send: (method, params = {}) => send(method, params, session),
  evalJs,
  media: hostNeutralMedia,
  table: fs.readFileSync(path.join(ROOT, "docs", "design", "accessibility-table.md"), "utf8"),
});
const text = () => evalJs("document.body.innerText");
const calls = async (cmd) =>
  JSON.parse(await evalJs(`JSON.stringify(window.__CALLS__${cmd ? `.filter(c=>c.cmd===${JSON.stringify(cmd)})` : ""})`));
const resetCalls = () => evalJs("window.__CALLS__ = []; true");
const click = (sel) => evalJs(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});if(!e)return false;e.click();return true;})()`);

const WAIT_MS = resolveWaitMs();

/// Waits for `sel` to match an element, up to `ms`.
async function elementPresentWhen(sel, ms = WAIT_MS) {
  return waitUntil(() => evalJs(`!!document.querySelector(${JSON.stringify(sel)})`), ms, 50, wait);
}

const cspViolations = [];
const collectCsp = async () => cspViolations.push(...(await evalJs("window.__CSP__ || []")));

const SHOTS = process.env.GUI_SMOKE_SCREENSHOTS;
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
if (BASELINE) fs.mkdirSync(BASELINE, { recursive: true });
const shotProblems = [];
function judgeShot(file, png) {
  if (UPDATE_BASELINE) {
    fs.writeFileSync(path.join(BASELINE, file), png);
    return;
  }
  if (!COMPARE) return;
  const baselinePath = path.join(BASELINE, file);
  if (!fs.existsSync(baselinePath)) {
    shotProblems.push(`${file}: no baseline at ${baselinePath}`);
    return;
  }
  let result;
  try {
    result = diffPng(decodePng(fs.readFileSync(baselinePath)), decodePng(png),
      { tolerance: DIFF_TOLERANCE, maxRatio: DIFF_MAX_RATIO });
  } catch (e) {
    shotProblems.push(`${file}: ${e.message}`);
    return;
  }
  if (result.ok) return;
  let note = "";
  if (result.diff) {
    fs.mkdirSync(DIFFS, { recursive: true });
    const diffPath = path.join(DIFFS, file.replace(/\.png$/, ".diff.png"));
    fs.writeFileSync(diffPath, encodePng(result.diff));
    note = ` (diff: ${diffPath})`;
  }
  shotProblems.push(`${file}: ${result.reason}${note}`);
}
const deadControls = [];
const unseenTexts = [];
const shotStates = new Set();
const fixedThemes = [];
async function shot(name, sizes = [[560, 480], [1024, 640], [1280, 800]]) {
  shotStates.add(name);
  if (await evalJs(`document.documentElement.hasAttribute("data-theme")`)) fixedThemes.push(name);
  const dead = await evalJs(`[...document.querySelectorAll("button")].filter((b) => {
    if (b.disabled || b.getAttribute("aria-disabled") === "true" || b.type === "submit") return false;
    const key = Object.keys(b).find((k) => k.startsWith("__reactProps$"));
    return typeof (key ? b[key] : {}).onClick !== "function";
  }).map((b) => b.getAttribute("aria-label") || b.textContent)`);
  deadControls.push(...dead.map((label) => `${name}: ${label}`));
  for (const [w, h] of [[560, 480], [1024, 640], [1280, 800]]) {
    const { unseen } = await atSize(w, h, () => cutText());
    unseenTexts.push(...unseen.map((what) => `${name} at ${w}: ${what}`));
  }
  if (SHOTS || BASELINE) for (const [w, h] of sizes) {
    for (const scheme of ["light", "dark"]) {
      await send("Emulation.setDeviceMetricsOverride",
        { width: w, height: h, deviceScaleFactor: 1, mobile: false }, session);
      await send("Emulation.setEmulatedMedia", { features: [
        ...hostNeutralMedia,
        { name: "prefers-color-scheme", value: scheme },
        { name: "prefers-reduced-motion", value: "reduce" },
      ] }, session);
      await wait(200);
      const { result: { data } } = await send("Page.captureScreenshot", { format: "png" }, session);
      const file = `${name}-${w}x${h}-${scheme}.png`;
      const png = Buffer.from(data, "base64");
      if (SHOTS) fs.writeFileSync(path.join(SHOTS, file), png);
      judgeShot(file, png);
    }
  }
  await send("Emulation.clearDeviceMetricsOverride", {}, session);
  await send("Emulation.setEmulatedMedia", { features: hostNeutralMedia }, session);
  await matrix.visit(name);
}

/// Loads the app fresh with seeded options.
let seedScriptId = null;
async function load(next = {}) {
  screen = JSON.stringify(next).slice(0, 300);
  await loadReady({
    applySeed: async (seed) => {
      if (seedScriptId) {
        await send("Page.removeScriptToEvaluateOnNewDocument", { identifier: seedScriptId }, session);
      }
      const { result } = await send("Page.addScriptToEvaluateOnNewDocument",
        { source: `window.__SEED__ = ${JSON.stringify(seed)};${next.keepTheme ? "" : `localStorage.removeItem("iqleb.theme");`}` }, session);
      seedScriptId = result.identifier;
    },
    collectCsp,
    navigate: () => send("Page.navigate", { url: origin }, session),
    waitFor: elementPresentWhen,
    evalJs,
    waitFn: wait,
    next,
    timeoutMs: WAIT_MS,
  });
}

/// Polls until neither sel1 nor sel2 is present in the DOM.
async function bothGone(sel1, sel2, ms = WAIT_MS) {
  return waitWhile(
    () =>
      evalJs(
        `(!!document.querySelector(${JSON.stringify(sel1)}) || !!document.querySelector(${JSON.stringify(sel2)})) && !document.querySelector(".error")`,
      ),
    ms,
    50,
    wait,
  );
}
async function openFile(next = {}) {
  await openFileReady({
    loadPage: load,
    resetCalls,
    clickPrimary: click,
    wait,
    waitGone: bothGone,
    waitFor: elementPresentWhen,
    waitLang: (language, timeoutMs) => waitUntil(() => evalJs(languageScript(language)), timeoutMs, 50, wait),
    openAllSettings: () => Promise.resolve(true),
    next,
    timeoutMs: WAIT_MS,
  });
}

async function openAllSettings() {
  await evalJs(`(() => {
    const button = document.querySelector(".filehead__inspect");
    if (button && button.getAttribute("aria-pressed") !== "true") button.click();
    return !!button;
  })()`);
  await elementPresentWhen(".inspect__body");
  return evalJs(`(() => {
    const tab = document.querySelector(".inspect__head [role=tab][id$='-settings']");
    if (!tab) return false;
    tab.click();
    const all = document.querySelectorAll(".inspect__tools [role=radio]")[1];
    all?.click();
    return !!all;
  })()`);
}

/// Sets a controlled React input and commits it. React delegates `onBlur` via
/// the native `focusout`, so dispatching `blur` would silently do nothing.
const setInput = (sel, value) => evalJs(`(()=>{
  const el = document.querySelector(${JSON.stringify(sel)});
  if (!el) return false;
  const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
  set.call(el, ${JSON.stringify(value)});
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
  return true;
})()`);

const setTextOption = (index, value) => evalJs(`(()=>{
  const el = document.querySelectorAll(".inspect__settings input[type=text]")[${index}];
  if (!el) return false;
  const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
  set.call(el, ${JSON.stringify(value)});
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
  return true;
})()`);

const TARGET_LIST = `async (match) => {
  const button = document.querySelector(".targetlist__button");
  if (!button) return false;
  if (!document.querySelector(".targetlist__list")) button.click();
  await new Promise((r) => setTimeout(r, 50));
  const option = [...document.querySelectorAll(".targetlist__list [role=option]")].find(match);
  if (option) option.click();
  else button.click();
  return !!option;
}`;

const targetOptions = () => evalJs(`(async () => {
  const button = document.querySelector(".targetlist__button");
  if (!button) return [];
  if (!document.querySelector(".targetlist__list")) button.click();
  await new Promise((r) => setTimeout(r, 50));
  const names = [...document.querySelectorAll(".targetlist__list [role=option]")].map((o) => o.textContent);
  button.click();
  return names;
})()`);

const selectOption = (label) => evalJs(`(()=>{
  const sel = [...document.querySelectorAll("select")]
    .find(s => [...s.options].some(o => o.text === ${JSON.stringify(label)}));
  if (!sel) return (${TARGET_LIST})(o => o.textContent === ${JSON.stringify(label)});
  const opt = [...sel.options].find(o => o.text === ${JSON.stringify(label)});
  const set = Object.getOwnPropertyDescriptor(window.HTMLSelectElement.prototype, "value").set;
  set.call(sel, opt.value);
  sel.dispatchEvent(new Event("change", { bubbles: true }));
  return true;
})()`);

const GEAR = ".topbar [data-action=settings]";
const chooseFromSettings = (label) => evalJs(`(async ()=>{
  const settle = () => new Promise((r) => setTimeout(r, 50));
  const gear = document.querySelector(${JSON.stringify(GEAR)});
  if (!gear || document.querySelector(".endpanel")) return false;
  gear.click();
  await settle();
  if (!document.querySelector(".endpanel")?.contains(document.activeElement)) return false;
  document.querySelector(".endpanel [data-nav=appearance]").click();
  await settle();
  const select = [...document.querySelectorAll(".endpanel select")].find(s => [...s.options].some(o => o.text === ${JSON.stringify(label)}));
  if (!select || !document.querySelector(".endpanel")?.contains(document.activeElement)) return false;
  const option = [...select.options].find(o => o.text === ${JSON.stringify(label)});
  if (!option) return false;
  const set = Object.getOwnPropertyDescriptor(window.HTMLSelectElement.prototype, "value").set;
  set.call(select, option.value);
  select.dispatchEvent(new Event("change", { bubbles: true }));
  await settle();
  if (!document.querySelector(".endpanel")) return false;
  document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true }));
  await settle();
  return !document.querySelector(".endpanel") && document.activeElement === gear;
})()`);

/// Waits for `document.body.innerText` to satisfy `predicate`, up to `ms`.
async function textWhen(predicate, ms = WAIT_MS) {
  const deadline = Date.now() + ms;
  let seen = await text();
  while (!predicate(seen) && Date.now() < deadline) {
    await wait(100);
    seen = await text();
  }
  return seen;
}

async function stateWhen(read, predicate, ms = WAIT_MS) {
  const deadline = Date.now() + ms;
  let seen = await read();
  while (!predicate(seen) && Date.now() < deadline) {
    await wait(50);
    seen = await read();
  }
  return seen;
}

const atSize = async (width, height, run) => {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false }, session);
  await wait(150);
  try {
    return await run();
  } finally {
    await send("Emulation.clearDeviceMetricsOverride", {}, session);
  }
};
const heightApart = (...selectors) => evalJs(`(() => {
  const [first, second] = ${JSON.stringify(selectors)}.map((selector) => {
    const range = document.createRange();
    const element = document.querySelector(selector);
    if (element.textContent) range.selectNodeContents(element);
    else range.selectNode(element);
    const { top, bottom } = range.getBoundingClientRect();
    return (top + bottom) / 2;
  });
  return Math.abs(first - second);
})()`);
const startsAtName = (words, boxes = []) => evalJs(`(() => {
  const start = ({ left, right }) => (document.documentElement.dir === "rtl" ? innerWidth - right : left);
  const range = document.createRange();
  const wordsOf = (node) => { range.selectNodeContents(node); return start(range.getBoundingClientRect()); };
  const name = wordsOf(document.querySelector(".filename").lastChild);
  return [
    ...${JSON.stringify(words)}.map((part) => wordsOf(document.querySelector(part))),
    ...${JSON.stringify(boxes)}.map((part) => start(document.querySelector(part).getBoundingClientRect())),
  ].map((at) => Math.round(at - name)).join();
})()`);
const cutRings = async (selector, within) => {
  await keyPress("Tab", "Tab", 9);
  return evalJs(`[...document.querySelectorAll(${JSON.stringify(selector)})].filter((el) => {
  if (!el.checkVisibility()) return false;
  el.focus();
  const { outlineStyle, outlineWidth, outlineOffset } = getComputedStyle(el);
  const reach = Math.max(0, parseFloat(outlineWidth) + parseFloat(outlineOffset)) - 0.5;
  const ring = el.getBoundingClientRect();
  if (outlineStyle !== "solid") return true;
  const cutBy = (edge) => ring.left - reach < edge.left || ring.right + reach > edge.right || ring.top - reach < edge.top || ring.bottom + reach > edge.bottom;
  if (cutBy({ left: 0, top: 0, right: innerWidth, bottom: innerHeight })) return true;
  for (let box = el.parentElement; box?.closest(${JSON.stringify(within)}); box = box.parentElement) {
    if (getComputedStyle(box).overflowX !== "visible" && cutBy(box.getBoundingClientRect())) return true;
  }
  return false;
}).map((el) => el.className + ": " + el.textContent)`);
};
const cutText = async (byKeyboard = false) => {
  if (byKeyboard) await keyPress("Tab", "Tab", 9);
  return evalJs(`(async () => {
    const until = async (seen, ms) => {
      for (let waited = 0; !seen() && waited < ms; waited += 30) await new Promise((done) => setTimeout(done, 30));
      return seen();
    };
    const bare = (text) => text.replace(/[\\s·…\\u200b\\u200e\\u200f\\u2066-\\u2069]/g, "");
    const parts = (el) => el.matches(".visually-hidden") ? [] :
      [...el.childNodes].flatMap((node) => node.nodeType === 3 ? bare(node.data) : node.nodeType === 1 ? parts(node) : []).filter(Boolean);
    const hides = (overflow) => overflow === "hidden" || overflow === "clip";
    const front = document.querySelector("dialog[open], .menu__pop") ?? document.body;
    const boxes = [...front.querySelectorAll("*:not(.term .ln, .term .ln__text, .bar__res)")].filter((box) => {
      if (box.closest(".visually-hidden, [inert], .tooltip, svg") || !box.checkVisibility({ visibilityProperty: true })) return false;
      const { overflowX, overflowY, textOverflow, whiteSpace, lineHeight } = getComputedStyle(box);
      const oneLine = textOverflow !== "clip" || whiteSpace === "nowrap";
      return parts(box).length > 0 && (box.clientWidth > 1 || !box.closest(".bar__res")) && !box.closest(".planline[aria-expanded=true]") &&
        (hides(overflowX) && oneLine && box.scrollWidth > box.clientWidth + 1 ||
          hides(overflowY) && box.clientHeight > 1 && box.scrollHeight > box.clientHeight + parseFloat(lineHeight) / 2);
    });
    const found = { cut: [], unseen: [] };
    document.body.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, clientX: 1 }));
    for (const box of boxes) {
      const site = box.closest("[class]:not(.tooltip-anchor)").className, texts = parts(box);
      const anchor = box.closest("th[data-type], .tooltip-anchor"), near = box.closest("button, [tabindex]");
      const stop = anchor?.contains(near) ? near : anchor?.querySelector("button, [tabindex]");
      const tips = () => [...document.querySelectorAll(".tooltip, .typecard[data-open], .npop")];
      const whole = () => tips().some((tip) => texts.every((text) => bare(tip.textContent).includes(text)));
      const point = (type) => box.dispatchEvent(new MouseEvent(type, { bubbles: true }));
      ${byKeyboard} ? stop?.focus() : point("mouseover");
      const shown = await until(whole, 5000);
      ${byKeyboard} ? stop?.blur() : point("mouseout");
      await until(() => tips().length === 0, 3000);
      found.cut.push(site);
      if (!shown || box.clientWidth <= 1 || !stop || box.closest("[title]")) found.unseen.push(site + ": " + box.textContent.slice(0, 60));
    }
    return found;
  })()`);
};
const parts = partClaimer(process.env.GUI_SMOKE_PARTS, process.env.GUI_SMOKE_TAKE.split(","), () => ({
  results, deadControls, unseenTexts, fixedThemes, shotStates: [...shotStates], cspViolations, pageProblems, shotProblems,
}));
const part = parts.claim;
function check(name, ok, detail = "") {
  results.push({ name, ok });
  console.log(`${ok ? "  ok  " : "FAIL  "}${name}`);
  if (!ok && detail) console.log("        " + String(detail).replace(/\n/g, "\n        ").slice(0, 600));
}
// basics, settings-panel — Help opens from the top bar and About from the
// Settings panel as modal dialogs; they pause the shortcuts and hand focus
// back to the control that opened them.
const keyPress = async (key, code, keyCode, text) => {
  for (const type of ["keyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent",
      { type, key, code, windowsVirtualKeyCode: keyCode, ...(type === "keyDown" && text ? { text } : {}) }, session);
  }
};
const focusControl = (selector) => evalJs(`(()=>{
  const control = document.querySelector(${JSON.stringify(selector)});
  control?.focus();
  return !!control && document.activeElement === control;
})()`);
const opensAndCloses = async (state, opener, popup, visited, within = () => {}) => {
  const seen = (selector) => evalJs(`!!document.querySelector(${JSON.stringify(selector)})`);
  const opened = (await focusControl(opener)) && (await keyPress("Enter", "Enter", 13, "\r"), await elementPresentWhen(popup));
  await within();
  if (visited) await matrix.visit(state);
  await keyPress("Escape", "Escape", 27);
  const closed = await waitUntil(async () => !(await seen(popup)), WAIT_MS, 50, wait);
  await wait(50);
  const why = !opened ? "opens nothing with Enter" : !closed ? "does not close what it opened with Escape"
    : (await evalJs(`document.activeElement === document.querySelector(${JSON.stringify(opener)})`)) ? null : "does not get focus back";
  matrix.note(state, await evalJs("[innerWidth, innerHeight].join('x') + ' ' + document.documentElement.lang"), ["A11Y-6"], why ? [["A11Y-6", opener, why]] : []);
};
const dialogState = () => evalJs(`(()=>{
  const d = document.querySelector("dialog[open]");
  const active = document.activeElement;
  return {
    open: !!d,
    modal: !!d && d.matches(":modal"),
    focusInside: !!d && d.contains(active),
    title: document.querySelector(".endpanel h2")?.textContent ?? null,
    focused: active?.getAttribute("data-action") ?? active?.getAttribute("data-nav") ?? null,
    panel: !!document.querySelector(".endpanel"),
  };
})()`);
const shellBox = () => evalJs(`(()=>{
  const box = (sel) => { const e = document.querySelector(sel); if (!e) return null; const r = e.getBoundingClientRect(); return { left: Math.round(r.left), right: Math.round(r.right), top: Math.round(r.top), bottom: Math.round(r.bottom), height: Math.round(r.height) }; };
  const island = document.querySelector(".frame__main > .stage");
  return {
    bar: box("header.topbar"), status: box("footer.status"), island: box(".frame__main > .stage"),
    radius: island && getComputedStyle(island).borderTopLeftRadius,
    islands: document.querySelectorAll(".frame__body > *").length,
    logo: document.querySelector("header.topbar button.topbar__logo:has(> svg.logo[aria-hidden=true])")?.getAttribute("aria-label"),
    statusOrder: [...document.querySelectorAll("footer.status .status__item")].map((e) => Math.round(e.getBoundingClientRect().left)),
    statusGap: Math.round(document.querySelector("footer.status .status__gap").getBoundingClientRect().width),
    win: box("[data-window=close]"), help: box("[data-action=help]"), gear: box("[data-action=settings]"), mark: box(".topbar__logo"),
    labels: [...document.querySelectorAll(".topbar__window button")].map((b) => b.getAttribute("aria-label")),
    drag: document.querySelector("header.topbar")?.hasAttribute("data-tauri-drag-region") ?? false,
    statusText: document.querySelector("footer.status")?.innerText ?? "",
    regions: [...document.querySelectorAll("[data-region]")].map((r) => r.getAttribute("data-region")).join(),
    width: innerWidth, height: innerHeight,
  };
})()`);
const VIEWED = {
  columns: [{ name: "order_id", type: "integer" }, { name: "amount", type: "float" }, { name: "placed", type: "date" }, { name: "note", type: "string" }],
  rowCount: 3,
  sample: [["1001", "129", "2024-03-05", "ok"], ["1002", "45.5", "2024-03-06", null], ["1003", "7", "2024-03-07", "late"]],
};
const WRITTEN = {
  columns: VIEWED.columns.map((column) => ({ name: column.name, type: "string" })),
  sample: [["1001", "129.00", "05/03/2024", "ok"], ["1002", "45.50", "06/03/2024", ""], ["1003", "7", "07/03/2024", "late"]],
};
const chooseView = async (index) => {
  await evalJs(`document.querySelectorAll(".viewbar [role=radio]")[${index}].click()`);
  await wait(120);
};
const fanoutState = () => evalJs(`({
  face: document.querySelector(".panel > .bar")?.dataset.face ?? null,
  rows: document.querySelectorAll(".panel > .plan__table .fanout__row").length,
  actions: [...document.querySelectorAll(".fanout__row")].map((row) => [...row.querySelectorAll("button")].map((b) => b.textContent).join("|")),
})`);
const checkFanout = async (kind, count) => {
  const state = await fanoutState();
  check(`finished-files every one of the ${kind} is a row of the plan table with Open and Show in folder, over the done face`,
    state.face === "done" && state.rows === count && state.actions.every((actions) => actions === "Open|Show in folder"), JSON.stringify(state));
};
const OPEN_ALL_TYPES = `document.querySelector(".data__col").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 80, clientY: 170 }))`;
const TWO_ROWS = { pick: ["/tmp/orders.csv"], inspection: {
  columns: [{ name: "id", type: "integer", arrowType: "Int64" }, { name: "city", type: "string", arrowType: "Utf8" }],
  rowCount: null,
  sample: [["1", "Oslo"], ["2", "Homs"]],
  noteDetails: [],
  previewBlocks: [],
} };
const cardOnShortTable = () => evalJs(`(async () => {
  const settle = () => new Promise((resolve) => setTimeout(resolve, 60));
  const chip = document.querySelector(".data__col");
  const card = document.getElementById(chip.getAttribute("aria-describedby"));
  const layout = () => {
    const region = document.querySelector(".data__scroll");
    return [region.clientWidth, region.clientHeight, region.scrollHeight, document.querySelector(".data__caption").getBoundingClientRect().top].join();
  };
  if (card.hasAttribute("data-open")) chip.click();
  await settle();
  const before = layout();
  chip.click();
  await settle();
  const box = card.getBoundingClientRect();
  const shown = ([x, y]) => card.contains(document.elementFromPoint(x, y));
  return {
    rows: document.querySelectorAll(".data tbody tr").length,
    dir: document.documentElement.dir,
    whole: box.height > 0 && card.scrollHeight <= card.clientHeight &&
      [[box.left + 12, box.top + 12], [box.right - 12, box.top + 12], [box.left + 12, box.bottom - 12], [box.right - 12, box.bottom - 12]].every(shown),
    under: box.top >= chip.getBoundingClientRect().bottom,
    still: layout() === before,
    before,
    after: layout(),
  };
})()`);
const checkCardOnShortTable = async (dir) => {
  for (const [width, height] of [[560, 480], [1024, 640]]) {
    const state = await atSize(width, height, cardOnShortTable);
    check(`cards-and-refusals at ${width}px the type card of a two-row table is whole, in front and moves nothing (${dir})`,
      state.rows === 2 && state.dir === dir && state.whole && state.under && state.still, JSON.stringify(state));
  }
};
const captionCardIn = () => evalJs(`(() => {
  const line = document.querySelector("[data-target-line]").getBoundingClientRect();
  const region = document.querySelector(".data").getBoundingClientRect();
  const card = document.querySelector(".data__line .typecard[data-open]");
  const box = card.getBoundingClientRect(), dir = getComputedStyle(card).direction;
  const corners = [[box.left + 8, box.top + 8], [box.right - 8, box.top + 8], [box.left + 8, box.bottom - 8], [box.right - 8, box.bottom - 8]];
  return {
    dir,
    side: box.bottom <= line.top + 1 ? "above" : box.top >= line.bottom - 1 ? "under" : "over",
    start: Math.abs(dir === "rtl" ? box.right - line.right : box.left - line.left) <= 8,
    inside: box.left >= region.left - 1 && box.right <= region.right + 1,
    whole: corners.every(([x, y]) => card.contains(document.elementFromPoint(x, y))),
    source: card.querySelector("[data-source]").textContent,
  };
})()`);
const EXCEL_DATE = { pick: ["/tmp/people.csv"], inspection: {
  columns: [{ name: "id", type: "integer", arrowType: "Int64" }, { name: "born", type: "date", arrowType: "Date32" }],
  rowCount: null,
  sample: [["1", "1985-03-02"], ["2", "1899-12-30"]],
  noteDetails: [],
  previewBlocks: [],
}, fail: { cmd: "convert_file", error: { kind: "excel-date-out-of-range", message: "x",
  fields: { path: "/tmp/people.csv", column: "born", value: "1899-12-30" } } } };
const refusalLines = () => evalJs(`(() => {
  const rtl = document.documentElement.dir === "rtl";
  const heading = document.querySelector(".bar__refused > .bar__state").getBoundingClientRect();
  return [...document.querySelectorAll("#error-text > span")].map((part) => {
    const box = part.getBoundingClientRect();
    const date = part.querySelector("span");
    return { under: box.top >= heading.bottom - 1, start: Math.round(rtl ? heading.right - box.right : box.left - heading.left), dateLines: /^\\d{4}-\\d\\d-\\d\\d$/.test(date?.textContent) ? date.getClientRects().length : 0 };
  });
})()`);
const refusalReadsWell = (lines) => lines.length === 2 && lines.every((line) => line.under && line.dateLines === 1) && lines[0].start === 0;
const BOMB = {
  kind: "decompression-bomb",
  message: "ENGINE-ENGLISH-FALLBACK",
  fields: { path: "/tmp/data.csv.gz", expanded: "400 GB", limit: "64 MiB" },
};
const barButtons = () => evalJs(`(() => {
  const bar = document.querySelector(".bar").getBoundingClientRect();
  const saved = document.querySelector(".bar__row > .bar__res")?.getBoundingClientRect();
  const rtl = document.documentElement.dir === "rtl";
  return [...document.querySelectorAll(".bar__row")].map((row) => [...row.querySelectorAll("button:not(.ntoken)")].map((button) => button.getBoundingClientRect()).filter((box) => box.width > 0))
    .filter((boxes) => boxes.length > 0)
    .map((boxes) => ({
      ends: Object.values(Object.groupBy(boxes, (box) => Math.round(box.top))).map((line) => Math.round(rtl ? Math.min(...line.map((box) => box.left)) - bar.left : bar.right - Math.max(...line.map((box) => box.right)))),
      besideFolder: !!saved && boxes.some((box) => box.top < saved.bottom && box.bottom > saved.top),
    }));
})()`);
const buttonsAtTheEnd = (rows) => rows.length > 0 && rows.every((row) => row.ends.every((end) => Math.abs(end - 16) <= 1));
const LISTEN = `(() => {
  const texts = () => new Map([...document.querySelectorAll("[role=status], [role=alert], [aria-live=polite], [aria-live=assertive]")].map((region) => [region, region.textContent]));
  let before = texts();
  window.__heard = [];
  new MutationObserver(() => {
    const now = texts();
    now.forEach((said, region) => said && said !== before.get(region) && window.__heard.push(said));
    before = now;
  }).observe(document.body, { childList: true, subtree: true, characterData: true });
  return true;
})()`;
const heardAfter = async (selector) => {
  await elementPresentWhen(selector);
  await wait(200);
  return evalJs(`window.__heard`);
};
const selectValue = (value) => evalJs(`(()=>{
  const sel = [...document.querySelectorAll("select")]
    .find(s => [...s.options].some(o => o.value === ${JSON.stringify(value)}));
  if (!sel) return (${TARGET_LIST})(o => o.dataset.value === ${JSON.stringify(value)});
  const set = Object.getOwnPropertyDescriptor(window.HTMLSelectElement.prototype, "value").set;
  set.call(sel, ${JSON.stringify(value)});
  sel.dispatchEvent(new Event("change", { bubbles: true }));
  return true;
})()`);
const AUDIO_INSPECTION = {
  format: "wav", family: "audio", columns: [], rowCount: null, sample: [],
  audio: { container: "WAV", codec: "PCM", lossy: false, durationSeconds: 1800, sampleRate: 44100,
    channels: 2, bitDepth: 16, bitrateBps: null, tagCount: 0 },
};
const WORKBOOK_INSPECTION = { format: "xlsx", sheetNames: ["Alpha", "Beta"] };
const DECK_INSPECTION = {
  format: "pptx", family: "presentation", columns: [], rowCount: null, sample: [],
  presentation: {
    slides: 3, slideWidthEmu: 9144000, slideHeightEmu: 5143500, hiddenSlides: [3], slidesWithNotes: [],
    masters: 1, layouts: 1, themes: 1, shapes: 3, pictures: 0, tables: 0, groups: 0, paragraphs: 3,
    rightToLeftParagraphs: 0, characters: 30, fonts: [], unsupported: [{ kind: "chart", count: 1, slides: [2] }],
    textPreview: "", diagnostics: [],
  },
};
const deckOf = (slides, hiddenSlides, kinds) => ({
  ...DECK_INSPECTION,
  presentation: {
    ...DECK_INSPECTION.presentation, slides, hiddenSlides,
    unsupported: Object.entries(kinds).map(([kind, on]) => ({ kind, count: on.length, slides: on })),
  },
});
const STAGE_SHOTS = [
  {
    name: "stage-cues", path: "/tmp/talk.srt", target: "vtt", marker: ".factlist",
    inspection: {
      format: "srt", family: "subtitle", columns: [], rowCount: null, sample: [],
      subtitle: {
        cues: 486, firstMs: 4000, lastMs: 2311000, encoding: "windows-1256", byteOrderMark: false, markup: [], timing: [],
        firstCues: [
          { startMs: 4000, endMs: 6500, text: "Good evening.", italic: false },
          { startMs: 7120, endMs: 9045, text: "مساء الخير", italic: true },
          { startMs: 3723004, endMs: 3725000, text: "<b>The end</b>", italic: false },
        ],
      },
    },
    en: "First 3 cues, read as Windows-1256", ar: "أول 3 ترجمات، مقروءة بترميز \u2066Windows-1256\u2069",
  },
  {
    name: "stage-archive", path: "/tmp/project.zip", target: "tar", marker: ".factlist",
    inspection: {
      format: "zip", family: "archive", columns: [], rowCount: null, sample: [],
      archive: {
        format: "zip", entries: 2037, files: 1991, directories: 46, symlinks: 0, hardlinks: 0, special: 0,
        declaredBytes: 9000000, compressedBytes: 4000000, methods: ["deflate"], encrypted: false,
        topLevel: ["docs", "src", "tests", "assets"], topLevelTruncated: true, singleRoot: false,
        topLevelEntries: [
          { name: "docs", directory: true, files: 12, bytes: 40960 },
          { name: "src", directory: true, files: 1500, bytes: 6000000 },
          { name: "tests", directory: true, files: 400, bytes: 2000000 },
          { name: "تقرير.txt", directory: false, files: 1, bytes: 959040 },
        ],
      },
    },
    en: "Read from the archive’s list of entries: nothing is unpacked to look", ar: "مقروء من قائمة مدخلات الأرشيف: لا يُفك شيء للاطلاع",
  },
  {
    name: "stage-model", path: "/tmp/part.obj", target: "stl", marker: "dl.kv",
    inspection: {
      format: "obj", family: "model", columns: [], rowCount: null, sample: [],
      model: {
        triangles: 212440, vertices: 106300, objects: 1, groups: 3, materials: 2, hasNormals: true,
        hasTextureCoordinates: false, hasVertexColours: false, polygonsTriangulated: 12,
      },
    },
    en: "No picture: Iqleb doesn’t draw 3D models", ar: "لا صورة: إقلب لا يرسم النماذج ثلاثية الأبعاد",
  },
  {
    name: "stage-tags", path: "/tmp/song.flac", target: "wav", marker: ".kvfacts",
    inspection: {
      format: "flac", family: "audio", columns: [], rowCount: null, sample: [],
      audio: {
        container: "FLAC", codec: "FLAC", lossy: false, durationSeconds: 245, sampleRate: 48000, channels: 2, bitDepth: 16,
        bitrateBps: null, tagCount: 4, coverBytes: 48000,
        tags: [
          { field: "title", value: "Night Drive" },
          { field: "artist", value: "فيروز" },
          { field: "disc", value: "2" },
          { field: "mood", value: "calm" },
        ],
      },
    },
  },
];
const TABLED_PDF = {
  format: "pdf", family: "document", columns: [], rowCount: null, sample: [],
  pdf: {
    pages: 3, positionedText: 20, tables: 2, images: 1, imageFallbackPages: 1, textPreview: "Quarterly report", diagnostics: [],
    pdfTables: [
      { name: "Table 1", page: 1, rows: 3, columns: 3, confidence: "high",
        firstRows: [["Region", "Units", "Revenue"], ["North", "120", "4,800"], ["الجنوب", "95", "3,610"]] },
      { name: "Table 2", page: 3, rows: 40, columns: 2, confidence: "low", firstRows: [["Month", "Total"], ["January", "310"]] },
    ],
  },
  previewBlocks: [
    { kind: "heading", level: 1, page: 1, text: "Quarterly report" },
    { kind: "paragraph", level: null, page: 1, text: "Sales rose in every region." },
    { kind: "imagePage", level: null, page: 2, text: "" },
    { kind: "paragraph", level: null, page: 3, text: "Totals by month follow." },
  ],
};
const PAGE_PLAN = {
  totalPages: 4,
  pages: [
    { frame: 0, sourceWidthPx: 800, sourceHeightPx: 1000, pageWidthPt: 595.28, pageHeightPt: 841.89, imageXPt: 56.69, imageYPt: 119.47, imageWidthPt: 481.9, imageHeightPt: 602.38, marginPt: 56.69, scale: 0.44 },
    { frame: 1, sourceWidthPx: 400, sourceHeightPx: 605, pageWidthPt: 595.28, pageHeightPt: 841.89, imageXPt: 56.69, imageYPt: 56.69, imageWidthPt: 481.9, imageHeightPt: 728.51, marginPt: 56.69, scale: 1 },
    { frame: 2, sourceWidthPx: 1000, sourceHeightPx: 500, pageWidthPt: 841.89, pageHeightPt: 595.28, imageXPt: 56.69, imageYPt: 115.51, imageWidthPt: 728.51, imageHeightPt: 364.26, marginPt: 56.69, scale: 0.73 },
    { frame: 3, sourceWidthPx: 100, sourceHeightPx: 100, pageWidthPt: 595.28, pageHeightPt: 841.89, imageXPt: 260.14, imageYPt: 383.45, imageWidthPt: 75, imageHeightPt: 75, marginPt: 56.69, scale: 1 },
  ],
};
const RAIL_STATE = `(() => {
  const rail = document.querySelector(".frame__body > nav.outline");
  const stage = document.querySelector("main.app").getBoundingClientRect();
  const box = rail?.getBoundingClientRect();
  const bar = document.querySelector(".viewbar");
  return {
    name: rail?.getAttribute("aria-label") ?? null,
    head: rail?.querySelector(".outline__head")?.firstChild?.textContent ?? null,
    count: rail?.querySelector(".outline__count")?.textContent ?? null,
    width: box ? Math.round(box.width) : 0,
    beside: !!box && box.width > 0 && (box.left >= stage.right || box.right <= stage.left),
    dir: rail ? getComputedStyle(rail).direction : null,
    buttons: rail?.querySelectorAll("button.outline__row").length ?? 0,
    plain: rail?.querySelectorAll("span.outline__row").length ?? 0,
    facts: rail?.querySelectorAll(".outline__facts > div").length ?? 0,
    foot: rail?.querySelector(".outline__foot")?.textContent ?? null,
    reachable: [...(rail?.querySelectorAll("span.outline__row, .outline__facts *") ?? [])].filter((row) => row.tabIndex >= 0).length,
    current: rail?.querySelectorAll("[aria-current=true]").length ?? 0,
    marked: [...document.querySelectorAll(".filestage [data-outline-current]")].map((node) => node.dataset.outlineTarget).join("|"),
    views: [...(bar?.querySelectorAll("[role=radio]") ?? [])].map((radio) => radio.textContent).join("|"),
    view: bar?.querySelector("[role=radio][aria-checked=true]")?.textContent ?? null,
    status: bar?.querySelector(".viewbar__status")?.textContent ?? null,
    caption: [...document.querySelectorAll(".stagecap > span")].map((item) => item.textContent).join("|"),
    fits: document.documentElement.scrollWidth <= document.documentElement.clientWidth,
  };
})()`;
const TAGGED_FLAC = STAGE_SHOTS.find((preview) => preview.name === "stage-tags").inspection;
const MOVIE = {
  format: "mov", family: "video", columns: [], rowCount: null, sample: [],
  video: {
    container: "MOV", durationSeconds: 2311, bitrateBps: null, chapterCount: 0, metadataCount: 0, remuxTargets: [],
    streams: [
      { index: 0, kind: "video", codec: "h264", selected: true, bitrateBps: null, width: 1920, height: 1080, frameRate: { variable: false, fps: 25 }, rotationDegrees: null, colorRange: null, hdr: null, sampleRate: null, channels: null, editListSegments: 0 },
      { index: 1, kind: "audio", codec: "aac", selected: true, bitrateBps: null, width: null, height: null, frameRate: null, rotationDegrees: null, colorRange: null, hdr: null, sampleRate: 48000, channels: 2, editListSegments: 0, language: "eng" },
    ],
  },
};
const OUTLINED_DOCX = {
  format: "docx", family: "document", columns: [], rowCount: null, sample: [],
  document: {
    sections: 1, paragraphs: 2, runs: 3, headings: 1, tables: 1, images: 0,
    hyperlinks: 0, headerParagraphs: 0, footerParagraphs: 0, characters: 42,
    textPreview: "Quarterly notes", diagnostics: [],
  },
  previewBlocks: [
    { kind: "heading", level: 1, page: null, text: "Quarterly notes" },
    { kind: "paragraph", level: null, page: null, text: "Sales rose in every region." },
    { kind: "listItem", level: 1, page: null, text: "North" },
    { kind: "listItem", level: 1, page: null, text: "الجنوب" },
    { kind: "tableRow", level: null, page: null, text: "Quarter\tTotal" },
    { kind: "tableRow", level: null, page: null, text: "Q1\t12" },
  ],
};
const FONT_COLLECTION = {
  format: "ttc", family: "font", columns: [], rowCount: null, sample: [],
  font: {
    format: "ttc", outlines: "TrueType", variable: false, tables: [], members: 3,
    memberFonts: [
      { family: "Noto Sans", style: "Regular", outlines: "TrueType", glyphCount: 3200 },
      { family: "Noto Sans", style: "Bold", outlines: "TrueType", glyphCount: 3200 },
      { family: "Noto Naskh Arabic", style: "Regular", outlines: "TrueType", glyphCount: 1800 },
    ],
  },
};
const LONG_PREVIEWS = [
  { name: "table", path: "/tmp/orders.csv", target: "parquet", part: ".data", inspection: {
    format: "csv", family: "tabular", rowCount: 60, columns: [{ name: "id", type: "int64" }, { name: "city", type: "utf8" }, { name: "total", type: "float64" }],
    sample: Array.from({ length: 60 }, (_, i) => [String(i + 1), "Aleppo", "12.5"]),
  } },
  { name: "archive", path: "/tmp/project.zip", target: "tar", part: ".data", inspection: {
    format: "zip", family: "archive", columns: [], rowCount: null, sample: [],
    archive: {
      format: "zip", entries: 40, files: 40, directories: 0, symlinks: 0, hardlinks: 0, special: 0, declaredBytes: 9000, compressedBytes: 4000, methods: ["deflate"], encrypted: false,
      topLevel: [], topLevelTruncated: false, singleRoot: false, topLevelEntries: Array.from({ length: 40 }, (_, i) => ({ name: `file-${i + 1}.txt`, directory: false, files: 1, bytes: 225 })),
    },
  } },
  { name: "cues", path: "/tmp/talk.srt", target: "vtt", part: ".data", inspection: {
    format: "srt", family: "subtitle", columns: [], rowCount: null, sample: [],
    subtitle: { cues: 40, firstMs: 4000, lastMs: 200000, encoding: "utf-8", byteOrderMark: false, markup: [], timing: [], firstCues: Array.from({ length: 40 }, (_, i) => ({ startMs: 4000 * (i + 1), endMs: 4000 * (i + 1) + 1500, text: `Line ${i + 1}`, italic: false })) },
  } },
  { name: "document", path: "/tmp/notes.docx", target: "pdf", part: ".document-preview", inspection: {
    format: "docx", family: "document", columns: [], rowCount: null, sample: [],
    document: { sections: 1, paragraphs: 40, runs: 40, headings: 1, tables: 0, images: 0, hyperlinks: 0, headerParagraphs: 0, footerParagraphs: 0, characters: 2000, textPreview: "Quarterly notes", diagnostics: [] },
    previewBlocks: [{ kind: "heading", level: 1, page: null, text: "Quarterly notes" }, ...Array.from({ length: 40 }, (_, i) => ({ kind: "paragraph", level: null, page: null, text: `Sales rose in every region (${i + 1}).` }))],
  } },
  { name: "picture", path: "/tmp/photo.png", target: "webp", part: ".image-preview", inspection: {
    format: "png", family: "image", columns: [], rowCount: null, sample: [], image: { width: 1200, height: 800, colorType: "RGB8", frames: 1 },
  } },
];
const staysInTheBar = async (what, language) => {
  await click("[data-action=settings]");
  const { beside, past, cut } = await atSize(561, 640, () => evalJs(`(() => {
    const bar = document.querySelector(".bar"), box = bar.getBoundingClientRect(), { paddingLeft, paddingRight } = getComputedStyle(bar);
    return {
      beside: !!document.querySelector(".endpanel"),
      past: [...bar.querySelectorAll("button:not(.planline), .bar__figures")].filter((part) => part.checkVisibility()).map((part) => {
        const { left, right } = part.getBoundingClientRect();
        return Math.round(Math.max(box.left + parseFloat(paddingLeft) - left, right - box.right + parseFloat(paddingRight)));
      }),
      cut: [...bar.querySelectorAll(".ntoken__title")].filter((title) => title.scrollWidth > title.clientWidth + 1).map((title) => title.textContent),
    };
  })()`));
  check(`pointer-and-tooltips no button of ${what} reaches past the edge of the bar, and its notice is whole, in the narrowest window that shows a panel beside the stage (${language})`,
    beside && past.length > 1 && past.every((by) => by < 1) && cut.length === 0, JSON.stringify({ beside, past, cut }));
};
const valueBoxes = (selector, values) => evalJs(`(() => {
  const el = document.querySelector(${JSON.stringify(selector)});
  if (!el) return null;
  return ${JSON.stringify(values)}.map((value) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const at = node.data.indexOf(value);
      if (at < 0) continue;
      const range = document.createRange();
      range.setStart(node, at);
      range.setEnd(node, at + value.length);
      const rects = [...range.getClientRects()];
      return { pieces: rects.length, left: Math.min(...rects.map((r) => r.left)) };
    }
    return null;
  });
})()`);
const keepsUnits = (boxes) => !!boxes && boxes.every((box) => box && box.pieces === 1);
const tableLines = (selector) => evalJs(`(() => {
  const table = document.querySelector(${JSON.stringify(selector)});
  return [...new Set([table, ...table.querySelectorAll("table, thead, tbody, tr, th, td")].flatMap((part) => ["Top", "Right", "Bottom", "Left"]
    .filter((side) => parseFloat(getComputedStyle(part)["border" + side + "Width"]) > 0)
    .map((side) => (part.closest("thead") ? "header " : "row ") + side.toLowerCase())))].join();
})()`);
const SMOKE_PRESET = { id: "p1", name: "Monthly archive for the finance team", target: "parquet", options: { kind: "tabular", codec: "zstd", zstdLevel: 9, rowGroupSize: 1024 } };
const planFile = (name, bytes = 12, format = "csv") =>
  ({ path: `/tmp/${name}`, rel: name, bytes, format, family: format === "csv" ? "tabular" : "document" });
const planOutcome = (file, index, more = {}) => ({ index, input: file.path, ok: true, outputPath: file.path.replace(/\w+$/, "parquet"), outputBytes: 735, ...more });
const PLAN_ROW_REFLOW = `(() => {
  const box = (el) => el.getBoundingClientRect();
  const row = document.querySelector(".plan__file");
  const name = row.querySelector("th");
  const cell = row.querySelector(".plan__becomes");
  const controls = [...row.querySelectorAll("select, button")].map(box);
  const parts = [name.querySelector(".plan__path"), ...cell.querySelectorAll(".plan__path, .plan__size")].map(box).concat(controls);
  const hits = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
  const edge = box(cell);
  const hang = getComputedStyle(cell).overflowX === "visible" ? 5 : 1;
  const inside = (b) => b.left >= edge.left - hang && b.right <= edge.right + hang && b.bottom <= edge.bottom + 1;
  const ruler = name.appendChild(document.createElement("span"));
  ruler.style.cssText = "position:absolute;inline-size:12ch;font:inherit";
  const twelveCh = box(ruler).width;
  ruler.remove();
  return {
    name: Math.round(box(name).width), path: Math.round(box(name.querySelector(".plan__path")).width), cell: Math.round(box(cell).width), twelveCh: Math.round(twelveCh), controls: controls.length,
    overlap: parts.some((a, i) => parts.slice(i + 1).some((b) => hits(a, b))),
    targets: controls.every((b) => b.width >= 24 && b.height >= 24),
    inside: controls.every(inside),
  };
})()`;
const BUDGET_FILES = Array.from({ length: 5000 }, (_, i) => ({ ...planFile(`file${i}.csv`), path: `/tmp/big/file${i}.csv` }));
const twoFrames = "new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))";
const budgetRuns = [];
let shown;

if (part()) {
// ------------------------------------------------------------------ checks --
console.log(`gui-smoke: ${path.basename(CHROME)} against ${DIST}\n`);

await load();
check("the app boots and renders", (await text()).includes("Drop files or a folder"), await text());

check("main-heading the hidden Iqleb h1 opens main, before the screen's h2",
  await evalJs(`(() => {
    const main = document.querySelector("main");
    const first = main?.firstElementChild;
    const h2 = main?.querySelector("h2");
    return !!first && first.tagName === "H1" && first.textContent === "Iqleb" &&
      document.querySelectorAll("h1").length === 1 && h2 !== null &&
      Boolean(first.compareDocumentPosition(h2) & Node.DOCUMENT_POSITION_FOLLOWING);
  })()`));

const fonts = await evalJs(`(async () => {
  await document.fonts.ready;
  const faces = [...document.fonts];
  const loaded = await Promise.allSettled(faces.map((f) => f.load()));
  return {
    families: [...new Set(faces.map((f) => f.family.replace(/["']/g, "")))],
    failed: faces.filter((f, i) => loaded[i].status === "rejected").map((f) => f.family),
  };
})()`);
check("FONT-1 the bundled brand fonts load under the CSP",
  fonts.failed.length === 0 &&
  ["Inter", "Roboto Mono", "Readex Pro"].every((f) => fonts.families.includes(f)),
  JSON.stringify(fonts));

const icons = await evalJs(`(async () => {
  const urls = new Set();
  const walk = (rules) => {
    for (const rule of rules) {
      const mask = rule.style?.maskImage || rule.style?.mask || "";
      for (const [, u] of mask.matchAll(/url\\(\\s*["']?([^"')]+)["']?\\s*\\)/g)) {
        urls.add(new URL(u, rule.parentStyleSheet?.href || location.href).href);
      }
      if (rule.cssRules) walk(rule.cssRules);
    }
  };
  for (const sheet of document.styleSheets) walk(sheet.cssRules);
  return Promise.all([...urls].map(async (url) => {
    try {
      const r = await fetch(url);
      const type = r.headers.get("content-type") || "";
      return { url, ok: r.ok && type.includes("image/svg+xml") && new URL(url).origin === location.origin };
    } catch (e) {
      return { url, ok: false, error: String(e) };
    }
  }));
})()`);
check("ICON-1 every CSS mask icon is served as a same-origin SVG",
  icons.length >= 8 && icons.every((i) => i.ok), JSON.stringify(icons));
await shot("idle");
check("IDLE-4 the start screen keeps the canvas rhythm: 16 px under the icon, 6 under the title, 20 above and below the buttons",
  (await evalJs(START_RHYTHM)) === "16,6,20,20", await evalJs(START_RHYTHM));

check("IDLE-1 a later start shows the glowing border without writing settings again",
  (await evalJs(`!!document.querySelector(".light")`)) && !(await calls("save_settings")).some((c) => c.args?.patch?.firstLightSeen === true));
await load({ settings: { firstLightSeen: false } });
await elementPresentWhen(".light");
const firstLight = () => evalJs(`(() => {
  const light = document.querySelector(".light");
  if (!light) return null;
  const style = getComputedStyle(light);
  return { hidden: light.getAttribute("aria-hidden"), layers: light.children.length, events: style.pointerEvents, display: style.display, opacity: style.getPropertyValue("--light-o").trim() };
})()`);
const light = await firstLight();
check("IDLE-1 the first start shows the first light behind the start screen and remembers it",
  light?.hidden === "true" && light.layers === 4 && light.events === "none" && light.display === "block" &&
  (await calls("save_settings")).some((c) => c.args?.patch?.firstLightSeen === true), JSON.stringify(light));
for (const [feature, expected] of [[{ name: "forced-colors", value: "active" }, (l) => l?.display === "none"], [{ name: "prefers-contrast", value: "more" }, (l) => Number(l?.opacity) === 0.5]]) {
  await send("Emulation.setEmulatedMedia",
    { features: [...hostNeutralMedia.filter((f) => f.name !== feature.name), feature] }, session);
  check(`IDLE-2 the first light yields to ${feature.name}: ${feature.value}`, expected(await firstLight()), JSON.stringify(await firstLight()));
}
await send("Emulation.setEmulatedMedia", { features: hostNeutralMedia }, session);
await click(".start .primary");
await bothGone(".start", ".panel > .muted");
await wait(400);
check("IDLE-3 the first light leaves when a file opens", !(await evalJs(`!!document.querySelector(".light")`)));
{
  const home = await atSize(560, 480, async () => {
    const before = await evalJs(`({ width: document.querySelector(".topbar__logo").getBoundingClientRect().width, start: !!document.querySelector(".start"), fresh: document.querySelector("[data-action=newConversion]")?.getBoundingClientRect().width })`);
    await evalJs(`document.querySelector(".topbar__logo").click(); true`);
    await wait(300);
    return { before, after: await evalJs(`({ start: !!document.querySelector(".start"), light: !!document.querySelector(".light"), focus: document.activeElement?.getAttribute("data-focus"), text: document.activeElement?.textContent, kept: !!document.querySelector("[data-action=toggleConversions]") })`) };
  });
  check("logo-button at 560px, where New conversion is hidden, the mark leaves the open file for the start screen with the glow, keeps its conversion and focuses Open files",
    home.before.width === 32 && home.before.fresh === 0 && !home.before.start && home.after.start && home.after.light && home.after.focus === "start" &&
    home.after.text === "Open files" && home.after.kept, JSON.stringify(home));
}
await load();

await resetCalls();
check("SET-2 the Appearance page applies the dark theme", await chooseFromSettings("Dark"));
check("SET-2 the dark theme reaches the document, the mirror and the settings file",
  (await evalJs(`document.documentElement.getAttribute("data-theme")`)) === "dark" &&
  (await evalJs(`localStorage.getItem("iqleb.theme")`)) === "dark" &&
  (await calls("save_settings")).some((c) => c.args?.patch?.theme === "dark"),
  JSON.stringify((await calls("save_settings")).map((c) => c.args?.patch)));
await load({ keepTheme: true });
check("SET-3 a stored theme is applied before the first paint",
  (await evalJs(`document.documentElement.getAttribute("data-theme")`)) === "dark" &&
  (await evalJs(`getComputedStyle(document.body).backgroundColor`)) === "rgb(21, 21, 21)");
check("SET-3 Match system clears the theme attribute", await chooseFromSettings("Match system") &&
  !(await evalJs(`document.documentElement.hasAttribute("data-theme")`)));
{
  const { result } = await send("Page.addScriptToEvaluateOnNewDocument", { source: `
    localStorage.setItem("iqleb.language", "ar");
    window.__FRAMES__ = [];
    document.addEventListener("DOMContentLoaded", () => {
      const root = document.documentElement;
      window.__BEFORE_REACT__ = [root.lang, root.dir, document.getElementById("root").childElementCount];
    });
    new MutationObserver((_, observer) => {
      if (!document.querySelector(".start")) return;
      const root = document.documentElement;
      window.__FRAMES__.push([root.lang, root.dir, true]);
      observer.disconnect();
    }).observe(document, { childList: true, subtree: true });` }, session);
  await load();
  const painted = (await evalJs(`window.__FRAMES__`)).filter(([, , dropzone]) => dropzone);
  const beforeReact = await evalJs(`window.__BEFORE_REACT__`);
  check("SET-4 the document is already Arabic and right-to-left before React mounts",
    beforeReact?.[0] === "ar" && beforeReact?.[1] === "rtl" && beforeReact?.[2] === 0, JSON.stringify(beforeReact));
  check("SET-4 a remembered language is applied before the first paint",
    painted.length > 0 && painted.every(([lang, dir]) => lang === "ar" && dir === "rtl"), JSON.stringify(painted));
  await send("Page.removeScriptToEvaluateOnNewDocument", { identifier: result.identifier }, session);
  await load();
  check("SET-4 without a remembered language the document starts English on an English computer",
    (await evalJs(`document.documentElement.lang + document.documentElement.dir`)) === "enltr");
}
check("basics Help is a button on the top bar", await focusControl(".topbar [data-action=help]"));
await keyPress(" ", "Space", 32, " ");
let dialog = await stateWhen(dialogState, (d) => d.title === "Help");
check("search-dialog Space on Help opens the Help panel, not a dialog, with focus on its chosen tab",
  !dialog.open && dialog.panel && dialog.title === "Help" && dialog.focused === "tab",
  JSON.stringify(dialog));
await shot("help");
await keyPress("Escape", "Escape", 27);
dialog = await stateWhen(dialogState, (d) => !d.panel && d.focused === "help");
check("search-dialog Escape closes the Help panel and focus returns to the Help button",
  !dialog.panel && dialog.focused === "help", JSON.stringify(dialog));
await evalJs(`window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: true, bubbles: true })); true`);
dialog = await stateWhen(dialogState, (d) => d.open);
check("search-dialog Ctrl+K opens the search as a modal dialog with focus in its field",
  dialog.open && dialog.modal && dialog.focusInside &&
    (await evalJs(`document.activeElement === document.querySelector("dialog.palette input")`)),
  JSON.stringify(dialog));
await resetCalls();
await evalJs(`window.dispatchEvent(new KeyboardEvent("keydown", { key: "o", code: "KeyO", ctrlKey: true, bubbles: true })); true`);
await wait(100);
check("basics Ctrl+O waits while a dialog is open", (await calls("plugin:dialog|open")).length === 0);
await shot("search");
{
  const heading = await evalJs(`(() => { const { x, y, height } = document.querySelector(".palette__group").getBoundingClientRect(); return { x: x + 20, y: y + height / 2 }; })()`);
  for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, ...heading, button: "left", clickCount: 1 }, session);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1, y: 1 }, session);
  await keyPress("o", "KeyO", 79, "o");
  await keyPress("ArrowDown", "ArrowDown", 40);
  const used = await evalJs(`(() => { const field = document.querySelector("dialog.palette input"); return [document.activeElement === field, field.value, [...document.querySelectorAll(".palette__option")].findIndex((row) => row.ariaSelected === "true")].join(); })()`);
  check("search-dialog after a press in the list of the search, letters and arrow keys still go to its field", used === "true,o,1", used);
}
await keyPress("Escape", "Escape", 27);
dialog = await stateWhen(dialogState, (d) => !d.open && d.focused === "help");
check("search-dialog Escape closes the search and focus returns to where it was",
  !dialog.open && dialog.focused === "help", JSON.stringify(dialog));
await click(GEAR);
await elementPresentWhen(".endpanel");
check("settings-panel About is a row of the Settings panel", await focusControl(".endpanel [data-nav=about]"));
await keyPress("Enter", "Enter", 13, "\r");
const about = await textWhen((seen) => seen.includes("Iqleb 0.1.0"));
check("basics About shows the version from the host",
  about.includes("Iqleb 0.1.0") && (await dialogState()).title === "About Iqleb", about);
await shot("about");
await click(".endpanel__back");
dialog = await stateWhen(dialogState, (d) => d.focused === "about");
check("search-dialog Back leaves About for Settings, and focus returns to its row in the open panel",
  !dialog.open && dialog.panel && dialog.title === "Settings" && dialog.focused === "about", JSON.stringify(dialog));
await keyPress("Escape", "Escape", 27);
dialog = await stateWhen(dialogState, (d) => !d.panel);
check("settings-panel the next Escape closes the panel and focus returns to the gear",
  !dialog.panel && dialog.focused === "settings", JSON.stringify(dialog));
const helpPlaces = await atSize(560, 480, async () => {
  const reached = [];
  for (const icon of ["keyboard", "terminal-2", "info", "search"]) {
    await click(".topbar [data-action=help]");
    await elementPresentWhen(".help__row");
    await focusControl(`.help__row:has(.icon--${icon})`);
    await keyPress("Enter", "Enter", 13, "\r");
    const { title, open } = await stateWhen(dialogState, (d) => d.open || d.title !== "Help");
    reached.push([title, open, await evalJs(`document.activeElement.closest("[data-region]")?.dataset.region`)].join(" "));
  }
  await keyPress("Escape", "Escape", 27);
  await bothGone("dialog.palette", "dialog.palette");
  return [...reached, ...(await evalJs(`[!!document.querySelector(".term"), document.activeElement.matches(".help__row:has(.icon--search)")]`))].join(", ");
});
check("help-rows at 560px the rows of Help open the Keyboard page, the terminal in Help's place, About, and the search, which gives the focus back",
  helpPlaces === "Keyboard false panel,  false status, About Iqleb false panel, Help true , true, true", helpPlaces);

const daysAgo = (days) => new Date(Date.now() - days * 86_400_000).toISOString().slice(0, 10);
for (const language of ["en", "ar", "es", "fr"]) {
  const spoiled = [];
  const see = async (name, box = ".endpanel", seenBefore = false) => {
    for (const [width, height] of [[560, 480], [1280, 800]]) {
      spoiled.push(...(await atSize(width, height, () => evalJs(`(() => {
        const box = document.querySelector(${JSON.stringify(box)}), edge = box.getBoundingClientRect();
        const parts = [...box.querySelectorAll(":not(.visually-hidden, .widthhandle)")];
        const words = parts.filter((el) => !el.matches("pre") && !el.childElementCount).map((el) => el.textContent).join(" ");
        const wide = parts.filter((el) => {
          const { left, right, width } = el.getBoundingClientRect();
          return width > 0 && (left < edge.left - 1 || right > edge.right + 1 || getComputedStyle(el).overflowX !== "visible" && el.scrollWidth > el.clientWidth + 1);
        });
        return [
          ...(edge.left < 0 || edge.right > innerWidth || edge.top < 0 || edge.bottom > innerHeight ? ["past the window"] : []),
          ...wide.map((el) => (el.className || el.tagName) + ": " + el.textContent.slice(0, 40)),
          ...(words.match(/\\{\\w+\\}|(?:Ctrl|Shift|Maj|Mayús|Échap|Esc)(?!\\p{L})/gu) ?? []),
        ];
      })()`))).map((fault) => `${name} at ${width}: ${fault}`));
    }
    if (!seenBefore) await shot(language === "en" ? name : `${name}-${language}`);
  };
  const seenAt = Date.now();
  const history = ["orders.csv", "quarterly-sales-of-the-northern-region-and-of-every-shop-in-it-2026.csv"].map((name, index) => ({
    id: `seen-${index}`, name, inputs: [`/tmp/${name}`], inputCount: 1, outputs: [`/tmp/out/${index}.parquet`], outputCount: 1,
    failedCount: 0, from: "csv", to: "parquet", status: "done", startedAt: seenAt - index, finishedAt: seenAt - index,
    durationMs: 1200, inputBytes: 2048, outputBytes: 1024, error: null, options: {}, verification: "counts",
  }));
  await load({ settings: { language }, history, appInfo: { releaseDate: daysAgo(30), installKind: "windows-installer", cliInstalled: true }, fail: { cmd: "open_update_page", error: { kind: "io", message: "x", fields: {} } } });
  await click(".start .primary");
  await elementPresentWhen(".filehead");
  await click(".topbar [data-action=help]");
  const cut = [];
  for (const [index, tab] of ["start", "cli", "formats"].entries()) {
    await evalJs(`(() => { const tab = document.querySelectorAll(".endpanel [role=tab]")[${index}]; tab.focus(); tab.click(); })()`);
    await elementPresentWhen(`[data-help=${tab}]`);
    if (tab === "cli") {
      const tool = await evalJs(`document.querySelector(".help__where").textContent`);
      check(`help-rows in ${language} Help of a copy from the Windows installer says that the tool is there and names no download`, tool !== "" && !tool.includes("iqleb-cli"), tool);
    }
    await see(tab === "start" ? "help" : `help-${tab}`, undefined, tab === "start" && ["en", "ar"].includes(language));
    cut.push(...(await atSize(560, 480, () => cutRings(".endpanel :is(button, select, input)", ".endpanel"))));
  }
  await click(".endpanel [data-action=closePanel]");
  await evalJs(`window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: true, bubbles: true })); true`);
  await elementPresentWhen("dialog.palette [data-item^=format-]");
  await see("search-groups", "dialog.palette");
  const SEARCH_ROWS = `(() => {
    const box = document.querySelector("dialog.palette").getBoundingClientRect(), rtl = document.documentElement.dir === "rtl";
    const start = (r) => Math.round(rtl ? box.right - r.right : r.left - box.left), end = (r) => Math.round(rtl ? box.right - r.left : r.right - box.left);
    const foot = document.querySelector(".palette__foot");
    const words = document.createRange();
    if (foot) words.selectNodeContents(foot);
    return {
      foot: foot && { text: foot.textContent, start: start(words.getBoundingClientRect()), under: Math.round(box.bottom - foot.getBoundingClientRect().bottom) },
      files: [...document.querySelectorAll("dialog.palette [data-item^=file-]")].map((row) => {
        const hint = row.querySelector(".palette__hint"), [icon, name, after] = [row.querySelector(".icon"), row.querySelector("bdi"), hint].map((part) => part.getBoundingClientRect());
        return { text: hint.textContent, gap: start(after) - end(name), under: after.top >= name.bottom && start(after) === start(name), icon: icon.top > name.top && icon.bottom < name.bottom ? start(name) - end(icon) : null };
      }),
    };
  })()`;
  for (const [width, height] of [[320, 640], [560, 480], [1280, 800]]) {
    const { foot, files: [short, long] } = await atSize(width, height, () => evalJs(SEARCH_ROWS));
    check(`search-dialog in ${language} at ${width} px a file in the search shows its folder and time after its name, or under a long one, and the foot speaks of the open file`,
      [short, long].every(({ text, icon }) => /^\u2068tmp\u2069 · \S+ \d\d:\d\d$/.test(text) && icon === 10) && short.gap === 6 && long.under && foot?.start === 16 && foot.under === 0 && foot.text.length > 20,
      JSON.stringify({ foot, short, long }));
  }
  await setInput("dialog.palette input", "zzz");
  await elementPresentWhen(".palette__none");
  await see("search-nothing", "dialog.palette");
  await setInput("dialog.palette input", "");
  await click("dialog.palette [data-item=option-theme]");
  await elementPresentWhen(".palette__crumb");
  await see("search-values", "dialog.palette");
  await keyPress("Escape", "Escape", 27);
  await keyPress("Escape", "Escape", 27);
  await bothGone("dialog.palette", "dialog.palette");
  await click(GEAR);
  await elementPresentWhen(".endpanel [data-nav=about]");
  const scrolled = await atSize(560, 480, async () => {
    cut.push(...(await cutRings(".endpanel :is(button, select, input)", ".endpanel")));
    await click(".endpanel [data-nav=about]");
    await elementPresentWhen(".about__facts");
    return evalJs(`document.querySelector(".endpanel__body").scrollTop`);
  });
  await see("about", undefined, language === "en");
  check(`update-button in ${language} About has a button for the update page`, await focusControl("[data-about=update] button"));
  await keyPress("Enter", "Enter", 13, "\r");
  await elementPresentWhen("dialog.updatecheck[open]");
  const asked = await evalJs(`(() => {
    const dialog = document.querySelector("dialog.updatecheck"), [cancel] = dialog.querySelectorAll("button");
    return { modal: dialog.matches(":modal"), onCancel: document.activeElement === cancel, address: dialog.querySelector("bdi").textContent, links: dialog.querySelectorAll("a").length };
  })()`);
  await click("dialog.updatecheck button.primary");
  await elementPresentWhen("dialog.updatecheck [role=alert]");
  const narrow = await atSize(320, 480, () => evalJs(`(() => {
    const dialog = document.querySelector("dialog.updatecheck"), edge = dialog.getBoundingClientRect(), url = dialog.querySelector(".updatecheck__url");
    const range = document.createRange();
    range.selectNodeContents(url);
    const text = range.getBoundingClientRect(), box = url.getBoundingClientRect();
    return { inside: edge.left >= 0 && edge.right <= innerWidth && edge.top >= 0 && edge.bottom <= innerHeight, wide: dialog.scrollWidth > dialog.clientWidth,
      apart: Math.round(document.documentElement.dir === "rtl" ? box.right - text.right : text.left - box.left) };
  })()`));
  await see("update-page", "dialog.updatecheck", true);
  await keyPress("Escape", "Escape", 27);
  await bothGone("dialog.updatecheck", "dialog.updatecheck");
  const left = await evalJs(`[!!document.querySelector("[data-about=update]"), document.activeElement.matches("[data-about=update] button")].join()`);
  check(`update-button in ${language} the update page is asked for in a modal with Cancel in focus, fits at 320px, and Escape leaves About open with focus on its button`,
    asked.modal && asked.onCancel && asked.address === "https://github.com/Iqleb/Iqleb/releases" && asked.links === 0 && narrow.inside && !narrow.wide && narrow.apart === 0 && left === "true,true",
    JSON.stringify({ asked, narrow, left }));
  await click(".endpanel [data-nav=notices]");
  await elementPresentWhen("pre.notices");
  await see("notices");
  await keyPress("Tab", "Tab", 9);
  const ring = await evalJs(`(() => { document.querySelector("pre.notices").focus(); return getComputedStyle(document.querySelector(".endpanel__body")).outlineStyle; })()`);
  check(`help-rows in ${language} nothing of Help, the search, About and the notices is cut or outside its box at 560 and 1280px, with no key name and no unfilled placeholder`,
    spoiled.length === 0, spoiled.join("\n"));
  check(`help-rows in ${language} at 560px every focus ring of Help and Settings is whole, the notices' too, and About opens at its start`,
    cut.length === 0 && ring === "solid" && scrolled === 0, JSON.stringify({ cut, ring, scrolled }));
}
for (const language of ["en", "ar"]) {
  await load({ settings: { language }, appInfo: { releaseDate: daysAgo(200), installKind: "windows-installer" } });
  await elementPresentWhen(".status__version .icon");
  const old = await atSize(320, 480, async () => {
    await click(".status__version");
    await elementPresentWhen(".about__stale");
    const shown = await evalJs(`(() => {
      const version = document.querySelector(".status__version");
      const parts = [version, ...document.querySelectorAll("[data-about=update] :is(p, button)")];
      const inside = parts.every((el) => { const { left, right } = el.getBoundingClientRect(); return left >= 0 && right <= innerWidth && el.scrollWidth <= el.clientWidth + 1; });
      return { inside, name: version.getAttribute("aria-label"), line: document.querySelector(".about__stale").textContent };
    })()`);
    await click(".about__actions button:not([aria-haspopup])");
    await bothGone(".about__stale", ".status__version .icon");
    const after = await evalJs(`[document.activeElement.matches(".about__actions [aria-haspopup]"), !!document.querySelector(".about__stale, .status__version .icon")].join()`);
    return { ...shown, after };
  });
  const stored = (await calls("save_settings")).some((c) => c.args?.patch?.buildAgeDismissedFor === "0.1.0");
  check(`old-copy in ${language} an old copy marks the version and says so in About at 320px, and Dismiss removes both, keeps focus on Check for updates and is saved`,
    old.inside && old.name.includes(old.line.split(/[.。] ?/).filter(Boolean).at(-1)) && old.after === "true,false" && stored, JSON.stringify({ old, stored }));
  await load({ settings: { language }, appInfo: { releaseDate: daysAgo(200), installKind: "windows-installer" } });
  await click(".status__version");
  await elementPresentWhen(".about__stale");
  await shot(language === "en" ? "about-old" : `about-old-${language}`);
}
}
if (part()) {
await load();
{
  const s = await shellBox();
  check("SHELL-1 a 40px top bar, the stage island and a 24px status line fill the window",
    !!s.bar && !!s.status && !!s.island && s.bar.top === 0 && s.bar.height === 40 && s.status.height === 24 && s.status.bottom === s.height &&
    s.island.top === 40 && s.island.left === 8 && s.island.right === s.width - 8 && s.island.bottom === s.status.top - 8 &&
    s.radius === "12px" && s.islands === 1 && s.regions === "topbar,stage,status", JSON.stringify(s));
  check("SHELL-2 the bar starts with the mark as the Start screen button, ends with Minimize, Maximize and Close, and drags the window",
    !!s.mark && !!s.help && !!s.gear && !!s.win && s.logo === "Iqleb: back to the start screen" && s.drag && s.labels.join() === "Minimize,Maximize,Close" &&
    s.mark.left < s.help.left && s.help.right <= s.gear.left && s.gear.right <= s.win.left && s.win.right === s.width,
    JSON.stringify(s));
  check("SHELL-3 the status line says Ready, where Iqleb runs and its version",
    ["Ready", "Runs on this PC", "0.1.0"].every((part) => s.statusText.includes(part)) &&
    !(await evalJs(`!!document.querySelector("[data-action=newConversion]")`)), s.statusText);
  check("logo-button the status line keeps the state word at the start and the platform sentence beside the version at the end",
    s.statusOrder.length === 4 && s.statusGap > 100 && s.statusOrder[1] - s.statusOrder[0] > s.statusGap &&
    s.statusOrder[2] - s.statusOrder[1] < s.statusGap && s.statusOrder[3] - s.statusOrder[2] < s.statusGap, JSON.stringify([s.statusOrder, s.statusGap]));
  await evalJs(`document.querySelector(".status__version")?.click(); true`);
  await wait(200);
  check("SHELL-3 the version opens About and Escape hands focus back to it",
    (await stateWhen(dialogState, (d) => d.title === "About Iqleb")).title === "About Iqleb");
  await keyPress("Escape", "Escape", 27);
  await wait(200);
  check("SHELL-3 focus returns to the version",
    await evalJs(`!document.querySelector(".endpanel") && document.activeElement === document.querySelector(".status__version")`));
  await keyPress("F1", "F1", 112);
  await wait(200);
  check("KEY-1 F1 opens Help", (await dialogState()).title === "Help");
  {
    const tab = () => evalJs(`(()=>{ const a = document.activeElement; return a?.getAttribute("role") === "tab" && a.getAttribute("aria-selected") === "true" ? a.textContent : null; })()`);
    const seen = [await tab()];
    for (const [key, code] of [["ArrowRight", 39], ["End", 35], ["ArrowRight", 39], ["ArrowLeft", 37], ["Home", 36]]) {
      await keyPress(key, key, code);
      await wait(100);
      seen.push(await tab());
    }
    const stops = await evalJs(`[...document.querySelectorAll(".tabs [role=tab]")].filter((t) => t.tabIndex === 0).length`);
    check("logo-button the arrow keys, Home and End choose the Help tabs, wrap, and leave one tab stop",
      seen.join() === "Start,Command line,Formats,Start,Formats,Start" && stops === 1, JSON.stringify([seen, stops]));
  }
  await keyPress("Escape", "Escape", 27);
  await wait(200);
  const regionsSeen = [];
  await evalJs(`document.activeElement?.blur?.(); true`);
  for (let i = 0; i < 4; i++) {
    await keyPress("F6", "F6", 117);
    regionsSeen.push(await evalJs(`document.activeElement?.closest?.("[data-region]")?.getAttribute("data-region") ?? null`));
  }
  check("KEY-2 F6 walks the top bar, the stage and the status line, then wraps",
    regionsSeen.join() === "topbar,stage,status,topbar", regionsSeen.join());
  {
    await evalJs(`document.querySelector("footer.status .status__toggle").click(); true`);
    await wait(400);
    const term = await atSize(560, 480, () => evalJs(`(()=>{
      const t = document.querySelector(".frame__main > .stage + section.term");
      const stage = document.querySelector(".frame__main > .stage").getBoundingClientRect();
      const status = document.querySelector("footer.status").getBoundingClientRect();
      const r = t?.getBoundingClientRect();
      return t && { height: Math.round(r.height), dir: t.getAttribute("dir"), pressed: document.querySelector(".status__toggle").getAttribute("aria-pressed"),
        fits: stage.bottom <= r.top && r.bottom <= status.top, typing: !!t.querySelector("input, textarea, [contenteditable]"),
        regions: [...document.querySelectorAll("[data-region]")].map((e) => e.getAttribute("data-region")).join(),
        empty: t.querySelector("[role=log]").textContent };
    })()`));
    check("terminal the Terminal item opens a read-only left-to-right island under the stage that fits a 560 x 480 window",
      !!term && term.height === 120 && term.dir === "ltr" && term.pressed === "true" && term.fits && !term.typing &&
      term.regions === "topbar,stage,terminal,status" && term.empty === "Only what this window does is listed here.", JSON.stringify(term));
    await evalJs(`document.querySelector("section.term .term__hide").click(); true`);
    await wait(400);
    check("terminal Hide closes the terminal and returns focus to the status item",
      await evalJs(`!document.querySelector("section.term") && document.activeElement === document.querySelector(".status__toggle")`));
    const shown = [];
    for (let i = 0; i < 2; i++) {
      for (const type of ["rawKeyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: "Dead", code: "Backquote", windowsVirtualKeyCode: 192, modifiers: 2 }, session);
      await wait(400);
      shown.push(await evalJs(`!!document.querySelector("section.term")`));
    }
    check("dead-key the shortcut shows and hides the terminal on a keyboard where its key is a dead key", shown.join() === "true,false", shown.join());
    const lines = (count) => stateWhen(() => evalJs(`document.querySelectorAll("section.term .ln").length`), (n) => n >= count);
    const ORDERS = { pick: ["/tmp/orders.csv"], settings: { terminalOpen: true } };
    await openFile({ ...ORDERS, deferConvert: true });
    await click("button.primary");
    await lines(2);
    await shot("terminal-running");
    await openFile(ORDERS);
    await click("button.primary");
    await lines(3);
    for (const [width, height] of [[560, 480], [1024, 640]]) {
      const edge = await atSize(width, height, () => evalJs(`(() => {
        const icon = document.querySelector(".term__head > .icon").getBoundingClientRect();
        const from = (box) => [box.left - icon.left, box.right - icon.left].map(Math.round);
        const words = (el) => { const range = document.createRange(); range.selectNodeContents(el); return from(range.getClientRects()[0]); };
        const [prompt, chevron] = [".term .p", ".term__hide > .icon"].map((part) => from(document.querySelector(part).getBoundingClientRect()));
        return { icon: [icon.width, icon.height].join(), prompt: prompt.join(), hide: [chevron[1] - chevron[0], words(document.querySelector(".term__hide").lastChild)[0] - chevron[1]].join(),
          starts: [...document.querySelectorAll(".term__title, .term .ln:not(.cmd), .term .cmd bdi")].map((el) => words(el)[0]).join() };
      })()`));
      check(`terminal the terminal's title, lines and command start 28px after its icon's edge, the prompt before them and a chevron before Hide at ${width}px`,
        edge.icon === "20,16" && edge.prompt === "0,20" && edge.hide === "16,6" && edge.starts === "28,28,28,28", JSON.stringify(edge));
    }
    await shot("terminal");
    await load();
  }
  {
    const reflow = [];
    for (const language of ["en", "ar"]) {
      await openFile({ pick: ["/tmp/" + "some-very-long-folder-name/".repeat(8) + "quarterly-orders-export-final-v3.csv"], settings: { terminalOpen: true, language } });
      await click("button.primary");
      await stateWhen(() => evalJs(`!!document.querySelector(".bar") && document.querySelectorAll("section.term .ln").length >= 3`), Boolean);
      for (const [width, height] of [[560, 480], [512, 320], [1280, 800]]) {
        reflow.push(await atSize(width, height, () => evalJs(`(()=>{
          document.querySelector("main.app").scrollTop = 0;
          const box = (sel) => document.querySelector(sel).getBoundingClientRect();
          const stage = box(".frame__main > .stage"), bar = box(".bar"), head = box(".filehead"), term = box("section.term"), status = box("footer.status");
          const cut = [...document.querySelectorAll("section.term .ln, section.term .ln *")].filter((e) => e.scrollWidth > e.clientWidth);
          return { language: ${JSON.stringify(language)}, width: innerWidth, height: innerHeight, scrolls: document.documentElement.scrollWidth - innerWidth,
            ellipsis: cut.length > 0 && cut.every((e) => getComputedStyle(e).textOverflow === "ellipsis"),
            inside: bar.top >= stage.top && bar.bottom <= stage.bottom && head.top >= stage.top && head.bottom <= stage.bottom,
            termFits: stage.bottom <= term.top && term.bottom <= status.top };
        })()`)));
      }
    }
    check("terminal-long-lines with the terminal open, long log lines end in an ellipsis and never widen the window, and the done bar and file header stay inside the stage",
      reflow.length === 6 && reflow.every((r) => r.scrolls === 0 && r.ellipsis && r.inside && r.termFits), JSON.stringify(reflow));
    await load();
  }
  const swallowed = await evalJs(`(()=>{
    const app = document.querySelector("main.app");
    if (!app) return [];
    const fire = (type, init) => { const e = new (type === "keydown" ? KeyboardEvent : MouseEvent)(type, { bubbles: true, cancelable: true, ...init }); app.dispatchEvent(e); return e.defaultPrevented; };
    return [fire("keydown", { key: "F5", code: "F5" }), fire("keydown", { key: "r", code: "KeyR", ctrlKey: true }),
      fire("keydown", { key: "p", code: "KeyP", ctrlKey: true }), fire("contextmenu", {}), fire("keydown", { key: "c", code: "KeyC", ctrlKey: true })];
  })()`);
  check("KEY-3 reload, print and the default context menu are swallowed; copy is not",
    swallowed.join() === "true,true,true,true,false", swallowed.join());
  await load({ platform: "linux" });
  check("SHELL-4 Linux says computer, never PC",
    /Runs on this computer/.test((await shellBox()).statusText) && !/\bPC\b/.test((await shellBox()).statusText));
  const linuxBar = await shellBox();
  const lostPress = await evalJs(`(() => {
    const heard = [];
    document.addEventListener("pointerdown", ({ pointerId, pointerType }) => heard.push(pointerType + pointerId), { once: true });
    document.querySelector("main.app").dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    return heard.join();
  })()`);
  check("pointer-and-tooltips on Linux a press that comes without its pointerdown gets one", lostPress === "mouse1", lostPress);
  await load({ platform: "macos" });
  check("SHELL-4 macOS keeps the system window buttons",
    (await shellBox()).labels.length === 0 && (await evalJs(`document.querySelector(".frame")?.dataset?.platform ?? null`)) === "macos");
  const macBar = await shellBox();
  check("macos-top-bar the macOS top bar starts at the window's edge and keeps the same gutter at its end",
    macBar.mark.left === linuxBar.mark.left && macBar.bar.right - macBar.gear.right === macBar.mark.left - macBar.bar.left && macBar.mark.left - macBar.bar.left < 16,
    JSON.stringify({ bar: macBar.bar, mark: macBar.mark, gear: macBar.gear }));
  await click(".topbar [data-action=settings]");
  await elementPresentWhen(".endpanel [role=switch]");
  await click(".endpanel [role=switch]");
  await elementPresentWhen(".endpanel [role=switch][aria-checked=false]");
  check("macos-top-bar Settings on a Mac switches the Finder menu off and says where to find it",
    (await calls("set_finder_menu")).map((call) => call.args.enabled).join() === "false" &&
    (await evalJs(`document.querySelector(".endpanel [role=switch] ~ .set__sub").textContent`)).includes("Quick Actions"));
  await evalJs(`window.__SEED__.handed = ["/tmp/data.csv"]; window.__emit("launch-paths-changed", null); true`);
  await elementPresentWhen(".filehead__inspect");
  check("macos-top-bar a file the Mac hands over while the app runs opens",
    (await calls("inspect_file")).at(-1)?.args.path === "/tmp/data.csv");
  await load({ maximized: true });
  const max = await stateWhen(shellBox, (b) => b.labels.includes("Restore"));
  check("SHELL-5 a maximized window drops the gutters and the island radius and offers Restore",
    !!max.island && !!max.status && max.labels.join() === "Minimize,Restore,Close" && max.island.left === 0 && max.island.right === max.width &&
    max.island.bottom === max.status.top && max.radius === "0px", JSON.stringify(max));
  await load();
}

{
  const today = new Date();
  const clock = (daysBack, hour, minute) =>
    new Date(today.getFullYear(), today.getMonth(), today.getDate() - daysBack, hour, minute).getTime();
  const past = (id, name, to, status, at) => ({
    id, name, inputs: ["/tmp/" + name], inputCount: 1,
    outputs: status === "done" ? ["/tmp/out/" + name.replace(/\.[^.]+$/, "." + to)] : [],
    outputCount: status === "done" ? 1 : 0, failedCount: 0,
    from: "csv", to, status, startedAt: at, finishedAt: at, durationMs: 1200,
    inputBytes: 2048, outputBytes: 1024,
    error: status === "failed" ? { kind: "source-missing", message: "", fields: { file: name, folder: "/tmp" } } : null,
    options: {},
    verification: status === "done" ? "counts" : null,
  });
  const HISTORY = [
    past("h1", "orders.csv", "parquet", "done", clock(0, 9, 5)),
    past("h2", "notes.csv", "json", "failed", clock(1, 16, 48)),
    past("h3", "old.csv", "xlsx", "stopped", clock(1, 11, 2)),
  ];
  await load({ history: HISTORY });
  await elementPresentWhen(".start");
  await elementPresentWhen("nav.runlist");
  const home = await evalJs(`(() => ({
    open: document.querySelector(".start [data-action=open]")?.className,
    light: !!document.querySelector(".light"),
    home: !!document.querySelector(".home"),
  }))()`);
  check("RUNS-1 the returning start shows the start canvas with the glow and keeps Open files primary",
    home.open === "primary" && home.light && !home.home,
    JSON.stringify(home));
  const list = await evalJs(`(() => {
    const nav = document.querySelector("nav.runlist");
    if (!nav) return null;
    return {
      label: nav.getAttribute("aria-label"),
      width: nav.getBoundingClientRect().width,
      days: [...nav.querySelectorAll("h2")].map((e) => e.textContent),
      rows: [...nav.querySelectorAll("[data-run]")].map((e) => e.getAttribute("data-run") + ":" + e.getAttribute("data-status")),
      marks: [...nav.querySelectorAll(".runlist__mark")].map((e) => e.closest("[data-run]")?.getAttribute("data-run") ?? ""),
      targets: [...nav.querySelectorAll(".runlist__to")].map((e) => e.textContent),
      pressed: document.querySelector("[data-action=toggleConversions]")?.getAttribute("aria-pressed"),
    };
  })()`);
  check("RUNS-2 the Conversions list opens by itself from the first history row: 240px, day groups, a mark for the failure only",
    !!list && list.label === "Conversions" && list.width === 240 && JSON.stringify(list.days) === '["Today","Yesterday"]' &&
      JSON.stringify(list.rows) === '["h1:done","h2:failed","h3:stopped"]' && JSON.stringify(list.marks) === '["h2"]' && list.targets[0] === "Parquet" && list.pressed === "true",
    JSON.stringify(list));
  await shot("returning-list-open");
  const START_LINES = `(() => {
    const start = document.querySelector(".start");
    const parts = [start.querySelector(".start__formats"), ...start.querySelectorAll(".start__actions button")].map((e) => e.getBoundingClientRect());
    const actions = [...start.querySelectorAll(".start__actions button")].map((e) => e.getBoundingClientRect());
    const box = start.getBoundingClientRect();
    return {
      parts: parts.length,
      actionLines: new Set(actions.map((r) => Math.round(r.top + r.height / 2))).size,
      inside: parts.every((r) => r.left >= box.left - 0.5 && r.right <= box.right + 0.5),
    };
  })()`;
  for (const language of ["ar", "es", "fr", "en"]) {
    await load({ history: HISTORY, settings: { language } });
    await elementPresentWhen(".start");
    await elementPresentWhen("nav.runlist");
    for (const [width, height] of [[560, 480], [700, 560], [780, 600], [1024, 640], [1280, 800]]) {
      const start = await atSize(width, height, () => evalJs(START_LINES));
      check(`start-actions the start screen's three actions stay inside the stage with aligned buttons at ${width}x${height} in ${language}`,
        start.parts === 3 && start.inside && (start.actionLines === 1 || start.actionLines === 2), JSON.stringify(start));
    }
  }
  const narrowList = await atSize(560, 480, async () => {
    const closed = await evalJs(`!document.querySelector("nav.runlist") && document.querySelector("[data-action=toggleConversions]")?.getAttribute("aria-pressed") === "false"`);
    await click("[data-action=toggleConversions]");
    await elementPresentWhen("nav.runlist");
    return { closed, position: await evalJs(`(() => { const nav = document.querySelector("nav.runlist"); return nav ? getComputedStyle(nav).position : null; })()`) };
  });
  check("RUNS-3 at 560px the list does not open by itself; opened by the person it lies over the stage",
    narrowList.closed === true && narrowList.position === "absolute", JSON.stringify(narrowList));
  await elementPresentWhen("nav.runlist");
  await click("[data-action=toggleConversions]");
  check("RUNS-4 the toggle closes the list and stays in the bar",
    (await evalJs(`!document.querySelector("nav.runlist") && document.querySelector("[data-action=toggleConversions]")?.getAttribute("aria-pressed") === "false"`)) === true);
  await shot("returning-list-closed");
  await click("[data-action=toggleConversions]");
  await click('[data-run="h1"]');
  await elementPresentWhen("[data-past]");
  await textWhen((body) => body.includes("Show in folder"));
  check("RUNS-5 a past row is shown again with Open and Show in folder, and is the current row",
    (await text()).includes("Show in folder") && (await evalJs(`document.querySelector('[data-run="h1"]')?.getAttribute("aria-current")`)) === "true",
    await text());
  await shot("past-result");
  const pressKey = (init) => evalJs(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { ...${JSON.stringify(init)}, bubbles: true, cancelable: true })); true`);
  await evalJs(`[...document.querySelectorAll("[data-past] button")].find((e) => e.textContent.includes("Show in folder")).focus()`);
  await pressKey({ key: "ArrowDown", code: "ArrowDown", altKey: true });
  await elementPresentWhen('[data-past="failed"]');
  await wait(50);
  const steppedTo = await evalJs(`document.activeElement.className`);
  await evalJs(`document.querySelector('[data-run="h2"]').focus()`);
  await pressKey({ key: "b", code: "KeyB", ctrlKey: true });
  await wait(50);
  const listHiddenTo = await evalJs(`!document.querySelector("nav.runlist") && document.activeElement.getAttribute("data-action")`);
  check("focus-after-hiding focus goes to the file name after Alt+Down and to the Conversions button after Ctrl+B hides the list",
    steppedTo.split(" ").includes("filename") && listHiddenTo === "toggleConversions", JSON.stringify({ steppedTo, listHiddenTo }));
  await click("[data-action=toggleConversions]");
  await click('[data-run="h1"]');
  await textWhen((body) => body.includes("Show in folder"));
  await click('[data-run="h2"]');
  check("RUNS-6 a failed row says what went wrong and offers no result",
    (await textWhen((body) => body.includes("notes.csv is no longer in /tmp."))).includes("notes.csv is no longer in /tmp.") && !(await text()).includes("Show in folder"), await text());
  await shot("past-failed");
  const PARTLY = {
    ...past("h4", "shoot", "parquet", "failed", clock(0, 10, 0)),
    inputs: ["/tmp/shoot/a.csv", "/tmp/shoot/b.csv"], inputCount: 42, outputs: ["/tmp/shoot/b.parquet"], outputCount: 41, failedCount: 1,
    error: { kind: "source-missing", message: "", fields: { file: "a.csv", folder: "/tmp/shoot" } },
  };
  for (const [language, words, reason] of [["en", "41 of 42 converted", "is no longer in"], ["ar", "حُوِّل ⁨41⁩ من ⁨42⁩", "لم يعد"]]) {
    await load({ history: [PARTLY, ...HISTORY], settings: { language } });
    await elementPresentWhen("[data-run=h4]");
    const marks = await evalJs(`["h4", "h2"].map((id) => {
      const row = document.querySelector("[data-run=" + id + "]");
      const mark = row.querySelector(".runlist__mark");
      return { said: row.querySelector(".visually-hidden").textContent, icon: mark?.className.match(/icon--(\\S+)/)[1], colour: mark && getComputedStyle(mark).color };
    })`);
    await click("[data-run=h4]");
    const line = await textWhen((body) => body.includes(reason));
    check(`stored-partial-run a stored run with one failed file says how many were converted, with the warning mark, in ${language}`,
      marks[0].said === words && marks[0].icon === "warning" && marks[1].icon === "circle-x" && marks[0].colour !== marks[1].colour &&
        line.split("\n").some((row) => row.startsWith(`${words} · `) && row.includes(reason)), JSON.stringify({ marks, line }));
    await click("[data-past] .filehead__tools > .tooltip-anchor button");
    const folder = (await calls("reveal_output_path")).at(-1);
    check(`stored-failures a stored run with one failed file shows where the others are, in ${language}`, folder?.args?.path === "/tmp/shoot/b.parquet", JSON.stringify(folder));
    await shot(`past-partly-${language}`, [[320, 640], [560, 480], [1024, 640], [1280, 800]]);
  }
  const ROUTES = { csv: { to: "parquet", updatedAt: 1, onDrop: true }, png: { to: "jpg", updatedAt: 2 }, parquet: { to: "csv", updatedAt: 3 }, msgpack: { to: "csv", updatedAt: 4 } };
  const PANEL_STATE = `(() => {
    const panel = document.querySelector(".endpanel");
    if (!panel) return null;
    const box = panel.getBoundingClientRect();
    const stage = document.querySelector(".stage").getBoundingClientRect();
    const list = document.querySelector("nav.runlist");
    const controls = [...panel.querySelectorAll("button, select, input")].map((c) => c.getBoundingClientRect()).filter((c) => c.width > 0);
    return {
      width: Math.round(box.width), left: Math.round(box.left), right: Math.round(box.right), viewport: innerWidth,
      position: getComputedStyle(panel).position,
      stageLeft: Math.round(stage.left), stageRight: Math.round(stage.right),
      list: !!list && getComputedStyle(list).display !== "none",
      focusInside: panel.contains(document.activeElement),
      inert: !!document.querySelector("[inert]"),
      scrolls: document.documentElement.scrollWidth > innerWidth,
      controlsInside: controls.every((c) => c.left >= box.left - 1 && c.right <= box.right + 1),
      rows: [...panel.querySelectorAll("[data-nav]")].map((r) => r.getAttribute("data-nav")).join(","),
      routes: [...panel.querySelectorAll("[data-route]")].map((r) => r.getAttribute("data-route") + ":" + r.querySelector("[role=switch]").getAttribute("aria-checked")).join(","),
      crowded: [...panel.querySelectorAll("[data-route]")].filter((r) => {
        const range = document.createRange();
        range.selectNodeContents(r.querySelector("th"));
        const name = range.getBoundingClientRect();
        const target = r.querySelector("select").getBoundingClientRect();
        const onDrop = r.querySelector("[role=switch]").getBoundingClientRect();
        const meets = (a, b) => a.right > b.left && b.right > a.left;
        return range.getClientRects().length > 1 || meets(name, target) || meets(target, onDrop);
      }).map((r) => r.getAttribute("data-route")).join(","),
      cut: [...panel.querySelectorAll("select")].filter((select) => {
        const alone = select.cloneNode();
        alone.append(new Option(select.selectedOptions[0].text));
        alone.style.cssText = "position: absolute; min-inline-size: 0; inline-size: max-content";
        select.after(alone);
        const wider = alone.offsetWidth > select.offsetWidth;
        alone.remove();
        return wider;
      }).map((select) => select.selectedOptions[0].text).concat([...panel.querySelectorAll("*")].filter((e) => e.scrollWidth > e.clientWidth && getComputedStyle(e).overflowX !== "visible" && !e.closest(".visually-hidden") &&
        [...e.childNodes].some((node) => node.nodeType === 3 && node.textContent.trim())).map((e) => e.textContent)).join("|"),
      touching: [...panel.querySelectorAll(".set > .pick ~ .set__sub")].filter((line) =>
        line.getBoundingClientRect().top < line.parentElement.querySelector(".pick").getBoundingClientRect().bottom).length,
      home: !!document.querySelector(".start")?.checkVisibility(),
      text: panel.innerText,
    };
  })()`;
  const capture = (init) => evalJs(`(async () => {
    document.querySelector("[data-capture]").dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...${JSON.stringify(init)} }));
    await new Promise((r) => setTimeout(r, 80));
    return {
      status: document.querySelector(".keyedit > p")?.textContent ?? null,
      caps: [...document.querySelectorAll("[data-key=open] .keycap")].map((c) => c.textContent).join("+"),
      editing: !!document.querySelector(".keyedit"),
    };
  })()`);
  const dropFiles = (...paths) => evalJs(`window.__emit("tauri://drag-drop", { paths: ${JSON.stringify(paths)}, position: { x: 1, y: 1 } }); true`);

  await load({ history: HISTORY, settings: { routes: ROUTES } });
  await elementPresentWhen(".start");
  check("settings-panel the start screen says which kind converts as soon as it is dropped",
    (await evalJs(`[...document.querySelectorAll(".start__ondrop")].map((e) => e.textContent).join("|")`)) === "A CSV file converts to Parquet as soon as it’s dropped.", await text());
  await resetCalls();
  await click(GEAR);
  await elementPresentWhen(".endpanel");
  let panelState = await evalJs(PANEL_STATE);
  check("settings-panel the gear opens Settings as a panel with focus inside, the start screen live beside it and nothing inert",
    panelState.focusInside && !panelState.inert && panelState.home &&
      (await evalJs(`document.querySelector(${JSON.stringify(GEAR)}).getAttribute("aria-pressed")`)) === "true",
    JSON.stringify(panelState));
  check("settings-root the Settings root holds Save to, If it exists, four categories and About, with no Add-ons or Connection",
    panelState.routes === "" && panelState.rows === "files,presets,appearance,keyboard,about" &&
      !/Add-ons|Connection|Managed|Column types/i.test(panelState.text) && panelState.text.includes("Save to") && panelState.text.includes("If it exists"),
    JSON.stringify(panelState));
  await click(".endpanel [data-nav=files]");
  await elementPresentWhen(".endpanel .routes");
  panelState = await evalJs(PANEL_STATE);
  check("settings-root the File types page lists the remembered targets and Column types",
    panelState.routes === "csv:true,msgpack:false,parquet:false,png:false" && panelState.text.includes("Column types"), JSON.stringify(panelState));
  for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
    panelState = await atSize(width, height, () => evalJs(PANEL_STATE));
    check(`settings-panel the Settings panel is 380 px inside the window at ${width} px`,
      panelState.width === 380 && panelState.left >= 0 && panelState.right <= panelState.viewport && !panelState.scrolls && panelState.controlsInside,
      JSON.stringify(panelState));
    check(`settings-panel at ${width} px every remembered target stands clear of its source name and its switch`, panelState.crowded === "", JSON.stringify(panelState));
    check(`settings-panel at ${width} px the panel ${width <= 560 ? "lies over the stage" : "sits beside the stage"} and the run list ${width >= 1280 ? "stays" : "gives way"}`,
      (width <= 560 ? panelState.position === "absolute" : panelState.position !== "absolute" && panelState.stageRight <= panelState.left) && panelState.list === (width >= 1280),
      JSON.stringify(panelState));
  }
  await click(".endpanel [data-route=png] [role=switch]");
  await wait(700);
  check("settings-panel a Convert on drop switch is saved with its route",
    (await calls("save_settings")).some((c) => c.args?.patch?.routes?.png?.onDrop === true && c.args?.patch?.routes?.csv?.onDrop === true),
    JSON.stringify((await calls("save_settings")).map((c) => c.args?.patch?.routes)));
  const switchState = (scroll) => evalJs(`(() => {
    const track = document.querySelector(".endpanel [data-route=png] [role=switch]");
    ${scroll ? `track.scrollIntoView({ block: "center" });` : ""}
    const box = track.getBoundingClientRect();
    return { fill: getComputedStyle(track).backgroundColor, under: track.matches(":hover"), x: box.left + box.width / 2, y: box.top + box.height / 2 };
  })()`);
  const atRest = await switchState(true);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: atRest.x, y: atRest.y }, session);
  await wait(700);
  const pointedAt = await switchState(false);
  check("layout-details a switch that is on keeps its dark track under the mouse",
    !atRest.under && pointedAt.under && pointedAt.fill === atRest.fill, JSON.stringify([atRest, pointedAt]));
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1, y: 1 }, session);
  await click(".endpanel__back");
  await click(".endpanel [data-nav=presets]");
  await elementPresentWhen(".endpanel__back");
  check("settings-panel the Presets page opens inside the panel and Back returns to the row it came from",
    (await evalJs(`document.querySelector(".endpanel h2").textContent`)) === "Presets" && (await click(".endpanel__back")) &&
      (await stateWhen(dialogState, (d) => d.focused === "presets")).focused === "presets");
  await click(".endpanel [data-nav=keyboard]");
  await elementPresentWhen(".keys");
  await click("[data-key=open]");
  await elementPresentWhen("[data-capture]");
  await shot("settings-keyboard");
  let captured = await capture({ key: "F4", code: "F4", altKey: true });
  check("settings-panel a chord the system keeps is refused with the message",
    captured.status === "This shortcut is kept by the system. Press another one." && captured.caps === "Ctrl+O", JSON.stringify(captured));
  await shot("settings-keyboard-system");
  captured = await capture({ key: "n", code: "KeyN" });
  check("key-editor a key without a modifier is refused with the message",
    captured.status === "A shortcut needs a modifier key or a function key." && captured.caps === "Ctrl+O", JSON.stringify(captured));
  await shot("settings-keyboard-modifier");
  captured = await capture({ key: "n", code: "KeyN", ctrlKey: true });
  check("settings-panel a chord another action holds is named and not taken",
    captured.status === "Already used by New conversion." && captured.caps === "Ctrl+O", JSON.stringify(captured));
  await resetCalls();
  captured = await capture({ key: "m", code: "KeyM", ctrlKey: true });
  await wait(700);
  check("settings-panel a captured chord applies at once and is saved in settings",
    captured.caps === "Ctrl+M" && !captured.editing && (await calls("plugin:dialog|open")).length === 0 &&
      (await calls("save_settings")).some((c) => c.args?.patch?.shortcuts?.open === "Control+M"),
    JSON.stringify([captured, (await calls("save_settings")).map((c) => c.args?.patch?.shortcuts)]));
  await click("[data-do=reset-all]");
  await wait(700);
  check("settings-panel Reset all restores every shortcut",
    (await evalJs(`[...document.querySelectorAll("[data-key=open] .keycap")].map((c) => c.textContent).join("+")`)) === "Ctrl+O" &&
      JSON.stringify((await calls("save_settings")).at(-1)?.args?.patch?.shortcuts) === "{}");

  {
    const ISLANDS = `(() => {
      const box = (selector) => document.querySelector(selector)?.getBoundingClientRect();
      const handles = [...document.querySelectorAll("[role=separator]")];
      return {
        names: handles.map((h) => h.getAttribute("aria-label")),
        now: handles.map((h) => h.getAttribute("aria-valuenow")),
        inGap: handles.map((h) => {
          const [grip, stage] = [h.getBoundingClientRect(), box(".stage")];
          return Math.abs(grip.left - stage.right) < 1 || Math.abs(grip.right - stage.left) < 1 ? Math.round(grip.width) : "away from the stage";
        }),
        list: box("nav.runlist") ? Math.round(box("nav.runlist").width) : null,
        panel: box("aside.endpanel") ? Math.round(box("aside.endpanel").width) : null,
        stage: Math.round(box(".stage").width),
        scrolls: document.documentElement.scrollWidth > innerWidth,
      };
    })()`;
    const widthPatches = async () => (await calls("save_settings")).map((c) => c.args?.patch).filter((p) => p && ("listWidth" in p || "panelWidth" in p));
    for (const [language, dir] of [["en", 1], ["ar", -1]]) {
      await load({ history: HISTORY, settings: { language, listWidth: 300, panelWidth: 420 } });
      await elementPresentWhen("nav.runlist");
      await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 800, deviceScaleFactor: 1, mobile: false }, session);
      await wait(150);
      await click(GEAR);
      await elementPresentWhen(".endpanel");
      await elementPresentWhen("[role=separator]");
      const wide = await evalJs(ISLANDS);
      check(`width-handles a 1440px window draws both handles in the gaps and the stored widths, in ${language}`,
        wide.names.length === 2 && wide.now.join() === "300,420" && wide.inGap.join() === "8,8" && wide.list === 300 && wide.panel === 420 &&
          wide.stage === 1440 - 16 - 308 - 428 && !wide.scrolls, JSON.stringify(wide));
      const full = await evalJs(`(() => {
        document.querySelector(".frame").dataset.maximized = "true";
        const found = ${ISLANDS};
        delete document.querySelector(".frame").dataset.maximized;
        return found;
      })()`);
      check(`maximized-window both handles stay in the gaps while the window is maximized, in ${language}`, full.inGap.join() === "8,8" && !full.scrolls, JSON.stringify(full));
      await resetCalls();
      await evalJs(`document.querySelector("[role=separator]").focus()`);
      await keyPress("ArrowRight", "ArrowRight", 39);
      await wait(150);
      const stepped = await evalJs(ISLANDS);
      check(`width-handles ArrowRight on the list's handle moves its edge 16px to the right and saves the width, in ${language}`,
        stepped.list === 300 + 16 * dir && JSON.stringify(await widthPatches()) === JSON.stringify([{ listWidth: 300 + 16 * dir }]),
        JSON.stringify([stepped, await widthPatches()]));
      await resetCalls();
      const grip = await evalJs(`(() => { const r = document.querySelectorAll("[role=separator]")[1].getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
      await send("Input.dispatchMouseEvent", { type: "mousePressed", x: grip[0], y: grip[1], button: "left", buttons: 1, clickCount: 1 }, session);
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: grip[0] + 25, y: grip[1], button: "left", buttons: 1 }, session);
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: grip[0] + 50, y: grip[1], button: "left", buttons: 1 }, session);
      const during = { patches: await widthPatches(), resizing: await evalJs(`document.documentElement.hasAttribute("data-resizing")`) };
      await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: grip[0] + 50, y: grip[1], button: "left", buttons: 0, clickCount: 1 }, session);
      await wait(150);
      const dragged = await evalJs(ISLANDS);
      check(`width-handles a drag of 50px to the right on the panel's handle moves its edge with the pointer and saves once, on release, in ${language}`,
        dragged.panel === 420 - 50 * dir && during.resizing && during.patches.length === 0 &&
          JSON.stringify(await widthPatches()) === JSON.stringify([{ panelWidth: 420 - 50 * dir }]) &&
          !(await evalJs(`document.documentElement.hasAttribute("data-resizing")`)),
        JSON.stringify([dragged, during, await widthPatches()]));
      if (language === "en") await shot("width-handles");
      for (const [width, height, panel] of [[880, 640, 376], [560, 480, 380]]) {
        const narrow = await atSize(width, height, () => evalJs(ISLANDS));
        check(`width-handles no width handle is rendered in a ${width}px frame and the panel is ${panel}px again, in ${language}`,
          narrow.names.length === 0 && narrow.panel === panel && !narrow.scrolls, JSON.stringify(narrow));
      }
      await send("Emulation.clearDeviceMetricsOverride", {}, session);
    }
  }

  await load({ history: HISTORY, settings: { language: "ar", routes: ROUTES } });
  await elementPresentWhen(".start");
  await click(GEAR);
  await click(".endpanel [data-nav=files]");
  await elementPresentWhen(".endpanel .routes");
  for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
    panelState = await atSize(width, height, () => evalJs(PANEL_STATE));
    check(`settings-panel in Arabic the Settings panel takes the left edge and fits at ${width} px`,
      panelState.width === 380 && panelState.left >= 0 && panelState.right <= panelState.viewport && !panelState.scrolls && panelState.controlsInside && panelState.crowded === "" &&
        (width <= 560 || panelState.right <= panelState.stageLeft),
      JSON.stringify(panelState));
  }
  const ARCHIVE = { id: "p1", name: "Monthly archive", target: "parquet", options: { kind: "tabular", codec: "zstd", zstdLevel: 9, rowGroupSize: 1024 } };
  const TARGETS_TABLE = `(() => {
    const range = document.createRange();
    const lines = (node, from, to) => {
      range.setStart(node, from);
      range.setEnd(node, to);
      return new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size;
    };
    const text = (cell) => {
      range.selectNodeContents(cell);
      return range.getBoundingClientRect();
    };
    const apart = (a, b) => Math.round(Math.max(b.left - a.right, a.left - b.right));
    const [, to, onDrop] = document.querySelectorAll(".routes thead th");
    const panel = document.querySelector(".endpanel__body");
    return {
      onDropLines: lines(onDrop.firstChild, 0, onDrop.textContent.length),
      headings: apart(text(to), text(onDrop)),
      switches: Math.min(...[...document.querySelectorAll(".routes .switch")].map((track) => apart(track.closest("tr").querySelector("select").getBoundingClientRect(), track.getBoundingClientRect()))),
      broken: [...document.querySelectorAll(".routes th")].flatMap(({ firstChild: node }) =>
        [...node.data.matchAll(/\\S+/g)].filter((word) => lines(node, word.index, word.index + word[0].length) > 1).map(String)).join(" "),
      scrolls: panel.scrollWidth > panel.clientWidth,
    };
  })()`;
  for (const [language, languageName] of [["en", "English"], ["ar", "Arabic"], ["es", "Spanish"], ["fr", "French"]]) {
    await load({ history: HISTORY, settings: { language, routes: { ...ROUTES, docx: { to: "txt", updatedAt: 5 }, tsv: { to: "msgpack", updatedAt: 6 } }, presets: [ARCHIVE], presetsVersion: 2 } });
    await elementPresentWhen(".start");
    await click(GEAR);
    for (const [page, shown, name] of [["root", ".setnav--pages", "settings"], ["files", ".routes", "settings-files"], ["appearance", ".setp", "settings-appearance"], ["presets", ".presetlist", "settings-presets"], ["keyboard", ".keys", "settings-keyboard-held"]]) {
      if (page !== "root") await click(`.endpanel [data-nav=${page}]`);
      await elementPresentWhen(`.endpanel ${shown}`);
      if (page === "keyboard") {
        await click("[data-key=open]");
        await elementPresentWhen("[data-capture]");
        await capture({ key: "n", code: "KeyN", ctrlKey: true });
      }
      for (const [width, height] of [[320, 640], [560, 480], [1024, 640], [1280, 800]]) {
        panelState = await atSize(width, height, () => evalJs(PANEL_STATE));
        check(`key-editor at ${width} px the ${page} page of Settings cuts no text, and no line touches the control above it, in ${languageName}`,
          panelState.cut === "" && panelState.touching === 0 && panelState.controlsInside && !panelState.scrolls, JSON.stringify(panelState));
      }
      for (const [width, height] of page === "files" ? [[320, 640], [560, 480], [1024, 640], [1280, 800]] : []) {
        const table = await atSize(width, height, () => evalJs(TARGETS_TABLE));
        check(`key-editor at ${width} px the remembered targets keep every word whole and every column apart, in ${languageName}`,
          table.broken === "" && table.switches >= 8 && table.headings >= 0 && !table.scrolls, JSON.stringify(table));
        if (language === "en" && width >= 560) check(`key-editor at ${width} px the heading Convert on drop stands on one line`, table.onDropLines === 1, JSON.stringify(table));
      }
      await shot(language === "en" ? name : `${name}-${language}`);
      const cut = await atSize(560, 480, () => cutRings(".endpanel__body :is(button, select, input)", ".endpanel"));
      check(`key-editor no focus ring on the ${page} page of Settings is cut in ${languageName}`, cut.length === 0, cut.join("\n"));
      if (page !== "root") {
        await click(".endpanel__back");
        await elementPresentWhen(".endpanel .setnav");
      }
    }
  }

  await load({ settings: { routes: ROUTES } });
  await resetCalls();
  await dropFiles("/tmp/data.csv");
  await elementPresentWhen(".bar[data-face=done]");
  let dropConverts = await calls("convert_file");
  check("settings-panel a dropped CSV converts to its remembered target at once, in one run",
    dropConverts.length === 1 && dropConverts[0].args.input === "/tmp/data.csv" && dropConverts[0].args.to === "parquet",
    JSON.stringify(dropConverts.map((c) => c.args)));
  await shot("on-drop-done");
  for (const [why, routes, paths] of [
    ["its switch is off", { csv: { to: "parquet", updatedAt: 1 } }, ["/tmp/data.csv"]],
    ["its kind has no remembered target", { png: ROUTES.csv }, ["/tmp/data.csv"]],
    ["its remembered route is in beta", { csv: { to: "pdf", updatedAt: 1, onDrop: true } }, ["/tmp/data.csv"]],
    ["several files are dropped", ROUTES, ["/tmp/a.csv", "/tmp/b.csv"]],
  ]) {
    await load({ settings: { routes } });
    await resetCalls();
    await dropFiles(...paths);
    await bothGone(".start", ".panel > .muted");
    await wait(400);
    dropConverts = [...(await calls("convert_file")), ...(await calls("convert_plan"))];
    check(`settings-panel a drop only opens the file when ${why}`,
      dropConverts.length === 0 && !(await evalJs(`!!document.querySelector(".start")`)), JSON.stringify(dropConverts.map((c) => c.args)));
  }

  await load({ history: [HISTORY[0]] });
  await elementPresentWhen(".start");
  const wideOneRow = await evalJs(`!!document.querySelector("[data-action=toggleConversions]") && !!document.querySelector("nav.runlist")`);
  const narrowOneRow = await atSize(560, 480, () => evalJs(`!!document.querySelector("[data-action=toggleConversions]") && !document.querySelector("nav.runlist")`));
  await elementPresentWhen("nav.runlist");
  check("RUNS-7 with one history row the toggle shows and the list opens at 1024px and stays closed at 560px",
    wideOneRow === true && narrowOneRow === true);
  await load();
  check("RUNS-8 with no history there is no toggle and the first start screen shows",
    (await evalJs(`!document.querySelector("[data-action=toggleConversions]") && !!document.querySelector(".start")`)) === true);

  const LIST_BUTTON = "[data-action=toggleConversions]";
  const LIST_FOCUS = `(() => {
    const at = document.activeElement;
    const box = at.getBoundingClientRect();
    const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    return {
      list: !!document.querySelector("nav.runlist"),
      inert: document.querySelector(".frame__main").inert,
      stage: !!at.closest(".frame__main"),
      shown: !!hit && (at === hit || at.contains(hit)),
      on: at.getAttribute("data-action") ?? at.getAttribute("data-run") ?? at.className,
      tip: !!document.querySelector(".tooltip"),
    };
  })()`;
  const listFocus = async () => {
    await wait(80);
    return evalJs(LIST_FOCUS);
  };
  const toggleByKey = () => pressKey({ key: "b", code: "KeyB", ctrlKey: true });
  for (const language of ["en", "ar"]) {
    for (const [width, height] of [[560, 480], [512, 320]]) {
      await load({ history: HISTORY, settings: { language } });
      await elementPresentWhen(".start");
      const over = await atSize(width, height, async () => {
        await click(LIST_BUTTON);
        await elementPresentWhen("nav.runlist");
        await focusControl(LIST_BUTTON);
        const walked = [];
        for (let step = 0; step < 24; step++) {
          await keyPress("Tab", "Tab", 9);
          walked.push(await evalJs(LIST_FOCUS));
        }
        await focusControl('[data-run="h1"]');
        await keyPress("Enter", "Enter", 13, "\r");
        await elementPresentWhen("[data-past]");
        const chosen = await listFocus();
        await toggleByKey();
        const opened = await listFocus();
        await keyPress("Escape", "Escape", 27);
        const escaped = await listFocus();
        await click(LIST_BUTTON);
        await elementPresentWhen("nav.runlist");
        const point = { x: language === "ar" ? 40 : width - 40, y: height / 2, button: "left", clickCount: 1 };
        await send("Input.dispatchMouseEvent", { type: "mousePressed", buttons: 1, ...point }, session);
        await send("Input.dispatchMouseEvent", { type: "mouseReleased", buttons: 0, ...point }, session);
        return { walked, chosen, opened, escaped, beside: await listFocus() };
      });
      check(`list-over-controls at ${width}x${height} Tab never lands on a control the open list covers, in ${language}`,
        over.walked.every((s) => s.list && s.inert && !s.stage && s.shown) && over.walked.some((s) => s.on === "h1"), JSON.stringify(over.walked));
      check(`list-over-controls at ${width}x${height} a choice closes the list with focus in the stage; Escape and a click beside it close it with focus on the Conversions button, in ${language}`,
        !over.chosen.list && !over.chosen.inert && over.chosen.stage && over.opened.list && over.opened.inert && over.opened.on === "h1" &&
          [over.escaped, over.beside].every((s) => !s.list && !s.inert && s.on === "toggleConversions") && !over.beside.tip,
        JSON.stringify({ ...over, walked: undefined }));
    }
    await click(LIST_BUTTON);
    await shot(`list-over-stage-${language}`, [[560, 480], [512, 320]]);
  }
  {
    const beside = await atSize(1024, 640, async () => {
      await click('[data-run="h1"]');
      await elementPresentWhen("[data-focus=done]");
      await focusControl("[data-focus=done]");
      return listFocus();
    });
    const narrowed = await atSize(560, 480, listFocus);
    check("list-over-controls at 1024px the list stays open beside a stage in reach after a choice; a window narrowed under it moves focus from the stage to the current row",
      beside.list && !beside.inert && beside.stage && beside.shown && narrowed.list && narrowed.inert && narrowed.on === "h1", JSON.stringify({ beside, narrowed }));
  }
  {
    await load({ pick: ["/tmp/orders.csv"], history: HISTORY });
    await elementPresentWhen(".start");
    await click(".start [data-action=open]");
    await elementPresentWhen(".planline");
    const chosen = await atSize(560, 480, async () => {
      await toggleByKey();
      await elementPresentWhen("nav.runlist");
      const covered = await listFocus();
      await pressKey({ key: "k", code: "KeyK", ctrlKey: true });
      await setInput("dialog.palette input", "compression");
      await click("dialog.palette [data-item=setting-codec]");
      await elementPresentWhen(".adjust");
      return { covered, ...(await listFocus()), setting: await evalJs(`document.activeElement.closest("[data-setting]")?.dataset.setting ?? null`) };
    });
    check("list-over-controls a setting chosen in the search closes the list that covers the stage, and the setting has the focus in view",
      chosen.covered.inert && !chosen.list && !chosen.inert && chosen.stage && chosen.shown && chosen.setting === "codec", JSON.stringify(chosen));
  }
  {
    await load({ history: Array.from({ length: 33 }, (_, at) => past(`r${at + 1}`, `table-${at + 1}.csv`, "parquet", "done", clock(0, 9, 5) - at * 60_000)) });
    await elementPresentWhen("nav.runlist");
    const tips = await atSize(1024, 640, async () => {
      const gap = () => evalJs(`(() => {
        const [tip, row] = [document.querySelector(".tooltip"), document.activeElement].map((e) => e?.getBoundingClientRect());
        return tip ? Math.round(Math.min(Math.abs(tip.top - row.bottom), Math.abs(row.top - tip.bottom))) : null;
      })()`);
      const roll = async (deltaY) => {
        await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: 60, y: 300, deltaX: 0, deltaY }, session);
        await wait(500);
        return gap();
      };
      await focusControl('[data-run="r1"]');
      for (let step = 0; step < 6; step++) await keyPress("ArrowDown", "ArrowDown", 40);
      await wait(200);
      return { open: await gap(), little: await roll(60), back: await roll(-60), far: await roll(600) };
    });
    check("row-tooltip the name of a focused row stays beside the row while the list scrolls, and goes when the row is out of view",
      tips.open === 6 && tips.little === 6 && tips.back === 6 && tips.far === null, JSON.stringify(tips));
    const { reached, hidden, shown } = await atSize(1024, 640, async () => {
      await evalJs(`(() => {
        window.__SAID__ = [];
        const region = document.querySelector("[aria-live=polite]:not([data-opened-file], [data-drag-heading])");
        new MutationObserver(() => region.textContent && window.__SAID__.push(region.textContent)).observe(region, { childList: true, characterData: true, subtree: true });
      })()`);
      for (let step = 0; step < 20; step++) {
        await pressKey({ key: "ArrowDown", code: "ArrowDown", altKey: true });
        await wait(30);
      }
      const reached = await evalJs(`(() => {
        const list = document.querySelector("nav.runlist");
        const view = list.getBoundingClientRect();
        const row = list.querySelector("[aria-current]");
        const box = row.getBoundingClientRect();
        return { row: row.dataset.run, scrolled: list.scrollTop > 0, whole: box.top >= view.top && box.bottom <= view.bottom, said: window.__SAID__ };
      })()`);
      const LIST_STATE = `(() => ({
        pressed: document.querySelector("[data-action=toggleConversions]").getAttribute("aria-pressed"),
        drawn: document.querySelector("nav.runlist")?.checkVisibility() ?? false,
        panel: !!document.querySelector(".endpanel"),
      }))()`;
      await click("[data-action=settings]");
      await elementPresentWhen(".endpanel");
      const hidden = await evalJs(LIST_STATE);
      await click(LIST_BUTTON);
      await wait(50);
      return { reached, hidden, shown: await evalJs(LIST_STATE) };
    });
    check("row-tooltip at 1024x640 the row that 20 presses of Alt+Down reach is whole in a list of 33",
      reached.row === "r20" && reached.scrolled && reached.whole, JSON.stringify(reached));
    check("row-tooltip each step says the conversion now shown once",
      JSON.stringify(reached.said) === JSON.stringify(Array.from({ length: 20 }, (_, at) => `table-${at + 1}.csv · Parquet · Done`)), JSON.stringify(reached.said));
    check("row-tooltip at 1024px the Conversions button is not pressed while Settings has the list's place, and a press closes Settings and shows the list",
      hidden.pressed === "false" && !hidden.drawn && hidden.panel && shown.pressed === "true" && shown.drawn && !shown.panel, JSON.stringify({ hidden, shown }));
  }
  const focused = async () => {
    await wait(80);
    return evalJs(`document.activeElement.getAttribute("data-action") ?? document.activeElement.className`);
  };
  {
    await load({ pick: ["/tmp/orders.csv"], history: [HISTORY[0]] });
    await elementPresentWhen(".start");
    await click(".start [data-action=open]");
    await elementPresentWhen(".filehead__inspect");
    await focusControl(".filehead__inspect");
    await keyPress("Enter", "Enter", 13, "\r");
    await elementPresentWhen(".inspect__body");
    await evalJs(`window.__SEED__.pick = ["/tmp/clients.csv"]; true`);
    await pressKey({ key: "o", code: "KeyO", ctrlKey: true });
    await waitUntil(() => evalJs(`document.querySelector(".filename")?.textContent === "clients.csv"`), WAIT_MS, 50, wait);
    const overInspect = await focused();
    await click(GEAR);
    await elementPresentWhen(".endpanel");
    await focusControl(".filehead__inspect");
    await pressKey({ key: "n", code: "KeyN", ctrlKey: true });
    await elementPresentWhen(".start");
    const besideSettings = await focused();
    await keyPress("Escape", "Escape", 27);
    await elementPresentWhen(".start");
    await focusControl(".start [data-action=open]");
    await evalJs(`window.__SEED__.history = []; window.__emit("history-changed", null); true`);
    await elementPresentWhen(".start");
    const firstStart = await focused();
    check("focus-after-opening focus goes to Inspect when a file opens over it, to Open files on New conversion beside Settings, and stays on Open files when history clears",
      overInspect.includes("filehead__inspect") && besideSettings === "open" && firstStart === "open", JSON.stringify({ overInspect, besideSettings, firstStart }));
  }
  {
    await load({ pick: ["/tmp/orders.csv"], history: HISTORY });
    await elementPresentWhen(".start");
    await click(".start [data-action=open]");
    await elementPresentWhen(".filehead__inspect");
    await click(".filehead__inspect");
    await elementPresentWhen(".inspect__body");
    await toggleByKey();
    const fromInspect = await focused();
    const fromRow = await atSize(1280, 800, async () => {
      await click(GEAR);
      await elementPresentWhen(".endpanel");
      await focusControl('[data-run="h1"]');
      return atSize(1100, 640, focused);
    });
    const fromStage = await atSize(1024, 640, async () => {
      await focusControl(".filehead__inspect");
      return atSize(560, 480, focused);
    });
    check("focus-after-hiding focus goes to Inspect when Ctrl+B closes it, to the Conversions button when a narrower window hides the list beside Settings, and into Settings when it comes to lie over the control in use",
      fromInspect.includes("filehead__inspect") && fromRow === "toggleConversions" && fromStage === "closePanel", JSON.stringify({ fromInspect, fromRow, fromStage }));
  }
  for (const language of ["ar", "en"]) {
    await load({ pick: ["/tmp/orders.csv"], history: HISTORY, settings: { language } });
    await elementPresentWhen(".start");
    await click(".start [data-action=open]");
    await elementPresentWhen(".filehead__inspect");
    const pressed = await atSize(560, 480, async () => {
      const seen = [];
      for (const opener of [GEAR, ".topbar [data-action=help]", ".filehead__inspect"]) {
        await click(opener);
        await elementPresentWhen(".endpanel");
        for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x: language === "ar" ? 520 : 40, y: 240, button: "left", clickCount: 1 }, session);
        await wait(80);
        seen.push(await evalJs(`[!!document.querySelector(".endpanel"), document.activeElement === document.querySelector(${JSON.stringify(opener)}), !!document.querySelector(".tooltip")].join()`));
      }
      return seen.join(" ");
    });
    check(`narrow-windows at 560px a press on the stage beside Settings, Help or Inspect closes it with focus on its button, in ${language}`,
      pressed === "false,true,false false,true,false false,true,false", pressed);
  }
  {
    const wrong = [];
    await atSize(560, 480, async () => {
      for (const [cover, chord] of [["nav.runlist", { key: "b", code: "KeyB", ctrlKey: true }], [".endpanel", { key: ",", code: "Comma", ctrlKey: true }]]) {
        for (const [opener, popup] of [["button.planline", ".adjust"], [".filehead__more", ".menu__pop"], [".data__typebtn", ".menu__pop"], [".targetlist__button", ".targetlist__list"]]) {
          await click(opener);
          await elementPresentWhen(popup);
          await pressKey(chord);
          await elementPresentWhen(cover);
          const left = [];
          for (let press = 0; press < 2; press++) {
            await keyPress("Escape", "Escape", 27);
            await wait(80);
            left.push(await evalJs(`${JSON.stringify([cover, popup])}.filter((part) => document.querySelector(part)).join(" and ")`));
          }
          if (left[0] !== popup || left[1] !== "") wrong.push(`${opener} under ${cover}: ${left.join(", then ")}`);
        }
      }
    });
    check("narrow-windows at 560px Escape closes the list or Settings before Adjust, More, a type menu or the target list left open under it, and the next Escape closes that",
      wrong.length === 0, wrong.join("\n"));
    const moved = [];
    for (const [selector, from, to] of [[".topbar__new", 1024, 560], [".topbar__search", 1024, 780], [".topbar__search-icon", 780, 1024], ["button.planline", 1024, 560]]) {
      moved.push(await atSize(from, 640, async () => {
        await focusControl(selector);
        return atSize(to, 640, focused);
      }));
    }
    check("narrow-windows a window size that hides the control in use gives focus to the mark for New conversion, to the other search control for the search, and to Convert for the plan line",
      moved.join() === "topbar__logo,search,search,convert", moved.join());
    await pressKey({ key: "n", code: "KeyN", ctrlKey: true });
    await click(GEAR);
    await elementPresentWhen(".start");
    const liveIdle = [];
    for (const width of [560, 1024]) liveIdle.push(await atSize(width, 640, () => evalJs(`({ inert: !!document.querySelector(".frame__main")?.inert, home: !!document.querySelector(".start")?.checkVisibility() })`)));
    check("narrow-windows the start screen stays live beside Settings at 1024px and inert behind Settings at 560px",
      liveIdle[0].inert && !liveIdle[1].inert && liveIdle[1].home, JSON.stringify(liveIdle));
  }
  {
    await load({ history: HISTORY });
    await elementPresentWhen(".start");
    const visited = async (from, count, shiftKey) => {
      await focusControl(from);
      const seen = [];
      for (let step = 0; step < count; step++) {
        await pressKey({ key: "F6", code: "F6", shiftKey });
        seen.push(await evalJs(`document.activeElement.closest("[data-region]")?.dataset.region ?? "none"`));
      }
      return seen.join(" ");
    };
    for (const [width, height, besideList, besidePanel] of [
      [560, 480, ["topbar", "runlist", "status"], ["topbar", "panel", "status"]],
      [1024, 640, ["topbar", "runlist", "stage", "status"], ["topbar", "stage", "panel", "status"]],
      [1280, 800, ["topbar", "runlist", "stage", "status"], ["topbar", "runlist", "stage", "panel", "status"]],
    ]) {
      const walks = await atSize(width, height, async () => {
        if (!(await evalJs(`!!document.querySelector("nav.runlist")`))) await click(LIST_BUTTON);
        await elementPresentWhen("nav.runlist");
        const list = [await visited(LIST_BUTTON, besideList.length, false), await visited(LIST_BUTTON, besideList.length, true)];
        await click(GEAR);
        await elementPresentWhen(".endpanel");
        const panel = [await visited(GEAR, besidePanel.length, false), await visited(GEAR, besidePanel.length, true)];
        await click(GEAR);
        return { list, panel };
      });
      const both = ([first, ...rest]) => [[...rest, first].join(" "), [first, ...rest].reverse().join(" ")];
      check(`f6-regions at ${width}px F6 and Shift+F6 visit each region that is drawn and not covered, with the list open and with Settings open`,
        JSON.stringify(walks) === JSON.stringify({ list: both(besideList), panel: both(besidePanel) }), JSON.stringify(walks));
    }
  }
  {
    const byKeys = async (tab) => {
      await focusControl(tab);
      await keyPress("Tab", "Tab", 9);
      if ((await evalJs(`document.activeElement.getAttribute("role")`)) !== "tabpanel") await keyPress("Tab", "Tab", 9);
      const role = await evalJs(`document.activeElement.getAttribute("role")`);
      await keyPress("End", "End", 35);
      await wait(400);
      return { role, scrolled: await evalJs(`document.querySelector(".endpanel__body").scrollTop > 0`) };
    };
    await openFile({ pick: ["/tmp/orders.csv"], fail: { cmd: "choose_output_folder", error: { kind: "internal", message: "no window", fields: { detail: "no window" } } } });
    const texts = await atSize(512, 320, async () => {
      await click("[data-action=help]");
      await elementPresentWhen(".help");
      const help = await byKeys("[role=tab][aria-selected=true]");
      await click(".filehead__inspect");
      await elementPresentWhen(".inspect__body");
      await evalJs(`[...document.querySelectorAll(".inspect__head [role=tab]")].at(-1).click()`);
      await elementPresentWhen(".inspect__facts");
      return { help, file: await byKeys("[role=tab][aria-selected=true]") };
    });
    check("f6-regions the text of a Help tab and of Inspect's File tab takes focus with Tab and scrolls with the keyboard",
      [texts.help, texts.file].every(({ role, scrolled }) => role === "tabpanel" && scrolled), JSON.stringify(texts));
    await keyPress("Escape", "Escape", 27);
    await click("button.planline");
    await elementPresentWhen(".adjust");
    await focusControl(".adjust [data-setting=saveTo] select");
    await selectOption("Choose a folder…");
    await wait(100);
    const unopened = await evalJs(`({ focus: document.activeElement === document.querySelector(".adjust [data-setting=saveTo] select"), said: document.querySelector(".adjust__said")?.textContent, failed: !!document.querySelector(".bar[data-face=failed]") })`);
    check("f6-regions a folder window that fails to open is said under Save to, with Adjust open and focus on Save to",
      unopened.focus && unopened.said.startsWith("The folder couldn’t be chosen") && !unopened.failed, JSON.stringify(unopened));
    await shot("adjust-folder-failed");
  }
}
}
if (part()) {
// text-options — dialect controls exist, and each change re-reads with the NEW value.
await openFile();
check("a CSV opens into the preview", (await text()).includes("Convert to"), await text());
await shot("ready-tabular");
{
  const calm = await evalJs(`(async () => {
    const settle = () => new Promise((r) => setTimeout(r, 80));
    const key = (target, init) => target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
    const button = document.querySelector(".targetlist__button");
    if (!button) return null;
    key(document.body, { key: "t", code: "KeyT", ctrlKey: true });
    await settle();
    const list = document.querySelector(".targetlist__list[role=listbox]");
    const opened = !!list && document.activeElement === list && button.getAttribute("aria-expanded") === "true";
    const options = list ? [...list.querySelectorAll("[role=option]")].map((o) => o.dataset.value) : [];
    const above = !!list && list.getBoundingClientRect().bottom <= button.getBoundingClientRect().top;
    if (list) key(list, { key: "Escape" });
    await settle();
    const listClosed = !document.querySelector(".targetlist__list") && document.activeElement === button;
    const line = document.querySelector(".planline");
    line?.click();
    await settle();
    const dialog = document.querySelector(".adjust[role=dialog]");
    const rows = dialog ? [...dialog.querySelectorAll("[data-setting]")].map((r) => r.dataset.setting) : [];
    const groups = dialog ? [...dialog.querySelectorAll("[role=group]")].map((g) => g.getAttribute("aria-label")) : [];
    const inView = !!dialog && dialog.getBoundingClientRect().top >= 0;
    const saving = dialog?.querySelector("[role=group][aria-label=Saving]");
    const selects = saving ? [...saving.querySelectorAll("select")] : [];
    const saved = {
      options: selects.map((select) => [...select.options].map((option) => option.textContent)),
      path: saving?.querySelector(".adjust__path")?.textContent,
      described: selects[0]?.getAttribute("aria-describedby") === saving?.querySelector(".adjust__path")?.id,
      parts: [...(line?.querySelectorAll(".planline__part") ?? [])].map((part) => part.textContent),
    };
    if (dialog) key(dialog, { key: "Escape" });
    await settle();
    return {
      target: button.getAttribute("aria-label"), keys: button.getAttribute("aria-keyshortcuts"), opened, options, above, listClosed,
      plan: line?.getAttribute("aria-label"), dialog: dialog?.getAttribute("aria-label"), rows, groups, inView,
      adjustClosed: !document.querySelector(".adjust") && document.activeElement === line, saved,
    };
  })()`);
  check("V8-12 the target list names the target, opens above the bar from its shortcut and closes on Esc with focus back",
    calm?.target === "Convert to: Parquet. Choose target" && calm.keys === "Control+T" && calm.opened &&
    calm.options.includes("parquet") && calm.above && calm.listClosed, JSON.stringify(calm));
  check("V8-13 the plan line opens the route's settings in groups and Esc returns focus to it",
    calm?.plan === "Settings: snappy compression, next to the original. Change them" &&
    calm.dialog === "Settings for CSV to Parquet" && calm.rows.includes("codec") &&
    calm.groups.includes("Output") && calm.inView && calm.adjustClosed, JSON.stringify(calm));
  check("V8-14 the Saving group closes the settings with Save to, its path line and If it exists, and the plan line ends with the destination",
    calm?.groups.at(-1) === "Saving" && calm.rows.slice(-2).join() === "saveTo,ifExists" &&
    JSON.stringify(calm.saved.options) === JSON.stringify([["Next to the original", "Choose a folder…"], ["Add a number", "Replace"]]) &&
    calm.saved.path === "/tmp/data.parquet" && calm.saved.described && calm.saved.parts.at(-1) === "Next to the original",
    JSON.stringify(calm?.saved));
  check("V8-14 the planned name is asked of the backend for the open file and its target",
    (await calls("plan_output")).some((c) => c.args?.inputs?.[0] === "/tmp/data.csv" && c.args.to === "parquet" &&
      c.args.mode === "files" && c.args.saving?.onExisting === "number" && !("folder" in c.args.saving)));
}
{
  const narrow = await atSize(560, 480, () => evalJs(`(async () => {
    const edge = (selector) => document.querySelector(selector)?.getBoundingClientRect() ?? null;
    const line = document.querySelector(".planline");
    if (!line) return null;
    line.click();
    await new Promise((r) => setTimeout(r, 80));
    const dialog = document.querySelector(".adjust[role=dialog]")?.getBoundingClientRect();
    const bar = document.querySelector(".bar");
    const targetBtn = edge(".targetlist__button");
    const primaryBtn = edge(".bar button.primary");
    const planParts = edge(".planline__parts");
    const targetLabel = edge(".targetlist__label");
    const result = dialog && bar && targetBtn && primaryBtn && planParts && targetLabel ? {
      edge: Math.round(dialog.bottom - bar.getBoundingClientRect().top - bar.clientTop),
      clear: dialog.bottom <= targetBtn.top && dialog.bottom <= primaryBtn.top,
      inside: dialog.left >= 0 && dialog.right <= innerWidth,
      lineDrawn: line.checkVisibility(),
      insets: [Math.round(dialog.left - edge(".bar").left), Math.round(edge(".bar").right - dialog.right)],
      convert: edge(".bar button.primary").right <= edge(".bar").right && edge(".bar button.primary").left >= edge(".bar").left,
    } : null;
    line.click();
    return result;
  })()`));
  check("width-handles at 560px the plan line is not drawn and the settings span the bar on its top edge, clear of the row, with Convert whole",
    narrow?.edge === 6 && narrow.clear && narrow.inside && !narrow.lineDrawn && narrow.insets.join() === "16,16" && narrow.convert, JSON.stringify(narrow));
}
for (const language of ["en", "ar"]) {
  const suffix = language === "ar" ? "-ar" : "";
  const panicked = { kind: "internal", message: "x", fields: { detail: "task 3 panicked" } };
  await openFile({ settings: { language }, fail: { cmd: "choose_output_folder", error: panicked } });
  await click(".planline");
  await elementPresentWhen(".adjust [data-setting=saveTo] select");
  await evalJs(`(() => { const select = document.querySelector(".adjust [data-setting=saveTo] select"); select.value = ":choose"; select.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
  const saidIn = (within) => stateWhen(() => evalJs(`(() => {
    const line = document.querySelector(${JSON.stringify(within)});
    return { text: line?.textContent ?? "", whole: !!line && line.scrollWidth <= line.clientWidth + 1, box: !!document.querySelector(".error") };
  })()`), (state) => state.text !== "");
  const couldNot = language === "ar" ? "تعذّر اختيار المجلد" : "The folder couldn’t be chosen, so nothing changed.";
  const under = await atSize(560, 480, () => saidIn(".adjust [role=group] [role=status]"));
  check(`failure-sentences a folder that could not be chosen is said under Save to, whole, and not as a failed conversion (${language})`,
    under.text.startsWith(couldNot) && under.whole && !under.box, JSON.stringify(under));
  await shot(`save-to-failed${suffix}`);

  await openFile({ settings: { language, presets: [], presetsVersion: 99 } });
  await click(GEAR);
  await click(".endpanel [data-nav=presets]");
  await elementPresentWhen(".endpanel p.set__sub");
  const hidden = await evalJs(`(() => ({
    lines: [...document.querySelectorAll(".endpanel p.set__sub")].map((line) => line.textContent).filter(Boolean),
    controls: document.querySelectorAll(".presetnew, .presetlist").length,
  }))()`);
  check(`failure-sentences presets a newer version hid are said to be hidden, once, with no field or button that could not save (${language})`,
    hidden.lines.length === 1 && hidden.lines[0].includes("Iqleb") && hidden.controls === 0, JSON.stringify(hidden));
  await shot(`presets-newer${suffix}`);
}
await openFile();
{
  const newButton = () => evalJs(`(()=>{ const b = document.querySelector("[data-action=newConversion]"); return b ? b.getBoundingClientRect().width : null; })()`);
  check("SHELL-6 New conversion shows once a file is open and hides at the small breakpoint",
    (await atSize(1024, 640, newButton)) === 32 && (await atSize(560, 480, newButton)) === 0);
  check("SHELL-6 the window is named after the open file",
    (await calls("plugin:window|set_title")).some((c) => c.args?.value === "data.csv — Iqleb"),
    JSON.stringify(await calls("plugin:window|set_title")));
}

check("text-options Text options are offered for CSV", (await openAllSettings()) && await evalJs(`!!document.querySelector(".inspect__settings [data-setting=separator] input[type=text]")`));
await wait(100);

await resetCalls();
await click(".inspect__settings [data-setting=firstLine] input");
await wait(600);
let sent = (await calls("inspect_file")).at(-1)?.args?.dialect;
check("text-options toggling a dialect option re-reads the file", !!sent, JSON.stringify(await calls()));
check("text-options the re-read carries the new value, not the stale one",
  sent?.noHeader === true, "sent: " + JSON.stringify(sent));

await resetCalls();
await setInput(".inspect__settings input[type=text]", ";");
await wait(600);
sent = (await calls("inspect_file")).at(-1)?.args?.dialect;
check("text-options the delimiter commits on blur with what was typed",
  sent?.delimiter === ";", "sent: " + JSON.stringify(sent));
check("settings-reread the Settings tab stays open on its rows after a re-read it started",
  await evalJs(`document.querySelector(".inspect__settings [data-setting=separator] input")?.value === ";"`));

for (const [index, field, value] of [[1, "quote", "'"], [2, "escape", "\\\\"], [3, "comment", "#"]]) {
  await resetCalls();
  await setTextOption(index, value);
  await wait(600);
  sent = (await calls("inspect_file")).at(-1)?.args?.dialect;
  check(`text-options the ${field} marker commits and re-reads with its new value`,
    sent?.[field] === value, "sent: " + JSON.stringify(sent));
}

const INSPECTED = {
  suggestedDelimiter: ";",
  notes: ["Column 'a' switched to text after row 10,000."],
  noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }],
};
const inspectState = () => evalJs(`(() => {
  const panel = document.querySelector(".frame__body > aside.endpanel");
  const button = document.querySelector(".filehead__inspect");
  if (!panel || !button) return { open: false, pressed: button?.getAttribute("aria-pressed") ?? null };
  const box = panel.getBoundingClientRect();
  const stage = document.querySelector("main.app").getBoundingClientRect();
  return {
    open: true,
    pressed: button.getAttribute("aria-pressed"),
    first: [...document.querySelectorAll(".filehead__tools button")].map((tool) => tool.textContent).slice(0, 2).join() === "Choose another file,Inspect",
    name: panel.getAttribute("aria-label"),
    region: panel.dataset.region,
    last: panel.parentElement.lastElementChild === panel,
    tabs: [...panel.querySelectorAll("[role=tab]")].map((tab) => tab.textContent).join("|"),
    selected: panel.querySelector("[role=tab][aria-selected=true]")?.textContent,
    focused: document.activeElement?.textContent,
    close: panel.querySelector(".inspect__head button.iconbtn")?.getAttribute("aria-label"),
    entries: panel.querySelectorAll(".npop__list > li").length,
    list: !!document.querySelector(".frame__body [data-region=list]"),
    plan: !!document.querySelector(".bar .bar__plan"),
    width: Math.round(box.width),
    inside: box.left >= 0 && box.right <= innerWidth,
    beside: box.left >= stage.right || box.right <= stage.left,
    over: box.left < stage.right && box.right > stage.left,
  };
})()`);
await openFile({ pick: ["/tmp/orders.csv"], inspection: INSPECTED });
await textWhen((s) => s.includes("Read with semicolons as the separator"));
const beforeInspect = await inspectState();
const settingsState = () => evalJs(`(() => {
  const panel = document.querySelector(".frame__body > aside.endpanel");
  const box = panel.getBoundingClientRect();
  const rows = [...panel.querySelectorAll(".inspect__settings [data-setting]")].filter((row) => !row.closest("[hidden]"));
  return {
    selected: panel.querySelector("[role=tab][aria-selected=true]")?.textContent,
    focused: document.activeElement?.textContent,
    level: panel.querySelector(".inspect__tools [role=radio][aria-checked=true]")?.textContent,
    find: panel.querySelector(".inspect__find > input")?.getAttribute("aria-label"),
    caption: [...panel.querySelectorAll(".inspect__caption span")].map((part) => part.textContent).join("|"),
    dots: [...panel.querySelectorAll(".inspect__caption span")].map((part) => getComputedStyle(part, "::after").content.includes("·")).join(),
    groups: [...panel.querySelectorAll(".inspect__group:not([hidden]) h3")].map((heading) => heading.textContent).join("|"),
    rows: rows.map((row) => row.dataset.setting),
    inside: rows.length > 0 && rows.every((row) => {
      const at = row.getBoundingClientRect();
      return at.width > 0 && at.left >= box.left - 0.5 && at.right <= box.right + 0.5;
    }),
    why: panel.querySelector(".inspect__why")?.textContent ?? null,
    dir: getComputedStyle(panel).direction,
  };
})()`);
await click(".filehead__inspect");
await elementPresentWhen(".inspect__settings");
const everyday = await atSize(1280, 800, settingsState);
check("inspect-settings Inspect opens on the Settings tab at Everyday, naming the route and counting its settings",
  everyday.selected === "Settings" && everyday.focused === "Settings" && everyday.level === "Everyday" &&
    everyday.find === "Find a setting" && /^CSV → Parquet\|\d+ settings\|0 set by you$/.test(everyday.caption) &&
    everyday.groups === "Input|Output|Saving" && everyday.rows.includes("codec") && !everyday.rows.includes("quote"),
  JSON.stringify(everyday));
check("layout-details the parts of the line over the settings stand apart by the middle dot of the other fact lines",
  everyday.dots === "true,true,false", everyday.dots);
const tabsApart = await atSize(1280, 800, () => heightApart(".inspect__head [role=tab][aria-selected=true]", ".inspect__head .iconbtn > .icon"));
check("layout-details the words of the tabs of Inspect are level with Close", tabsApart <= 1, String(tabsApart));
await shot("inspect-settings");
await evalJs(`document.querySelectorAll(".inspect__tools [role=radio]")[1].click()`);
await wait(80);
const everySetting = await atSize(1280, 800, settingsState);
check("inspect-settings All draws every setting of the route once, in groups that end with Saving",
  everySetting.level === "All" && everySetting.rows.length > everyday.rows.length &&
    new Set(everySetting.rows).size === everySetting.rows.length && everyday.rows.every((row) => everySetting.rows.includes(row)) &&
    ["quote", "escape", "comment", "rowGroupSize", "saveTo", "ifExists"].every((row) => everySetting.rows.includes(row)) &&
    everySetting.groups.endsWith("|Saving"),
  JSON.stringify(everySetting));
{
  const narrow = await atSize(560, 480, settingsState);
  check("inspect-settings every setting row stays inside the Inspect panel at 1280px and at 560px",
    everySetting.inside && narrow.inside, JSON.stringify({ wide: everySetting.rows, narrow }));
}
await shot("inspect-settings-all");
for (const [width, height] of [[512, 320], [320, 256]]) {
  const reached = await atSize(width, height, () => evalJs(`(() => {
    const body = document.querySelector(".inspect__body");
    const list = document.querySelector(".inspect__settings");
    const room = (el) => { const r = el.getBoundingClientRect(); return [r.top, r.bottom]; };
    const parts = [...list.querySelectorAll("[data-setting] :is(select, input)"), document.querySelector(".inspect__command")].filter((part) => part.checkVisibility());
    const hidden = parts.filter((part) => {
      part.scrollIntoView({ block: "nearest" });
      const seen = [body, list].filter((el) => el.contains(part) && getComputedStyle(el).overflowY !== "visible").map(room);
      const [top, bottom] = room(part);
      return seen.length === 0 || seen.some(([from, to]) => top < from - 0.5 || bottom > to + 0.5);
    });
    body.scrollTop = 0;
    return { parts: parts.length, hidden: hidden.map((part) => part.closest("[data-setting]")?.dataset.setting ?? part.className) };
  })()`));
  check(`inspect-settings every setting of Inspect and its command can be scrolled into view at ${width}x${height}`,
    reached.parts > 5 && reached.hidden.length === 0, JSON.stringify(reached));
}
await evalJs(`document.querySelector(".inspect__settings [data-setting=codec] select").focus()`);
await wait(80);
const whyCodec = await settingsState();
check("inspect-settings the footer says why the focused setting exists and names its flag",
  whyCodec.why.includes("Smaller files take longer to write") && whyCodec.why.includes("--codec"), JSON.stringify(whyCodec.why));
await setInput(".inspect__find > input", "compress");
await wait(80);
const found = await settingsState();
check("inspect-settings Find narrows the tab to the rows that match and hides the other groups",
  found.rows.includes("codec") && found.rows.length < everySetting.rows.length && !found.rows.includes("saveTo") &&
    !found.groups.includes("Saving"), JSON.stringify(found));
await setInput(".inspect__find > input", "");
await wait(80);
await evalJs(`document.querySelectorAll(".inspect__head [role=tab]")[1].click()`);
await elementPresentWhen(".inspect__body .npop__list");
const inspectOpen = await atSize(1280, 800, inspectState);
check("inspector Inspect is the first header tool and opens the Inspector panel at the end of the frame, with Changes beside Settings",
  beforeInspect.open === false && beforeInspect.pressed === "false" && inspectOpen.open && inspectOpen.pressed === "true" &&
    inspectOpen.first && inspectOpen.name === "Inspector" && inspectOpen.region === "panel" && inspectOpen.last &&
    inspectOpen.tabs === `Settings|Changes ${inspectOpen.entries}|File` && inspectOpen.selected === `Changes ${inspectOpen.entries}` &&
    inspectOpen.close === "Close Inspect" && inspectOpen.entries > 0,
  JSON.stringify(inspectOpen));
check("inspector the open Inspect panel takes the end panel's width beside the stage, with no run list and no plan line",
  inspectOpen.width === 380 && inspectOpen.inside && inspectOpen.beside && !inspectOpen.list && !inspectOpen.plan,
  JSON.stringify(inspectOpen));
{
  const mid = await atSize(1024, 640, inspectState);
  const narrow = await atSize(560, 480, inspectState);
  check("inspector the Inspect panel stays inside the window at 1024px and lies over the stage at 560px",
    mid.inside && mid.beside && narrow.inside && narrow.over, JSON.stringify({ mid, narrow }));
  const covered = await atSize(560, 480, async () => {
    const seen = [];
    for (let step = 0; step < 40; step++) {
      await keyPress("Tab", "Tab", 9);
      seen.push(await evalJs(`(() => {
        const at = document.activeElement;
        const box = at.getBoundingClientRect();
        const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
        return { stage: !!at.closest(".frame__main"), shown: !!hit && (at === hit || at.contains(hit)) };
      })()`));
    }
    return { seen, inert: await evalJs(`document.querySelector(".frame__main").inert`) };
  });
  const beside = await atSize(1024, 640, () => evalJs(`document.querySelector(".frame__main").inert`));
  check("covered-stage at 560px with Inspect open the stage is inert and Tab never lands on a covered control; at 1024px it is not inert",
    covered.inert && covered.seen.every((s) => !s.stage && s.shown) && beside === false, JSON.stringify({ covered, beside }));
}
await shot("inspect-changes");
await evalJs(`document.querySelectorAll(".inspect__head [role=tab]")[2].click()`);
await elementPresentWhen(".inspect__facts");
const inspectFile = await evalJs(`(() => {
  const facts = document.querySelector(".inspect__facts");
  return {
    terms: [...facts.querySelectorAll("dt")].map((dt) => dt.textContent).join("|"),
    name: facts.querySelector("dd")?.textContent,
    note: document.querySelector(".inspect__body .inspect__note")?.textContent,
  };
})()`);
check("inspector the File tab lists the name, folder, size, format and how the file was read, and says the file is only read",
  inspectFile.terms === "Name|Folder|Size|Format|Read as" && inspectFile.name === "orders.csv" &&
    inspectFile.note === "Iqleb only reads this file. It is never changed.", JSON.stringify(inspectFile));
await shot("inspect-file");
await keyPress("Escape", "Escape", 27);
await wait(80);
check("inspector Escape closes Inspect and returns focus to the Inspect button",
  await evalJs(`!document.querySelector(".frame__body > aside.endpanel") &&
    document.activeElement === document.querySelector(".filehead__inspect") &&
    document.activeElement.getAttribute("aria-pressed") === "false"`));
await openFile({ pick: ["/tmp/orders.csv"], settings: { language: "ar" }, inspection: INSPECTED });
await elementPresentWhen(".filehead__inspect");
await click(".filehead__inspect");
await elementPresentWhen(".inspect__body");
{
  const ar = await atSize(1280, 800, inspectState);
  const stageLeft = await atSize(1280, 800, () => evalJs(`document.querySelector("main.app").getBoundingClientRect().left`));
  const box = await atSize(1280, 800, () => evalJs(`document.querySelector(".frame__body > aside.endpanel").getBoundingClientRect().right`));
  check("inspector Arabic names the Inspect panel and puts it at the left of the stage",
    ar.name === "لوحة التفحّص" && ar.close !== "Close Inspect" && ar.beside && box <= stageLeft, JSON.stringify({ ar, box, stageLeft }));
}
{
  const ar = await atSize(1280, 800, settingsState);
  const narrow = await atSize(560, 480, settingsState);
  check("inspect-settings the Settings tab is drawn in Arabic, right to left, with its rows inside the panel",
    ar.dir === "rtl" && ar.selected === "الإعدادات" && ar.level === "اليومية" && ar.find === "ابحث عن إعداد" &&
      ar.groups.endsWith("الحفظ") && ar.inside && narrow.inside, JSON.stringify({ ar, narrow }));
}
await shot("inspect-settings-ar");
await evalJs(`document.querySelectorAll(".inspect__head [role=tab]")[1].click()`);
await elementPresentWhen(".inspect__body .npop__list");
await shot("inspect-changes-ar");
await evalJs(`document.querySelectorAll(".inspect__head [role=tab]")[2].click()`);
await elementPresentWhen(".inspect__facts");
await shot("inspect-file-ar");
const viewState = () => evalJs(`(() => {
  const bar = document.querySelector(".viewbar");
  const outline = document.querySelector(".frame__body > nav.outline");
  const panel = document.querySelector(".frame__body > aside.endpanel");
  const stage = document.querySelector("main.app").getBoundingClientRect();
  const box = outline?.getBoundingClientRect();
  return {
    views: [...(bar?.querySelectorAll("[role=radio]") ?? [])].map((radio) => radio.textContent).join("|"),
    view: bar?.querySelector("[role=radio][aria-checked=true]")?.textContent ?? null,
    status: bar?.querySelector(".viewbar__status")?.textContent ?? null,
    shown: document.querySelector(".data")?.dataset.view ?? null,
    cells: [...document.querySelectorAll(".data tbody tr:first-child td")].map((cell) => cell.querySelector("[aria-hidden]")?.textContent ?? cell.textContent).join("|"),
    marked: document.querySelectorAll(".data td[data-diff]").length,
    struck: [...document.querySelectorAll(".data td[data-diff] del")].map((part) => part.textContent).join("|"),
    spoken: document.querySelector(".data td[data-diff] .visually-hidden")?.textContent ?? null,
    outline: outline?.getAttribute("aria-label") ?? null,
    outlineWidth: box ? Math.round(box.width) : 0,
    outlineBeside: !!box && box.width > 0 && (box.left >= stage.right || box.right <= stage.left),
    panelLast: !!panel && panel.parentElement.lastElementChild === panel,
    head: outline?.querySelector(".outline__head")?.textContent ?? null,
    rows: [...(outline?.querySelectorAll(".outline__row") ?? [])].map((row) => row.querySelector(".outline__name").textContent + ":" + (row.querySelector(".outline__differ")?.lastChild.textContent ?? "")).join("|"),
    foot: outline?.querySelector(".outline__foot")?.textContent ?? null,
    current: outline?.querySelector("[aria-current=true] .outline__name")?.textContent ?? null,
    currentCells: document.querySelectorAll(".data [data-current]").length,
    facts: [...(outline?.querySelectorAll(".outline__facts > div") ?? [])].map((fact) => fact.querySelector("dt").textContent + ":" + fact.querySelector("dd").textContent).join("|"),
    handle: document.querySelector(".frame__body [role=separator]")?.getAttribute("aria-label") ?? null,
    list: !!document.querySelector(".frame__body [data-region=list]"),
    dir: outline ? getComputedStyle(outline).direction : null,
  };
})()`);
await openFile({ pick: ["/tmp/orders.csv"], inspection: VIEWED, written: WRITTEN });
await elementPresentWhen(".filehead__inspect");
check("inspect-views a closed Inspect draws no view bar and no outline, and asks for no second reading",
  await evalJs(`!document.querySelector(".viewbar") && !document.querySelector(".outline__head")`) &&
    !(await calls("inspect_file")).some((call) => call.args?.dialect?.allStrings), JSON.stringify(await calls("inspect_file")));
await click(".filehead__inspect");
await elementPresentWhen(".viewbar [role=radio]:nth-child(3)");
const stored = await atSize(1280, 800, viewState);
check("inspect-views a guessed input read with types offers As stored, As written and Differences, and counts the values shown that differ",
  stored.views === "As stored|As written|Differences" && stored.view === "As stored" && stored.shown === "stored" &&
    stored.status === "6 of the values shown differ" && stored.cells === "1001|129|2024-03-05|ok" && stored.marked === 0 &&
    (await calls("inspect_file")).filter((call) => call.args?.dialect?.allStrings === true).length === 1,
  JSON.stringify(stored));
check("inspect-views the Columns outline sits beside the stage where the conversions list was, with a count per column that differs",
  stored.outline !== null && stored.outlineBeside && stored.panelLast && !stored.list && stored.head === "Columns4" &&
    stored.rows === "order_id:|amount:2 differ|placed:3 differ|note:1 differs" && stored.foot === "Types detected from the first 10,000 rows. Click a type icon in the table’s header to change one column, or right-click the header for all." &&
    stored.handle === "Width of the outline", JSON.stringify(stored));
{
  const mid = await atSize(1024, 640, viewState);
  const narrow = await atSize(560, 480, viewState);
  check("inspect-views the outline is not drawn under 1280px and the view bar stays",
    mid.outlineWidth === 0 && narrow.outlineWidth === 0 && mid.views === stored.views && narrow.views === stored.views,
    JSON.stringify({ mid, narrow }));
}
await shot("inspect-view-stored");
await chooseView(1);
const written = await atSize(1280, 800, viewState);
check("inspect-views As written shows the same rows with every value as the file has it",
  written.view === "As written" && written.shown === "written" && written.cells === "1001|129.00|05/03/2024|ok" && written.marked === 0,
  JSON.stringify(written));
await shot("inspect-view-written");
await chooseView(2);
const differing = await atSize(1280, 800, viewState);
check("inspect-views Differences marks only the cells that differ and strikes what the result does not store",
  differing.view === "Differences" && differing.shown === "differences" && differing.marked === 6 &&
    differing.struck.split("|").includes(".00") && differing.spoken === "Written 129.00, stored 129", JSON.stringify(differing));
await shot("inspect-view-differences");
const columnTip = await atSize(1280, 800, async () => {
  const [x, y] = await evalJs(`(() => { const r = document.querySelector(".outline__row[data-column='1']").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, session);
  await wait(400);
  const seen = await evalJs(`({ tip: document.querySelector(".tooltip")?.textContent ?? null, titles: document.querySelectorAll("nav.outline :is(.outline__row, .outline__row *)[title]").length })`);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1, y: 1 }, session);
  await wait(200);
  return seen;
});
check("cut-text a Columns outline row names its column and type in a tooltip on hover, with no title",
  typeof columnTip.tip === "string" && columnTip.tip.split(" · ").length >= 2 && columnTip.titles === 0, JSON.stringify(columnTip));
await evalJs(`document.querySelector(".outline__row[data-column='2']").click()`);
await wait(150);
const chosen = await atSize(1280, 800, viewState);
check("inspect-views choosing a column in the outline marks it current in the outline and in the table",
  chosen.current === "placed" && chosen.currentCells === 4, JSON.stringify(chosen));
await keyPress("Escape", "Escape", 27);
await wait(80);
check("inspect-views closing Inspect removes the view bar and the outline and brings the table back as stored",
  await evalJs(`!document.querySelector(".viewbar") && !document.querySelector(".outline__head") && !document.querySelector(".data[data-view]") && !document.querySelector(".data td[data-diff]")`));

await openFile({ pick: ["/tmp/orders.csv"], settings: { language: "ar" }, inspection: VIEWED, written: WRITTEN });
await elementPresentWhen(".filehead__inspect");
await click(".filehead__inspect");
await elementPresentWhen(".viewbar [role=radio]:nth-child(3)");
await chooseView(2);
{
  const ar = await atSize(1280, 800, viewState);
  const stageLeft = await atSize(1280, 800, () => evalJs(`document.querySelector("main.app").getBoundingClientRect().right`));
  const outlineLeft = await atSize(1280, 800, () => evalJs(`document.querySelector(".frame__body > nav.outline").getBoundingClientRect().left`));
  check("inspect-views Arabic names the views and the outline, right to left, with the outline at the right of the stage",
    ar.views === "كما سيُخزَّن|كما كُتب|الفروق" && ar.view === "الفروق" && ar.marked === 6 && ar.dir === "rtl" &&
      ar.head.startsWith("الأعمدة") && ar.handle === "عرض قائمة المخطَّط" && outlineLeft >= stageLeft, JSON.stringify({ ar, stageLeft, outlineLeft }));
}
await shot("inspect-view-differences-ar");
await chooseView(1);
await shot("inspect-view-written-ar");
await chooseView(0);
await shot("inspect-view-stored-ar");

await openFile({ pick: ["/tmp/orders.csv"], inspection: VIEWED, written: { columns: WRITTEN.columns, sample: VIEWED.sample.map((row) => row.map((value) => value ?? "")) } });
await elementPresentWhen(".filehead__inspect");
await click(".filehead__inspect");
await elementPresentWhen(".viewbar [role=radio]:nth-child(2)");
await wait(200);
{
  const one = await atSize(1280, 800, viewState);
  check("inspect-views an empty value the result stores as null counts as one difference",
    one.views === "As stored|As written|Differences" && one.status === "1 of the values shown differs" && one.rows.endsWith("note:1 differs"),
    JSON.stringify(one));
}
await openFile({ pick: ["/tmp/orders.parquet"], inspection: Object.assign({ format: "parquet" }, VIEWED) });
await elementPresentWhen(".filehead__inspect");
await click(".filehead__inspect");
await elementPresentWhen(".viewbar");
await wait(200);
{
  const typed = await atSize(1280, 800, viewState);
  check("inspect-views a file that sets its own types shows one sentence and no choice, and is not read a second time",
    typed.views === "" && typed.status === "Types set by the file" &&
      typed.foot === "Types set by the file." && !(await calls("inspect_file")).some((call) => call.args?.dialect?.allStrings),
    JSON.stringify(typed));
}
await openFile({ inspection: { columns: [{ name: "average_household_income_before_tax_in_thousands_of_dollars_a_year", type: "integer" }], sample: [["1"]] } });
await elementPresentWhen(".filehead__inspect");
await click(".filehead__inspect");
await elementPresentWhen(".outline__row[data-column='0']");
const longTip = await atSize(1280, 800, async () => {
  const [x, y] = await evalJs(`(() => { const r = document.querySelector(".outline__row[data-column='0']").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, session);
  await wait(400);
  const seen = await evalJs(`((tip) => tip && { text: tip.textContent, over: tip.scrollWidth - tip.clientWidth })(document.querySelector(".tooltip"))`);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1, y: 1 }, session);
  await wait(200);
  return seen;
});
check("cut-text a tooltip breaks a long name without spaces inside its bubble",
  !!longTip && longTip.text.includes("dollars_a_year") && longTip.over <= 0, JSON.stringify(longTip));

const PICTURE = {
  format: "png", family: "image", columns: [], rowCount: null, sample: [],
  image: { width: 1200, height: 800, colorType: "RGBA8", frames: 1 },
};
await openFile({ pick: ["/tmp/photo.png"], inspection: PICTURE });
await elementPresentWhen(".image-preview canvas:not([hidden])");
await click(".filehead__inspect");
await elementPresentWhen(".outline__facts");
{
  const picture = await atSize(1280, 800, viewState);
  check("inspect-views a picture gets The picture outline with its size, format, size on disk and colour, and no view bar",
    picture.head === "The picture" && picture.views === "" && picture.status === null && picture.outlineBeside &&
      /^Size:1200 × 800 px\|Format:PNG\|On disk:[^|]+\|Colour:RGBA8$/.test(picture.facts), JSON.stringify(picture));
}
await shot("inspect-picture");
await openFile({ pick: ["/tmp/photo.png"], settings: { language: "ar" }, inspection: PICTURE });
await elementPresentWhen(".image-preview canvas:not([hidden])");
await click(".filehead__inspect");
await elementPresentWhen(".outline__facts");
check("inspect-views Arabic draws the picture outline right to left",
  await evalJs(`document.querySelector(".outline__head").textContent === "الصورة" && getComputedStyle(document.querySelector(".frame__body > nav.outline")).direction === "rtl"`));
{
  const edges = await atSize(1280, 800, () => evalJs(`[...document.querySelectorAll(".outline__facts > div")].map((row) => [...row.children].map((part) => {
    const text = document.createRange();
    text.selectNodeContents(part);
    return Math.round(text.getBoundingClientRect().right);
  }))`));
  check("narrow-windows Arabic draws each value of the picture outline under its label",
    edges.length === 4 && edges.every(([label, value]) => Math.abs(label - value) <= 1), JSON.stringify(edges));
}
await shot("inspect-picture-ar");

for (const language of ["en", "ar"]) {
  const names = ["orders.csv", "مبيعات.csv"];
  const folders = ["quarterly-reports-of-the-northern-region-and-of-every-shop-in-it", "التقارير-الفصلية-للمنطقة-الشمالية-وكل-متجر-فيها-لعام-ألفين-وستة-وعشرين"];
  const seenAt = Date.now();
  const history = names.map((name, index) => ({
    id: `name-${index}`, name, inputs: [`/tmp/${name}`], inputCount: 1, outputs: [`/tmp/${folders[index]}/out.parquet`], outputCount: 1,
    failedCount: 0, from: "csv", to: "parquet", status: "done", startedAt: seenAt - index, finishedAt: seenAt - index,
    durationMs: 1200, inputBytes: 2048, outputBytes: 1024, error: null, options: {}, verification: "counts",
  }));
  const startsAt = (selector, box = "el") => atSize(1280, 800, () => evalJs(`[...document.querySelectorAll(${JSON.stringify(selector)})].map((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    const text = range.getBoundingClientRect(), box = ${box}.getBoundingClientRect(), rtl = getComputedStyle(${box}.parentElement).direction === "rtl";
    range.setEnd(el.firstChild, 1);
    const first = range.getBoundingClientRect();
    return { name: el.textContent, off: Math.round(rtl ? box.right - text.right : text.left - box.left), cut: text.width > box.width + 1, kept: first.left >= box.left - 1 && first.right <= box.right + 1 };
  })`));
  await load({ settings: { language }, history });
  await elementPresentWhen("nav.runlist .runlist__name");
  await evalJs(`window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", code: "KeyK", ctrlKey: true, bubbles: true })); true`);
  await elementPresentWhen("dialog.palette [data-item^=file-]");
  const found = await startsAt("dialog.palette [data-item^=file-] > bdi");
  await openFile({ settings: { language }, inspection: { columns: [{ name: "amount", type: "integer" }, { name: "المبلغ", type: "integer" }], rowCount: 1, sample: [["1", "2"]] } });
  await click(".filehead__inspect");
  await elementPresentWhen("nav.outline .outline__name");
  const columns = await startsAt("nav.outline .outline__name");
  check(`name-alignment in ${language} every name in the search and in the Columns outline starts at its column's start edge, whatever its script`,
    [found, columns].every((rows) => rows.length === 2 && rows.every((row) => row.off === 0)), JSON.stringify({ found, columns }));
}

// reader-note — the reader's advisory has to reach the user.
await openFile({ inspection: {
  notes: ["Read the array under key 'data' — the largest array of objects."],
  noteDetails: [{ kind: "jsonWrapper", key: "data", columns: [], count: null }],
} });
check("reader-note the reader advisory is surfaced as a quiet fact under the table",
  await evalJs(`document.querySelector(".data .facts")?.textContent === "Rows come from the “data” list, the largest in the file."`),
  await text());

await openFile({ pick: ["/tmp/orders.csv"], inspection: {
  suggestedDelimiter: ";",
  notes: ["Column 'a' switched to text after row 10,000."],
  noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }],
} });
await textWhen((s) => s.includes("Read with semicolons as the separator"));
await click(".bar .ntoken");
await elementPresentWhen(".npop");
const advisory = await text();
check("notice-token a delimiter that recurs is named in the notice token, with no box above the table",
  await evalJs(`!!document.querySelector(".bar .ntoken") && !document.querySelector(".notice, .notices")`), advisory);
check("basics a column read as text is marked in its header and explained once in Before you convert",
  await evalJs(`document.querySelectorAll(".data thead .data__flag").length === 1`) &&
  advisory.includes("1 column was read as text") && !advisory.includes("switched to text"), advisory);
await shot("ready-notices");
await resetCalls();
await click(".npop__action");
await wait(600);
sent = (await calls("inspect_file")).at(-1)?.args?.dialect;
check("wrong-separator Read it with commas re-reads the file with the extension's separator",
  sent?.delimiter === ",", "sent: " + JSON.stringify(sent));
for (const language of ["en", "ar"]) {
  await openFile({ settings: { language }, pick: ["/tmp/orders.csv"], inspection: {
    suggestedDelimiter: ";",
    noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }],
  } });
  await elementPresentWhen(".bar .ntoken");
  const lines = [];
  for (const width of [1024, 940, 860, 780]) lines.push(await atSize(width, 640, () => evalJs(`(() => {
    const line = document.querySelector(".planline");
    const room = line.querySelector(".planline__parts").getBoundingClientRect();
    const last = [...line.querySelectorAll(".planline__part")].map((part) => part.getBoundingClientRect()).filter((part) => part.bottom <= room.bottom + 1).at(-1);
    const more = line.querySelector(".planline__more")?.getBoundingClientRect();
    return { cut: line.dataset.cut, gap: more && Math.round(Math.max(more.left - last.right, last.left - more.right)) };
  })()`)));
  const shortened = lines.filter((line) => line.cut === "parts");
  check(`narrow-windows the ellipsis of a shortened plan line stands right behind its last part (${language})`,
    shortened.length > 0 && shortened.every(({ gap }) => gap >= 0 && gap <= 8), JSON.stringify(lines));
}

await openFile({ pick: ["/tmp/orders.csv"], inspection: {
  textReading: { delimiter: ",", delimiterSource: "default", encoding: "Windows-1256", encodingSource: "detected" },
} });
await openAllSettings();
const codePage = await textWhen((s) => s.includes("Read as Windows-1256"));
check("detected-code-page a detected code page is named in the notice token and in Text options",
  await evalJs(`!!document.querySelector(".bar .ntoken") &&
    [...document.querySelectorAll(".inspect__settings .field small")].some((hint) => hint.textContent === "In use: Windows-1256 (detected)")`), codePage);
await click("button.primary");
const codePageDone = await textWhen((s) => s.includes("Show in folder"));
check("detected-code-page the done view names the detected code page again",
  codePageDone.includes("Read as Windows-1256"), codePageDone);

await openFile({ pick: ["/tmp/orders.csv"], inspection: { fileBytes: 700 * 1024 * 1024 } });
check("basics the meta line gives the file size and Convert gives a time band",
  await evalJs(`[...document.querySelectorAll(".meta li")].some((li) => li.textContent === "700.0 MB") &&
    document.querySelector(".bar .bar__estimate")?.textContent === "under a minute"`),
  await text());
await click("button.primary");
const sized = await textWhen((s) => s.includes("Show in folder"));
check("basics Done gives the sizes, how much smaller and how long it took",
  (await evalJs(`[...document.querySelectorAll(".meta li")].map((li) => li.textContent).join(" · ")`)).includes("100 B → 50 B · 50% smaller") &&
  sized.includes("under a second"), sized);

await openFile({ inspection: { format: "xlsx", sheetNames: ["Alpha", "Beta"] }, sheets: ["Alpha", "Beta"] });
await openAllSettings();
check("sheet-picker the sheet picker offers All sheets", (await text()).includes("All sheets"), await text());
await selectOption("All sheets");
await wait(400);
check("sheet-picker the button becomes a sheet count", /Convert 2 sheets/.test(await text()), await text());
await resetCalls();
await click("button.primary");
await wait(800);
check("sheet-picker Convert fans out via convert_sheets", (await calls("convert_sheets")).length === 1,
  JSON.stringify(await calls()));
check("sheet-picker every sheet is listed in the result",
  (await text()).includes("Alpha") && (await text()).includes("Beta"), await text());
await checkFanout("sheets", 2);
await shot("sheets");
const runLines = await atSize(560, 480, () => evalJs(`(() => {
  const start = (el) => { const range = document.createRange(); range.selectNodeContents(el); return Math.round(range.getBoundingClientRect().left); };
  return {
    caption: start(document.querySelector(".stagecap span")) - start(document.querySelector(".fanout tbody th")),
    split: [...document.querySelectorAll(".plan__acts")].filter((acts) => new Set([...acts.querySelectorAll("button")].map((b) => b.getBoundingClientRect().top)).size > 1).length,
  };
})()`));
check("finished-files at 560px a run's caption starts under its table's text and each row keeps its two buttons together",
  Math.abs(runLines.caption) <= 1 && runLines.split === 0, JSON.stringify(runLines));

await openFile({ inspection: { format: "xlsx", sheetNames: ["Sheet", "Data"], inspectedSheet: "Data", skippedEmptySheet: "Sheet" }, sheets: ["Sheet", "Data"] });
const skippedBlank = await evalJs(`({ picked: [...document.querySelectorAll("select")].find((el) => [...el.options].some((o) => o.text === "Data"))?.value, text: document.body.innerText })`);
check("empty-first-sheet a workbook whose first sheet is empty opens on the sheet with data and says so",
  skippedBlank.picked === "Data" && skippedBlank.text.includes("A blank first sheet was skipped"), JSON.stringify(skippedBlank));
await resetCalls();
await click("button.primary");
await wait(800);
check("empty-first-sheet Convert sends the sheet shown",
  (await calls("convert_file")).at(-1)?.args?.sheet === "Data", JSON.stringify(await calls()));
}
if (part()) {
// basics — the desktop shows data, not statistics: every sampled row, a row
// number gutter, a type icon per column and a meta line of separate items.
await openFile({ inspection: {
  columns: [{ name: "id", type: "integer" }, { name: "city", type: "string" }],
  rowCount: null,
  sample: Array.from({ length: 10 }, (_, i) => [String(i + 1), i === 2 ? null : "Oslo"]),
  statsScope: { source: "scan", rows: 16384, complete: false },
  noteDetails: [],
  previewBlocks: [],
} });
const tbl = await textWhen((s) => s.includes("First 10 rows"));
check("TBL-1 the preview carries no statistics",
  !/Statistics cover|distinct|[0-9] null$/m.test(tbl) &&
  !(await evalJs(`!!document.querySelector(".colstats, .badge, .schema__scope")`)), tbl);
check("TBL-2 the table shows all ten sampled rows with row numbers and a caption",
  await evalJs(`document.querySelectorAll(".data tbody tr").length === 10 &&
    document.querySelector(".data tbody tr:last-child th")?.textContent === "10"`) &&
  tbl.includes("First 10 rows"), tbl);
check("TBL-3 each column header carries a type icon and a spoken type",
  await evalJs(`[...document.querySelectorAll(".data thead th[data-type]")].map(th =>
    !!th.querySelector(".icon--" + (th.dataset.type === "string" ? "text" : th.dataset.type)) &&
    th.querySelector(".data__col").textContent).join("|") === "id, Whole number|city, Text"`));
check("TBL-4 a null value is the word null in monospace, read as null value",
  await evalJs(`(()=>{ const n = document.querySelector(".data__null");
    return !!n && n.textContent === "nullnull value" &&
      getComputedStyle(n).borderTopStyle === "none" &&
      getComputedStyle(n).fontFamily !== getComputedStyle(n.closest("td")).fontFamily; })()`));
check("TBL-5 numbers are end-aligned and the header is sticky",
  await evalJs(`(() => { const td = document.querySelector(".data td[data-type=integer]"); const th = document.querySelector(".data thead th"); return !!td && !!th && getComputedStyle(td).textAlign === "end" && getComputedStyle(th).position === "sticky"; })()`));
check("TBL-6 the meta line lists the format by name and its size, and leaves out an unknown row count",
  await evalJs(`[...document.querySelectorAll(".filehead .meta li")].map(li => li.textContent).join("|")`) === "CSV|47.1 KB|2 columns");
const shortRoom = await atSize(320, 480, async () => {
  await elementPresentWhen(".data__frame[data-more-below]");
  return evalJs(`(() => {
    const frame = document.querySelector(".data__frame"), scroller = document.querySelector(".data__scroll");
    const side = getComputedStyle(frame, "::after"), below = getComputedStyle(scroller, "::after");
    return {
      bars: [scroller.offsetWidth - scroller.clientWidth, scroller.offsetHeight - scroller.clientHeight],
      side: [side.right, side.bottom].map(parseFloat), below: [parseFloat(below.width), scroller.clientWidth], hidden: frame.scrollHeight - frame.clientHeight,
    };
  })()`);
});
check("layout-details the fades of a cut table end where its scroll bars begin, and only its rows scroll",
  Math.max(...shortRoom.bars) > 0 && shortRoom.side.join() === shortRoom.bars.join() && shortRoom.below[0] === shortRoom.below[1] && shortRoom.hidden === 0, JSON.stringify(shortRoom));
const fades = [];
for (const height of [480, 560]) {
  fades.push(await atSize(560, height, async () => {
    await elementPresentWhen(".data__frame[data-more-below]");
    return evalJs(`parseFloat(getComputedStyle(document.querySelector(".data__scroll"), "::after").height) - document.querySelector(".data tbody tr").getBoundingClientRect().height`);
  }));
}
check("table-fade the fade under a cut table is higher than a row, so it reaches a line of text wherever the cut falls, and lower where only a few rows fit",
  fades[0] < 0 && fades[1] >= 10, fades.join());
await evalJs(`document.querySelector(".filehead__more")?.click()`);
await elementPresentWhen(".filehead__tools [role=menu]");
const moreMenu = await evalJs(`(() => {
  const pop = document.querySelector(".filehead__tools .menu__pop").getBoundingClientRect();
  const button = document.querySelector(".filehead__more");
  return {
    name: button.getAttribute("aria-label"),
    expanded: button.getAttribute("aria-expanded"),
    items: [...document.querySelectorAll(".filehead__tools [role=menuitem]")].map((item) => item.textContent).join("|"),
    focused: document.activeElement.textContent,
    inside: pop.left >= 0 && pop.right <= innerWidth && pop.bottom <= innerHeight,
    under: Math.round(pop.top - button.getBoundingClientRect().bottom),
    width: Math.round(pop.width),
  };
})()`);
check("stage-menu More on the stage header opens a menu under it with Copy the file name and Remove from the list",
  moreMenu.name === "More" && moreMenu.expanded === "true" && moreMenu.items === "Copy the file name|Remove from the list" &&
    moreMenu.focused === "Copy the file name" && moreMenu.inside && moreMenu.under === 4 && moreMenu.width === 220, JSON.stringify(moreMenu));
await evalJs(`document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
await wait(50);
check("stage-menu Escape closes the More menu and returns focus to its button",
  await evalJs(`!document.querySelector("[role=menu]") && document.activeElement === document.querySelector(".filehead__more")`));
await evalJs(`document.querySelector(".filehead__open")?.click()`);
await elementPresentWhen(".filehead__tools [role=menu]");
const openMenu = await evalJs(`(() => {
  const pop = document.querySelector(".filehead__tools .menu__pop");
  const box = pop.getBoundingClientRect();
  return {
    button: document.querySelector(".filehead__open").textContent,
    items: [...pop.querySelectorAll("[role=menuitem]")].map((item) => item.textContent).join("|"),
    foot: pop.querySelector(".menu__foot").textContent,
    separated: pop.querySelectorAll("[role=separator]").length,
    inside: box.left >= 0 && box.right <= innerWidth && box.bottom <= innerHeight,
    width: Math.round(box.width),
  };
})()`);
check("stage-menu Open with on a file not yet converted offers Default app, Choose another app and Show in folder for the original",
  openMenu.button === "Open with" && openMenu.items === "Default app|Choose another app…|Show in folder" && openMenu.separated === 1 &&
    openMenu.foot === "Opens the original, data.csv, in another app. Iqleb doesn’t change it." && openMenu.inside && openMenu.width === 260,
  JSON.stringify(openMenu));
await evalJs(`document.querySelector(".filehead__tools [role=menuitem]")?.click()`);
await wait(50);
const sourceOpen = (await calls("open_source_path")).at(-1)?.args;
check("stage-menu Default app opens the original through the source command and closes the menu",
  sourceOpen?.path === "/tmp/data.csv" && await evalJs(`!document.querySelector("[role=menu]")`), JSON.stringify(sourceOpen));
await evalJs(`document.querySelector(".filehead__open")?.click()`);
await elementPresentWhen(".filehead__tools [role=menu]");
await evalJs(`document.querySelectorAll(".filehead__tools [role=menuitem]")[1]?.click()`);
await wait(50);
const chooserAsked = await calls("choose_app_for_path");
check("open-with Choose another app asks the system chooser for the original, closes the menu and returns focus to Open with",
  chooserAsked.length === 1 && chooserAsked[0].args.path === "/tmp/data.csv" &&
    await evalJs(`!document.querySelector("[role=menu]") && document.activeElement === document.querySelector(".filehead__open")`),
  JSON.stringify(chooserAsked));
await evalJs(`document.querySelector(".data__col")?.focus()`);
await evalJs(`document.querySelector(".data__col")?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }))`);
await wait(50);
check("TBL-7 the arrow keys move along the header as one tab stop",
  await evalJs(`!!document.querySelectorAll(".data__col")[1] && document.activeElement === document.querySelectorAll(".data__col")[1] &&
    [...document.querySelectorAll(".data__col")].map(c => c.tabIndex).join() === "-1,0"`));
await shot("ready-table");

await resetCalls();
await click(".data__typebtn");
await elementPresentWhen(".menu__pop");
const typeMenu = await evalJs(`(() => {
  const menu = document.querySelector(".menu__pop");
  const box = menu.getBoundingClientRect();
  const stage = document.querySelector(".filestage").getBoundingClientRect();
  const button = document.querySelector(".data__typebtn");
  return {
    name: menu.querySelector("[role=menu]").getAttribute("aria-label"),
    button: button.getAttribute("aria-label"),
    expanded: button.getAttribute("aria-expanded"),
    items: [...menu.querySelectorAll("[role=menuitemradio]")].map((item) => item.querySelector(".menu__label").textContent + (item.getAttribute("aria-checked") === "true" ? "*" : "")),
    hint: menu.querySelector("[aria-checked=true] .menu__hint")?.textContent,
    focused: document.activeElement?.getAttribute("aria-checked"),
    inside: box.width > 0 && box.left >= stage.left && box.right <= stage.right && box.top >= stage.top && box.bottom <= stage.bottom,
    near: Math.round(box.top - button.getBoundingClientRect().bottom) === 4 || Math.round(stage.bottom - box.bottom) === 4,
  };
})()`);
check("column-menu a column's type button opens its Read as menu inside the stage, with the detected type checked",
  typeMenu.name === "Type of id" && typeMenu.button === "id: Whole number, detected. Change the type" && typeMenu.expanded === "true" &&
    typeMenu.items.join("|") === "Text|Whole number*|Decimal number|True or false|Date|Date and time" &&
    typeMenu.hint === "Detected" && typeMenu.focused === "true" && typeMenu.inside && typeMenu.near,
  JSON.stringify(typeMenu));
await shot("table-type-menu");
await evalJs(`document.querySelector(".data__scroll").dispatchEvent(new Event("scroll"))`);
await wait(50);
check("focus-after-hiding scrolling the table closes the type menu and returns focus to the type button",
  await evalJs(`!document.querySelector(".menu__pop") && document.activeElement === document.querySelector(".data__typebtn")`));
await click(".data__typebtn");
await elementPresentWhen(".menu__pop");
await evalJs(`document.querySelector(".menu__pop [role=menuitemradio]").click()`);
await wait(100);
const typeChosen = (await calls("inspect_file")).at(-1)?.args;
check("column-menu choosing Text re-reads the file with that column declared and returns focus to the type button",
  JSON.stringify(typeChosen?.columnTypes) === JSON.stringify([{ name: "id", readAs: "text" }]) && !typeChosen?.dialect?.allStrings &&
    await evalJs(`!document.querySelector(".menu__pop") && document.activeElement === document.querySelector(".data__typebtn") &&
      document.querySelector(".data__alltext input").getAttribute("aria-checked") === "mixed"`),
  JSON.stringify(typeChosen));
await click(".data__corner");
await elementPresentWhen(".menu__pop");
const allMenu = await evalJs(`[...document.querySelectorAll(".menu__pop [role=menuitemradio]")].map((item) => item.textContent).join("|")`);
await evalJs(`document.querySelectorAll(".menu__pop [role=menuitemradio]")[1].click()`);
await wait(100);
const typesDetected = (await calls("inspect_file")).at(-1)?.args;
check("column-menu the corner button opens the all-columns menu, and Detect types clears the per-column choice",
  allMenu === "Every column as textAs written|Detect typesNumbers, dates, true or false" &&
    !("columnTypes" in (typesDetected ?? {})) && !typesDetected?.dialect?.allStrings &&
    await evalJs(`!document.querySelector(".data__alltext input").hasAttribute("aria-checked") && document.activeElement === document.querySelector(".data__corner")`),
  JSON.stringify({ allMenu, typesDetected }));

const typeMenuAt = (opener) => evalJs(`(() => {
  const menu = document.querySelector(".menu__pop");
  const box = menu.getBoundingClientRect();
  const stage = document.querySelector(".filestage").getBoundingClientRect();
  const button = document.querySelector(${JSON.stringify(opener)}).getBoundingClientRect();
  const rtl = document.documentElement.dir === "rtl";
  return {
    dir: document.documentElement.dir,
    inside: box.width > 0 && box.left >= stage.left && box.right <= stage.right && box.top >= stage.top && box.bottom <= stage.bottom,
    side: Math.round(rtl ? button.right - box.right : box.left - button.left),
    near: Math.round(box.top - button.bottom) === 4 || Math.round(stage.bottom - box.bottom) === 4,
    box: [box.left, box.right, box.top, box.bottom].map(Math.round).join(),
    stage: [stage.left, stage.right, stage.top, stage.bottom].map(Math.round).join(),
  };
})()`);
for (const language of ["en", "ar"]) {
  if (language === "ar") {
    await openFile({ settings: { language: "ar" }, inspection: {
      columns: [{ name: "id", type: "integer" }, { name: "city", type: "string" }],
      rowCount: null,
      sample: Array.from({ length: 10 }, (_, i) => [String(i + 1), i === 2 ? null : "Oslo"]),
      noteDetails: [],
      previewBlocks: [],
    } });
    await elementPresentWhen(".data__typebtn");
  }
  for (const [opener, menuName] of [[".data__typebtn", "Read as"], [".data__corner", "all-columns"]]) {
    for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
      const placed = await atSize(width, height, async () => {
        await click(opener);
        await elementPresentWhen(".menu__pop");
        const state = await typeMenuAt(opener);
        const name = `${opener === ".data__typebtn" ? "table-type-menu-opened" : "table-all-types-menu"}${language === "ar" ? "-ar" : ""}`;
        shotStates.add(name);
        if (SHOTS) {
          const { result: { data } } = await send("Page.captureScreenshot", { format: "png" }, session);
          fs.writeFileSync(path.join(SHOTS, `${name}-${width}x${height}.png`), Buffer.from(data, "base64"));
        }
        await evalJs(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
        await waitUntil(() => evalJs(`!document.querySelector(".menu__pop")`), WAIT_MS, 50, wait);
        return state;
      });
      check(`menu-edges the ${menuName} menu opened at ${width} px ${language === "ar" ? "in Arabic sits on the mirrored side" : "sits on the reading side"} and stays inside the stage, next to its button`,
        placed.dir === (language === "ar" ? "rtl" : "ltr") && placed.inside && placed.side === 0 && placed.near, JSON.stringify(placed));
    }
  }
}

await openFile();
await click(".filehead__open");
await elementPresentWhen(".filehead__tools [role=menu]");
await shot("open-with");
await openFile({ platform: "linux" });
await evalJs(`document.querySelector(".filehead__open").click()`);
await elementPresentWhen(".filehead__tools [role=menu]");
const linuxOpenMenu = await evalJs(`[...document.querySelectorAll(".filehead__tools [role=menuitem]")].map((item) => item.textContent).join("|")`);
check("open-with Linux has no Choose another app item and never asks for the chooser",
  linuxOpenMenu === "Default app|Show in folder" && (await calls("choose_app_for_path")).length === 0, linuxOpenMenu);

const menuRows = () => evalJs(`(() => {
  const menu = document.querySelector(".menu__pop");
  const { left, right, top, bottom } = menu.getBoundingClientRect();
  const inWindow = left >= 0 && right <= innerWidth && top >= 0 && bottom <= innerHeight;
  return { inWindow, edges: [left, right, top, bottom].map(Math.round).join(), fits: menu.scrollWidth <= menu.clientWidth, rows: [...menu.querySelectorAll(".menu__item")].map((item) => {
    const textBox = (part) => {
      const range = document.createRange();
      range.selectNodeContents(part);
      return range.getBoundingClientRect();
    };
    const parts = [...item.querySelectorAll(".menu__label, .menu__hint")].map(textBox);
    const [label, hint] = parts;
    const box = item.getBoundingClientRect();
    return {
      text: item.textContent,
      hinted: !!hint,
      checked: item.getAttribute("aria-checked") === "true",
      apart: !hint || label.right <= hint.left || hint.right <= label.left || label.bottom <= hint.top || hint.bottom <= label.top,
      within: item.scrollWidth <= item.clientWidth && parts.every((part) => part.width > 0 && part.left >= box.left && part.right <= box.right && part.top >= box.top && part.bottom <= box.bottom),
      boxes: parts.map((part) => [part.left, part.right, part.top, part.bottom].map(Math.round).join()),
    };
  }) };
})()`);
const OPEN_COLUMN_TYPE = `document.querySelector(".data__typebtn").click()`;
for (const [language, languageName] of [["en", "English"], ["ar", "Arabic"], ["es", "Spanish"], ["fr", "French"]]) {
  await openFile({ settings: { language } });
  await elementPresentWhen(".data__corner");
  for (const [state, menuName, opener, hinted, checkedRow] of [
    ["all-types-detected", "all-columns menu with Detect types checked", OPEN_ALL_TYPES, 3, 1],
    ["all-types-corner", "corner button's menu", `document.querySelector(".data__corner").click()`, 2, 1],
    ["column-type", "column's Read as menu", OPEN_COLUMN_TYPE, 1, 1],
    ["all-types-text", "all-columns menu with Every column as text checked", OPEN_ALL_TYPES, 3, 0],
  ]) {
    if (state === "all-types-text") {
      await click(".data__alltext input");
      await elementPresentWhen(".data[data-all-text] .data__col");
    }
    for (const [width, height] of [[512, 320], [560, 480], [1024, 640], [1280, 800]]) {
      const menu = await atSize(width, height, async () => {
        await evalJs(opener);
        await elementPresentWhen(".menu__pop");
        const measured = await menuRows();
        shotStates.add(`table-menu-${state}-${language}`);
        if (SHOTS) {
          const { result: { data } } = await send("Page.captureScreenshot", { format: "png" }, session);
          fs.writeFileSync(path.join(SHOTS, `table-menu-${state}-${language}-${width}x${height}.png`), Buffer.from(data, "base64"));
        }
        await evalJs(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
        await waitUntil(() => evalJs(`!document.querySelector(".menu__pop")`), WAIT_MS, 50, wait);
        return measured;
      });
      check(`menu-labels the ${menuName} keeps every label and hint apart and inside at ${width} px in ${languageName}`,
        menu.fits && menu.rows[checkedRow].checked && menu.rows.filter((row) => row.hinted).length === hinted &&
          menu.rows.every((row) => row.apart && row.within), JSON.stringify(menu));
      check(`table-menus the ${menuName} opens inside the ${width}x${height} window in ${languageName}`, menu.inWindow, menu.edges);
    }
  }
  for (const [width, height] of [[320, 640], [560, 480]]) {
    const foot = await atSize(width, height, async () => {
      await evalJs(OPEN_COLUMN_TYPE);
      await elementPresentWhen(".menu__pop");
      const { inWindow, fits } = await menuRows();
      const seen = await evalJs(`(() => {
        const [pop, menu, foot] = [".menu__pop", ".menu__pop [role=menu]", ".menu__foot"].map((part) => document.querySelector(part));
        return { last: pop.lastElementChild === foot && !menu.contains(foot), describes: menu.getAttribute("aria-describedby") === foot?.id, unscrolled: pop.scrollHeight <= pop.clientHeight };
      })()`);
      await keyPress("Escape", "Escape", 27);
      return { inWindow, fits, ...seen };
    });
    check(`column-menu the column's Read as menu ends with a sentence that describes it, outside its items and whole at ${width}x${height} in ${languageName}`,
      Object.values(foot).every(Boolean), JSON.stringify(foot));
  }
}
for (const [language, languageName] of [["en", "English"], ["ar", "Arabic"]]) {
  await openFile({ settings: { language, terminalOpen: true } });
  await elementPresentWhen(".term");
  for (const [menuName, opener] of [
    ["all-columns menu", OPEN_ALL_TYPES],
    ["corner button's menu", `document.querySelector(".data__corner").click()`],
    ["column's Read as menu", OPEN_COLUMN_TYPE],
  ]) {
    for (const [width, height] of [[512, 320], [560, 480], [1024, 640]]) {
      const hidden = await atSize(width, height, async () => {
        await evalJs(opener);
        await elementPresentWhen(".menu__pop");
        const covered = await evalJs(`[...document.querySelectorAll(".menu__pop button")].filter((item) => {
          item.scrollIntoView({ block: "nearest" });
          const box = item.getBoundingClientRect();
          return !item.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));
        }).map((item) => item.textContent)`);
        await evalJs(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
        await waitUntil(() => evalJs(`!document.querySelector(".menu__pop")`), WAIT_MS, 50, wait);
        return covered;
      });
      check(`table-menus an open terminal covers no choice of the ${menuName} at ${width}x${height} in ${languageName}`, hidden.length === 0, hidden.join(" | "));
    }
  }
}
const COVERED_ITEMS = `[...document.querySelectorAll(".menu__pop .menu__item")].filter((item) => {
  const { left, top, width, height } = item.getBoundingClientRect();
  return !item.contains(document.elementFromPoint(left + width / 2, top + height / 2));
}).map((item) => item.textContent)`;
for (const [language, languageName] of [["ar", "Arabic"], ["fr", "French"]]) {
  await openFile({ pick: ["/tmp/quarterly-sales-of-the-northern-region-and-of-every-shop-in-it-2026.csv"], settings: { language, terminalOpen: true } });
  await elementPresentWhen("section.term");
  for (const [width, height] of [[320, 256], [512, 320], [560, 480]]) {
    const menus = await atSize(width, height, async () => {
      const seen = [];
      for (const opener of [".filehead__open", ".filehead__more", ".data__typebtn"]) {
        await click(opener);
        await elementPresentWhen(".menu__pop");
        const { inWindow, edges } = await menuRows();
        seen.push({ opener, inWindow, edges, covered: await evalJs(COVERED_ITEMS) });
        await keyPress("Escape", "Escape", 27);
        await wait(100);
      }
      return seen;
    });
    check(`narrow-windows at ${width}x${height} Open with, More and a type menu open inside the window and in front of the terminal, in ${languageName}`,
      menus.every((menu) => menu.inWindow && menu.covered.length === 0), JSON.stringify(menus));
  }
  const followed = await atSize(1024, 640, async () => {
    await click(".filehead__open");
    await elementPresentWhen(".menu__pop");
    return atSize(560, 480, () => evalJs(`(() => {
      const [menu, button] = [".menu__pop", ".filehead__open"].map((part) => document.querySelector(part).getBoundingClientRect());
      return [menu.top - button.bottom, document.documentElement.dir === "rtl" ? button.left - menu.left : menu.right - button.right].map(Math.round).join();
    })()`));
  });
  check(`narrow-windows a menu of the stage header stays 4px under its button, end edge on end edge, when the window gets smaller, in ${languageName}`, followed === "4,0", followed);
}
await openFile(TWO_ROWS);
await elementPresentWhen(".data__col");
await click(".data__col");
await elementPresentWhen(".typecard[data-open]");
const typeCard = await evalJs(`(() => {
  const chip = document.querySelector(".data__col");
  const card = document.getElementById(chip.getAttribute("aria-describedby"));
  const box = card.getBoundingClientRect();
  const region = document.querySelector(".data__scroll").getBoundingClientRect();
  return {
    role: card.getAttribute("role"),
    open: card.hasAttribute("data-open") && getComputedStyle(card).display !== "none",
    type: card.querySelector("strong")?.textContent,
    lines: [...card.querySelectorAll(":scope > span:not(.icon)")].map((e) => e.textContent),
    code: card.querySelector("[data-target] code")?.textContent,
    inside: box.left >= region.left - 1 && box.right <= region.right + 1 && box.width > 0,
    others: [...document.querySelectorAll(".typecard")].filter((c) => c !== card && getComputedStyle(c).display !== "none").length,
    region: document.querySelector(".data__scroll").getAttribute("aria-label"),
    hint: [...document.querySelectorAll(".data > .visually-hidden")].some((e) => e.textContent.startsWith("Each column header shows its type as a button")),
  };
})()`);
check("stage-cards a column header opens a type card with the type, the stored type and where the type came from",
  typeCard.role === "tooltip" && typeCard.open && typeCard.type === "Whole number" &&
    JSON.stringify(typeCard.lines) === JSON.stringify(["Guessed from the first 10,000 rows", "Stored in Parquet as INT64"]) &&
    typeCard.code === "INT64" && typeCard.inside && typeCard.others === 0 &&
    typeCard.region === "Preview of orders.csv" && typeCard.hint,
  JSON.stringify(typeCard));
await checkCardOnShortTable("ltr");
await shot("table-type-card");
await evalJs(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); true`);
await wait(50);
const captionBefore = await evalJs(`(() => {
  const caption = document.querySelector(".data__caption");
  const box = caption.querySelector(".data__alltext input");
  return {
    closed: !document.querySelector(".typecard[data-open]"),
    frameless: getComputedStyle(document.querySelector(".data__frame")).borderTopWidth === "0px" &&
      getComputedStyle(document.querySelector(".data tbody td")).borderBottomWidth === "0px" &&
      getComputedStyle(document.querySelector(".data thead th")).borderBottomWidth === "1px",
    box: box && getComputedStyle(box).inlineSize,
    parts: [...caption.children].map((e) => e.className + ":" + (e.querySelector("[data-target-line]") ?? e).textContent),
    checked: box?.checked,
  };
})()`);
check("stage-cards the caption states the rows, carries Read every column as text and says what the target gets",
  captionBefore.closed && captionBefore.checked === false &&
    JSON.stringify(captionBefore.parts) === JSON.stringify([":First 2 rows", "data__check:Read every column as text", "data__line:Parquet gets numbers and dates"]) &&
    captionBefore.frameless && captionBefore.box === "16px",
  JSON.stringify(captionBefore));
await resetCalls();
await click(".data__caption .data__alltext input");
await textWhen((s) => s.includes("Parquet readers see only text"));
const captionAfter = await evalJs(`(() => {
  const line = document.querySelector("[data-target-line]");
  line.click();
  const card = document.getElementById(line.getAttribute("aria-describedby"));
  return {
    checked: document.querySelector(".data__caption .data__alltext input").checked,
    allText: document.querySelector(".data").hasAttribute("data-all-text"),
    region: document.querySelector(".data__scroll").getAttribute("aria-label"),
    source: card.querySelector("[data-source]")?.textContent,
  };
})()`);
check("stage-cards ticking the box re-reads the file as text, and the caption card says it was set for this file",
  (await calls("inspect_file")).at(-1)?.args?.dialect?.allStrings === true && captionAfter.checked && captionAfter.allText &&
    captionAfter.region === "Preview of orders.csv, every column read as text" && captionAfter.source === "Set for this file",
  JSON.stringify({ captionAfter, calls: await calls("inspect_file") }));
await wait(100);
const captionCard = await captionCardIn();
check("stage-cards the caption card opens at the start of the caption and clear of it",
  captionCard.whole && captionCard.start && captionCard.side !== "over", JSON.stringify(captionCard));
await shot("table-caption-card");
for (const language of ["en", "fr"]) {
  const seen = [];
  for (const rows of [1, 10]) {
    for (const [width, height] of [[1024, 640], [560, 480]]) {
      seen.push(await atSize(width, height, async () => {
        await openFile({ pick: ["/tmp/orders.csv"], settings: { language }, inspection: {
          rowCount: rows, columns: [{ name: "id", type: "integer" }, { name: "day", type: "date" }], sample: Array.from({ length: rows }, (_, i) => [String(i + 1), "2026-01-01"]),
        } });
        await evalJs("document.fonts.ready.then(() => true)");
        await click("[data-target-line]");
        await elementPresentWhen(".data__line .typecard[data-open]");
        return { rows, width, ...(await captionCardIn()) };
      }));
    }
  }
  check(`cards-and-refusals the caption card is whole over a table of one row and of ten, above the caption when the stage has room there (${language})`,
    seen.every((card) => card.whole && card.inside) && seen.filter(({ rows }) => rows === 10).every(({ side }) => side === "above") && seen[0].side === "under", JSON.stringify(seen));
}
for (const language of ["en", "ar"]) {
  await openFile({ settings: { language, target: "parquet" } });
  await click(".planline");
  await elementPresentWhen(".adjust");
  await selectOption("zstd");
  await click(".planline");
  const before = await atSize(1024, 640, () => evalJs(`(() => {
    const part = document.querySelector(".planline__part[data-set]");
    const [box, value] = [part, part.querySelector("bdi")].map((el) => el.getBoundingClientRect());
    return document.documentElement.dir === "rtl" ? box.right - value.right : value.left - box.left;
  })()`));
  check(`narrow-windows the dot of a setting set by hand stands before its value in ${language}`, before >= 11, String(before));
}
}
if (part()) {
await openFile(EXCEL_DATE);
await evalJs(`(${TARGET_LIST})((o) => o.dataset.value === "xlsx")`);
await click("button.primary");
await elementPresentWhen(".bar[data-face=failed] [data-read-as-text]");
const excelRefusal = await evalJs(`(() => {
  const bar = document.querySelector(".bar[data-face=failed]");
  return {
    state: bar.querySelector(".bar__state")?.textContent,
    facts: [...bar.querySelectorAll("#error-text > span")].map((e) => e.textContent),
    buttons: [...bar.querySelectorAll("button")].map((e) => e.textContent),
    assure: bar.querySelector(".bar__assure")?.textContent,
    mark: document.querySelector(".data thead [data-mark=refused]")?.closest("th")?.querySelector(".data__name")?.textContent,
    bad: [...document.querySelectorAll(".data td[data-bad] .data__value")].map((e) => e.textContent),
    stage: document.querySelector("section.filestage")?.getAttribute("aria-label"),
    raw: bar.textContent.includes("excel-date-out-of-range"),
  };
})()`);
check("stage-cards an Excel date refusal states the column, the value and the limit, marks them in the table and offers two ways on",
  excelRefusal.state === "Couldn’t convert to XLSX" &&
    JSON.stringify(excelRefusal.facts) === JSON.stringify(["Column “born” holds 1899-12-30", "Excel dates start at 1900-01-01"]) &&
    JSON.stringify(excelRefusal.buttons) === JSON.stringify(["Read every column as text", "Choose another format"]) &&
    excelRefusal.mark === "born" && JSON.stringify(excelRefusal.bad) === JSON.stringify(["1899-12-30"]) &&
    excelRefusal.stage === "Conversion of people.csv, failed" && excelRefusal.raw === false,
  JSON.stringify(excelRefusal));
await evalJs("document.activeElement.blur()");
await wait(150);
await shot("excel-date-refusal");
const narrowRefusal = await atSize(560, 480, () => evalJs(`(() => {
  const bar = document.querySelector(".bar[data-face=failed]").getBoundingClientRect();
  const spans = [...document.querySelectorAll("#error-text > span")];
  const [fact, limit] = spans.map((e) => e.getBoundingClientRect());
  return {
    whole: spans.every((e) => e.scrollWidth <= e.clientWidth + 1),
    apart: fact.right <= limit.left + 1 || limit.right <= fact.left + 1 || fact.bottom <= limit.top + 1,
    inside: [fact, limit].every((r) => r.width > 0 && r.left >= bar.left - 1 && r.right <= bar.right + 1),
    leadingDot: spans.some((e) => getComputedStyle(e, "::before").content !== "none"),
  };
})()`));
check("stage-cards at 560px the refusal's fact and limit are whole, apart and inside the bar, and no line starts with a dot",
  narrowRefusal.whole && narrowRefusal.apart && narrowRefusal.inside && !narrowRefusal.leadingDot, JSON.stringify(narrowRefusal));
const refusalEn = await atSize(560, 480, refusalLines);
check("narrow-windows at 560px the refusal's facts start under its heading, and no date breaks over two lines", refusalReadsWell(refusalEn), JSON.stringify(refusalEn));
const refusalMarks = [];
for (const width of [560, 1024]) refusalMarks.push(await atSize(width, 640, () => heightApart(".bar[data-face=failed] .bar__mark", ".bar__refused > .bar__state")));
check("layout-details the mark of a refusal is level with its heading, in one line and in several", refusalMarks.every((apart) => apart <= 1), refusalMarks.join());
await click(".bar[data-face=failed] .targetlist__button");
await elementPresentWhen(".targetlist__list");
const refusalTargets = await evalJs(`[...document.querySelectorAll(".targetlist__list [role=option]")].map((e) => e.dataset.value)`);
check("stage-cards Choose another format opens the target list without the refused format",
  refusalTargets.includes("parquet") && !refusalTargets.includes("xlsx"), JSON.stringify(refusalTargets));
const listInTheBar = () => evalJs(`(() => {
  const app = document.querySelector("main.app"), bar = document.querySelector(".bar").getBoundingClientRect(), list = document.querySelector(".targetlist__list").getBoundingClientRect();
  return { sideways: app.scrollWidth - app.clientWidth, inside: list.left >= bar.left && list.right <= bar.right };
})()`);
const refusalLists = [await atSize(1024, 640, listInTheBar)];
await evalJs(`document.querySelector(".targetlist__list [data-value=parquet]").click(); true`);
await elementPresentWhen(".bar[data-face=ready]");
check("stage-cards choosing another format clears the refusal and its marks",
  await evalJs(`!document.querySelector(".bar[data-face=failed]") && !document.querySelector("[data-mark=refused], td[data-bad]")`), await text());
await openFile({ ...EXCEL_DATE, settings: { language: "fr" } });
await evalJs(`(${TARGET_LIST})((o) => o.dataset.value === "xlsx")`);
await click("button.primary");
await elementPresentWhen(".bar[data-face=failed] .bar__refused");
const longRefusal = await atSize(1024, 640, async () => {
  const apart = [];
  for (const part of [".bar[data-face=failed] .bar__mark", "[data-read-as-text]", "#error-text > :first-child", "#error-text > :last-child"])
    apart.push(await heightApart(part, ".bar__refused > .bar__state"));
  return apart;
});
check("layout-details the mark, the button and the fact of a refusal stay level with its heading when the limit takes a second line (fr)",
  longRefusal.slice(0, 3).every((apart) => apart <= 1) && longRefusal[3] >= 16, longRefusal.join());
const leavesTheBar = () => evalJs(`(() => {
  const bar = document.querySelector(".bar[data-face=failed]"), { left, right } = bar.getBoundingClientRect(), { paddingLeft, paddingRight } = getComputedStyle(bar);
  return [...bar.querySelectorAll("button")].filter((button) => {
    const at = button.getBoundingClientRect();
    return at.left < left + parseFloat(paddingLeft) - 0.5 || at.right > right - parseFloat(paddingRight) + 0.5 || button.scrollWidth > button.clientWidth;
  }).map((button) => button.textContent);
})()`);
const outsideTheBar = [await atSize(320, 640, leavesTheBar)];
await click(GEAR);
await elementPresentWhen(".endpanel");
outsideTheBar.push(await atSize(561, 640, leavesTheBar));
const besideAPanel = await atSize(1024, 640, refusalLines);
check("narrow-windows beside a panel in the default window no date of a refusal breaks over two lines (fr)", besideAPanel.length === 2 && besideAPanel.every((line) => line.dateLines === 1), JSON.stringify(besideAPanel));
check("layout-details at 320px, and beside a panel, the long button of a refusal wraps its words and stays inside the bar (fr)", outsideTheBar.flat().length === 0, JSON.stringify(outsideTheBar));
await click(".bar[data-face=failed] .targetlist__button");
await elementPresentWhen(".targetlist__list");
for (const width of [561, 1024]) refusalLists.push(await atSize(width, 640, listInTheBar));
check("pointer-and-tooltips the list of Choose another format stays inside the bar and moves nothing sideways, also beside a panel",
  refusalLists.every(({ sideways, inside }) => sideways === 0 && inside), JSON.stringify(refusalLists));
await openFile({ ...EXCEL_DATE, fail: { ...EXCEL_DATE.fail, afterMs: 100 } });
await evalJs(`(${TARGET_LIST})((o) => o.dataset.value === "xlsx")`);
const refusalTips = await atSize(1024, 640, async () => {
  const middle = (selector) => evalJs(`(() => { const { left, top, width, height } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: left + width / 2, y: top + height / 2 }; })()`);
  const pointer = async (at, ...types) => { for (const type of types) await send("Input.dispatchMouseEvent", { type, ...at, ...(type === "mouseMoved" ? {} : { button: "left", clickCount: 1 }) }, session); };
  const bubbles = () => evalJs(`[...document.querySelectorAll(".tooltip")].map((tip) => tip.textContent).join(" | ")`);
  const convert = await middle(".bar[data-face=ready] button.primary");
  await wait(600);
  await pointer(convert, "mouseMoved", "mousePressed", "mouseReleased");
  await elementPresentWhen(".bar[data-face=failed] .bar__refused");
  await wait(600);
  const resting = await bubbles();
  await pointer({ x: convert.x + 2, y: convert.y }, "mouseMoved");
  const moved = await stateWhen(bubbles, (said) => said !== "");
  const asText = await middle("[data-read-as-text]");
  const covered = await evalJs(`(() => { const box = document.querySelector(".tooltip")?.getBoundingClientRect(); return !!box && ${asText.x} > box.left && ${asText.x} < box.right && ${asText.y} > box.top && ${asText.y} < box.bottom; })()`);
  await pointer(asText, "mouseMoved");
  await wait(600);
  const over = await bubbles();
  await pointer(asText, "mousePressed");
  const pressed = await bubbles();
  await pointer(asText, "mouseReleased");
  const runs = await stateWhen(async () => (await calls("convert_file")).length, (count) => count === 2);
  return { resting, moved, covered, over, pressed, runs };
});
check("pointer-and-tooltips after a refusal the resting pointer opens no tooltip, and a press reaches Read every column as text through the tooltip of Choose another format",
  refusalTips.resting === "" && refusalTips.moved !== "" && refusalTips.covered && refusalTips.over === refusalTips.moved && refusalTips.pressed === "" && refusalTips.runs === 2, JSON.stringify(refusalTips));

const tipOverCaption = await atSize(1024, 640, async () => {
  const remark = "a remark that is longer than its column ".repeat(6).trim();
  await openFile({ pick: ["/tmp/orders.csv"], inspection: { columns: [{ name: "id", type: "integer" }, { name: "remark", type: "string" }], rowCount: 2, sample: [["1", remark], ["2", remark]] } });
  const move = (x, y) => send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, session);
  const cell = await evalJs(`(() => { const box = [...document.querySelectorAll(".data tbody tr:last-child .tooltip-anchor > *")].at(-1).getBoundingClientRect(); return { x: box.left + 100, y: box.top + box.height / 2 }; })()`);
  await move(cell.x, cell.y);
  await elementPresentWhen(".tooltip");
  await wait(100);
  const { left, end, y } = await evalJs(`(() => { const tip = document.querySelector(".tooltip").getBoundingClientRect(), line = document.querySelector(".data__line").getBoundingClientRect(); return { left: (line.left + tip.right) / 2, end: line.right - 4, y: line.top + line.height / 2, covers: tip.bottom > line.top }; })()`);
  await move(left, y);
  await wait(700);
  const seen = () => evalJs(`({ tooltip: !!document.querySelector(".tooltip"), card: !!document.querySelector(".data__line .typecard[data-open]") })`);
  const over = await seen();
  await move(end, y);
  await elementPresentWhen(".data__line .typecard[data-open]");
  const off = await seen();
  await move(1, 1);
  return { over, off, clear: left < end };
});
check("pointer-and-tooltips a tooltip that lies over the caption opens no type card under itself, and the card opens once the pointer has left the tooltip",
  tipOverCaption.clear && tipOverCaption.over.tooltip && !tipOverCaption.over.card && !tipOverCaption.off.tooltip && tipOverCaption.off.card, JSON.stringify(tipOverCaption));

const straightUp = await atSize(1024, 640, async () => {
  await openFile({ pick: ["/tmp/orders.csv"] });
  await evalJs(`(${TARGET_LIST})((o) => o.dataset.value === "parquet")`);
  const pointer = async (at, ...types) => { for (const type of types) await send("Input.dispatchMouseEvent", { type, ...at, ...(type === "mouseMoved" ? {} : { button: "left", clickCount: 1 }) }, session); };
  const from = await evalJs(`(() => { const { left, top, height } = document.querySelector(".targetlist__button").getBoundingClientRect(); return { x: left + 20, y: top + height / 2 }; })()`);
  await pointer(from, "mouseMoved", "mousePressed", "mouseReleased");
  await elementPresentWhen(".targetlist__list");
  const to = await evalJs(`(() => {
    const list = document.querySelector(".targetlist__list"), rows = [...list.children], { bottom } = list.getBoundingClientRect();
    const cut = rows.findIndex((row) => row.getBoundingClientRect().bottom > bottom);
    list.scrollTop += rows[cut].getBoundingClientRect().top + 4 - bottom;
    const { top, height } = rows[cut - 1].getBoundingClientRect();
    return { y: top + height / 2, wanted: rows[cut - 1].dataset.value, strip: bottom - rows[cut].getBoundingClientRect().top, scrolled: list.scrollTop };
  })()`);
  for (let y = from.y; y > to.y; y -= 2) await pointer({ x: from.x, y }, "mouseMoved");
  const scrolled = await evalJs(`document.querySelector(".targetlist__list").scrollTop`);
  await pointer({ x: from.x, y: to.y }, "mouseMoved", "mousePressed", "mouseReleased");
  const chosen = await stateWhen(() => evalJs(`document.querySelector(".targetlist__list") ? "" : document.querySelector(".targetlist__button").textContent`), (name) => name !== "");
  return { ...to, now: scrolled, chosen };
});
check("pointer-and-tooltips a pointer that goes straight up to a format crosses the cut row below it without scrolling the list, and a click chooses that format",
  straightUp.strip > 0 && straightUp.now === straightUp.scrolled && straightUp.chosen.toLowerCase() === straightUp.wanted, JSON.stringify(straightUp));

await openFile({ pick: ["/tmp/IMG_0412.heic"] });
await elementPresentWhen(".refusal");
const refusalBlock = await evalJs(`(() => {
  const block = document.querySelector(".refusal");
  return {
    role: block.getAttribute("role"),
    reason: block.dataset.reason,
    title: block.querySelector("h2")?.textContent,
    body: block.querySelector("p")?.textContent,
    file: block.previousElementSibling?.querySelector(".filename")?.textContent,
    labelled: block.getAttribute("aria-labelledby") === block.querySelector("h2")?.id,
    buttons: [...block.querySelectorAll("button")].map((e) => e.textContent),
    primary: [...document.querySelectorAll("button.primary")].map((e) => e.textContent).join(),
    start: !!document.querySelector(".start"),
    alert: !!document.querySelector("[role=alert]"),
  };
})()`);
check("stage-cards a known unsupported file gets a block that names the format and the reason, with one action",
  refusalBlock.role === "status" && refusalBlock.reason === "patent" && refusalBlock.title === "Iqleb doesn’t convert HEIC" &&
    refusalBlock.body === "It isn’t built in because HEIC isn’t confirmed free of patent claims." &&
    refusalBlock.file === "IMG_0412.heic" && refusalBlock.labelled &&
    JSON.stringify(refusalBlock.buttons) === JSON.stringify(["Choose another file"]) && !refusalBlock.start && !refusalBlock.alert,
  JSON.stringify(refusalBlock));
check("refusal-and-read-back the refusal screen has one primary button, the one that leads on",
  refusalBlock.primary === "Choose another file", refusalBlock.primary);
await shot("refusal-block");

for (const language of ["en", "ar"]) {
  await openFile({ settings: { language }, pick: ["/tmp/report.doc"] });
  await elementPresentWhen(".refusal .updatecheck__offer");
  const primaryFocused = await evalJs(`document.activeElement === document.querySelector(".refusal button.primary")`);
  const fit = await atSize(320, 480, () => evalJs(`(() => {
    const button = document.querySelector(".refusal .updatecheck__offer"), box = button.getBoundingClientRect(), app = document.querySelector("main.app");
    return { inside: box.left >= 0 && box.right <= innerWidth, whole: button.scrollWidth <= button.clientWidth, sideways: app.scrollWidth - app.clientWidth, words: button.textContent };
  })()`));
  await focusControl(".refusal .updatecheck__offer");
  await keyPress("Enter", "Enter", 13, "\r");
  await elementPresentWhen("dialog.updatecheck[open]");
  const address = await evalJs(`document.querySelector("dialog.updatecheck bdi").textContent`);
  await keyPress("Escape", "Escape", 27);
  await bothGone("dialog.updatecheck", "dialog.updatecheck");
  const back = await evalJs(`document.activeElement === document.querySelector(".refusal .updatecheck__offer")`);
  check(`update-offer in ${language} a refused file offers to ask about a newer version, fits at 320px, shows the address with its extension and takes the focus back on Escape`,
    primaryFocused && fit.inside && fit.whole && fit.sideways <= 0 && fit.words.includes(".doc") && address === "https://github.com/Iqleb/Iqleb/releases&ext=doc" && back,
    JSON.stringify({ primaryFocused, fit, address, back }));
}

for (const language of ["en", "ar"]) {
  await openFile({ settings: { language }, pick: [`/tmp/${"quarterly-orders-".repeat(8)}.heic`] });
  await elementPresentWhen(".refusal");
  const line = await atSize(560, 480, () => evalJs(`(() => {
    const status = document.querySelector("footer.status");
    const word = status.querySelector("[data-status]");
    const box = word.getBoundingClientRect();
    const rest = [...status.querySelectorAll(".status__item:not([data-status])")].map((item) => item.getBoundingClientRect());
    return { text: word.textContent, cut: word.scrollWidth > word.clientWidth, height: status.offsetHeight,
      clear: rest.every((item) => item.left >= box.right || item.right <= box.left), inside: [box, ...rest].every((item) => item.left >= 0 && item.right <= innerWidth) };
  })()`));
  check(`failure-sentences the status line names a refused file, cuts a long name and keeps the rest in place (${language})`,
    line.text.includes("quarterly-orders") && line.cut && line.height === 24 && line.clear && line.inside, JSON.stringify(line));
  await shot(`status-long-name${language === "ar" ? "-ar" : ""}`, [[560, 480]]);
}

for (const settings of [{ language: "en" }, { language: "ar" }]) {
  for (const [what, path, error] of [
    ["an unsupported file", "/tmp/notes.xyz", { kind: "unsupported-input", message: "", fields: { name: "notes.xyz" } }],
    ["a long unsupported name", `/tmp/${"quarterly-orders-".repeat(8)}.xyz`, { kind: "unsupported-input", message: "", fields: { name: `${"quarterly-orders-".repeat(8)}.xyz` } }],
    ["a failed read", "/tmp/locked.xlsx", { kind: "read-failed", message: "The file is in use.", fields: { path: "locked.xlsx" } }],
    ["a refused decompression", "/tmp/big.csv.gz", { kind: "decompression-bomb", message: "", fields: {} }],
  ]) {
    for (const [width, height] of [[512, 320], [560, 480]]) {
      const seen = await atSize(width, height, async () => {
        await load({ pick: [path], fail: { cmd: "inspect_file", error }, settings });
        await evalJs("document.fonts.ready.then(() => true)");
        await focusControl('[data-focus="start"]');
        await keyPress("Enter", "Enter", 13, "\r");
        await elementPresentWhen(".app > .error");
        await wait(200);
        return evalJs(`(() => {
          const area = document.querySelector("main.app").getBoundingClientRect();
          const shown = (el) => { const box = el.getBoundingClientRect(); return Math.min(box.bottom, area.bottom) - Math.max(box.top, area.top); };
          const at = document.activeElement;
          const heading = document.querySelector(".app > .error strong");
          return { focus: at.closest("main.app button")?.textContent.trim() ?? "", shown: shown(at), errorHead: shown(heading), errorHeight: document.querySelector(".app > .error").offsetHeight, area: area.height };
        })()`);
      });
      check(`error-and-focus after ${what} the error and the focused control are both in view at ${width}x${height} (${settings.language})`,
        seen.focus !== "" && seen.shown > 0 && seen.errorHead > 0, JSON.stringify(seen));
    }
  }
}

for (const [what, path, error] of [
  ["a locked workbook", "/tmp/locked.xlsx", { kind: "read-failed", message: "The file is in use.", fields: { path: "locked.xlsx" } }],
  ["an unsupported picture", "/tmp/IMG_0412.heic", null],
  ["a picture", "/tmp/photo.png", null],
]) {
  const opens = path.endsWith(".png");
  await openFile({ pick: ["/tmp/data.csv"] });
  await openAllSettings();
  await setInput(".inspect__settings [data-setting=separator] input[type=text]", ";");
  await wait(400);
  await evalJs(`window.__SEED__.fail = ${JSON.stringify(error && { cmd: "inspect_file", error })};
    window.__emit("tauri://drag-drop", { paths: [${JSON.stringify(path)}], position: { x: 1, y: 1 } }); true`);
  await wait(600);
  if (opens) {
    await evalJs(`[...document.querySelectorAll("nav.runlist [data-run]")].find((row) => row.textContent.includes("data.csv"))?.click(); true`);
    await wait(300);
  }
  await openAllSettings();
  const kept = await evalJs(`({
    file: document.querySelector(".filestage .filename")?.textContent ?? null,
    face: document.querySelector(".bar")?.dataset.face ?? null,
    delimiter: document.querySelector(".inspect__settings [data-setting=separator] input[type=text]")?.value ?? null,
    notice: document.querySelector(".error [role=alert] strong")?.textContent ?? null,
  })`);
  if (path.endsWith(".heic")) {
    check("refusal-and-read-back a HEIC picture refused beside an open file gives its own reason",
      kept.notice?.includes("Needs an add-on") && (await text()).includes("is a file in HEIC format. Iqleb does not convert HEIC itself."), kept.notice);
  }
  await shot(opens ? "dropped-picture" : error ? "dropped-locked" : "dropped-unsupported");
  await resetCalls();
  await click(".bar button.primary");
  await wait(300);
  const converted = (await calls("convert_file"))[0]?.args;
  check(`refused-drop ${what} dropped on an open CSV leaves the CSV, its delimiter and what Convert sends as they were`,
    kept.file?.includes("data.csv") && kept.face === "ready" && kept.delimiter === ";" && opens === (kept.notice === null) &&
      converted?.input === "/tmp/data.csv" && converted?.dialect?.delimiter === ";",
    JSON.stringify({ kept, converted }));
}

const LONG_NAME = "date_de_naissance_du_titulaire_principal_du_compte";
for (const language of ["en", "ar"]) {
  await openFile({ ...TWO_ROWS, settings: { language }, inspection: { ...TWO_ROWS.inspection,
    columns: [{ name: LONG_NAME, type: "date", arrowType: "Date32" }, TWO_ROWS.inspection.columns[1]] } });
  await elementPresentWhen(".data__col");
  const tall = await atSize(512, 320, async () => {
    await click(".data__col");
    await elementPresentWhen(".typecard[data-open]");
    return evalJs(`(() => {
      const card = document.querySelector(".typecard[data-open]");
      const box = card.getBoundingClientRect();
      const header = card.closest("th").getBoundingClientRect();
      return { name: card.textContent.includes(${JSON.stringify(LONG_NAME)}), wraps: card.scrollWidth <= card.clientWidth,
        clear: box.top >= header.bottom || box.bottom <= header.top, inWindow: box.top >= 0 && box.bottom <= innerHeight };
    })()`);
  });
  check(`cards-and-refusals at 512x320 the type card of a long name stays in the window, holds the name and leaves its header clear in ${language}`,
    tall.name && tall.wraps && tall.clear && tall.inWindow, JSON.stringify(tall));
}

const inArabic = (state) => openFile({ ...state, settings: { language: "ar" } });
await inArabic(TWO_ROWS);
await elementPresentWhen(".data__col");
await checkCardOnShortTable("rtl");
await shot("table-type-card-ar");
await evalJs(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); true`);
await click(".data__caption .data__alltext input");
await elementPresentWhen(".data[data-all-text]");
await click("[data-target-line]");
await elementPresentWhen(".data__line .typecard[data-open]");
const captionCardAr = await captionCardIn();
check("cards-and-refusals in Arabic the caption card opens from the right edge of the caption and clear of it",
  captionCardAr.dir === "rtl" && captionCardAr.whole && captionCardAr.side !== "over" && captionCardAr.start && captionCardAr.source === "محدَّد لهذا الملف",
  JSON.stringify(captionCardAr));
const captionCardNarrow = await atSize(560, 480, captionCardIn);
check("cards-and-refusals a caption card open while the window narrows to 560px stays whole inside the table's column",
  captionCardNarrow.dir === "rtl" && captionCardNarrow.whole && captionCardNarrow.inside, JSON.stringify(captionCardNarrow));
await shot("table-caption-card-ar");

await inArabic(EXCEL_DATE);
await evalJs(`(${TARGET_LIST})((o) => o.dataset.value === "xlsx")`);
await click("button.primary");
await elementPresentWhen(".bar[data-face=failed] [data-read-as-text]");
const refusalAr = await atSize(560, 480, () => evalJs(`(() => {
  const bar = document.querySelector(".bar[data-face=failed]");
  const edge = bar.getBoundingClientRect();
  const spans = [...bar.querySelectorAll("#error-text > span")];
  return {
    dir: getComputedStyle(bar).direction,
    facts: spans.map((e) => e.textContent),
    whole: spans.every((e) => e.scrollWidth <= e.clientWidth + 1 && e.getBoundingClientRect().left >= edge.left - 1 && e.getBoundingClientRect().right <= edge.right + 1),
    marked: document.querySelectorAll(".data td[data-bad]").length,
  };
})()`));
check("cards-and-refusals in Arabic at 560px the Excel date refusal is whole, right to left, and marks its cell",
  refusalAr.dir === "rtl" && refusalAr.facts.length === 2 && refusalAr.facts[0].includes("1899-12-30") && refusalAr.whole && refusalAr.marked === 1,
  JSON.stringify(refusalAr));
const refusalLinesAr = await atSize(560, 480, refusalLines);
check("narrow-windows in Arabic at 560px the refusal's facts start under its heading, and no date breaks over two lines", refusalReadsWell(refusalLinesAr), JSON.stringify(refusalLinesAr));
await evalJs("document.activeElement.blur()");
await wait(150);
await shot("excel-date-refusal-ar");

await inArabic({ pick: ["/tmp/IMG_0412.heic"] });
await elementPresentWhen(".refusal");
const refusalBlockAr = await evalJs(`(() => {
  const block = document.querySelector(".refusal");
  return { dir: getComputedStyle(block).direction, title: block.querySelector("h2").textContent, buttons: block.querySelectorAll("button").length };
})()`);
check("cards-and-refusals in Arabic a known unsupported file gets the refusal block, right to left",
  refusalBlockAr.dir === "rtl" && refusalBlockAr.title.includes("HEIC") && !refusalBlockAr.title.includes("Iqleb doesn") && refusalBlockAr.buttons === 1,
  JSON.stringify(refusalBlockAr));
await shot("refusal-block-ar");

// parquet-target — Parquet must offer Parquet.
await openFile({ inspection: { format: "parquet", columns: [{ name: "a", type: "integer" }] } });
check("parquet-target a Parquet input offers Parquet as a target",
  (await targetOptions()).includes("Parquet"),
  await text());

// language-and-direction, stored-settings — language flips the layout and is remembered.
await resetCalls();
check("SET-1 the Appearance page switches to Arabic and the panel closes on Escape", await chooseFromSettings("العربية"));
await waitUntil(() => evalJs(languageScript("ar")), WAIT_MS, 50, wait);
check("language-and-direction Arabic flips the document to RTL",
  (await evalJs("document.documentElement.getAttribute('dir')")) === "rtl" &&
  (await evalJs("document.documentElement.getAttribute('lang')")) === "ar");
check("language-and-direction the chrome is translated",
  (await text()).includes("حوّل إلى") &&
  (await evalJs(`document.querySelector(".topbar [data-action=settings]")?.getAttribute("aria-label")`)) === "الإعدادات", await text());
check("stored-settings the choice is persisted",
  (await calls("save_settings")).some((c) => c.args?.patch?.language === "ar"),
  JSON.stringify((await calls("save_settings")).map((c) => c.args?.patch)));
await focusControl(".topbar [data-action=help]");
await keyPress("Enter", "Enter", 13, "\r");
await wait(200);
check("basics Help follows the language and the reading direction",
  (await dialogState()).title === "التعليمات" &&
  (await evalJs(`(() => { const p = document.querySelector(".endpanel"); return p ? getComputedStyle(p).direction : null; })()`)) === "rtl" &&
  !(await evalJs(`!!document.querySelector(".endpanel kbd")`)));
{
  const tab = () => evalJs(`[...document.querySelectorAll(".tabs [role=tab]")].findIndex((t) => t === document.activeElement && t.getAttribute("aria-selected") === "true")`);
  const seen = [await tab()];
  for (const [key, code] of [["ArrowLeft", 37], ["ArrowRight", 39]]) {
    await keyPress(key, key, code);
    await wait(100);
    seen.push(await tab());
  }
  check("logo-button in Arabic the left arrow chooses the next Help tab and the right arrow the previous one",
    seen.join() === "0,1,0", seen.join());
}
await shot("help-rtl");
await keyPress("Escape", "Escape", 27);
await wait(200);
{
  const s = await shellBox();
  check("SHELL-2 Arabic mirrors the bar: logo at the right, Close at the left edge",
    !!s.win && !!s.gear && !!s.help && !!s.mark && s.win.left === 0 && s.win.right <= s.gear.left && s.gear.right <= s.help.left && s.help.right < s.mark.right &&
    s.labels.join() === "إغلاق,تكبير,تصغير".split(",").reverse().join(), JSON.stringify(s));
}
}
if (part()) {
await openFile({ settings: { language: "ar" }, inspection: {
  columns: [{ name: "المدينة", type: "string" }, { name: "amount", type: "float" }, { name: "التاريخ", type: "date" }],
  rowCount: 3,
  sample: [["عمّان", "12.50", "2026-09-01"], ["Oslo", "7.25", null], ["القاهرة", "", "2026-09-03"]],
} });
const arTable = await textWhen((s) => s.includes("كل الصفوف"));
check("TBL-8 Arabic mirrors the table, isolates the meta items and pluralizes the counts",
  await evalJs(`(() => {
    const row = document.querySelector(".data .data__row");
    const first = document.querySelector(".data thead th:first-child");
    const last = document.querySelector(".data thead th:last-child");
    const meta = document.querySelector(".meta li");
    return !!row && !!first && !!last && !!meta &&
      getComputedStyle(row).insetInlineStart === "0px" &&
      first.getBoundingClientRect().right > last.getBoundingClientRect().right &&
      getComputedStyle(meta).unicodeBidi === "isolate";
  })()`) &&
  arTable.includes("3 صفوف") && arTable.includes("3 أعمدة"), arTable);
check("TBL-8 left-to-right text in an Arabic table keeps to its column's side",
  await evalJs(`(() => {
    const nearRight = (cell, part) => {
      const inner = cell?.querySelector(part)?.getBoundingClientRect();
      if (!cell || !inner) return null;
      const outer = cell.getBoundingClientRect();
      return outer.right - inner.right < inner.left - outer.left;
    };
    const rows = document.querySelectorAll(".data tbody tr");
    const cells = rows[1]?.querySelectorAll("td");
    const th2 = document.querySelectorAll(".data thead th")[2];
    const c0 = nearRight(cells?.[0], ".data__value");
    const c1 = nearRight(cells?.[1], ".data__value");
    const h2 = nearRight(th2, ".data__name");
    return c0 === true && c1 === false && h2 === false;
  })()`));
await shot("ready-table-ar");

// A third locale uses the same picker and persisted setting, while
// retaining the default left-to-right layout.
await resetCalls();
await chooseFromSettings("Español");
await waitUntil(() => evalJs(languageScript("es")), WAIT_MS, 50, wait);
check("FTR-6 Spanish stays left-to-right",
  (await evalJs("document.documentElement.getAttribute('dir')")) === "ltr" &&
  (await evalJs("document.documentElement.getAttribute('lang')")) === "es");
check("FTR-6 the Spanish chrome is translated", (await text()).includes("Convertir a"), await text());
check("FTR-6 the Spanish choice is persisted",
  (await calls("save_settings")).some((c) => c.args?.patch?.language === "es"),
  JSON.stringify((await calls("save_settings")).map((c) => c.args?.patch)));

// A fourth locale, proving the picker and persistence generalize past
// a single extra entry rather than special-casing "the second locale".
await resetCalls();
await chooseFromSettings("Français");
await waitUntil(() => evalJs(languageScript("fr")), WAIT_MS, 50, wait);
check("FTR-6b French stays left-to-right",
  (await evalJs("document.documentElement.getAttribute('dir')")) === "ltr" &&
  (await evalJs("document.documentElement.getAttribute('lang')")) === "fr");
check("FTR-6b the French chrome is translated", (await text()).includes("Convertir en"), await text());
check("FTR-6b the French choice is persisted",
  (await calls("save_settings")).some((c) => c.args?.patch?.language === "fr"),
  JSON.stringify((await calls("save_settings")).map((c) => c.args?.patch)));

await openFile({ settings: { language: "ar", target: "csv" } });
check("stored-settings stored settings are applied on launch",
  (await evalJs("document.documentElement.getAttribute('dir')")) === "rtl");
await shot("ready-tabular-ar");

await openFile({ fail: { cmd: "inspect_file", error: BOMB } });
shown = await textWhen((s) => s.includes("400 GB"));
check("MTA-5 an engine error's body is composed from its fields, not its message",
  shown.includes("expands to 400 GB when decompressed") &&
  shown.includes("64 MiB") &&
  !shown.includes("ENGINE-ENGLISH-FALLBACK"), shown);
check("MTA-5 the heading is still the one keyed on the error kind",
  shown.includes("File expands too much when opened"), shown);
await shot("error");
await click(".error__dismiss");
await wait(100);
check("basics Dismiss clears the error and hands focus to Choose files",
  await evalJs(`!document.querySelector(".error") && document.activeElement === document.querySelector(".start .primary")`));

await openFile({ settings: { language: "ar" }, fail: { cmd: "inspect_file", error: BOMB } });
shown = await textWhen((s) => s.includes("400 GB"));
check("MTA-5 the same failure is translated end to end in Arabic",
  shown.includes("عند فكّ ضغطه") &&           // the body, not just the heading
  shown.includes("يتمدّد الملف كثيرًا") &&      // the heading
  shown.includes("400 GB") && shown.includes("64 MiB") &&
  !/expands to|safety limit/.test(shown) &&
  !shown.includes("ENGINE-ENGLISH-FALLBACK"), shown);
check("MTA-5 a translated error still lays out right-to-left",
  (await evalJs("document.documentElement.getAttribute('dir')")) === "rtl");

await openFile({ settings: { language: "es" }, fail: { cmd: "inspect_file", error: BOMB } });
shown = await textWhen((s) => s.includes("400 GB"));
check("FTR-6 the same failure is translated end to end in Spanish",
  shown.includes("se expande a 400 GB al descomprimirse") &&
  shown.includes("El archivo se expande demasiado al abrirlo") &&
  shown.includes("400 GB") && shown.includes("64 MiB") &&
  !/expands to|safety limit/.test(shown) &&
  !shown.includes("ENGINE-ENGLISH-FALLBACK"), shown);
check("FTR-6 a Spanish error stays left-to-right",
  (await evalJs("document.documentElement.getAttribute('dir')")) === "ltr" &&
  (await evalJs("document.documentElement.getAttribute('lang')")) === "es");

await openFile({ settings: { language: "fr" }, fail: { cmd: "inspect_file", error: BOMB } });
shown = await textWhen((s) => s.includes("400 GB"));
check("FTR-6b the same failure is translated end to end in French",
  shown.includes("une fois décompressé") &&
  shown.includes("grossit trop à l’ouverture") &&
  shown.includes("400 GB") && shown.includes("64 MiB") &&
  !/expands to|safety limit/.test(shown) &&
  !shown.includes("ENGINE-ENGLISH-FALLBACK"), shown);
check("FTR-6b a French error stays left-to-right",
  (await evalJs("document.documentElement.getAttribute('dir')")) === "ltr" &&
  (await evalJs("document.documentElement.getAttribute('lang')")) === "fr");

await openFile({ settings: { language: "ar" }, fail: { cmd: "inspect_file", error: {
  kind: "internal", message: "the converter crashed on this file",
  fields: { detail: "the converter crashed on this file" },
} } });
shown = await textWhen((s) => s.includes("حدث خطأ ما"));
check("failure-sentences an internal error says what to do next in Arabic, without the host's text",
  shown.includes("حدث خطأ ما") && shown.includes("حاول مرة أخرى") && !shown.includes("crashed"), shown);

await openFile({ settings: { language: "ar" }, fail: { cmd: "inspect_file", error: {
  kind: "decompression-bomb", message: "FALLBACK-WHEN-FIELDS-DRIFT",
  fields: { path: "/tmp/data.csv.gz", expanded: "400 GB" },   // no `limit`
} } });
shown = await textWhen((s) => s.includes("FALLBACK-WHEN-FIELDS-DRIFT"));
check("MTA-5 a missing field falls back to the message instead of showing a placeholder",
  shown.includes("FALLBACK-WHEN-FIELDS-DRIFT") && !shown.includes("{limit}"), shown);

await openFile({ settings: { language: "ar" }, fail: { cmd: "inspect_file", error: {
  kind: "unsupported-conversion", message: "FALLBACK-ON-UNKNOWN-FAMILY",
  fields: { from: "FLAC", to: "Parquet", reason: "cross-family",
            fromFamily: "hologram", toFamily: "tabular" },
} } });
shown = await textWhen((s) => s.includes("FALLBACK-ON-UNKNOWN-FAMILY"));
check("MTA-5 an unknown family tag falls back instead of leaking the raw tag",
  shown.includes("FALLBACK-ON-UNKNOWN-FAMILY") && !shown.includes("hologram"), shown);

for (const language of ["en", "ar"]) {
  await openFile({ settings: { language }, pick: ["/tmp/budget.xlsx"], fail: { cmd: "inspect_file", error: {
    kind: "document-refused", message: "FALLBACK-ON-DOCUMENT-CODE",
    fields: { path: "/tmp/budget.xlsx", code: "encrypted", stage: "workbook-preflight",
              detail: "workbook is password-protected; remove the password and try again", detailTag: "document-encrypted" },
  } } });
  shown = await textWhen((s) => s.includes("budget.xlsx"));
  const beside = await evalJs(`document.querySelector(".status [data-status]").textContent`);
  check(`failure-sentences the status line names the locked workbook instead of saying that all is ready (${language})`, beside.includes("budget.xlsx"), beside);
  check(`locked-workbook a locked workbook is refused without the engine's words, its code or its stage (${language})`,
    shown.includes(language === "ar" ? "ثم افتح تلك النسخة" : "Save a copy without the password, then open that copy.") &&
      !/FALLBACK-ON-DOCUMENT-CODE|workbook-preflight|password-protected;/.test(shown), shown);
  await shot(`locked-workbook${language === "ar" ? "-ar" : ""}`);
}

const LONG_TABLE = {
  pick: ["/tmp/orders.csv"],
  inspection: {
    format: "csv", family: "tabular", rowCount: null, fileBytes: 212000000,
    columns: [{ name: "city", type: "string" }, { name: "ordered", type: "date" }, { name: "total", type: "float" }],
    sample: [["Oslo", "2026-01-04", "18.50"], ["Rome", "2026-01-04", "7.25"], ["Amman", "2026-01-05", "31.00"]],
  },
  splitPlans: {
    rows: { rows: 2500000, values: null, sheetLimit: 200, tooManySheets: false, sheets: [["orders", 1048575], ["orders (2)", 1048575], ["orders (3)", 402850]].map(([name, rows], i) => ({ name, rows, followOn: i > 0 })) },
    city: { rows: 2500000, values: 4, sheetLimit: 200, tooManySheets: false, sheets: [["Oslo", 1048575, false], ["Oslo (2)", 351425, true], ["Rome", 640000, false], ["Amman", 459998, false], ["(blank)", 2, false]].map(([name, rows, followOn]) => ({ name, rows, followOn })) },
    total: { rows: null, values: null, sheetLimit: 200, tooManySheets: true, sheets: [] },
  },
};
for (const language of ["en", "ar"]) {
  const suffix = language === "ar" ? "-ar" : "";
  const settings = { language, target: "xlsx" };
  const said = (words) => words[language];
  const chooseSplit = (value) => evalJs(`(() => {
    const select = document.querySelector(".splitplan select");
    Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(select, ${JSON.stringify(value)});
    select.dispatchEvent(new Event("change", { bubbles: true }));
  })()`);
  const answer = (name) => evalJs(`[...document.querySelectorAll('.bar[data-face="question"] button')].find((button) => button.textContent === ${JSON.stringify(name)})?.click()`);
  await openFile({ ...LONG_TABLE, settings, deferCount: true });
  await resetCalls();
  await click("button.primary");
  shown = await textWhen((s) => s.includes(said({ en: "Counting rows", ar: "جارٍ عدّ الصفوف" })));
  await click('.bar [data-action="cancel"]');
  await elementPresentWhen('.bar[data-face="ready"]');
  check(`rows-question Cancel stops the count and nothing starts (${language})`,
    (await calls("cancel_conversion")).length === 1 && (await calls("convert_file")).length === 0, JSON.stringify(await calls()));

  await openFile({ ...LONG_TABLE, settings });
  await resetCalls();
  await click("button.primary");
  await elementPresentWhen('.bar[data-face="question"]');
  shown = await text();
  check(`rows-question a too-long table is asked about before anything starts (${language})`,
    shown.includes("2,500,000") && shown.includes(said({ en: "Fits on 3 sheets", ar: "تكفيه 3 أوراق" })) &&
    (await calls("convert_file")).length === 0 && !(await evalJs(`!!document.querySelector(".error, .bar__failure")`)), shown);
  await shot(`rows-question${suffix}`);
  await wait(600);
  await answer(said({ en: "Split by a column", ar: "التقسيم حسب عمود" }));
  await elementPresentWhen(".splitplan select");
  check(`rows-question Split by a column puts the focus on the column list and holds Convert (${language})`,
    await evalJs(`document.activeElement === document.querySelector(".splitplan select") && document.querySelector("button.primary").getAttribute("aria-disabled") === "true"`));
  await chooseSplit("column:city");
  await elementPresentWhen(".splitplan table");
  shown = await text();
  check(`rows-question the preview lists each sheet with its rows (${language})`,
    ["Oslo (2)", "351,425", "Amman", "459,998"].every((part) => shown.includes(part)), shown);
  await shot(`split-preview${suffix}`);
  await chooseSplit("column:total");
  await elementPresentWhen(".splitplan__refusal");
  check(`rows-question too many sheets are refused beside the select and hold Convert (${language})`,
    await evalJs(`(() => {
      const select = document.querySelector(".splitplan select");
      return select.getAttribute("aria-describedby").split(" ").includes(document.querySelector(".splitplan__refusal").id) &&
        document.querySelector("button.primary").getAttribute("aria-disabled") === "true";
    })()`));
  await shot(`split-refused${suffix}`);
  await chooseSplit("column:city");
  await elementPresentWhen(".splitplan table");
  await click("button.primary");
  await stateWhen(() => calls("convert_file"), (sent) => sent.length > 0);
  const [split] = await calls("convert_file");
  check(`rows-question the chosen column is sent with the conversion (${language})`,
    JSON.stringify(split?.args?.extras?.split) === JSON.stringify({ by: "column", column: "city" }), JSON.stringify(split));

  await openFile({ ...LONG_TABLE, settings });
  await resetCalls();
  await click("button.primary");
  await elementPresentWhen('.bar[data-face="question"] [data-focus="file"]:focus');
  await keyPress("Enter", "Enter", 13, "\r");
  await stateWhen(() => calls("convert_file"), (sent) => sent.length > 0);
  check(`rows-question Enter on the question continues on more sheets (${language})`,
    JSON.stringify((await calls("convert_file"))[0]?.args?.extras?.split) === JSON.stringify({ by: "rows" }), JSON.stringify(await calls()));
}

await openFile({ pick: ["/tmp/notes.xyz"] });
shown = await textWhen((s) => s.includes("notes.xyz"));
check("MTA-5 the pre-command unsupported-extension refusal renders in English",
  shown.includes("unrecognized extension") && shown.includes("notes.xyz"), shown);
await chooseFromSettings("العربية");
shown = await textWhen((s) => s.includes("امتداد غير معروف"));
check("MTA-5 an error already on screen re-translates when the language changes",
  shown.includes("امتداد غير معروف") && shown.includes("notes.xyz") &&
  !shown.includes("unrecognized extension"), shown);

await openFile({ pick: ["/tmp/notes.docx"], inspection: {
  format: "docx", family: "document", columns: [], rowCount: null, sample: [],
  sheetNames: [], looksNonTabular: false, notes: [], image: null, pdf: null,
  document: {
    sections: 1, paragraphs: 2, runs: 3, headings: 1, tables: 1, images: 1,
    hyperlinks: 1, headerParagraphs: 1, footerParagraphs: 1, characters: 42,
    textPreview: "Heading\nBody", diagnostics: [],
  },
  previewBlocks: [
    { kind: "heading", level: 1, page: null, text: "Quarterly notes" },
    { kind: "paragraph", level: null, page: null, text: "Sales rose in every region." },
    { kind: "listItem", level: 1, page: null, text: "North" },
    { kind: "listItem", level: 2, page: null, text: "Oslo" },
    { kind: "tableRow", level: null, page: null, text: "Quarter\tTotal" },
    { kind: "tableRow", level: null, page: null, text: "Q1\t12" },
  ],
} });
shown = await textWhen((s) => s.includes("Quarterly notes"));
check("docx-preview DOCX renders its text preview with its plain-text target and no summary figures",
  shown.includes("DOCX") && shown.includes("Sales rose in every region.") &&
  !shown.includes("Document summary") && !shown.includes("Sections") &&
  shown.includes("Convert to") && (await targetOptions()).includes("Plain text"), shown);
check("basics a Word document reads as headings, paragraphs, lists and tables in one focusable region",
  await evalJs(`(() => {
    const region = document.querySelector('.document-preview[aria-label="Text preview"]');
    return !!region && region.tabIndex === 0 &&
      region.querySelector("h3.reading__h--1")?.textContent === "Quarterly notes" &&
      [...region.querySelectorAll("li")].map((item) => item.dataset.level).join() === "1,2" &&
      [...region.querySelectorAll("tr")].map((row) => row.cells.length).join() === "2,2" &&
      !region.querySelector("h2");
  })()`));
await shot("ready-docx");
const smallText = await atSize(560, 480, () => evalJs(`(() => {
  const view = document.querySelector(".document-preview");
  return { scrolls: view.scrollHeight > view.clientHeight, cut: [...view.children].filter((block) => block.scrollHeight > block.clientHeight).map((block) => block.className) };
})()`));
check("layout-details in a small window a text scrolls and none of its blocks is cut", smallText.scrolls && smallText.cut.length === 0, JSON.stringify(smallText));

const diagnosticOf = (action, construct) => ({
  code: "unsupported-content", severity: "warning",
  location: { packagePart: null, page: null, slide: null, object: null },
  construct, action, fidelityImpact: "minor", message: construct + " changed.",
});
await openFile({ pick: ["/tmp/busy.docx"], inspection: {
  format: "docx", family: "document", columns: [], rowCount: null, sample: [],
  sheetNames: [], looksNonTabular: false, notes: [], image: null, pdf: null,
  document: {
    sections: 1, paragraphs: 2, runs: 3, headings: 1, tables: 1, images: 1,
    hyperlinks: 1, headerParagraphs: 1, footerParagraphs: 1, characters: 42,
    textPreview: "Heading\nBody",
    diagnostics: [diagnosticOf("refused", "macro"), diagnosticOf("omitted", "comment"),
      diagnosticOf("substituted", "font"), diagnosticOf("normalized", "list")],
  },
} });
await elementPresentWhen(".bar .ntoken");
const noticeCounts = async () => evalJs(`(() => ({
  shown: document.querySelectorAll(".bar .ntoken .ntoken__title").length,
  more: document.querySelector(".bar .ntoken__more")?.textContent ?? null,
  count: document.querySelector(".bar .ntoken").dataset.count,
  rows: document.querySelectorAll(".npop__list > li").length,
  boxes: document.querySelectorAll(".notice").length,
}))()`);
const before = await noticeCounts();
await click(".bar .ntoken");
await wait(100);
const after = await noticeCounts();
await click(".bar .ntoken");
check("notice-token the token shows one title and a count until Before you convert lists every notice",
  before.shown === 1 && before.more === "+3" && before.count === "4" && before.rows === 0 && before.boxes === 0 &&
  after.rows === 4 && after.boxes === 0,
  JSON.stringify({ before, after }));

{
  const reasons = [["docx-footnote-reference-missing"], ["docx-endnote-reference-missing"], ["epub-math-omitted", { count: 2 }], ["epub-svg-omitted", { count: 2 }],
    ["markdown-raw-html"], ["markup-block-flattened", { construct: "line block", count: 2 }], ["markup-source-kept", { construct: "math", count: 2 }]];
  const readsFromTheRight = (selector) => evalJs(`[...document.querySelectorAll(${JSON.stringify(selector)})].map((el) => {
    const range = document.createRange();
    range.setStart(el.firstChild, 0);
    range.setEnd(el.firstChild, 2);
    const line = el.closest("div, p").getBoundingClientRect(), lead = range.getBoundingClientRect();
    return { text: el.textContent.slice(0, 24), dir: getComputedStyle(el).direction, first: line.right - lead.right < line.width / 2 };
  })`);
  await openFile({
    pick: ["/tmp/references.docx"], settings: { language: "ar", target: "markdown" },
    inspection: {
      format: "docx", family: "document", columns: [], rowCount: null, sample: [], sheetNames: [], looksNonTabular: false, notes: [], image: null, pdf: null,
      document: {
        sections: 1, paragraphs: 2, runs: 3, headings: 1, tables: 0, images: 0, hyperlinks: 0, headerParagraphs: 0, footerParagraphs: 0, characters: 42, textPreview: "Heading\nBody",
        diagnostics: reasons.map(([id, params = {}]) => ({ ...diagnosticOf("omitted", id), reason: { id, params } })),
      },
    },
    outcome: { rows: 0, inputBytes: 48213, outputBytes: 1024, outputPath: "/tmp/references.md", noteDetails: [{ kind: "emptyTableColumnsNotStored", key: null, columns: ["a"], count: null }] },
  });
  await click(".bar .ntoken");
  await elementPresentWhen(".npop__list");
  const listed = await readsFromTheRight(".npop__list > li > div > span[dir]");
  await shot("notices-latin-first-ar");
  await click(".bar .ntoken");
  await click(".bar .primary");
  await elementPresentWhen(".nline__detail");
  const changed = await readsFromTheRight(".nline__detail");
  check("arabic-notices in ar a notice sentence that starts with a Latin word is drawn right to left, before and after the conversion",
    listed.length === reasons.length && changed.length === 1 && [...listed, ...changed].every((line) => line.dir === "rtl" && line.first), JSON.stringify({ listed, changed }));
}

const PDF_INSPECTION = {
  format: "pdf", family: "document", columns: [], rowCount: null, sample: [],
  sheetNames: [], looksNonTabular: false, image: null, document: null,
  notes: ["Bounded semantic PDF inspection; conversion produces reflowed, editable Word content rather than a pixel-identical rendering."],
  noteDetails: [{ kind: "documentScope", key: null, columns: [], count: null }],
  pdf: {
    pages: 2, positionedText: 4, tables: 1, images: 1, imageFallbackPages: 1,
    textPreview: "Editable PDF text", diagnostics: [],
  },
  previewBlocks: [
    { kind: "paragraph", level: null, page: 1, text: "Editable PDF text" },
    { kind: "imagePage", level: null, page: 2, text: "" },
  ],
};
await openFile({
  pick: ["/tmp/report.pdf"],
  inspection: PDF_INSPECTION,
  settings: { target: "docx" },
  outcome: {
    rows: 0, inputBytes: 120, outputBytes: 240, outputPath: "/tmp/report.docx",
    document: {
      pages: 2, fallbackPages: 1, fidelity: "reflowed-editable",
      diagnostics: [{
        code: "fidelity-loss", severity: "warning",
        location: { packagePart: null, page: null, slide: null, object: null },
        construct: "PDF fixed-page geometry", action: "flattened",
        fidelityImpact: "partial-content", message: "Geometry was reflowed.",
      }],
    },
  },
});
await textWhen((s) => s.includes("1 page stays a picture"));
await click(".bar .ntoken");
shown = await textWhen((s) => s.includes("Word output is editable, not identical"));
check("DOC-QA-1a PDF offers DOCX with the explicit reflowed-fidelity warning",
  !shown.includes("PDF semantic summary") && shown.includes("Editable PDF text") &&
  shown.includes("2 pages") && shown.includes("DOCX") && shown.includes("1 page stays a picture"), shown);
check("basics the engine's document scope disclaimer stays out of the desktop",
  !shown.includes("Bounded semantic") && !(await evalJs(`!!document.querySelector(".panel > .facts")`)), shown);
check("basics the PDF reading view labels its pages and names the scanned one",
  await evalJs(`(() => [...document.querySelectorAll(".document-preview .reading__page, .document-preview .reading__scanned")]
    .map((line) => line.textContent).join("|"))()`) === "Page 1|Page 2 is a scanned imageStays a picture");
check("notice-token target consequences sit in the token beside Convert and describe it",
  await evalJs(`(() => {
    const convert = document.querySelector(".bar .primary");
    const id = convert?.getAttribute("aria-describedby");
    const token = id ? document.getElementById(id) : null;
    return !!token && token.matches(".bar .ntoken[data-tone=loss]") && !document.querySelector(".notice") &&
      document.querySelectorAll(".npop__list > li").length === 2 && document.querySelectorAll(".npop__list > li[data-tone=loss]").length === 1;
  })()`));
await click(".bar .ntoken");
await shot("ready-pdf");
await resetCalls();
await click("button.primary");
shown = await textWhen((s) => s.includes("Show in folder"));
const pdfConverted = (await calls("convert_file"))[0];
check("DOC-QA-1a PDF conversion sends the DOCX target and operation id",
  pdfConverted?.args?.to === "docx" &&
  /^gui-/.test(pdfConverted?.args?.operationId || "") &&
  shown.includes("report.docx"),
  JSON.stringify(await calls()));
check("notice-token Done repeats the loss as one past-tense line and draws no boxes",
  await evalJs(`!document.querySelector(".filestage .notice") &&
    !document.querySelector(".bar [role=note] button") &&
    document.querySelector(".bar > :first-child").matches("[role=note][aria-label='What changed']") &&
    document.querySelector(".bar [role=note]").textContent === "Changed: 1 page was written as a pictureScanned: its text can’t be edited or searched."`) &&
  !shown.includes("Geometry was reflowed"), shown);
await shot("done");

for (const [language, title, body, written] of [
  ["en", "Page 2 left out", "Scanned: it has no text to read. Word keeps it as a picture.", "1 of 2 pages written"],
  ["ar", "تُركت الصفحة \u20682\u2069", "ممسوحة ضوئيًا: لا نص فيها يمكن قراءته. يُبقيها Word صورةً.", "كُتبت 1 من صفحتين"],
]) {
  const scan = (action, reason) => ({
    code: "unsupported-content", severity: "warning", location: { packagePart: null, page: 2, slide: null, object: null },
    construct: "image-only PDF page", action, fidelityImpact: "partial-content", message: "ENGLISH-ENGINE-NOTE", reason,
  });
  await openFile({
    pick: ["/tmp/report.pdf"],
    inspection: {
      ...PDF_INSPECTION,
      pdf: { ...PDF_INSPECTION.pdf, diagnostics: [scan("rasterized", { id: "pdf-image-only-page-preserved", params: { count: 1, page: 2 } })] },
    },
    settings: { target: "markdown", language },
    planned: [{ path: "/tmp/report.md", replaces: false, renamed: false }],
    outcome: {
      rows: 0, inputBytes: 120, outputBytes: 80, outputPath: "/tmp/report.md",
      document: {
        pages: 2, fallbackPages: 1, fidelity: "markdown-semantic-editable",
        diagnostics: [scan("omitted", { id: "pdf-image-only-page-omitted", params: { count: 1, pages: "2" } })],
      },
    },
  });
  await elementPresentWhen(".bar .ntoken");
  const before = await evalJs(`document.querySelector(".bar .ntoken__title").textContent`);
  await click("button.primary");
  const page = await textWhen((s) => s.includes("report.md"));
  const changed = await evalJs(`[...document.querySelectorAll(".bar .nline__row")].map((line) => [line.dataset.tone, line.querySelector(".nline__title").textContent, line.querySelector(".nline__detail").textContent])`);
  const counted = await evalJs(`document.querySelector("[data-written]").textContent`);
  check(`narrow-windows a scanned page that Markdown leaves out is said to be left out, once, before and after the conversion, and not counted as written (${language})`,
    before === title && counted === written && JSON.stringify(changed) === JSON.stringify([["loss", title, body]]) && !page.includes("ENGLISH-ENGINE-NOTE"), JSON.stringify({ before, changed, counted }) + page);
  await shot(`scanned-left-out-${language}`);
  const readBack = await startsAtName([".reading__page", ".data__caption > span"]);
  check(`layout-details the text of a finished file and its caption start at the file name (${language})`, readBack === "0,0", readBack);
}

for (const [language, title] of [["en", "2 columns lost their labels"], ["ar", "فقد عمودان تسمياتهما"]]) {
  await openFile({
    pick: ["/tmp/survey.dta"],
    inspection: {
      format: "stata",
      columns: [{ name: "id", type: "integer" }, { name: "sex", type: "integer" }, { name: "grade", type: "integer" }],
      sample: [["1", "1", "3"], ["2", "2", "5"]],
    },
    settings: { target: "xlsx", language },
    planned: [{ path: "/tmp/survey.xlsx", replaces: false, renamed: false }],
    outcome: {
      rows: 2, inputBytes: 2900, outputBytes: 5400, outputPath: "/tmp/survey.xlsx",
      notes: ["ENGLISH-ENGINE-NOTE"],
      noteDetails: [{ kind: "labelsLeftOut", key: null, columns: ["sex", "grade"], count: 2 }],
    },
  });
  await click("button.primary");
  const page = await textWhen((s) => s.includes("survey.xlsx"));
  const changed = await evalJs(`[...document.querySelectorAll(".bar .nline__title")].map((line) => line.textContent)`);
  check(`lost-labels labels that the target cannot hold are said once, in the app's words (${language})`,
    JSON.stringify(changed) === JSON.stringify([title]) && !page.includes("ENGLISH-ENGINE-NOTE"), JSON.stringify(changed) + page);
  await shot(`lost-labels-${language}`);
}

for (const [label, settings] of [["dark", { theme: "dark" }], ["light", { theme: "light" }], ["English", {}], ["Arabic", { language: "ar" }]]) {
  await openFile({ pick: ["/tmp/report.pdf"], inspection: PDF_INSPECTION, settings: { target: "docx", ...settings } });
  await elementPresentWhen(".bar .ntoken");
  const token = await evalJs(`(async () => {
    const pause = () => new Promise((r) => setTimeout(r, 80));
    const token = document.querySelector(".bar .ntoken");
    const bar = document.querySelector(".bar");
    token.focus();
    token.click();
    await pause();
    const dialog = document.querySelector(".npop[role=dialog]");
    const box = dialog?.getBoundingClientRect();
    const result = {
      theme: document.documentElement.getAttribute("data-theme"),
      dir: getComputedStyle(bar).direction,
      count: token.dataset.count,
      tone: token.dataset.tone,
      chip: token.querySelector(".ntoken__more")?.textContent,
      expanded: token.getAttribute("aria-expanded"),
      focused: document.activeElement === dialog,
      dismissable: !!dialog?.hasAttribute("data-dismissable"),
      rows: dialog?.querySelectorAll(".npop__list > li").length,
      edge: box ? Math.round(box.bottom - bar.getBoundingClientRect().top - bar.clientTop) : null,
      inside: !!box && box.left >= 0 && box.right <= innerWidth && box.top >= 0,
      mark: getComputedStyle(token.querySelector(".icon")).backgroundColor,
      ink: getComputedStyle(token).color,
      surface: dialog ? getComputedStyle(dialog).backgroundColor : null,
      page: getComputedStyle(document.body).backgroundColor,
    };
    document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await pause();
    return { ...result, closed: !document.querySelector(".npop"), returned: document.activeElement === token };
  })()`);
  check(`notice-token ${label}: the notice token counts two notices, opens Before you convert on the bar's top edge, and Escape hands focus back`,
    token.count === "2" && token.tone === "loss" && token.chip === "+1" && token.expanded === "true" && token.focused &&
    token.dismissable && token.rows === 2 && token.edge === 6 && token.inside && token.closed && token.returned &&
    token.mark !== token.ink && token.surface !== token.page &&
    token.theme === (settings.theme ?? null) && token.dir === (label === "Arabic" ? "rtl" : "ltr"),
    JSON.stringify(token));
  if (!settings.theme) await shot(label === "Arabic" ? "notice-token-ar" : "notice-token");
}
{
  await openFile({ pick: ["/tmp/report.pdf"], inspection: PDF_INSPECTION, settings: { target: "docx" } });
  await elementPresentWhen(".bar .ntoken");
  const narrow = await atSize(560, 480, () => evalJs(`(async () => {
    const edge = (selector) => document.querySelector(selector).getBoundingClientRect();
    const middle = (selector) => Math.round(edge(selector).top + edge(selector).height / 2);
    const token = document.querySelector(".bar .ntoken");
    token.click();
    await new Promise((r) => setTimeout(r, 80));
    const dialog = document.querySelector(".npop")?.getBoundingClientRect();
    const result = {
      level: Math.abs(middle(".bar .ntoken") - middle(".bar button.primary")) <= 2,
      title: Math.round(edge(".bar .ntoken__title").width),
      count: document.querySelector(".bar .ntoken__more").scrollWidth <= document.querySelector(".bar .ntoken__more").clientWidth,
      convert: edge(".bar button.primary").right <= edge(".bar").right,
      tokenInside: edge(".bar .ntoken").left >= 0 && edge(".bar .ntoken").right <= innerWidth,
      insets: dialog ? [Math.round(dialog.left - edge(".bar").left), Math.round(edge(".bar").right - dialog.right)] : null,
      inside: !!dialog && dialog.left >= 0 && dialog.right <= innerWidth,
      scroll: document.querySelector("main").scrollWidth <= document.querySelector("main").clientWidth,
    };
    token.click();
    return result;
  })()`));
  check("width-handles at 560px the token keeps its count and 72px of title level with a whole Convert, and Before you convert spans the bar",
    narrow.level && narrow.title >= 72 && narrow.count && narrow.convert && narrow.tokenInside && narrow.inside &&
      narrow.insets?.join() === "16,16" && narrow.scroll, JSON.stringify(narrow));
  const besideRoom = `(() => {
    const [title, token, room] = [".ntoken__title", ".ntoken", ".bar__row:has(.ntoken) > .bar__grow"].map((part) => document.querySelector(".bar " + part));
    const [line, free] = [token, room].map((part) => part.getBoundingClientRect());
    return title.scrollWidth > title.clientWidth && free.top >= line.top && free.bottom <= line.bottom ? Math.round(free.width) : 0;
  })()`;
  for (const [language, inspect] of [["en", false], ["en", true], ["fr", false]]) {
    await openFile({ pick: ["/tmp/report.pdf"], inspection: PDF_INSPECTION, settings: { target: "docx", language } });
    await elementPresentWhen(".bar .ntoken");
    if (inspect) await click(".filehead__inspect");
    const left = [];
    for (const width of [560, 640, 1024, 1280]) left.push(await atSize(width, 800, () => evalJs(besideRoom)));
    check(`layout-details the notice beside Convert is cut only when its row has no room left (${language}${inspect ? ", beside Inspect" : ""})`, left.every((px) => px <= 2), left.join());
  }
  for (const language of ["en", "es", "fr"]) {
    await openFile({ pick: ["/tmp/logo.png"], settings: { target: "jpg", language }, inspection: { format: "png", family: "image", columns: [], rowCount: null, sample: [], image: { width: 800, height: 600, colorType: "RGBA8", frames: 1, transparent: true } } });
    await elementPresentWhen(".bar .ntoken");
    const lost = [];
    for (const width of [680, 700, 720, 760, 800]) lost.push(await atSize(width, 480, () => evalJs(`(() => {
      const [title, plan, first, mark, arrow] = [".ntoken__title", ".plan:has(.planline)", ".planline__part > bdi", ".planline__more", ".planline > .icon"].map((part) => document.querySelector(".bar " + part));
      return {
        lost: plan.clientWidth > 48 ? title.scrollWidth - title.clientWidth : 0,
        whole: first.scrollWidth <= first.clientWidth,
        marked: !!mark && getComputedStyle(mark).visibility === "visible",
        gap: Math.round(arrow.getBoundingClientRect().left - first.getBoundingClientRect().right),
      };
    })()`)));
    check(`layout-details the settings line gives way before a word of the notice beside Convert is lost (${language})`, lost.every((at) => at.lost === 0), JSON.stringify(lost));
    check(`layout-details a settings line that shows its first part whole says with … that more follows, right behind it (${language})`,
      lost.some((at) => at.whole) && lost.every((at) => !at.whole || (at.marked && at.gap <= 40)), JSON.stringify(lost));
  }
  await openFile({ pick: ["/tmp/logo.png"], settings: { target: "jpg" }, inspection: { format: "png", family: "image", columns: [], rowCount: null, sample: [], image: { width: 800, height: 600, colorType: "RGBA8", frames: 1, transparent: true } }, fail: { cmd: "convert_file", error: { kind: "io", message: "m", fields: { path: "/tmp/logo.jpg", detail: "Permission denied (os error 13)", detailTag: "foreign" } } } });
  await click(".bar .primary");
  await elementPresentWhen(".bar__failure");
  const failedRows = [];
  for (const width of [560, 640, 700, 1024, 1280]) failedRows.push(await atSize(width, 480, () => evalJs(`(() => {
    const [title, token, retry, failure, row] = [".ntoken__title", ".ntoken", ".bar__acts button:not(.ntoken)", ".bar__failure", ".bar__row"].map((part) => document.querySelector(".bar " + part));
    const [said, beside, whole, room] = [token, retry, failure, row].map((part) => part.getBoundingClientRect());
    return { cut: title.scrollWidth - title.clientWidth, apart: Math.round(beside.left - said.right), level: Math.abs(said.top + said.height / 2 - beside.top - beside.height / 2) < 2, alone: whole.bottom <= said.top + 1 ? Math.round(room.right - whole.right) : 0 };
  })()`)));
  check("layout-details a failed conversion keeps its notice whole beside its buttons and gives its sentence the rest of the row",
    failedRows.every((at) => at.cut === 0 && at.level && at.apart <= 16 && at.alone <= 24), JSON.stringify(failedRows));
}
{
  const paintedOver = (popover) => evalJs(`(() => {
    const layer = document.querySelector(${JSON.stringify(popover)});
    const { left, right, top, bottom } = layer.getBoundingClientRect();
    const table = document.querySelector(".data__frame").getBoundingClientRect();
    const over = new Set();
    for (let y = top + 4; y < bottom - 2; y += 6) for (let x = left + 4; x < right - 2; x += 6) {
      const seen = document.elementFromPoint(x, y);
      if (!layer.contains(seen)) over.add(seen.className);
    }
    return { crosses: left < table.right && right > table.left && top < table.bottom && bottom > table.top, over: [...over] };
  })()`);
  const names = ["a", "b", "c", "d", "e", "f", "g", "h"];
  for (const language of ["en", "ar"]) {
    await openFile({ settings: { language }, inspection: {
      columns: names.map((name) => ({ name, type: "integer" })), sample: [names.map(() => "1"), names.map(() => "2")], suggestedDelimiter: ";",
      noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }],
      textReading: { delimiter: ",", delimiterSource: "default", encoding: "Windows-1256", encodingSource: "detected" },
    } });
    const seen = await atSize(400, 560, async () => {
      await elementPresentWhen(".data__frame[data-more-end]:not([data-more-below])");
      await evalJs(`(() => {
        const fades = new CSSStyleSheet();
        fades.replaceSync(".data__frame::before, .data__frame::after { pointer-events: auto; }");
        document.adoptedStyleSheets.push(fades);
        return document.adoptedStyleSheets.length;
      })()`);
      const states = {};
      for (const [opener, popover] of [[".ntoken", ".npop"], [".planline", ".adjust"], [".targetlist__button", ".targetlist__list"]]) {
        await click(opener);
        await elementPresentWhen(popover);
        await wait(200);
        states[popover] = await paintedOver(popover);
        await click(".data__col");
        await elementPresentWhen(".typecard[data-open]");
        states[`${popover} with a type card open`] = await paintedOver(popover);
        await click(".data__col");
        await click(opener);
        await waitUntil(() => evalJs(`!document.querySelector(${JSON.stringify(popover)})`), WAIT_MS, 50, wait);
      }
      return states;
    });
    for (const [state, { crosses, over }] of Object.entries(seen)) {
      check(`bar-popovers at 400 px no part of the table is drawn over ${state} in ${language}`, crosses && over.length === 0, JSON.stringify(seen[state]));
    }
  }
}
for (const language of ["en", "ar", "es", "fr"]) {
  await openFile({ settings: { language }, inspection: { noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }] } });
  for (const [width, height, terminal] of [[512, 320, false], [1024, 640, true], [560, 480, true]]) {
    if (terminal && !(await evalJs(`!!document.querySelector(".term")`))) {
      await click(".status__toggle");
      await elementPresentWhen(".term");
      await wait(400);
    }
    const tops = await atSize(width, height, async () => {
      const seen = {};
      for (const [opener, popover, first] of [[".ntoken", ".npop", "h2"], [".planline", ".adjust", "h2"], [".targetlist__button", ".targetlist__list", "[role=option]"]]) {
        const press = () => evalJs(`document.querySelector(${JSON.stringify(opener)}).click(); true`);
        if (await evalJs(`getComputedStyle(document.querySelector(${JSON.stringify(opener)})).display === "none"`)) continue;
        await press();
        await elementPresentWhen(popover);
        await wait(200);
        seen[popover] = await evalJs(`(() => {
          document.querySelector("${popover}").scrollTop = 0;
          const head = document.querySelector("${popover} ${first}"), box = head.getBoundingClientRect();
          return box.top >= document.querySelector("main.app").getBoundingClientRect().top && head.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));
        })()`);
        await press();
      }
      return seen;
    });
    check(`narrow-windows at ${width}x${height}${terminal ? " over the open terminal" : ""} the tops of Before you convert, Adjust and the target list are in view in ${language}`,
      Object.values(tops).every(Boolean) && tops[".targetlist__list"], JSON.stringify(tops));
  }
}

await openFile({
  pick: ["/tmp/cancel.pdf"], inspection: PDF_INSPECTION, deferConvert: true,
});
await click("button.primary");
shown = await textWhen((s) => s.includes("Reading and checking the PDF"));
check("DOC-QA-1a an active PDF conversion exposes cancellation",
  shown.includes("Cancel"), shown);
const activePdf = (await calls("convert_file"))[0];
await click("[data-action=cancel]");
await wait(200);
const cancelledPdf = (await calls("cancel_conversion"))[0];
check("DOC-QA-1a cancellation targets the active PDF operation",
  cancelledPdf?.args?.operationId === activePdf?.args?.operationId,
  JSON.stringify(await calls()));

await openFile({ pick: ["/tmp/orders.csv"], deferConvert: true });
await click("button.primary");
shown = await textWhen((s) => s.includes("Cancel"));
check("cancel-button an active tabular conversion exposes cancellation",
  shown.includes("Cancel"), shown);
check("the theme checks leave no stored theme, so the later dark screenshots follow the dark scheme",
  !(await evalJs(`document.documentElement.hasAttribute("data-theme")`)));
await shot("converting");
const activeTabular = (await calls("convert_file"))[0];
await click("[data-action=cancel]");
await wait(200);
const cancelledTabular = (await calls("cancel_conversion"))[0];
check("cancel-button cancellation targets the active tabular operation",
  cancelledTabular?.args?.operationId === activeTabular?.args?.operationId &&
  /^gui-/.test(activeTabular?.args?.operationId || ""),
  JSON.stringify(await calls()));
await openFile({ pick: ["/tmp/orders.csv"], fail: { cmd: "convert_file", error: { kind: "cancelled", message: "cancelled", fields: {} } } });
await click("button.primary");
await elementPresentWhen(".bar[data-face=stopped]");
check("basics a cancelled conversion reads as the stopped face, not an error",
  await evalJs(`!!document.querySelector(".panel .bar[data-face=stopped]") && !document.querySelector(".error") && !document.querySelector("[role=alert]")`),
  await text());
await shot("stopped");
for (const language of ["en", "ar", "es", "fr"]) {
  await openFile({ settings: { language }, pick: ["/tmp/orders.csv"], fail: { cmd: "convert_file", error: { kind: "cancelled", message: "cancelled", fields: {} } } });
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=stopped]");
  const widths = [];
  for (let width = 480; width <= 760; width += 20) widths.push({ width, rows: await atSize(width, 480, barButtons) });
  check(`narrow-windows Convert again stays at the end of the bar when its row wraps (${language})`,
    widths.every(({ rows }) => buttonsAtTheEnd(rows)), JSON.stringify(widths.filter(({ rows }) => !buttonsAtTheEnd(rows))));
}

await openFile({ pick: ["/tmp/orders.csv"], fail: { cmd: "convert_file", error: { kind: "write-failed", message: "x", fields: { path: "/tmp/orders.parquet" } } } });
await click("button.primary");
await elementPresentWhen(".bar[data-face=failed]");
check("stage-states a failed conversion shows the failed face with its promise and a way back",
  await evalJs(`(() => {
    const bar = document.querySelector(".bar[data-face=failed]");
    return !!bar && !!bar.querySelector("[role=alert] strong") && bar.textContent.includes("No new file was saved") &&
      [...bar.querySelectorAll("button")].map((b) => b.textContent).join() === "Try again,Dismiss";
  })()`), await text());
await shot("failed");
}
if (part()) {
{
  await openFile({ pick: ["/tmp/orders.csv"], deferConvert: true });
  await evalJs(LISTEN);
  const figures = [];
  for (const [run, button] of ["button.primary", "[data-action=convertAgain]"].entries()) {
    await click(button);
    const { operationId } = (await stateWhen(() => calls("convert_file"), (runs) => runs.length > run))[run].args;
    for (const percent of [10, 26, 49, 51, 80, 100]) {
      await evalJs(`window.__emit("convert-progress", ${JSON.stringify({ operationId, rows: 1, percent })}); true`);
      figures.push(await stateWhen(() => evalJs(`document.querySelector(".bar__figures").textContent.split(" · ")[0]`), (shown) => shown === `${percent}%`));
    }
    await evalJs(`window.__finishConvert({ rows: 2, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/orders.parquet", durationMs: 1200 }); true`);
    await elementPresentWhen(".bar[data-face=done]");
  }
  const heard = await heardAfter("section.filestage[data-readback]");
  const once = ["Converting orders.csv", "25%", "50%", "75%", "Converted orders.csv to Parquet."];
  check("announcements a file's run and a second run like it are each said once: the start, three steps and the end",
    heard.join("|") === [...once, ...once].join("|") && figures.join() === "10%,26%,49%,51%,80%,100%,10%,26%,49%,51%,80%,100%", JSON.stringify({ heard, figures }));
  const drop = (path) => evalJs(`window.__emit("tauri://drag-drop", { paths: ["${path}"], position: { x: 1, y: 1 } }); true`);
  await load({ inspectMs: 100 });
  await focusControl("[data-action=settings]");
  await evalJs(LISTEN);
  await drop("/tmp/orders.csv");
  const dropped = await heardAfter(".bar[data-face=ready]");
  check("pointer-and-tooltips a dropped file is said by its name, and the focus stays on the button that has it",
    dropped.at(-1) === "Opened orders.csv" && await evalJs(`document.activeElement.dataset.action === "settings"`), JSON.stringify(dropped));
  await load({ inspectMs: 100, settings: { routes: {} }, inspection: { format: "xlsx", sheetNames: ["S1"] } });
  await drop("/tmp/book.xlsx");
  await elementPresentWhen(".bar[data-face=ready]");
  await evalJs(`window.__SEED__.inspection = { format: "csv" }; true`);
  await evalJs(LISTEN);
  await drop("/tmp/orders.csv");
  await stateWhen(() => calls("inspect_file"), (reads) => reads.length === 3);
  const reread = await heardAfter(".bar[data-face=ready]");
  check("pointer-and-tooltips a CSV that follows a workbook is said by its name, although the app reads it again at once for the format it proposes",
    reread.includes("Opened orders.csv") && reread.at(-1) === "Column types are guessed again. Excel gets number and date cells.", JSON.stringify(reread));
  const alertText = () => evalJs(`document.querySelector("[role=alert]")?.textContent`);
  await openFile({ pick: ["/tmp/orders.csv"], fail: { cmd: "convert_file", afterMs: 100, error: { kind: "write-failed", message: "x", fields: { path: "/tmp/orders.parquet" } } } });
  await evalJs(LISTEN);
  await click("button.primary");
  const failure = await heardAfter(".bar[data-face=failed]");
  check("announcements a failed conversion is said once, by the alert on the bar",
    failure.join("|") === `Converting orders.csv|${await alertText()}`, JSON.stringify(failure));
  await load({ pick: ["/tmp/locked.csv"], fail: { cmd: "inspect_file", afterMs: 100, error: { kind: "read-failed", message: "x", fields: { path: "/tmp/locked.csv", detail: "in use" } } } });
  await evalJs(LISTEN);
  await click(".start .primary");
  const unread = await heardAfter(".app > .error");
  check("announcements a failed read is said once, by the alert of the error box",
    unread.join("|") === `Reading locked.csv…|${await alertText()}`, JSON.stringify(unread));
}

{
  const PROOF = {
    pick: ["/tmp/orders.csv"],
    outcome: { rows: 2, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/orders.parquet", verification: "counts", durationMs: 1200 },
  };
  const READ_BACK = { format: "parquet", columns: [{ name: "town", type: "string" }], sample: [["Homs"], ["Aleppo"]], fileBytes: 50 };
  await openFile({ ...PROOF, readBack: READ_BACK });
  await click("button.primary");
  await elementPresentWhen("section.filestage[data-readback=file]");
  const proof = await evalJs(`(() => {
    const row = document.querySelector(".bar[data-face=done] .bar__proof");
    const region = document.querySelector(".data__scroll");
    return {
      level: row?.getAttribute("data-proof"),
      parts: [...(row?.querySelectorAll(":scope > span") ?? [])].map((e) => e.textContent),
      region: region?.getAttribute("aria-label"),
      caption: document.querySelector(".data__caption")?.textContent,
      head: document.querySelector(".filehead")?.textContent,
      cells: [...document.querySelectorAll(".data__value")].map((e) => e.textContent),
      list: !!document.querySelector(".bar__checks"),
    };
  })()`);
  check("PROOF-1 the done face states the rows written, the check and the unchanged original",
    proof.level === "counts" && JSON.stringify(proof.parts) === JSON.stringify(["All 2 rows written",
      "rows and columns checked by reading the file back", "the original is unchanged"]) && proof.list === false,
    JSON.stringify(proof));
  check("PROOF-2 the preview is the result read back from the file, with its facts in the header",
    proof.region === "First rows of orders.parquet, read back from the file" &&
      proof.caption === "First 2 rows, read back from the file" && JSON.stringify(proof.cells) === '["Homs","Aleppo"]' &&
      Boolean(proof.head?.includes("from orders.csv, 100 B") && proof.head?.includes("50 B")),
    JSON.stringify(proof));
  await shot("done-proof");
  await click(".bar__claim");
  const covers = await evalJs(`(() => {
    const list = document.querySelector(".bar[data-face=done] [role=list]");
    const claim = document.querySelector(".bar__claim");
    const proofRow = document.querySelector(".bar__proof");
    return {
      name: list?.getAttribute("aria-label"),
      items: [...(list?.querySelectorAll("[role=listitem] b") ?? [])].map((e) => e.textContent),
      expanded: claim?.getAttribute("aria-expanded"),
      controls: claim?.getAttribute("aria-controls") === list?.id,
      above: list && proofRow ? list.getBoundingClientRect().bottom <= proofRow.getBoundingClientRect().top + 1 : false,
    };
  })()`);
  check("PROOF-3 the claim opens the list of what the check covers, above the proof row",
    covers.name === "What the check covers" && covers.expanded === "true" && covers.controls && covers.above &&
      JSON.stringify(covers.items) === JSON.stringify(["The new file opens", "The row count matches", "The column count matches", "Not checked"]),
    JSON.stringify(covers));
  await shot("done-proof-check-open");
  const runsOut = await atSize(320, 256, () => evalJs(`[...document.querySelectorAll(".bar__check > *")].filter((part) => {
    const text = document.createRange();
    text.selectNodeContents(part);
    return text.getBoundingClientRect().right > part.closest(".bar").getBoundingClientRect().right;
  }).map((part) => part.textContent)`));
  check("check-explanations every explanation of the check is whole at 320x256", runsOut.length === 0, runsOut.join(" | "));
  await click(".bar__claim");
  await evalJs(`Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text) => { window.__COPIED__ = text; } } }); true`);
  const copyWidth = () => evalJs(`document.querySelector("[data-copy]")?.getBoundingClientRect().width ?? null`);
  const widthBefore = await copyWidth();
  await click("[data-copy]");
  await textWhen((body) => body.includes("Copied"));
  const copied = await evalJs(`(() => {
    const el = document.querySelector("[data-copied]");
    return { text: window.__COPIED__, said: el?.textContent ?? null, status: el?.getAttribute("role") ?? null };
  })()`);
  check("PROOF-4 Copy summary copies the file, rows, size, time, check and version, and says Copied without moving",
    typeof copied.text === "string" && copied.status === "status" && copied.said === "Copied" && widthBefore !== null && (await copyWidth()) === widthBefore &&
      JSON.stringify(copied.text.split("\n")) === JSON.stringify(["orders.parquet, from orders.csv",
        "All 2 rows written · 100 B → 50 B · 1 second", "Check: rows and columns checked by reading the file back",
        "Options: codec: snappy", "Iqleb 0.1.0"]),
    JSON.stringify(copied));
  await wait(1600);
  check("PROOF-5 Copied goes away by itself",
    (await evalJs(`document.querySelector("[data-copied]")?.textContent ?? null`)) === "", await text());
  await evalJs(`Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.reject(new Error("denied")) } }); document.execCommand = () => false; true`);
  await click("[data-copy]");
  await elementPresentWhen(".bar__manual textarea");
  const manual = await evalJs(`(() => {
    const field = document.querySelector(".bar__manual textarea");
    const line = document.querySelector(".bar__manual span");
    const copiedEl = document.querySelector("[data-copied]");
    if (!field || !line || !copiedEl) return null;
    return { line: line.textContent, lines: field.value.split(String.fromCharCode(10)).length, readOnly: field.readOnly,
      selected: document.activeElement === field && field.selectionStart === 0 && field.selectionEnd === field.value.length,
      said: copiedEl.textContent };
  })()`);
  check("PROOF-4b a refused clipboard shows the summary selected in a read-only field and claims no copy",
    !!manual && manual.line.startsWith("Couldn’t copy to the clipboard") && manual.lines === 5 && manual.readOnly && manual.selected && manual.said === "",
    JSON.stringify(manual));
  await shot("done-copy-refused");
  const again = await evalJs(`(() => {
    const button = document.querySelector(".bar[data-face=done] [data-action=convertAgain]");
    return { name: button?.textContent, keys: button?.getAttribute("aria-keyshortcuts"), printed: /Ctrl|Shift\+/.test(document.body.innerText) };
  })()`);
  await click("[data-action=convertAgain]");
  await wait(300);
  const runs = await calls("convert_file");
  const sameRun = (run) => JSON.stringify({ ...run?.args, operationId: null });
  check("PROOF-6 Convert again reruns the same file and options as a new conversion and keeps the finished one",
    again.name === "Convert again" && again.keys === "Control+Shift+Enter" && again.printed === false && runs.length === 2 &&
      sameRun(runs[0]) === sameRun(runs[1]) && runs[0].args.operationId !== runs[1].args.operationId &&
      (await evalJs(`document.querySelectorAll("nav.runlist [data-run]").length`)) === 2,
    JSON.stringify({ again, runs }));

  await openFile(PROOF);
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=done]");
  await click("[data-action=settings]");
  await wait(1000);
  await evalJs(`Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.reject(new Error("denied")) } }); document.execCommand = () => false; true`);
  await resetCalls();
  const twice = await atSize(610, 510, async () => {
    const { x, y } = await evalJs(`(() => { const button = document.querySelector("[data-copy]"); button.scrollIntoView({ block: "center" }); const { x, y, width, height } = button.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2 }; })()`);
    for (const clickCount of [1, 2]) {
      for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount }, session);
      await elementPresentWhen(".bar__manual textarea");
    }
    return { under: await evalJs(`document.elementFromPoint(${x}, ${y}).closest("button")?.textContent ?? null`), opened: [...await calls("open_output_path"), ...await calls("reveal_output_path")].length };
  });
  check("pointer-and-tooltips the second click of a double click on Copy summary, which finds another button there once the refused text stands above it, presses nothing", twice.under !== "Copy summary" && twice.under !== null && twice.opened === 0, JSON.stringify(twice));

  await openFile(PROOF);
  await click("button.primary");
  await elementPresentWhen("section.filestage[data-readback=original]");
  check("PROOF-7 a result that cannot be read back keeps the original under a past-tense caption",
    (await evalJs(`document.querySelector(".data__caption")?.textContent`)) === "The original, as it was read" &&
      (await evalJs(`document.querySelector(".data__scroll")?.getAttribute("aria-label")`)) === "Preview of orders.csv",
    await text());

  await openFile({ pick: ["/tmp/logo.png"], inspection: { format: "png", family: "image", columns: [], sample: [], rowCount: null,
    image: { width: 32, height: 32, colorType: "RGBA", frames: 1 } },
    outcome: { rows: 0, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/logo.pdf", durationMs: 40 } });
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=done] .bar__proof");
  const unchecked = await evalJs(`(() => {
    const row = document.querySelector(".bar__proof");
    if (!row) return null;
    return { level: row.getAttribute("data-proof"), claim: !!row.querySelector("button"), parts: [...row.querySelectorAll(":scope > span")].map((e) => e.textContent) };
  })()`);
  check("PROOF-8 a route that is not checked makes no claim",
    !!unchecked && unchecked.level === "none" && unchecked.claim === false && unchecked.parts.join() === "The original is unchanged",
    JSON.stringify(unchecked));

  await openFile({ pick: ["/tmp/orders.csv"], fail: { cmd: "convert_file", error: { kind: "verify-mismatch", message: "x",
    fields: { output: "/tmp/orders.parquet", expectedRows: "2", actualRows: "3", expectedColumns: "2", actualColumns: "2", publishedPath: "/tmp/orders.parquet" } } } });
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=failed]");
  const kept = await evalJs(`(() => {
    const bar = document.querySelector(".bar[data-face=failed]");
    if (!bar) return null;
    return { title: bar.querySelector("[role=alert] strong")?.textContent ?? null, kept: bar.querySelector("[data-kept]")?.textContent,
      buttons: [...bar.querySelectorAll("button")].map((b) => b.textContent).join() };
  })()`);
  check("PROOF-9 a difference found after the file was written keeps the file and says where",
    !!kept && kept.title === "The file was written, but the check found a difference" &&
      kept.kept === "The file was kept in /tmp so you can look at it; the original is unchanged." &&
      kept.buttons === "Show in folder,Try again,Dismiss",
    JSON.stringify(kept));
  await shot("failed-kept");
  const reasonLines = await atSize(1280, 800, () => evalJs(`((p) => Math.round(p.clientHeight / parseFloat(getComputedStyle(p).lineHeight)))(document.querySelector(".bar__failure > p"))`));
  check("stage-cards the reason of a failure uses the free room of its row before it wraps", reasonLines === 1, `${reasonLines} lines at 1280px`);

  for (const language of ["en", "ar"]) {
    const reason = "No application is associated with the specified file for this operation. (os error 1155)";
    await openFile({ settings: { language }, pick: ["/tmp/orders.csv"], fail: { cmd: "open_output_path",
      error: { kind: "open-failed", message: "x", fields: { path: "/tmp/data.parquet", detail: reason, detailTag: "foreign" } } } });
    await click("button.primary");
    await elementPresentWhen(".bar[data-face=done]");
    await wait(600);
    const pressOpen = () => evalJs(`(async () => {
      const open = document.querySelector(".bar[data-face=done] .bar__row:has(> .bar__state) button:not(.primary)"), was = open.getBoundingClientRect();
      open.click();
      await new Promise((done) => setTimeout(done, 300));
      const under = document.elementFromPoint((was.left + was.right) / 2, (was.top + was.bottom) / 2);
      return { said: !!document.querySelector(".bar__failure"), under: under.textContent, stays: under === open };
    })()`);
    for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
      const pressed = await atSize(width, height, pressOpen);
      check(`pointer-and-tooltips a button that fails stays under the pointer while the bar says why, at ${width} px (${language})`, pressed.said && pressed.stays, JSON.stringify(pressed));
      await click(".bar__failure ~ .bar__acts button");
      await wait(100);
    }
    await pressOpen();
    for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
      const failed = await atSize(width, height, () => evalJs(`(() => {
        const said = document.querySelector(".bar[data-face=done] .bar__failure");
        const bar = document.querySelector(".bar").getBoundingClientRect();
        const parts = [...said.querySelectorAll("strong, p")];
        return { text: said.textContent, whole: parts.every((part) => part.scrollWidth <= part.clientWidth + 1),
          inside: parts.every((part) => { const box = part.getBoundingClientRect(); return box.left >= bar.left && box.right <= bar.right && box.bottom <= bar.bottom; }) };
      })()`));
      check(`open-and-save-failures a file the system can't open is explained above the result, whole at ${width} px (${language})`,
        failed.text.includes(reason) && failed.text.includes(language === "ar" ? "افتحه بنفسك" : "Open it yourself from your file manager.") && failed.whole && failed.inside,
        JSON.stringify(failed));
    }
    await shot(`open-failed${language === "ar" ? "-ar" : ""}`);
  }
}

{
  const FINISHED = {
    pick: ["/tmp/orders.csv"],
    outcome: { rows: 2, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/a-long-folder-name/with-several-parts/quarterly-reports-2026/orders.parquet",
      verification: "counts", durationMs: 1200, notes: ["x", "y"],
      noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }, { kind: "typeNormalized", key: null, columns: ["b"], count: null }] },
    readBack: { format: "parquet", columns: [{ name: "town", type: "string" }], sample: [["Homs"], ["Aleppo"]], fileBytes: 50 },
  };
  const LINE = `(() => {
    const bar = document.querySelector(".bar[data-face=done]").getBoundingClientRect();
    const [saved, time] = document.querySelector(".bar__row > .bar__res").children;
    const words = document.createRange();
    words.selectNode(saved.firstChild);
    const [a, b] = [words.getBoundingClientRect(), time.getBoundingClientRect()];
    const path = document.querySelector(".bar__path");
    const groups = [...document.querySelectorAll(".bar__acts")].map((group) => group.getBoundingClientRect());
    const rtl = document.documentElement.dir === "rtl";
    return { folder: path.scrollWidth <= path.clientWidth || path.clientWidth >= 240, over: Math.min(a.right, b.right) - Math.max(a.left, b.left) > 0,
      rows: groups.map((group) => Math.round(group.height)).join(), ends: groups.every((group) => Math.abs((rtl ? group.left - bar.left : bar.right - group.right) - 16) <= 1) };
  })()`;
  const covered = async (modifiers) => {
    const found = new Set();
    for (let stop = 0; stop < 30; stop++) {
      for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, modifiers }, session);
      await wait(20);
      const hit = await evalJs(FOCUS_UNDER_DOCK_SCRIPT);
      if (hit) found.add(hit);
    }
    return [...found];
  };
  for (const language of ["en", "ar", "es", "fr"]) {
    await openFile({ settings: { language }, ...FINISHED });
    await click("button.primary");
    await elementPresentWhen(".bar[data-face=done]");
    const lines = [];
    for (const [width, height] of [[512, 320], [560, 480], [1024, 640]]) lines.push(await atSize(width, height, () => evalJs(LINE)));
    await click(".filehead__inspect");
    await elementPresentWhen(".inspect__body");
    lines.push(await atSize(1024, 640, () => evalJs(LINE)));
    await click(".filehead__inspect");
    check(`done-bar the done bar shows the saved folder with nothing over it, and its buttons together at the end (${language})`,
      lines.every((line) => line.folder && !line.over && line.rows === "32,32" && line.ends), JSON.stringify(lines));
    if (language === "es" || language === "fr") continue;
    const short = await atSize(512, 320, async () => {
      const closed = [...await covered(0), ...await covered(8)];
      await evalJs(`document.querySelector(".bar__claim").focus(); document.querySelector(".bar__claim").click()`);
      await wait(200);
      const claim = await evalJs(`(() => {
        const box = document.querySelector(".bar__claim").getBoundingClientRect();
        const app = document.querySelector("main.app").getBoundingClientRect();
        return document.querySelector(".bar").hasAttribute("data-flows") && box.top >= app.top && box.bottom <= app.bottom;
      })()`);
      return { closed, claim, open: [...await covered(0), ...await covered(8)] };
    });
    check(`done-bar at 512x320 the done bar hides no Tab stop, and its open check list scrolls with the stage and keeps its button in view (${language})`,
      short.closed.length === 0 && short.claim && short.open.length === 0, JSON.stringify(short));
  }
  await openFile({ pick: ["/tmp/orders.csv"], fail: { cmd: "convert_file", error: { kind: "verify-mismatch", message: "x", fields: {
    output: "/tmp/orders.parquet", expectedRows: "2", actualRows: "3", expectedColumns: "2", actualColumns: "2", publishedPath: "/tmp/orders.parquet" } } } });
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=failed]");
  const failedEnd = await atSize(560, 480, () => evalJs(`(() => {
    const bar = document.querySelector(".bar[data-face=failed]").getBoundingClientRect();
    const group = document.querySelector(".bar__acts").getBoundingClientRect();
    return { end: Math.round(bar.right - group.right), height: Math.round(group.height), buttons: document.querySelectorAll(".bar__acts button").length };
  })()`));
  check("done-bar at 560px the three buttons of a failure stay together at the end of the bar",
    Math.abs(failedEnd.end - 16) <= 1 && failedEnd.height === 32 && failedEnd.buttons === 3, JSON.stringify(failedEnd));
}

await load();
await evalJs(`window.__emit("tauri://drag-enter", { paths: ["/tmp/orders.csv"], position: { x: 1, y: 1 } }); true`);
await wait(100);
check("stage-states a file dragged over the start screen rings the stage and is named in the heading",
  await evalJs(`!!document.querySelector(".stage")?.hasAttribute("data-drop") && document.querySelector(".start h2")?.textContent === "Drop to open orders.csv"`), await text());
await shot("drag-over");
await evalJs(`window.__emit("tauri://drag-leave", {}); true`);
await evalJs(`window.__emit("tauri://drag-enter", { paths: ["/tmp/Reports"], position: { x: 1, y: 1 } }); true`);
await wait(100);
check("drag-targets one folder dragged over the start screen is called a folder in the heading and the live region",
  await evalJs(`document.querySelector(".start h2").textContent === "Drop to open the folder Reports" && document.querySelector("[data-drag-heading]").textContent === "Drop to open the folder Reports"`), await text());
await evalJs(`window.__emit("tauri://drag-leave", {}); true`);
await wait(100);
check("stage-states the heading returns when the drag leaves",
  await evalJs(`!!document.querySelector(".stage") && !document.querySelector(".stage").hasAttribute("data-drop") && document.querySelector(".start h2")?.textContent === "Drop files or a folder"`), await text());

await openFile({ pick: ["/tmp/orders.csv"], deferConvert: true });
await click("button.primary");
await elementPresentWhen(".bar[data-face=converting]");
check("stage-states the stage glows from the bar while a conversion runs and the bar names its progress",
  await evalJs(`(() => {
    const glow = document.querySelector(".glow");
    const progress = document.querySelector(".bar [role=progressbar]");
    return glow?.getAttribute("data-state") === "progress" && glow.getAttribute("aria-hidden") === "true" &&
      progress?.getAttribute("aria-label") === "Converting orders.csv" && progress.getAttribute("aria-valuemin") === "0" &&
      progress.getAttribute("aria-valuemax") === "100" && document.activeElement === document.querySelector("[data-action=cancel]");
  })()`), await text());

for (const language of ["en", "ar", "es", "fr"]) {
  await openFile({ settings: { language }, pick: ["/tmp/orders.csv"], deferConvert: true });
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=converting]");
  await evalJs(`(() => {
    const { operationId } = window.__CALLS__.find((call) => call.cmd === "convert_file").args;
    window.__emit("convert-progress", { operationId, rows: 1200, percent: 97, stage: null, completedPages: null, totalPages: null });
    window.__emit("convert-progress", { operationId, rows: 0, percent: null, stage: "checking", completedPages: null, totalPages: null });
    return true;
  })()`);
  await wait(300);
  await keyPress("Escape", "Escape", 27);
  const reading = await atSize(560, 480, () => evalJs(`(() => {
    const bar = document.querySelector(".bar[data-face=converting]");
    const cancel = bar.querySelector("[data-action=cancel]");
    const edge = bar.getBoundingClientRect();
    const parts = [bar.querySelector(".bar__state"), bar.querySelector(".bar__assure"), cancel];
    return { word: document.querySelector(".status [data-status]").dataset.status, state: bar.querySelector(".bar__state").textContent, figures: bar.querySelector(".bar__figures").textContent, plan: !!bar.querySelector(".bar__plan"),
      value: bar.querySelector("[role=progressbar]").getAttribute("aria-valuenow"), focus: document.activeElement === cancel, inert: cancel.getAttribute("aria-disabled"),
      whole: parts.every((part) => { const box = part.getBoundingClientRect(); return part.scrollWidth <= part.clientWidth + 1 && box.left >= edge.left && box.right <= edge.right; }) };
  })()`));
  check(`refusal-and-read-back while the new file is read back the bar says so without a percentage, and neither Cancel nor Esc stops it (${language})`,
    reading.state === { en: "Checking the file…", ar: "جارٍ فحص الملف…", es: "Comprobando el archivo…", fr: "Vérification du fichier…" }[language] &&
      reading.word === "checking" && reading.figures === "" && !reading.plan && reading.value === null && reading.focus && reading.inert === "true" && reading.whole &&
      (await calls("cancel_conversion")).length === 0, JSON.stringify(reading));
  if (language === "en" || language === "ar") await shot(`checking-file${language === "ar" ? "-ar" : ""}`);
}

{
  const SELECTION = {
    files: [
      { path: "/tmp/a.csv", rel: "a.csv", bytes: 48230, format: "csv", family: "tabular" },
      { path: "/tmp/b.csv", rel: "b.csv", bytes: 48230, format: "csv", family: "tabular" },
    ],
  };
  const results = [
    { index: 0, input: "/tmp/a.csv", ok: true, outputPath: "/tmp/a.parquet" },
    { index: 1, input: "/tmp/b.csv", ok: false, error: { kind: "duplicate-column", message: "ROW-ENGLISH-FALLBACK", fields: { name: "id" } } },
  ];
  await openFile({ pick: ["/tmp/a.csv", "/tmp/b.csv"], folderPlan: SELECTION, planResults: results });
  shown = await textWhen((s) => s.includes("Selection"));
  check("file-selection several chosen files open as one selection plan",
    shown.includes("Selection") && shown.includes("2 files") && !!(await evalJs(`!!document.querySelector(".plan__table")`)), shown);
  await shot("selection-ready");
  await click("[data-plan-convert]");
  const sent = (await calls("convert_plan")).at(-1);
  check("file-selection a selection plan converts its files in one run",
    JSON.stringify(sent?.args?.items?.map((item) => item.input)) === JSON.stringify(["/tmp/a.csv", "/tmp/b.csv"]), JSON.stringify(sent));
  await openFile({ settings: { language: "ar" }, pick: ["/tmp/a.csv", "/tmp/b.csv"], folderPlan: SELECTION, planResults: results });
  await elementPresentWhen("[data-plan-convert]");
  await click("[data-plan-convert]");
  shown = await textWhen((s) => s.includes("مذكور مرتين") || s.includes("ROW-ENGLISH-FALLBACK"));
  check("MTA-5 a failed file in a plan is localized too",
    shown.includes("مذكور مرتين") && shown.includes("id") && !shown.includes("ROW-ENGLISH-FALLBACK"), shown);
}

await openFile({
  pick: ["/tmp/photo.png"],
  inspection: {
    format: "png", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 1200, height: 800, colorType: "RGBA8", frames: 1 },
  },
});
shown = await textWhen((s) => s.includes("1200 × 800"));
check("FTR-1e an image reports its size and colour instead of rows and columns",
  shown.includes("1200 × 800 px") && shown.includes("Has transparency") &&
  !/\bcolumns\b/.test(shown), shown);
check("image-without-table an image shows no row statistics or schema table",
  !shown.includes("Statistics cover") && !(await evalJs(`!!document.querySelector("table")`)),
  shown);
await elementPresentWhen(".image-preview canvas:not([hidden])");
check("basics an image shows the host's thumbnail painted on a canvas",
  await evalJs(`(() => {
    const canvas = document.querySelector(".image-preview canvas");
    if (!canvas || canvas.hidden) return false;
    const pixel = [...canvas.getContext("2d").getImageData(10, 10, 1, 1).data].join();
    return canvas.width === 480 && canvas.height === 320 && pixel === "0,128,0,255" &&
      canvas.getAttribute("role") === "img" && canvas.getAttribute("aria-label") === "Preview of photo.png";
  })()`));
check("basics the thumbnail is asked for by the picked path",
  (await calls("image_thumbnail")).some((c) => c.args.path === "/tmp/photo.png"));
await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false }, session);
await wait(100);
check("stage-states the action bar spans the stage under the image preview at 1280 px",
  await evalJs(`(() => {
    const preview = document.querySelector(".image-preview")?.getBoundingClientRect();
    const bar = document.querySelector(".panel > .bar")?.getBoundingClientRect();
    return !!preview && !!bar && bar.top >= preview.bottom - 1 && bar.left <= preview.left;
  })()`));
await send("Emulation.clearDeviceMetricsOverride", {}, session);
await shot("ready-image");
await openAllSettings();
check("FTR-1e the image target offers the image options, not the Parquet ones",
  await evalJs(`!!document.querySelector(".inspect__settings [data-setting=lossless]") && !document.querySelector(".inspect__settings [data-setting=codec]")`));
shown = await textWhen((s) => s.includes("Quality"));
check("FTR-1e the quality and lossless controls are both present",
  shown.includes("Quality") && shown.includes("lossless"), shown);
check("image-options no setting offers to keep or remove camera data, which is never carried",
  await evalJs(`!document.querySelector(".inspect__settings [data-setting=stripMetadata]") && document.querySelectorAll(".inspect__settings input[type=checkbox]").length === 1`) &&
  !shown.includes("EXIF"), shown);
await shot("image-settings");

await selectOption("JPG");
shown = await textWhen((s) => s.includes("no lossless mode"));
check("FTR-1e lossless is disabled for a format that has no lossless mode",
  shown.includes("JPG has no lossless mode") &&
  (await evalJs(`document.querySelector(".inspect__settings [data-setting=lossless] input")?.disabled === true`)),
  shown);

check("FTR-1e quality is live for the one format that reads it",
  (await evalJs(`document.querySelector(".inspect__settings input[type=range]")?.disabled === false`)), shown);
await selectOption("PNG");
await wait(200);
check("FTR-1e quality is not offered when the format ignores it",
  await evalJs(`!document.querySelector(".inspect__settings [data-setting=quality]") && !!document.querySelector(".inspect__settings [data-setting=pngPreset]")`));
const pngChoice = await evalJs(`document.querySelector(".inspect__settings [data-setting=pngPreset] select")?.selectedOptions[0].text`);
check("png-compression the PNG compression selected at first is named after the file it writes", pngChoice === "Fast, larger file", pngChoice);
await shot("png-compression");

await openFile({
  inspection: {
    format: "png", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 8, height: 8, colorType: "RGBA8", frames: 1 },
  },
  outcome: { rows: 0, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/logo.jpg" },
});
await openAllSettings();
await selectOption("JPG");
await wait(300);
await evalJs(`(()=>{
  const el = document.querySelector(".inspect__settings input[type=range]");
  if (!el) return false;
  const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
  set.call(el, "37");
  el.dispatchEvent(new Event("input", { bubbles: true }));
  return true;
})()`);
await wait(400);
// Asserted before the calls are reset: the settings write fires on the slider
// change, not on Convert, so clearing first would look like it never happened.
check("FTR-1e the settings are remembered",
  (await calls("save_settings")).some((c) => c.args?.patch?.imageQuality === 37),
  JSON.stringify((await calls("save_settings")).map((c) => c.args?.patch)));
await resetCalls();
await click("button.primary");
await wait(700);
const converted = (await calls("convert_file"))[0];
check("FTR-1e the image options are sent with the conversion",
  converted?.args?.image?.quality === 37 &&
  converted?.args?.image?.stripMetadata === true,
  JSON.stringify(await calls()));
shown = await textWhen((s) => s.includes("logo.jpg"));
check("image-without-table a finished image conversion names its output without a row count",
  shown.includes("logo.jpg") && shown.includes("Converted to") && !/\brows\b/.test(shown), shown);

for (const [language, title] of [["en", "Picture details (EXIF) were left out"], ["ar", "تُركت تفاصيل الصورة (EXIF) خارج الملف"]]) {
  await openFile({
    pick: ["/tmp/photo.jpg"],
    inspection: {
      format: "jpeg", family: "image", columns: [], rowCount: null, sample: [],
      image: { width: 1200, height: 800, colorType: "RGB8", frames: 1 },
    },
    settings: { target: "png", language },
    planned: [{ path: "/tmp/photo.png", replaces: false, renamed: false }],
    outcome: {
      rows: 0, inputBytes: 310000, outputBytes: 1240000, outputPath: "/tmp/photo.png",
      notes: ["ENGLISH-ENGINE-NOTE"],
      noteDetails: [{ kind: "cameraDataNotCarried", key: null, columns: [], count: null }],
    },
  });
  await click("button.primary");
  const page = await textWhen((s) => s.includes("photo.png"));
  const changed = await evalJs(`[...document.querySelectorAll(".bar .nline__row")].map((line) => line.dataset.tone + " " + line.querySelector(".nline__title").textContent)`);
  check(`image-options camera, date and place that are not carried are said once, as information (${language})`,
    JSON.stringify(changed) === JSON.stringify([`note ${title}`]) && !page.includes("ENGLISH-ENGINE-NOTE"), JSON.stringify(changed) + page);
  await shot(`camera-data-${language}`);
}

const LOGO = (transparent) => ({
  pick: ["/tmp/logo.png"],
  inspection: {
    format: "png", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 1200, height: 800, colorType: "RGBA8", frames: 1, transparent },
  },
});
for (const [transparent, name, said] of [[false, "opaque", null], [true, "clear", "loss Transparency becomes white"]]) {
  await openFile({ ...LOGO(transparent), settings: { target: "jpg" } });
  const page = await textWhen((s) => s.includes("1200 × 800 px"));
  const token = await evalJs(`(() => {
    const token = document.querySelector(".bar .ntoken");
    return token && token.dataset.tone + " " + token.querySelector(".ntoken__title").textContent;
  })()`);
  check(`lost-transparency white in place of transparency is said before a JPG only when a pixel is transparent (${name})`,
    token === said && page.includes("Has transparency") === transparent, token + page);
  await shot(`jpg-${name}`);
}
for (const [language, title] of [["en", "Partial transparency was written over white"], ["ar", "كُتبت المناطق الشفافة جزئيًا على خلفية بيضاء"]]) {
  await openFile({
    ...LOGO(true),
    settings: { target: "gif", language },
    planned: [{ path: "/tmp/logo.gif", replaces: false, renamed: false }],
    outcome: {
      rows: 0, inputBytes: 48200, outputBytes: 21700, outputPath: "/tmp/logo.gif",
      noteDetails: [{ kind: "transparencyFlattened", key: null, columns: [], count: null }],
    },
  });
  await click("button.primary");
  const page = await textWhen((s) => s.includes("logo.gif"));
  const changed = await evalJs(`[...document.querySelectorAll(".bar .nline__row")].map((line) => line.dataset.tone + " " + line.querySelector(".nline__title").textContent)`);
  check(`lost-transparency a GIF says when it is done that partly transparent areas were written over white (${language})`,
    JSON.stringify(changed) === JSON.stringify([`loss ${title}`]), JSON.stringify(changed) + page);
  await shot(`gif-transparency-${language}`);
}

await openFile({
  inspection: {
    format: "png", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 8, height: 8, colorType: "RGBA8", frames: 1 },
  },
  deferConvert: true,
});
await click("button.primary");
shown = await textWhen((s) => s.includes("Converting to"));
check("image-without-table an image conversion in progress counts no rows",
  shown.includes("Converting to") && !/\brows\b/.test(shown), shown);

await openFile({
  pick: ["/tmp/song.wav"],
  inspection: AUDIO_INSPECTION,
  outcome: { rows: 0, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/song.flac" },
});
await openAllSettings();
shown = await text();
check("audio-options a WAV opens on another format and offers the audio options with a time estimate",
  (await evalJs(`!!document.querySelector(".inspect__settings [data-group=output] [data-setting]")`)) && (await evalJs(`!!document.querySelector(".bar .bar__estimate")?.textContent`)) &&
  !shown.includes("This file is already"), shown);
check("audio-facts an audio file reports its length, codec, rate and channels instead of columns",
  (await evalJs(`[...document.querySelectorAll(".filehead .meta li")].map((li) => li.textContent).join("|")`)) ===
    "WAV|30:00|47.1 KB|PCM 16-bit|44.1 kHz|Stereo" && !/\bcolumns\b/.test(shown) && !/\brows\b/.test(shown), shown);
check("stage-previews an audio file lists its one stream in a fact list, not a data table",
  await evalJs(`(() => {
    const cells = [...document.querySelectorAll(".factlist table.grid tbody td")].map((td) => td.textContent);
    const region = document.querySelector(".factlist .data__scroll");
    return !document.querySelector("[data-card-region]") && cells.join("|") === "Audio 1|PCM 16-bit|44.1 kHz|Stereo|30:00" &&
      region.tabIndex === 0 && region.getAttribute("aria-label") === "Preview of song.wav" &&
      document.querySelector(".stagecap")?.textContent === "What AIFF keeps: every sample, the sample rate and the channels";
  })()`), shown);
await selectValue("flac");
await wait(200);
check("audio-options every audio control is a labelled native select",
  await evalJs(`(() => {
    const selects = [...document.querySelectorAll(".inspect__settings [data-group=output] label.field select")];
    return selects.length === 3 && selects.every((s) => (s.closest("label")?.textContent.trim().length ?? 0) > 0);
  })()`));
await selectValue("48000");
await selectValue("8");
await wait(300);
await shot("ready-audio");
await resetCalls();
await click("button.primary");
await wait(700);
const audioConverted = (await calls("convert_file"))[0];
check("audio-options the chosen audio options are sent with the conversion",
  audioConverted?.args?.to === "flac" &&
  JSON.stringify(audioConverted?.args?.audio) ===
    JSON.stringify({ sampleRate: 48000, channels: null, flacLevel: 8, quality: null, auEncoding: null }),
  JSON.stringify(await calls()));
shown = await textWhen((s) => s.includes("Converted to"));
check("audio-facts a finished audio conversion names its output without a row count",
  shown.includes("song.flac") && shown.includes("Converted to") && !/\brows\b/.test(shown), shown);

await openFile({ pick: ["/tmp/song.wav"], inspection: AUDIO_INSPECTION, settings: { target: "flac" } });
await selectValue("wav");
shown = await textWhen((s) => s.includes("This file is already"));
check("audio-options same-format output waits for an option and says why",
  shown.includes("This file is already WAV") &&
  (await evalJs(`document.querySelector("button.primary")?.getAttribute("aria-disabled") === "true"`)), shown);
await shot("audio-same-format");

await openFile({ pick: ["/tmp/song.wav"], inspection: AUDIO_INSPECTION, settings: { language: "ar", target: "flac" } });
await openAllSettings();
shown = await textWhen((s) => s.includes("الإخراج"));
check("audio-options the audio options are worded in Arabic in a right-to-left document",
  shown.includes("الإخراج") && (await evalJs(`document.documentElement.dir`)) === "rtl", shown);
await shot("ready-audio-ar");

await openFile({ pick: ["/tmp/song.wav"], inspection: AUDIO_INSPECTION, settings: { target: "au" } });
await openAllSettings();
await wait(200);
check("au-encodings the AU target shows one encoding select with PCM, mu-law and A-law",
  await evalJs(`(() => {
    const selects = [...document.querySelectorAll(".inspect__settings [data-group=output] label.field select")];
    return selects.length === 1 && [...selects[0].options].map((o) => o.value).join() === "pcm,mulaw,alaw" &&
      selects[0].value === "pcm";
  })()`));
await selectValue("mulaw");
await wait(300);
await resetCalls();
await click("button.primary");
await wait(700);
const auConverted = (await calls("convert_file"))[0];
check("au-encodings the chosen AU encoding is sent with the conversion",
  auConverted?.args?.to === "au" &&
  JSON.stringify(auConverted?.args?.audio) ===
    JSON.stringify({ sampleRate: null, channels: null, flacLevel: null, quality: null, auEncoding: "mulaw" }),
  JSON.stringify(await calls()));
await openFile({
  pick: ["/tmp/book.xlsx"],
  inspection: WORKBOOK_INSPECTION,
  settings: { target: "pdf" },
  outcome: { rows: 4, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/book.pdf" },
});
await openAllSettings();
shown = await textWhen((s) => s.includes("Page layout"));
await wait(200);
shown = await text();
check("print-options a workbook printed to PDF offers the page, orientation and header controls",
  shown.includes("Page layout") && shown.includes("Orientation") &&
  shown.includes("Repeat the header row on every page"), shown);
shown = await textWhen((s) => s.includes("About 12 pages"));
check("print-options the page count and the page ceiling are shown before the run",
  shown.includes("About 12 pages (a PDF holds up to 5,000 pages)") &&
  (await evalJs(`document.querySelector(".inspect__settings [role=status]")?.textContent.includes("5,000")`)), shown);
check("print-options orientation, header and page controls are labelled native controls",
  await evalJs(`(() => {
    const controls = [...document.querySelectorAll(".inspect__settings [data-group=pageLayout] :is(select, input)")];
    return controls.length >= 4 && controls.every((c) => c.closest("label")?.textContent.trim().length > 0);
  })()`));
await selectValue("landscape");
await click(".inspect__settings [data-setting=repeatHeader] input");
await wait(500);
await shot("ready-table-pdf");
await resetCalls();
await click("button.primary");
await wait(700);
const printed = (await calls("convert_file"))[0];
check("print-options the chosen table options are sent with the conversion",
  printed?.args?.to === "pdf" && printed.args.pdf?.orientation === "landscape" &&
  printed.args.pdf?.repeatHeader === false && printed.args.pdf?.allSheets === false,
  JSON.stringify(await calls()));

await openFile({ pick: ["/tmp/book.xlsx"], inspection: WORKBOOK_INSPECTION, settings: { target: "pdf" } });
await openAllSettings();
await selectOption("All sheets");
await wait(300);
shown = await text();
check("print-options all sheets offers one PDF with every sheet or one PDF per sheet",
  shown.includes("All sheets in one PDF") && shown.includes("One PDF per sheet") &&
  !shown.includes("Convert 2 sheets"), shown);
await resetCalls();
await click("button.primary");
await wait(700);
check("print-options all sheets in one PDF is a single conversion of every sheet",
  (await calls("convert_sheets")).length === 0 &&
  (await calls("convert_file"))[0]?.args?.pdf?.allSheets === true, JSON.stringify(await calls()));

await openFile({ pick: ["/tmp/book.xlsx"], inspection: WORKBOOK_INSPECTION, settings: { target: "pdf", language: "ar" } });
await openAllSettings();
await textWhen((s) => s.includes("تخطيط الصفحة"));
await wait(200);
shown = await text();
check("print-options the table PDF options are worded in Arabic in a right-to-left document",
  shown.includes("الاتجاه") && (await evalJs(`document.documentElement.dir`)) === "rtl", shown);
await shot("ready-table-pdf-ar");

await openFile();
await openAllSettings();
check("FTR-1e a tabular target still gets the codec controls",
  await evalJs(`!!document.querySelector(".inspect__settings [data-setting=codec]") && !document.querySelector(".inspect__settings [data-setting=quality]")`),
  await text());

await openFile({
  inspection: {
    format: "gif", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 64, height: 64, colorType: "RGBA8", frames: 12 },
  },
});
shown = await textWhen((s) => s.includes("12 frames"));
check("FTR-1e an animation says how many frames it holds", shown.includes("12 frames"), shown);
}
if (part()) {
await openFile({
  inspection: {
    format: "gif", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 64, height: 64, colorType: "RGBA8", frames: 3 },
  },
  frames: ["1", "2", "3"],
});
await openAllSettings();
check("FTR-1g a multi-frame image offers the frame checkbox",
  await evalJs(`[...document.querySelectorAll("label.check")].some((l) => l.querySelector("input[type=checkbox]") && l.textContent.includes("Convert every frame"))`),
  await text());
await click(".inspect__settings [data-setting=parts] input");
await wait(300);
check("FTR-1g checking it turns the button into a frame count",
  /Convert 3 frames/.test(await text()), await text());
await resetCalls();
await click("button.primary");
await wait(800);
check("FTR-1g Convert fans out via convert_frames",
  (await calls("convert_frames")).length === 1, JSON.stringify(await calls()));
check("FTR-1g every frame's output is listed in the result",
  (await text()).includes("anim-1.png") && (await text()).includes("anim-3.png"), await text());
await checkFanout("frames", 3);
await shot("frames");

const STAGE_STATE = `(() => {
  const root = document.documentElement;
  return {
    dir: root.dir,
    caption: [...document.querySelectorAll(".stagecap > span")].map((item) => item.textContent).join("|"),
    fits: root.scrollWidth <= root.clientWidth,
    table: !!document.querySelector("[data-card-region]"),
  };
})()`;

await openFile({ pick: ["/tmp/deck.pptx"], inspection: DECK_INSPECTION, settings: { language: "ar", target: "png" } });
await elementPresentWhen(".slidemap");
{
  const ar = await evalJs(STAGE_STATE);
  const marks = await evalJs(`[...document.querySelectorAll(".slidemap li")].map((li) =>
    [li.dataset.mark ?? "", li.querySelector("small")?.textContent.trim() ?? ""].join(":")).join("|")`);
  check("stage-previews Arabic draws the slide map right to left with its marks and caption in Arabic",
    ar.dir === "rtl" && ar.fits && marks === ":|unsupported:تحذير: مخطط|hidden:مخفية" &&
      ar.caption === "الشرائح بأرقامها: إقلب لا يرسم الشرائح قبل التحويل|التي عليها علامة تحذير يوضع مكان عناصرها مربع رمادي",
    JSON.stringify({ ar, marks }));
}
await shot("slide-map-ar");
const SLIDE_MARKS = `(() => {
  const range = document.createRange();
  const drawn = (node) => { range.selectNodeContents(node); return range.getBoundingClientRect(); };
  const middle = (box) => (box.top + box.bottom) / 2;
  const cells = [...document.querySelectorAll(".slidemap li")];
  const warned = cells.filter((li) => li.querySelector(".icon--warning"));
  const edge = (li) => { const { borderTopStyle, borderTopWidth } = getComputedStyle(li); return borderTopStyle === "solid" ? parseFloat(borderTopWidth) : 0; };
  return {
    cut: cells.filter((li) => {
      const { left, top } = li.getBoundingClientRect(), x = left + li.clientLeft, y = top + li.clientTop;
      const lines = [li.querySelector("bdi").parentElement, ...li.querySelectorAll("small > :not(.visually-hidden)")].map(drawn);
      return !lines.every((line, i) => line.left >= x && line.right <= x + li.clientWidth && line.top >= y && line.bottom <= y + li.clientHeight && (i === 0 || middle(line) - middle(lines[i - 1]) > 12));
    }).map((li) => li.value),
    warned: warned.filter((li) => Math.abs(middle(li.querySelector(".icon--warning").getBoundingClientRect()) - middle(li.querySelector("bdi").getBoundingClientRect())) < 3).map((li) => li.value).join(),
    plainEdge: Math.min(...cells.filter((li) => !warned.includes(li)).map(edge)),
    warnedEdge: Math.min(...warned.map(edge)),
  };
})()`;
for (const language of ["en", "ar", "es", "fr"]) {
  await openFile({ pick: ["/tmp/deck.pptx"], settings: { language, target: "png" }, inspection: deckOf(24, [3, 5], {
    chart: [2, 5], smartart: [5], "ole-object": [7], media: [8], ink: [11], "3d-model": [13], metafile: [14], "picture-format": [14], other: [16],
    animation: [8, 9], transition: [9, 10, 24],
  }) });
  await elementPresentWhen(".slidemap");
  const wrong = [];
  for (const colours of ["none", "active"]) {
    await send("Emulation.setEmulatedMedia", { features: [...hostNeutralMedia.filter((f) => f.name !== "forced-colors"), { name: "forced-colors", value: colours }] }, session);
    for (const [w, h] of [[560, 480], [1024, 640], [1280, 800]]) {
      const marks = await atSize(w, h, () => evalJs(SLIDE_MARKS));
      const edged = colours === "none" || (marks.plainEdge >= 1 && marks.warnedEdge > marks.plainEdge);
      if (marks.cut.length > 0 || marks.warned !== "2,5,7,8,11,13,14,16" || !edged) wrong.push({ colours, w, ...marks });
    }
  }
  await send("Emulation.setEmulatedMedia", { features: hostNeutralMedia }, session);
  check(`slide-marks in ${language} every mark of a slide is whole and on its own line, the warning is beside the number of each slide that gets a grey box, and with forced colours every slide has an edge and those a thicker one`,
    wrong.length === 0, JSON.stringify(wrong));
  if (language === "en") await shot("slide-marks");
  if (language === "ar") await shot("slide-marks-ar");
  const crowded = [];
  for (const inspect of [false, true]) {
    if (inspect) await click(".filehead__inspect");
    for (const [w, h] of [[560, 480], [1024, 640], [1280, 800]]) {
      const { map, scrolls } = await atSize(w, h, () => evalJs(`(() => {
        const stage = document.querySelector("main.app");
        return { map: document.querySelector(".slidemap").offsetHeight, scrolls: stage.scrollHeight - stage.clientHeight };
      })()`));
      if (scrolls > 0 && map > 160) crowded.push({ inspect, w, map, scrolls });
    }
  }
  check(`slide-marks in ${language} the slide map leaves its whole caption in view above the action bar, with Inspect closed and open`,
    crowded.length === 0, JSON.stringify(crowded));
  const numbers = await atSize(1280, 800, () => evalJs(`[...document.querySelectorAll(".outline__name")].map((name) => name.scrollWidth <= name.clientWidth)`));
  check(`slide-marks in ${language} the outline keeps every slide number whole, however many words stand beside it`,
    numbers.length === 24 && numbers.every(Boolean), JSON.stringify(numbers));
}
await openFile({ pick: ["/tmp/deck.pptx"], inspection: deckOf(5000, [5, 2505], { chart: [5, 2505], smartart: [5, 2505] }), settings: { language: "ar", target: "png" } });
await elementPresentWhen(".slidemap");
{
  const wrong = await atSize(1280, 800, async () => {
    const found = [];
    for (const share of [0, 0.5, 1]) {
      const { placed, full, still, at } = await evalJs(`(async () => {
        const map = document.querySelector(".slidemap"), grid = map.querySelector("ol"), stage = document.querySelector("main.app");
        map.scrollTop = (map.scrollHeight - map.clientHeight) * ${share};
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        const cells = [...grid.children], columns = getComputedStyle(grid).gridTemplateColumns.split(" ").length;
        const [top] = cells.map((li) => li.getBoundingClientRect().top - map.getBoundingClientRect().top + map.scrollTop);
        const row = cells[columns].offsetTop - cells[0].offsetTop;
        return {
          placed: Math.abs(top - Math.floor((cells[0].value - 1) / columns) * row) < 1 && cells.every((li) => li.offsetTop - cells[0].offsetTop === Math.floor((li.value - cells[0].value) / columns) * row),
          full: top <= map.scrollTop && top + Math.ceil(cells.length / columns) * row >= map.scrollTop + map.clientHeight,
          still: stage.scrollHeight <= stage.clientHeight,
          at: [cells[0].value, cells.at(-1).value],
        };
      })()`);
      const { cut } = await evalJs(SLIDE_MARKS);
      if (!placed || !full || !still || cut.length > 0) found.push({ share, placed, full, still, at, cut });
    }
    return found;
  });
  check("slide-marks a deck of 5,000 slides draws each slide at its place in the whole deck, fills the view, keeps every mark whole and leaves the stage unscrolled at the start, the middle and the end",
    wrong.length === 0, JSON.stringify(wrong));
}
for (const preview of STAGE_SHOTS) {
  for (const language of ["en", "ar"]) {
    await openFile({ pick: [preview.path], inspection: preview.inspection, settings: { language, target: preview.target } });
    await elementPresentWhen(preview.marker);
    const state = await evalJs(STAGE_STATE);
    const marked = await evalJs(`!!document.querySelector(${JSON.stringify(preview.marker)})`);
    check(`stage-previews ${preview.name} is drawn ${language === "ar" ? "in Arabic, right to left" : "in English"}, captioned and inside the window`,
      marked && !state.table && state.fits && state.dir === (language === "ar" ? "rtl" : "ltr") &&
        (preview[language] === undefined ? state.caption.includes("|") : state.caption === preview[language]),
      JSON.stringify(state));
    await shot(language === "ar" ? `${preview.name}-ar` : preview.name);
  }
}
const DOCUMENT_STAGE = `(() => {
  const root = document.documentElement;
  const texts = (selector) => [...document.querySelectorAll(selector)].map((item) => item.textContent);
  return {
    dir: root.dir,
    fits: root.scrollWidth <= root.clientWidth,
    marks: texts(".filestage .kv__mark").join("|"),
    scanned: [...document.querySelectorAll(".reading__scanned .kv__mark")].length,
    caption: texts(".stagecap > span").join("|"),
    rules: texts(".pdftables__rule").length,
    rows: [...document.querySelectorAll(".pdftables__table")].map((table) => table.querySelectorAll("tbody tr").length).join(),
    region: document.querySelector(".pdftables .data__scroll")?.tabIndex,
    reading: !!document.querySelector(".document-preview"),
    facts: texts(".filehead .meta li").join("|"),
  };
})()`;
const TEXT_LOOK = `(() => {
  const view = document.querySelector(".document-preview");
  const label = view.querySelector(".reading__page");
  const line = getComputedStyle(label, "::after");
  const range = document.createRange();
  range.selectNodeContents(label);
  const words = range.getBoundingClientRect();
  const { borderWidth, boxShadow } = getComputedStyle(view);
  const short = label.offsetWidth - words.width - parseFloat(getComputedStyle(label).columnGap) - parseFloat(line.width);
  const mark = getComputedStyle(view.querySelector(".kv__mark"));
  return [borderWidth + "," + boxShadow, Math.round(short), Math.round(words.top + words.height / 2 - view.getBoundingClientRect().top), mark.borderRadius + "," + (mark.backgroundColor !== "rgba(0, 0, 0, 0)")].join(" ");
})()`;
for (const language of ["en", "ar"]) {
  const suffix = language === "ar" ? "-ar" : "";
  await openFile({ pick: ["/tmp/report.pdf"], inspection: TABLED_PDF, settings: { language, target: "docx" } });
  await elementPresentWhen(".reading__scanned .kv__mark");
  const word = await evalJs(DOCUMENT_STAGE);
  check(`scanned-pages a PDF going to Word marks its one scanned page and captions the whole file (${language})`,
    word.reading && word.rules === 0 && word.scanned === 1 && word.marks === (language === "ar" ? "تبقى صورة" : "Stays a picture") &&
      word.caption === (language === "ar" ? "الملف كله كما قُرئ" : "The whole file, as it was read") &&
      word.fits && word.dir === (language === "ar" ? "rtl" : "ltr") &&
      (language === "ar" || word.facts.includes("3 pages") && word.facts.includes("2 tables") && word.facts.includes("1 scanned page")),
    JSON.stringify(word));
  await shot(`stage-pdf-marks${suffix}`);
  const looks = [];
  for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) looks.push(await atSize(width, height, async () => `${await startsAtName([".reading__page", ".data__caption > span"])} ${await evalJs(TEXT_LOOK)}`));
  check(`layout-details a text has no frame, starts with its caption at the file name and level with a table's header, the line beside a page ends with the text and a mark has a ground of its own (${language})`,
    looks.every((look) => /^0,0 0px,none 0 1[5-9] 4px,true$/.test(look)), looks.join(" | "));
  const edges = await atSize(1280, 800, () => evalJs(`[...document.querySelectorAll(".document-preview > .reading__h, .document-preview > p:not([class])")].map((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    return Math.round(range.getBoundingClientRect().left);
  })`));
  check(`scanned-pages a document's heading and paragraphs start on one edge when its direction differs from the window's (${language})`,
    edges.length > 1 && Math.max(...edges) - Math.min(...edges) <= 1, JSON.stringify(edges));
  await openFile({ pick: ["/tmp/report.pdf"], inspection: TABLED_PDF, settings: { language, target: "xlsx" } });
  await elementPresentWhen(".pdftables__table");
  const tables = await evalJs(DOCUMENT_STAGE);
  check(`scanned-pages a PDF going to a workbook lists the tables found, the low-confidence one marked in words (${language})`,
    !tables.reading && tables.rules === 2 && tables.rows === "3,2" && tables.region === 0 &&
      tables.marks === (language === "ar" ? "ثقة منخفضة" : "Low confidence") && tables.fits &&
      (language === "ar" || tables.caption === "Tables found from the layout of each page|first 3 rows of each"),
    JSON.stringify(tables));
  const dots = await evalJs(`[...document.querySelectorAll(".pdftables__rule > :first-child")].map((el) => [el.textContent, getComputedStyle(el).direction, getComputedStyle(el.parentElement).direction])`);
  check(`scanned-pages the dot after a PDF table's name stands on the side of the next item, whatever the name's script (${language})`,
    dots.length === 2 && dots.every(([, item, heading]) => item === heading), JSON.stringify(dots));
  for (const width of [560, 1024, 1280]) {
    const inside = await atSize(width, 700, () => evalJs(`(() => {
      const stage = document.querySelector(".filestage").getBoundingClientRect();
      const box = document.querySelector(".pdftables").getBoundingClientRect();
      return document.documentElement.scrollWidth <= document.documentElement.clientWidth && box.left >= stage.left - 1 && box.right <= stage.right + 1;
    })()`));
    check(`scanned-pages the PDF tables stay inside the stage at ${width} px (${language})`, inside);
  }
  await shot(`stage-pdf-tables${suffix}`);
}

{
  const ringSides = async () => {
    const { edges, ring } = await evalJs(`(() => {
      const { left, right, top, bottom } = (document.activeElement.closest(".data__frame") ?? document.activeElement).getBoundingClientRect();
      const probe = document.body.appendChild(document.createElement("i"));
      probe.style.color = "var(--focus-ring)";
      const ring = getComputedStyle(probe).color.match(/\\d+/g).slice(0, 3).map(Number);
      probe.remove();
      return { edges: [left, right, top, bottom].map(Math.round), ring };
    })()`);
    const { result: { data } } = await send("Page.captureScreenshot", { format: "png" }, session);
    const png = decodePng(Buffer.from(data, "base64"));
    const drawn = (x, y) => ring.every((part, i) => Math.abs(png.data[(y * png.width + x) * 4 + i] - part) <= 8);
    const whole = (from, to, pointAt) => [-4, -3, -2, -1, 0, 1, 2, 3].some((off) => Array.from({ length: to - from }, (_, i) => pointAt(from + i, off)).every(([x, y]) => drawn(x, y)));
    const [left, right, top, bottom] = edges;
    return {
      top: whole(left, right, (x, off) => [x, top + off]), bottom: whole(left, right, (x, off) => [x, bottom + off]),
      left: whole(top, bottom, (y, off) => [left + off, y]), right: whole(top, bottom, (y, off) => [right + off, y]),
    };
  };
  const names = Array.from({ length: 18 }, (_, i) => `column_${i + 1}`);
  const REGIONS = [
    ["a data table", { pick: ["/tmp/orders.csv"], inspection: { columns: names.map((name) => ({ name, type: "integer" })), rowCount: 60, sample: Array.from({ length: 60 }, (_, row) => names.map((name) => `${row}`)) } }],
    ["a fact list", { pick: [STAGE_SHOTS[0].path], inspection: { ...STAGE_SHOTS[0].inspection, subtitle: { ...STAGE_SHOTS[0].inspection.subtitle, firstCues: Array.from({ length: 40 }, (_, i) => ({ startMs: i * 1000, endMs: i * 1000 + 900, text: `Line ${i} `.repeat(20), italic: false })) } } }],
    ["the PDF tables", { pick: ["/tmp/report.pdf"], inspection: TABLED_PDF, settings: { target: "xlsx" } }],
    ["a text", { pick: ["/tmp/notes.docx"], inspection: { format: "docx", family: "document", columns: [], rowCount: null, sample: [], document: { tables: 0, images: 0, textPreview: "Line", diagnostics: [] }, previewBlocks: Array.from({ length: 40 }, (_, i) => ({ kind: "paragraph", level: null, page: null, text: `Line ${i} `.repeat(20) })) } }],
    ["the slide map", { pick: ["/tmp/deck.pptx"], inspection: deckOf(80, [3], { chart: [2] }), settings: { target: "png" } }],
    ["the pages on paper", {
      pick: ["/tmp/scan.tiff"],
      inspection: { format: "tiff", family: "image", columns: [], rowCount: null, sample: [], image: { width: 800, height: 1000, colorType: "RGB8", frames: 8 } },
      settings: { target: "pdf", pdfPageSize: "a4", pdfMarginMm: 20 },
      pagePlan: { totalPages: 8, pages: Array.from({ length: 8 }, (_, frame) => ({ frame, sourceWidthPx: 800, sourceHeightPx: 1000, pageWidthPt: 595.28, pageHeightPt: 841.89, imageXPt: 56.69, imageYPt: 119.47, imageWidthPt: 481.9, imageHeightPt: 602.38, marginPt: 56.69, scale: 0.44 })) },
    }],
  ];
  const scroller = ".filestage :is(.data__scroll, .document-preview, .slidemap, .paperpages)";
  for (const [region, seed] of REGIONS) {
    await openFile(seed);
    await elementPresentWhen(scroller);
    for (const scheme of ["light", "dark"]) {
      await send("Emulation.setEmulatedMedia", { features: [...hostNeutralMedia, { name: "prefers-color-scheme", value: scheme }, { name: "prefers-reduced-motion", value: "reduce" }] }, session);
      for (const [width, height] of [[560, 480], [1024, 640]]) {
        const rings = await atSize(width, height, async () => {
          const seen = {};
          await keyPress("Tab", "Tab", 9);
          await focusControl(scroller);
          for (const by of [0, 60]) {
            await evalJs(`document.activeElement.scrollTo(${by}, ${by}); true`);
            await wait(200);
            seen[by] = await ringSides();
          }
          return seen;
        });
        check(`focus-ring the focus ring around ${region} is whole on all four sides, scrolled and not, at ${width} px in ${scheme}`,
          Object.values(rings).every((sides) => Object.values(sides).every(Boolean)), JSON.stringify(rings));
      }
    }
    await send("Emulation.setEmulatedMedia", { features: hostNeutralMedia }, session);
  }
}
}
if (part()) {
for (const language of ["en", "ar"]) {
  await openFile({
    pick: ["/tmp/photo.png"],
    inspection: { format: "png", family: "image", columns: [], rowCount: null, sample: [], image: { width: 1200, height: 800, colorType: "RGBA8", frames: 1 } },
    settings: { language, target: "jpg" },
    outcome: { rows: 0, inputBytes: 48213, outputBytes: 20480, outputPath: "/tmp/photo.jpg" },
    readBack: { format: "jpeg", family: "image", columns: [], rowCount: null, sample: [], fileBytes: 20480, image: { width: 1200, height: 800, colorType: "RGB8", frames: 1 } },
  });
  await elementPresentWhen(".picpair canvas:not([hidden])");
  const before = await evalJs(`({ figures: document.querySelectorAll(".picpair__fig").length, titles: document.querySelectorAll(".picpair figcaption").length,
    choice: !!document.querySelector(".viewbar") })`);
  await click("button.primary");
  await elementPresentWhen('.picpair[data-count="2"] .picpair__fig:nth-child(2) canvas:not([hidden])');
  const pair = await atSize(1280, 800, () => evalJs(`(() => {
    const boxes = [...document.querySelectorAll(".picpair__fig")].map((figure) => figure.getBoundingClientRect());
    const start = getComputedStyle(document.documentElement).direction === "rtl" ? boxes[0].left > boxes[1].left : boxes[0].left < boxes[1].left;
    return {
      titles: [...document.querySelectorAll(".picpair figcaption b")].map((title) => title.textContent).join("|"),
      details: [...document.querySelectorAll(".picpair figcaption span")].map((detail) => detail.textContent).join("|"),
      beside: Math.abs(boxes[0].top - boxes[1].top) < 2 && start,
      caption: [...document.querySelectorAll(".stagecap > span")].map((item) => item.textContent).join("|"),
      fits: document.documentElement.scrollWidth <= document.documentElement.clientWidth,
      choice: !!document.querySelector(".viewbar"),
    };
  })()`));
  const stacked = await atSize(560, 700, () => evalJs(`(() => {
    const boxes = [...document.querySelectorAll(".picpair__fig")].map((figure) => figure.getBoundingClientRect());
    return boxes[1].top >= boxes[0].bottom - 1 && document.documentElement.scrollWidth <= document.documentElement.clientWidth;
  })()`));
  check(`scanned-pages a converted picture stands beside its result, each under its title, and stacks in a narrow window (${language})`,
    before.figures === 1 && before.titles === 0 && !before.choice && pair.beside && stacked && pair.fits && !pair.choice &&
      (language === "ar" || pair.titles === "The original|The result" && /^PNG · .+\|JPG · .+$/.test(pair.details) &&
        pair.caption === "The picture as JPG holds it|1200 × 800 px"),
    JSON.stringify({ before, pair, stacked }));
  await shot(`stage-picture-pair${language === "ar" ? "-ar" : ""}`);
  await click(".filehead__inspect");
  await elementPresentWhen(".viewbar [role=radio]");
  const views = await evalJs(`(() => {
    const radios = [...document.querySelectorAll(".viewbar [role=radio]")];
    const drawn = () => document.querySelectorAll(".picpair__fig").length;
    const seen = [radios.length, drawn()];
    radios[0].click();
    return { radios: radios.length, checked: radios.findIndex((radio) => radio.getAttribute("aria-checked") === "true"), both: seen[1] };
  })()`);
  await wait(100);
  const one = await evalJs(`document.querySelectorAll(".picpair__fig").length`);
  check(`scanned-pages Inspect on the done face offers three picture views and the first one leaves the result alone (${language})`,
    views.radios === 3 && views.checked === 2 && views.both === 2 && one === 1, JSON.stringify({ views, one }));
}
for (const language of ["en", "ar"]) {
  await openFile({
    pick: ["/tmp/scan.tiff"],
    inspection: { format: "tiff", family: "image", columns: [], rowCount: null, sample: [], image: { width: 800, height: 1000, colorType: "RGB8", frames: 4 } },
    settings: { language, target: "pdf", pdfPageSize: "a4", pdfMarginMm: 20 },
    pagePlan: PAGE_PLAN,
  });
  await elementPresentWhen(".paper__pic canvas:not([hidden])");
  const paper = await atSize(1280, 800, () => evalJs(`(() => {
    const papers = [...document.querySelectorAll(".paper")];
    const boxes = papers.map((item) => item.getBoundingClientRect());
    const pics = papers.map((item) => item.querySelector(".paper__pic").getBoundingClientRect());
    const region = document.querySelector(".paperpages");
    return {
      ratios: boxes.map((box) => (box.width / box.height).toFixed(2)).join(),
      inside: pics.every((pic, i) => pic.left >= boxes[i].left - 1 && pic.right <= boxes[i].right + 1 && pic.top >= boxes[i].top - 1 && pic.bottom <= boxes[i].bottom + 1),
      share: (pics[0].width / boxes[0].width).toFixed(2),
      left: Math.round(pics[0].left - boxes[0].left) === Math.round(boxes[0].right - pics[0].right),
      labels: [...document.querySelectorAll(".paperpages figcaption")].map((caption) => [...caption.children].map((part) => part.textContent).join(":")).join("|"),
      caption: [...document.querySelectorAll(".stagecap > span")].map((item) => item.textContent).join("|"),
      focusable: region.tabIndex === 0 && region.getAttribute("role") === "region" && !!region.getAttribute("aria-label"),
      single: !document.querySelector(".image-preview"),
      fits: document.documentElement.scrollWidth <= document.documentElement.clientWidth,
      margin: document.querySelectorAll(".paper__margin").length,
    };
  })()`));
  const args = (await calls("plan_pdf_pages")).map((call) => call.args);
  check(`scanned-pages a picture going to PDF is drawn as the engine's pages on paper, in their own proportions (${language})`,
    paper.ratios === "0.71,0.71,1.41,0.71" && paper.inside && paper.share === "0.81" && paper.left && paper.focusable && paper.single &&
      paper.fits && paper.margin === 0 && args.length === 1 && args[0].input === "/tmp/scan.tiff" && args[0].pdf.pageSize === "a4" &&
      args[0].pdf.marginMm === 20 &&
      (language === "ar" || paper.labels === "Page 1:Scaled to 44%|Page 2:Fills the page|Page 3:Scaled to 73%|Page 4:Its own size" &&
        paper.caption === "Every page as it will sit in the PDF"),
    JSON.stringify({ paper, args }));
  check(`scanned-pages each page asks for its own frame of the picture (${language})`,
    (await calls("image_thumbnail")).map((call) => call.args.frame).sort().join() === "0,1,2,3",
    JSON.stringify(await calls("image_thumbnail")));
  const starts = [];
  for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) starts.push(await atSize(width, height, () => startsAtName([".data__caption > span"], [".paper"])));
  check(`layout-details the pages on paper and their caption start at the file name, in every window (${language})`,
    starts.every((at) => at === "0,0"), starts.join(" "));
  await shot(`stage-pages-on-paper${language === "ar" ? "-ar" : ""}`);
  await click(".filehead__inspect");
  await elementPresentWhen(".paper__margin");
  const lined = await evalJs(`({ lines: document.querySelectorAll(".paper__margin").length,
    caption: [...document.querySelectorAll(".stagecap > span")].map((item) => item.textContent).join("|"),
    dashed: getComputedStyle(document.querySelector(".paper__margin")).borderTopStyle })`);
  check(`scanned-pages the dashed margin line and its caption show while Inspect is open (${language})`,
    lined.lines === 4 && lined.dashed === "dashed" &&
      (language === "ar" || lined.caption === "Every page as it will sit in the PDF|the dashed line is the 20 mm margin"), JSON.stringify(lined));
  await shot(`stage-pages-margin${language === "ar" ? "-ar" : ""}`);
}
const STYLED_CUES = {
  format: "ass", family: "subtitle", columns: [], rowCount: null, sample: [],
  subtitle: {
    cues: 486, firstMs: 4000, lastMs: 2311000, encoding: "utf-8", byteOrderMark: false, timing: [],
    markup: [{ key: "italic", label: "italic", count: 12 }, { key: "position", label: "position", count: 3 }],
    firstCues: [{ startMs: 4000, endMs: 6500, text: "Good evening.", italic: false }],
  },
};
const ONE_FONT = {
  format: "otf", family: "font", columns: [], rowCount: null, sample: [],
  font: { format: "otf", outlines: "CFF", variable: false, tables: [], glyphCount: 1320, family: "Amiri", style: "Bold" },
};
for (const [name, path, inspection, target, offered] of [
  ["image-options a film", "/tmp/film.mov", MOVIE, "mp4", true],
  ["image-options a film", "/tmp/film.mov", MOVIE, "m4a", true],
  ["image-options a film", "/tmp/film.mov", MOVIE, "mp3", false],
  ["document-settings a document", "/tmp/notes.docx", OUTLINED_DOCX, "html", true],
  ["document-settings a document", "/tmp/notes.docx", OUTLINED_DOCX, "markdown", false],
]) {
  await openFile({ pick: [path], inspection, settings: { target }, outcome: { rows: 0, inputBytes: 9000, outputBytes: 8000, outputPath: `/tmp/new.${target}` } });
  await openAllSettings();
  const box = await evalJs(`(() => {
    const input = document.querySelector(".inspect__settings [data-setting=stripMetadata] input[type=checkbox]");
    return input && { checked: input.checked, name: input.closest("label").innerText.trim() };
  })()`);
  check(`${name} going to ${target.toUpperCase()} ${offered ? "offers to remove its camera and location data, and does so at first" : "has no such data to offer"}`,
    offered ? box?.checked === true && box.name === "Remove camera and location data" : box === null, JSON.stringify(box));
  if (!offered) continue;
  await click(".inspect__settings [data-setting=stripMetadata] input[type=checkbox]");
  await click(".filehead__inspect");
  await elementPresentWhen(".planline");
  const kept = await evalJs(`document.querySelector(".planline").textContent`);
  await resetCalls();
  await click(".bar .primary");
  await wait(400);
  const sent = (await calls("convert_file"))[0]?.args?.image?.stripMetadata;
  check(`${name}: the line beside Convert names data that stays, and the ${target.toUpperCase()} file keeps it`, kept.includes("Camera and location data kept") && sent === false, JSON.stringify({ kept, sent }));
}
const OUTLINED = [
  { name: "slides", path: "/tmp/deck.pptx", target: "png", inspection: DECK_INSPECTION, en: "Slides", ar: "الشرائح", count: "3", buttons: 3, choose: 1, mark: "slide-2" },
  { name: "streams", path: "/tmp/film.mov", target: "mp4", inspection: MOVIE, en: "Streams", ar: "المسارات", count: "2", buttons: 2, choose: 1, mark: "row-1", numbers: 3, icons: "movie 16x16,music 16x16" },
  { name: "audio", path: "/tmp/song.flac", target: "wav", inspection: TAGGED_FLAC, en: "Streams", ar: "المسارات", count: "1", buttons: 1, choose: 0, mark: "row-0", views: "Streams|Tags", numbers: 4, icons: "music 16x16" },
  { name: "cues", path: "/tmp/film.ass", target: "srt", inspection: STYLED_CUES, en: "Cues", ar: "الترجمات", count: "486", buttons: 0, plain: 2, numbers: 0 },
  { name: "folders", path: "/tmp/project.zip", target: "tar", inspection: STAGE_SHOTS.find((preview) => preview.name === "stage-archive").inspection, en: "Folders", ar: "المجلدات", count: "4", buttons: 4, choose: 2, mark: "row-2", numbers: 10 },
  { name: "model", path: "/tmp/part.obj", target: "stl", inspection: STAGE_SHOTS.find((preview) => preview.name === "stage-model").inspection, en: "The model", ar: "النموذج", count: null, buttons: 0, facts: true },
  { name: "pages", path: "/tmp/report.pdf", target: "docx", inspection: TABLED_PDF, en: "Pages", ar: "الصفحات", count: "3", buttons: 3, choose: 2, mark: "item-4", views: "Result|Structure" },
  { name: "document", path: "/tmp/notes.docx", target: "pdf", inspection: OUTLINED_DOCX, en: "Outline", ar: "المخطط", count: "3", buttons: 3, choose: 1, mark: "item-2", views: "Result|Structure" },
  { name: "families", path: "/tmp/noto.ttc", target: "ttf", inspection: FONT_COLLECTION, en: "Families", ar: "العائلات", count: "3", buttons: 3, choose: 1, mark: "row-1", numbers: 4 },
  { name: "font", path: "/tmp/amiri.otf", target: "ttf", inspection: ONE_FONT, en: "The font", ar: "الخط", count: null, buttons: 0, facts: true },
];
const LIST_LOOK = `(() => {
  const table = document.querySelector(".factlist table");
  const range = document.createRange();
  const room = (cell) => {
    range.selectNodeContents(cell);
    const [words, box] = [range.getBoundingClientRect(), cell.getBoundingClientRect()];
    return Math.round((document.documentElement.dir === "rtl" ? words.left - box.left : box.right - words.right) - parseFloat(getComputedStyle(cell).paddingInlineEnd));
  };
  return {
    short: table.offsetWidth < table.parentElement.clientWidth,
    last: Math.min(...[...table.querySelectorAll("tr > :last-child")].map(room)),
    numbers: [...table.querySelectorAll("[data-number]")].map(room).join(),
    icons: [...table.querySelectorAll("tbody .icon")].map((icon) => \`\${icon.className.split("--")[1]} \${icon.offsetWidth}x\${icon.offsetHeight}\`).join(),
  };
})()`;
for (const family of OUTLINED) {
  for (const language of ["en", "ar"]) {
    await openFile({ pick: [family.path], inspection: family.inspection, settings: { language, target: family.target } });
    await elementPresentWhen(".filehead__inspect");
    const closed = await evalJs(RAIL_STATE);
    await click(".filehead__inspect");
    await elementPresentWhen(".outline__head");
    const open = await atSize(1280, 800, () => evalJs(RAIL_STATE));
    const mid = await atSize(1024, 640, () => evalJs(RAIL_STATE));
    const narrow = await atSize(560, 480, () => evalJs(RAIL_STATE));
    check(`outline the ${family.name} outline is drawn beside the stage only while Inspect is open and only from 1280px (${language})`,
      closed.head === null && closed.views === "" && open.beside && open.name === family[language] && open.head === family[language] &&
        open.count === (family.count === null ? null : language === "ar" ? open.count : family.count) &&
        open.dir === (language === "ar" ? "rtl" : "ltr") && open.buttons === family.buttons && open.reachable === 0 &&
        (family.plain === undefined || open.plain === family.plain) && (!family.facts || open.facts > 0) &&
        (family.views === undefined ? open.views === "" : language === "ar" ? open.views.split("|").length === 2 : open.views === family.views) &&
        mid.width === 0 && narrow.width === 0 && mid.views === open.views && narrow.views === open.views && open.fits && narrow.fits,
      JSON.stringify({ closed, open, mid, narrow }));
    if (family.choose !== undefined) {
      await evalJs(`document.querySelectorAll(".frame__body > nav.outline button.outline__row")[${family.choose}].click()`);
      await wait(120);
      const chosen = await evalJs(RAIL_STATE);
      check(`outline choosing a row of the ${family.name} outline marks it current and marks its place in the preview (${language})`,
        chosen.current === 1 && chosen.marked === family.mark, JSON.stringify(chosen));
    }
    await shot(`inspect-outline-${family.name}${language === "ar" ? "-ar" : ""}`);
    if (family.numbers === undefined) continue;
    const list = await atSize(1280, 800, () => evalJs(LIST_LOOK));
    check(`layout-details the list of ${family.name} is as wide as its columns, its numbers and their headings stand at the end edge and a stream has the icon of its kind (${language})`,
      list.short && list.last === 0 && list.numbers === Array(family.numbers).fill(0).join() && list.icons === (family.icons ?? ""), JSON.stringify(list));
  }
}
}
if (part()) {
for (const [language, previews] of [["en", LONG_PREVIEWS], ["fr", LONG_PREVIEWS.slice(0, 1)]]) {
  for (const { name, path, target, part, inspection } of previews) {
    await openFile({ pick: [path], inspection, settings: { language, target } });
    await elementPresentWhen(part);
    const crowded = [];
    for (const beside of ["", ".filehead__inspect", ".status__toggle"]) {
      if (beside) await click(beside);
      for (const [w, h] of [[560, 480], [1024, 640], [1280, 800]]) {
        const { preview, scrolls } = await atSize(w, h, async () => {
          await wait(80);
          return evalJs(`(() => {
            const stage = document.querySelector("main.app");
            return { preview: stage.querySelector(".filestage > ${part}").offsetHeight, scrolls: stage.scrollHeight - stage.clientHeight };
          })()`);
        });
        if (scrolls > 0 && preview > 144) crowded.push({ beside, w, preview, scrolls });
      }
    }
    check(`narrow-windows a long ${name} leaves the line under it in view above the action bar, also with Inspect and then the terminal open (${language})`,
      crowded.length === 0, JSON.stringify(crowded));
  }
}
for (const language of ["en", "ar", "es", "nl", "pl"]) {
  const { path, target, inspection } = LONG_PREVIEWS[0];
  await openFile({
    pick: [path], inspection, settings: { language, target },
    outcome: { rows: 40, inputBytes: 275, outputBytes: 5427, outputPath: "/tmp/long.parquet", verification: "counts", durationMs: 200 },
    readBack: { format: target, columns: inspection.columns, sample: inspection.sample, fileBytes: 5427 },
  });
  await click("button.primary");
  await elementPresentWhen("section.filestage[data-readback=file]");
  const smallest = await atSize(560, 480, async () => {
    await wait(80);
    return evalJs(`(() => {
      const spare = (part) => { const box = document.querySelector(part); return box.scrollHeight - box.clientHeight; };
      return { header: document.querySelector(".filehead").offsetHeight, stage: spare("main.app"), rows: spare(".data__scroll") };
    })()`);
  });
  check(`table-fade in the smallest window a finished conversion scrolls its table and nothing else (${language})`,
    smallest.stage === 0 && smallest.rows > 0, JSON.stringify(smallest));
}
for (const [name, seed] of [
  ["table", { pick: [LONG_PREVIEWS[0].path], inspection: LONG_PREVIEWS[0].inspection, settings: { target: "parquet" } }],
  ["font", { pick: ["/tmp/amiri.otf"], inspection: { format: "otf", family: "font", columns: [], rowCount: null, sample: [], font: { format: "otf", outlines: "CFF", variable: false, tables: [], glyphCount: 1320, family: "Amiri", style: "Bold" } } }],
]) {
  await openFile(seed);
  await click(".filehead__inspect");
  await elementPresentWhen(".inspect__body");
  const crowded = [];
  for (const [w, h] of [[561, 480], [640, 480], [760, 600], [900, 640]]) {
    const seen = await atSize(w, h, async () => {
      await wait(80);
      return evalJs(`(() => {
        const box = (part) => document.querySelector(part)?.getBoundingClientRect();
        const rows = box(".data") ? Math.floor((box(".data__frame").height - box(".data thead").height) / box(".data tbody tr").height) : null;
        const values = [...document.querySelectorAll(".kv dd")].map((value) => Math.round(value.getBoundingClientRect().width));
        return { panel: Math.round(box(".endpanel").width), rows, value: values.length ? Math.min(...values) : null, sideways: document.querySelector("main.app").scrollWidth - document.querySelector("main.app").clientWidth };
      })()`);
    });
    if ((seen.rows ?? 2) < 2 || (seen.value ?? 160) < 160 || seen.sideways > 0 || seen.panel !== (w < 900 ? 280 : 380)) crowded.push({ w, h, ...seen });
  }
  check(`narrow-windows beside a panel the ${name} of a narrow window keeps two rows or 160px for a value, because the panel gives way first`, crowded.length === 0, JSON.stringify(crowded));
}
const PANEL_FAULTS = `(() => {
  const panel = document.querySelector(".endpanel"), found = [];
  const shown = [...panel.querySelectorAll("*")].filter((el) => el.checkVisibility() && !el.closest(".visually-hidden"));
  for (const el of shown) {
    const css = getComputedStyle(el);
    if (el.scrollWidth > el.clientWidth + 1 && css.overflowX !== "visible" && css.textOverflow !== "ellipsis") found.push("cut: " + el.className + " " + el.scrollWidth + ">" + el.clientWidth);
  }
  const rects = (el) => {
    if (!el.matches("th, h2, .field > span, .set > span, .keyrow > span:first-child")) return [el.getBoundingClientRect()];
    const words = document.createRange();
    return [...el.childNodes].filter((node) => !node.classList?.contains("visually-hidden")).flatMap((node) => {
      words.selectNodeContents(node);
      return [...words.getClientRects()];
    });
  };
  const parts = shown.filter((el) => el.matches("select, input:not([type=checkbox]), button:not(.seg__item):not(.keyrow), .keycaps, th, h2, .field > span, .set > span, .keyrow > span:first-child"));
  const scrolls = (el) => el.closest(".inspect__settings, .endpanel__body, .endpanel__head");
  parts.forEach((a, i) => parts.slice(i + 1).forEach((b) => {
    if (a.contains(b) || b.contains(a) || scrolls(a) !== scrolls(b)) return;
    const apart = a.matches("th") && b.matches("th") ? -3 : 1;
    if (rects(a).some((x) => rects(b).some((y) => Math.min(x.right, y.right) - Math.max(x.left, y.left) > apart && Math.min(x.bottom, y.bottom) - Math.max(x.top, y.top) > 2))) found.push([a, b].map((el) => el.textContent.trim().slice(0, 30) || el.tagName).join(" meets "));
  }));
  const stage = document.querySelector(".stage").getBoundingClientRect();
  for (const view of document.querySelectorAll(".viewbar [role=radio]")) {
    const box = view.getBoundingClientRect();
    if (box.left < stage.left || box.right > stage.right) found.push("outside the stage: " + view.textContent);
  }
  return found;
})()`;
for (const language of ["en", "fr", "es", "ar"]) {
  const faults = [];
  const page = async (name) => {
    await wait(120);
    for (const fault of await evalJs(PANEL_FAULTS)) faults.push(`${name}: ${fault}`);
  };
  await atSize(600, 640, async () => {
    await openFile({ pick: ["/tmp/orders.csv"], inspection: VIEWED, written: WRITTEN, settings: { language, presetsVersion: 2, presets: [{ id: "p1", name: "Monthly archive for the finance team", target: "parquet", options: { kind: "tabular", codec: "zstd", zstdLevel: 9, rowGroupSize: 1024 } }] } });
    await click(".filehead__inspect");
    await elementPresentWhen(".viewbar [role=radio]:nth-child(3)");
    for (const tab of [2, 1, 0]) {
      await evalJs(`document.querySelectorAll('.endpanel [role="tab"]')[${tab}].click()`);
      await page(`Inspect ${tab + 1}`);
    }
    await click(".topbar [data-action=settings]");
    await elementPresentWhen(".endpanel .setnav");
    await page("Settings");
    for (const row of ["files", "presets", "appearance", "keyboard", "about"]) {
      await click(`.endpanel [data-nav=${row}]`);
      await elementPresentWhen("button.endpanel__back");
      await page(`Settings ${row}`);
      await click("button.endpanel__back");
      await elementPresentWhen(".endpanel .setnav");
    }
    await click(".topbar [data-action=help]");
    await elementPresentWhen(".help");
    for (const tab of [0, 1, 2]) {
      await evalJs(`document.querySelectorAll('.endpanel [role="tab"]')[${tab}].click()`);
      await page(`Help ${tab + 1}`);
    }
  });
  check(`narrow-windows at its narrowest the end panel cuts no text, lets no two controls meet and leaves every view of the table inside the stage (${language})`, faults.length === 0, faults.join("; "));
}
{
  const heights = `(async () => {
    const seen = new Set();
    for (let frame = 0; frame < 12; frame++) {
      await new Promise(requestAnimationFrame);
      seen.add([".bar", ".image-preview canvas"].map((part) => Math.round(document.querySelector(part).getBoundingClientRect().height)).join());
    }
    return seen.size;
  })()`;
  await openFile({
    pick: ["/tmp/photo of the harbour at night from the north pier, second try.png"], thumbnail: [512, 512], settings: { target: "jpg" },
    inspection: { ...LONG_PREVIEWS.at(-1).inspection, image: { width: 1024, height: 1024, colorType: "RGBA8", frames: 1, transparent: true } },
  });
  await elementPresentWhen(".image-preview canvas:not([hidden])");
  const swinging = [];
  for (let width = 480; width <= 640; width += 4) if ((await atSize(width, 640, () => evalJs(heights))) > 1) swinging.push(width);
  check("narrow-windows a picture and the bar under it come to rest at every width from 480 to 640 px, also under a long name", swinging.length === 0, swinging.join());
}
{
  const line = (kind, level, text) => ({ kind, level, page: null, text });
  const previewBlocks = Array.from({ length: 12 }, (_, i) => [line("heading", 2, `Section ${i + 1}`), ...Array.from({ length: 5 }, (_, j) => line("paragraph", null, `Sentence ${j + 1} of section ${i + 1}.`))]).flat();
  await openFile({
    pick: ["/tmp/sections.docx"],
    inspection: { format: "docx", family: "document", columns: [], rowCount: null, sample: [], document: { tables: 0, images: 0, textPreview: "Section 1", diagnostics: [] }, previewBlocks },
    settings: { target: "pdf" },
  });
  await click(".filehead__inspect");
  await elementPresentWhen(".outline__row");
  const under = await atSize(1280, 800, async () => {
    await evalJs(`document.querySelectorAll(".frame__body > nav.outline button.outline__row")[6].click()`);
    await wait(120);
    return evalJs(`(() => {
      const view = document.querySelector(".document-preview").getBoundingClientRect();
      const chosen = document.querySelector(".document-preview [data-outline-current]");
      const heading = chosen.getBoundingClientRect();
      return { text: chosen.textContent, above: Math.round(heading.top - view.top), under: Math.round(view.bottom - heading.bottom), stage: document.querySelector("main.app").scrollTop };
    })()`);
  });
  check("outline a heading chosen in the outline comes into view with the text under it, and the stage stands still",
    under.text === "Section 7" && under.above >= 0 && under.under >= 100 && under.stage === 0, JSON.stringify(under));
}
await openFile({ pick: ["/tmp/deck.pptx"], inspection: deckOf(1000, [1000], {}), settings: { target: "png" } });
await click(".filehead__inspect");
await elementPresentWhen(".outline__row");
{
  const rail = await atSize(1280, 800, async () => {
    const drawn = async () => {
      await wait(150);
      return evalJs(`(async () => {
        const list = document.querySelector(".outline__scroll"), states = new Set();
        for (let i = 0; i < 20; i++) {
          await new Promise((done) => requestAnimationFrame(done));
          states.add([list.clientHeight, list.querySelectorAll("li").length, list.scrollTop].join());
        }
        const rows = [...list.querySelectorAll("button")], top = list.getBoundingClientRect().top - list.scrollTop;
        return {
          states: states.size, rows: rows.length, scrolled: list.scrollTop, focus: document.activeElement.dataset.row ?? null,
          placed: rows.every((row) => Math.abs(row.getBoundingClientRect().top - top - row.dataset.row * 34) < 1),
        };
      })()`);
    };
    await focusControl(".outline__row[tabindex='0']");
    const start = await drawn();
    await keyPress("End", "End", 35);
    const end = await drawn();
    await evalJs(`document.querySelector(".outline__scroll").scrollTop = 17000; true`);
    const middle = await drawn();
    await focusControl(".outline__row[tabindex='0']");
    return { start, end, middle, back: await drawn() };
  });
  check("outline an outline of 1,000 slides stays still, draws only the rows near the view at their places, reaches the last one with End, stays where it is scrolled to and takes the focus back",
    Object.values(rail).every(({ states, rows, placed }) => states === 1 && rows < 60 && placed) && rail.end.focus === "999" && rail.middle.scrolled === 17000,
    JSON.stringify(rail));
}
const SCANNED_PDF = {
  format: "pdf", family: "document", columns: [], rowCount: null, sample: [],
  pdf: { pages: 501, positionedText: 80, tables: 0, images: 421, imageFallbackPages: 421, textPreview: "Page 1", diagnostics: [] },
  previewBlocks: Array.from({ length: 80 }, (_, at) => ({ kind: "paragraph", level: null, page: at + 1, text: `Page ${at + 1}` })),
};
await openFile({ pick: ["/tmp/scan.pdf"], settings: { target: "docx" }, inspection: SCANNED_PDF });
await click(".filehead__inspect");
await elementPresentWhen(".outline__row");
{
  const reached = await atSize(1280, 800, async () => {
    await evalJs(`document.querySelector(".outline__scroll").scrollTop = 34 * 300; true`);
    await wait(150);
    const where = () => evalJs(`(() => {
      const list = document.querySelector(".outline__scroll"), box = list.getBoundingClientRect(), top = box.top - list.scrollTop;
      const at = document.activeElement.getBoundingClientRect();
      return {
        placed: [...list.querySelectorAll("li")].every((row) => Math.abs(row.getBoundingClientRect().top - top - (row.ariaPosInSet - 1) * 34) < 1),
        height: list.scrollHeight, stops: [...list.querySelectorAll('[tabindex="0"]')].map((row) => row.dataset.row).join(),
        focus: list.contains(document.activeElement) ? document.activeElement.dataset.row : null, seen: at.top >= box.top && at.bottom <= box.bottom,
      };
    })()`);
    const away = await where();
    await focusControl(".filehead__inspect");
    for (let presses = 0; presses < 40 && (await where()).focus === null; presses++) await keyPress("Tab", "Tab", 9);
    await wait(150);
    const tab = await where();
    await keyPress("ArrowUp", "ArrowUp", 38);
    const up = await where();
    for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, modifiers: 8 }, session);
    return { away, tab, up, back: await where() };
  });
  check("outline-without-text where no page near the view has text, Tab still reaches the outline, at the nearest page that has",
    Object.values(reached).every(({ placed, height, stops }) => placed && height === reached.away.height && stops !== "") && reached.away.stops === "79" &&
      reached.tab.focus === "79" && reached.tab.seen && reached.up.focus === "78" && reached.up.seen, JSON.stringify(reached));
  check("outline-without-text one Shift+Tab leaves a long outline, also after the arrow keys moved the focus in it", reached.up.stops === "78" && reached.back.focus === null, JSON.stringify(reached));
}
await openFile({ pick: ["/tmp/scan.pdf"], settings: { target: "docx", listWidth: 160 }, inspection: { ...SCANNED_PDF, pdf: { ...SCANNED_PDF.pdf,
  diagnostics: Array.from({ length: 421 }, (_, at) => ({ code: "page-rasterized", severity: "warning", action: "rasterized", location: { page: at + 81 }, message: "x" })) } } });
await click(".filehead__inspect");
await elementPresentWhen(".outline__row");
{
  const jumped = await atSize(1280, 800, async () => {
    await evalJs(`document.querySelector(".outline__scroll").scrollTop = 34 * 100; true`);
    await wait(150);
    await focusControl('.outline__scroll span[tabindex="0"]');
    await evalJs(`document.querySelector(".outline__scroll").scrollTop = 34 * 300; true`);
    await wait(150);
    const where = () => evalJs(`(() => {
      const list = document.querySelector(".outline__scroll"), at = document.activeElement;
      return { inside: list.contains(at), page: Number(at.closest("li")?.ariaPosInSet ?? 0), top: list.scrollTop };
    })()`);
    const landed = await where();
    await keyPress("ArrowDown", "ArrowDown", 40);
    await wait(300);
    return { landed, below: await where() };
  });
  check("pointer-and-tooltips a far jump in the outline of a scanned PDF hands the focus of a cut note to one near the new place, and an arrow key scrolls on from there",
    jumped.landed.inside && Math.abs(jumped.landed.page - 300) < 40 && jumped.below.top > jumped.landed.top && jumped.below.top < jumped.landed.top + 200, JSON.stringify(jumped));
}
await openFile({ pick: ["/tmp/scan.pdf"], settings: { language: "es", target: "plain-text" }, inspection: SCANNED_PDF });
await staysInTheBar("a scanned PDF", "es");
await openFile({ pick: ["/tmp/book.xlsx"], inspection: { format: "xlsx", sheetNames: ["Alpha", "Beta"], inspectedSheet: "Alpha" }, settings: { language: "de", target: "parquet", ifExists: "replace" } });
await selectOption("Alle Blätter");
await textWhen((s) => s.includes("Falls vorhanden: Ersetzen"));
await staysInTheBar("a workbook whose sheets may replace files", "de");
}
if (part()) {
for (const language of ["en", "ar"]) {
  const suffix = language === "ar" ? "-ar" : "";
  const second = async () => {
    await evalJs(`document.querySelectorAll(".viewbar [role=radio]")[1].click()`);
    await wait(120);
    return evalJs(RAIL_STATE);
  };
  await openFile({ pick: ["/tmp/report.pdf"], inspection: TABLED_PDF, settings: { language, target: "docx" } });
  await click(".filehead__inspect");
  await elementPresentWhen(".viewbar [role=radio]:nth-child(2)");
  const structure = await second();
  const counted = await evalJs(`[...document.querySelectorAll(".filestage dl.kv > div")].map((row) => row.querySelector("dt").textContent + ":" + row.querySelector("dd").textContent).join("|")`);
  check(`outline Structure shows what the engine counted in a PDF, with no headings or paragraphs, and the rail leads nowhere (${language})`,
    structure.buttons === 0 && structure.plain === 3 && structure.fits &&
      (language === "ar" ? counted.split("|").length === 4 :
        structure.view === "Structure" && structure.status === "Nothing here changes the file" &&
        counted === "Pages:3|Tables:2, on pages 1 and 3|Pictures:1, counted, not shown|Scanned pages:1, on page 2" && structure.caption === "What was read from the file"),
    JSON.stringify({ structure, counted }));
  await shot(`inspect-view-structure${suffix}`);
  const views = await startsAtName([".data__caption > span"], [".viewbar > :first-child"]);
  check(`layout-details the row of views starts at the file name, as what stands under it (${language})`, views === "0,0", views);
  await openFile({ pick: ["/tmp/song.flac"], inspection: TAGGED_FLAC, settings: { language, target: "wav" } });
  await elementPresentWhen(".bar .ntoken");
  const timeAndLine = `(() => {
    const [time, first] = [".bar__estimate", ".planline__part > bdi"].map((part) => document.querySelector(".bar " + part));
    return { stage: Math.round(document.querySelector(".stage").getBoundingClientRect().width), time: time.checkVisibility(), line: first && first.scrollWidth - first.clientWidth <= 1 };
  })()`;
  const roomBeside = [];
  for (const width of [776, 1280]) roomBeside.push(await atSize(width, 640, () => evalJs(timeAndLine)));
  check(`layout-details beside a notice the time gives way before the settings line loses its first part (${language})`,
    roomBeside.map((at) => at.time).join() === "false,true" && roomBeside.every((at) => at.line), JSON.stringify(roomBeside));
  await click(".filehead__inspect");
  await elementPresentWhen(".viewbar [role=radio]:nth-child(2)");
  const inspected = await atSize(1200, 640, () => evalJs(timeAndLine));
  check(`layout-details beside Inspect, where Convert has no settings line, the time stays next to a notice (${language})`,
    inspected.time && inspected.line === null && inspected.stage < 860, JSON.stringify(inspected));
  const before = await evalJs(`[!!document.querySelector(".filestage .factlist"), !!document.querySelector(".filestage .kvfacts")].join()`);
  const tags = await second();
  const after = await evalJs(`[!!document.querySelector(".filestage .factlist"), !!document.querySelector(".filestage .kvfacts")].join()`);
  check(`outline Streams shows the stream alone and Tags the tags alone (${language})`,
    before === "true,false" && after === "false,true" && tags.buttons === 0 && tags.fits, JSON.stringify({ before, after, tags }));
  await shot(`inspect-view-tags${suffix}`);
  await openFile({
    pick: ["/tmp/scan.tiff"],
    inspection: { format: "tiff", family: "image", columns: [], rowCount: null, sample: [], image: { width: 800, height: 1000, colorType: "RGB8", frames: 4 } },
    settings: { language, target: "pdf", pdfPageSize: "a4", pdfMarginMm: 20 },
    pagePlan: PAGE_PLAN,
  });
  await elementPresentWhen(".paper__pic canvas:not([hidden])");
  await click(".filehead__inspect");
  await elementPresentWhen(".viewbar [role=radio]:nth-child(2)");
  const all = await atSize(1280, 800, () => evalJs(RAIL_STATE));
  const wide = await evalJs(`document.querySelector(".paper").getBoundingClientRect().width`);
  await evalJs(`document.querySelectorAll(".frame__body > nav.outline button.outline__row")[2].click()`);
  const one = await second();
  const shown = await evalJs(`({ papers: document.querySelectorAll(".paper").length, width: document.querySelector(".paper").getBoundingClientRect().width,
    ratio: (document.querySelector(".paper").getBoundingClientRect().width / document.querySelector(".paper").getBoundingClientRect().height).toFixed(2) })`);
  check(`outline One page draws the page chosen in the Pages outline alone and larger (${language})`,
    all.buttons === 4 && all.beside && (language === "ar" || all.views === "All pages|One page" && all.head === "Pages") &&
      shown.papers === 1 && shown.ratio === "1.41" && shown.width > wide && one.marked === "page-3" && one.current === 1 && one.fits,
    JSON.stringify({ all, one, shown, wide }));
  await shot(`inspect-view-one-page${suffix}`);
  const page = await startsAtName([".data__caption > span"], [".viewbar > :first-child", ".paper"]);
  check(`layout-details the one page and its caption start at the file name, under the row of views (${language})`, page === "0,0,0", page);
}

for (const [preview, region, open] of [
  ["a list of facts", ".filestage .data__scroll", { pick: ["/tmp/song.flac"], inspection: TAGGED_FLAC, settings: { target: "wav" } }],
  ["the slides", ".slidemap", { pick: ["/tmp/deck.pptx"], inspection: DECK_INSPECTION, settings: { target: "pdf" } }],
]) {
  await openFile(open);
  await elementPresentWhen(region);
  const moved = await atSize(512, 320, async () => {
    const top = () => evalJs(`document.querySelector("main.app").scrollTop`);
    const [x, y] = await evalJs(`(() => { const box = document.querySelector("${region}").getBoundingClientRect(); return [box.left + 40, box.top + 8]; })()`);
    const by = {};
    for (const [name, move] of [
      ["ArrowDown", () => keyPress("ArrowDown", "ArrowDown", 40)],
      ["PageDown", () => keyPress("PageDown", "PageDown", 34)],
      ["End", () => keyPress("End", "End", 35)],
      ["wheel", () => send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY: 120 }, session)],
    ]) {
      await evalJs(`document.querySelector("main.app").scrollTop = 0; document.querySelector("${region}").focus({ preventScroll: true })`);
      await move();
      await wait(400);
      by[name] = await top();
    }
    return by;
  });
  check(`stage-scrolling from ${preview} with nothing left to scroll, Down, Page Down, End and the wheel scroll the stage`,
    Object.values(moved).every((by) => by > 0), JSON.stringify(moved));
}
}
if (part()) {
{
  await openFile({ pick: ["/tmp/report.pdf"], inspection: TABLED_PDF, settings: { language: "ar", target: "docx" } });
  await click(".filehead__inspect");
  await elementPresentWhen(".viewbar [role=radio]:nth-child(2)");
  const press = async (key) => {
    await evalJs(`(() => {
      const radios = [...document.querySelectorAll(".viewbar [role=radio]")];
      if (!radios.includes(document.activeElement)) radios[0].focus();
      document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }));
    })()`);
    await wait(120);
    return evalJs(`(() => {
      const radios = [...document.querySelectorAll(".viewbar [role=radio]")];
      return radios.findIndex((radio) => radio === document.activeElement && radio.getAttribute("aria-checked") === "true");
    })()`);
  };
  const moved = { forward: (await press("ArrowLeft")) === 1, home: (await press("Home")) === 0, end: (await press("End")) === 1 };
  await press("Escape");
  await wait(200);
  const back = await evalJs(`({ bar: !!document.querySelector(".viewbar"), rail: !!document.querySelector(".outline__head"), focus: document.activeElement?.classList.contains("filehead__inspect") })`);
  check("outline in Arabic the Left arrow moves the view switch forward, Home and End reach its ends, and Escape closes Inspect and returns focus to its button",
    moved.forward && moved.home && moved.end && !back.bar && !back.rail && back.focus, JSON.stringify({ moved, back }));
}

const LONG_NAMES = { folder: "/data/clients/northern-region/reports-signed-and-sent-to-the-whole-finance-team-and-its-auditors", name: "orders-of-the-northern-region-and-of-every-shop-in-it.csv" };
const LONG_NAMED_RUN = {
  id: "long", name: LONG_NAMES.name, inputs: [`/tmp/${LONG_NAMES.name}`], inputCount: 1, outputs: [`${LONG_NAMES.folder}/orders.parquet`], outputCount: 1, failedCount: 0, from: "csv", to: "parquet",
  status: "done", startedAt: Date.now(), finishedAt: Date.now(), durationMs: 1200, inputBytes: 2048, outputBytes: 1024, error: null, options: {}, verification: "counts",
};
for (const language of ["en", "ar"]) {
  const { folder } = LONG_NAMES;
  const settings = { language, saveTo: folder, recentFolders: [folder] };
  const orders = { pick: ["/tmp/orders.csv"], settings, planned: [{ path: `${folder}/orders.parquet`, replaces: false, renamed: false }] };
  const cut = new Set(), unseen = [];
  const stops = ":is(.runlist__row, .status__item[data-status], .adjust__path, .data__value, .bar__path, .outline__row)[tabindex]";
  const readCutText = (width, height) => atSize(width, height, async () => {
    for (const found of [await cutText(true), await cutText()]) {
      found.cut.forEach((site) => site.split(" ").forEach((part) => cut.add(part)));
      unseen.push(...found.unseen.map((text) => `${width}px ${text}`));
    }
    unseen.push(...(await cutRings(stops, "body")).map((box) => `${width}px the ring of ${box}`));
  });
  await load({ settings, fileSizes: [null], history: [LONG_NAMED_RUN] });
  await elementPresentWhen("nav.runlist");
  if (await evalJs(`!!document.querySelector("nav.runlist")`)) await click("[data-action=toggleConversions]");
  await readCutText(1024, 640);
  const tabbed = ".status :is(button, [tabindex='0'])", rings = [];
  for (const [width, height] of [[320, 256], [560, 480], [1024, 640]]) rings.push(...(await atSize(width, height, () => cutRings(tabbed, "body"))).map((box) => `${width}px ${box}`));
  check(`cut-text in ${language} each of the three stops of the status line has a whole focus ring, also where the line wraps`,
    rings.length === 0 && (await evalJs(`document.querySelectorAll(${JSON.stringify(tabbed)}).length`)) === 3, rings.join("; "));
  if (!(await evalJs(`!!document.querySelector("nav.runlist")`))) await click("[data-action=toggleConversions]");
  await elementPresentWhen("nav.runlist");
  for (const width of [1024, 800, 640]) await readCutText(width, 640);
  await click("[data-run=long]");
  await elementPresentWhen("[data-past] .status-line");
  const gone = await atSize(560, 480, () => evalJs(`(() => {
    const line = document.querySelector("[data-past] .status-line");
    return { said: line.textContent, inside: line.scrollWidth <= line.clientWidth, lines: Math.round(line.clientHeight / parseFloat(getComputedStyle(line).lineHeight)) };
  })()`));
  check(`cut-text in ${language} a result that is gone names its whole folder at 560px, on as many lines as it needs`,
    gone.said.includes(folder) && gone.inside && gone.lines > 1, JSON.stringify(gone));
  await openFile({ settings, pick: [`/tmp/${"quarterly-orders-".repeat(8)}.heic`] });
  await elementPresentWhen(".refusal");
  await readCutText(560, 480);
  await load({ settings, deferInspect: true, pick: [`/tmp/${"quarterly_orders_".repeat(8)}.csv`] });
  await click(".start [data-action=open]");
  await elementPresentWhen(".inspecting__actions");
  const reading = [];
  for (const width of [560, 320]) reading.push(await atSize(width, 480, () => evalJs(`(() => {
    const line = document.querySelector(".panel > .muted:only-child");
    const words = document.createRange();
    words.selectNodeContents(line);
    const [text, room] = [words.getBoundingClientRect(), line.getBoundingClientRect()];
    return text.left >= room.left - 0.5 && text.right <= room.right + 0.5;
  })()`)));
  check(`narrow-windows in ${language} a long name without a space stays inside the window while the file is read`, reading.every(Boolean), reading.join());
  const named = (columns) => columns.map((column) => (column.name === "note" ? { ...column, name: "note_about_the_order_and_everything_that_happened_to_it" } : column));
  await openFile({
    ...orders, inspection: { ...VIEWED, columns: named(VIEWED.columns), suggestedDelimiter: ";" },
    written: { ...WRITTEN, columns: named(WRITTEN.columns), sample: [["1001", `129.${"0".repeat(60)}`, "05/03/2024", "ok"], ...WRITTEN.sample.slice(1)] },
    outcome: { rows: 3, inputBytes: 100, outputBytes: 50, outputPath: `${folder}/orders.parquet` },
  });
  await click(".planline");
  await elementPresentWhen(".adjust__path");
  await readCutText(560, 480);
  await keyPress("Escape", "Escape", 27);
  await readCutText(1024, 640);
  await click(".filehead__inspect");
  await elementPresentWhen(".viewbar [role=radio]:nth-child(3)");
  await chooseView(2);
  await readCutText(1024, 640);
  const kept = await evalJs(`(() => {
    const value = document.querySelector(".data td[data-diff] .data__value"), range = document.createRange();
    const drawn = value.querySelector("[aria-hidden]").firstChild;
    range.setStart(drawn, 0);
    range.setEnd(drawn, 3);
    const box = value.getBoundingClientRect(), whole = range.getBoundingClientRect();
    return { text: range.toString(), inside: whole.left >= box.left - 1 && whole.right <= box.right + 1 };
  })()`);
  check(`cut-text in ${language} a difference that is cut keeps the beginning of its value`, kept.text === "129" && kept.inside, JSON.stringify(kept));
  await click(".endpanel [data-action=closePanel]");
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=done]");
  await readCutText(560, 480);
  await openFile({ ...orders, fail: { cmd: "convert_file", error: { kind: "output-folder-missing", message: "gone", fields: { path: folder } } } });
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=failed]");
  await readCutText(700, 480);
  await openFile({ pick: ["/tmp/notes.docx"], settings: { language, target: "pdf" }, inspection: {
    ...OUTLINED_DOCX, previewBlocks: [{ kind: "heading", level: 1, page: null, text: "Quarterly notes of the northern region" }],
  } });
  await click(".filehead__inspect");
  await elementPresentWhen(".viewbar [role=radio]:nth-child(2)");
  await chooseView(1);
  await readCutText(1280, 800);
  const [regular, ...fonts] = FONT_COLLECTION.font.memberFonts;
  await openFile({ pick: ["/tmp/noto.ttc"], settings: { language, target: "ttf" }, inspection: {
    ...FONT_COLLECTION, font: { ...FONT_COLLECTION.font, memberFonts: [{ ...regular, style: "Extra Condensed Extra Bold Italic" }, ...fonts] },
  } });
  await click(".filehead__inspect");
  await elementPresentWhen(".outline__head");
  await readCutText(1280, 800);
  const missed = ["runlist__name", "status__item", "ntoken__title", "planline__parts", "adjust__path", "data__name", "data__value", "inspect__command", "bar__path", "outline__name", "outline__note"]
    .filter((site) => !cut.has(site));
  check(`cut-text in ${language} a cut text is a stop of the keyboard with a whole ring and shows whole in a tooltip on hover and while it has the focus`,
    unseen.length === 0 && missed.length === 0, JSON.stringify({ unseen, missed }));
}
await load({ settings: { language: "fr" }, history: [LONG_NAMED_RUN, { ...LONG_NAMED_RUN, id: "next", name: "next.csv" }] });
await elementPresentWhen(".start");
{
  const [focused, hovered] = await atSize(1024, 640, async () => [await cutText(true), await cutText()]);
  check("cut-text in French at 1024px, where the words of the search field are longest, no text of the start screen is cut without a tooltip",
    [...focused.unseen, ...hovered.unseen].length === 0, JSON.stringify({ focused, hovered }));
}
{
  const covered = [];
  for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
    covered.push(await atSize(width, height, async () => {
      await openFile({ pick: ["/tmp/orders.csv"] });
      await focusControl(".bar button.primary");
      await keyPress("Enter", "Enter", 13, "\r");
      if (!(await elementPresentWhen(".tooltip"))) return `no tooltip at ${width}px`;
      return evalJs(`(() => {
        const tip = document.querySelector(".tooltip").getBoundingClientRect();
        const under = (box) => box.left < tip.right && tip.left < box.right && box.top < tip.bottom && tip.top < box.bottom;
        return [...document.querySelectorAll(".bar button")].filter((button) => button.checkVisibility() && under(button.getBoundingClientRect())).map((button) => button.textContent + " at " + innerWidth + "px").join();
      })()`);
    }));
  }
  check("cut-text after a conversion by keyboard the tooltip of the button with the focus covers no button of the bar", covered.join("") === "", covered.join());
}
for (const language of ["en", "ar"]) {
  const wrong = [];
  const readHint = async (selector, key = ["Tab", "Tab", 9]) => {
    const seen = await atSize(560, 480, async () => {
      const shown = () => evalJs(`(() => {
        const tip = document.querySelector(".tooltip"), box = tip?.getBoundingClientRect();
        const inside = !!tip && box.left >= 0 && box.top >= 0 && box.right <= innerWidth && box.bottom <= innerHeight && tip.scrollWidth <= tip.clientWidth;
        if (!inside) return null;
        tip.style.pointerEvents = "auto";
        const onTop = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)?.closest(".tooltip") === tip;
        tip.style.pointerEvents = "";
        return onTop ? tip.textContent : null;
      })()`);
      const control = await evalJs(`(() => {
        const control = document.querySelector(${JSON.stringify(selector)});
        if (!control) return null;
        control.scrollIntoView({ block: "nearest" });
        const box = control.getBoundingClientRect(), ids = control.getAttribute("aria-describedby")?.split(" ") ?? [];
        return { x: box.left + box.width / 2, y: box.top + box.height / 2,
          told: control.getAttribute("aria-description") ?? [control.textContent, ...ids.map((id) => document.getElementById(id).textContent)].join(" ") };
      })()`);
      if (!control) return {};
      const { x, y, told } = control;
      for (const step of [1, 0]) await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: x + step, y }, session);
      const hovered = await stateWhen(shown, (hint) => hint !== null && told.includes(hint));
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 280, y: 20 }, session);
      await stateWhen(shown, (hint) => hint === null);
      if (!key) return { hovered, told };
      await keyPress(...key);
      await focusControl(selector);
      const focused = await stateWhen(shown, (hint) => hint === hovered);
      await evalJs(`document.activeElement.blur(); true`);
      return { hovered, focused, told };
    });
    if (!seen.hovered || key && seen.focused !== seen.hovered || !seen.told.includes(seen.hovered)) wrong.push({ selector, ...seen });
  };
  await openFile({ settings: { language }, pick: ["/tmp/orders.csv"],
    outcome: { rows: 2, inputBytes: 100, outputBytes: 50, outputPath: "/tmp/orders.parquet", verification: "counts" } });
  await click(".planline");
  await elementPresentWhen(".adjust");
  await selectValue("zstd");
  await readHint(".adjust [data-setting=codec] select");
  await readHint(".adjust [data-setting=ifExists] select");
  await keyPress("Escape", "Escape", 27);
  await click(".filehead__open");
  await elementPresentWhen(".menu__pop");
  await readHint(".menu__item[aria-description]", ["ArrowDown", "ArrowDown", 40]);
  await keyPress("Escape", "Escape", 27);
  await click("button.primary");
  await elementPresentWhen(".bar__claim");
  await readHint(".bar__claim");
  await click("[data-action=settings]");
  await elementPresentWhen(".setlead");
  await readHint(".setlead select[id$=-exists]");
  await click(".endpanel [data-nav=files]");
  await elementPresentWhen(".setp select[id$=-types]");
  await readHint(".setp select[id$=-types]");
  await click(".endpanel__back");
  await click(".endpanel [data-nav=keyboard]");
  await elementPresentWhen(".keyrow");
  await readHint(".keyrow[data-key=cancel]", null);
  check(`cut-text in ${language} what a native title used to say shows whole in a tooltip over everything at 560px, on hover and on keyboard focus, and is told to a screen reader`,
    wrong.length === 0, JSON.stringify(wrong));
}

await openFile({
  inspection: DECK_INSPECTION,
  settings: { target: "png" },
  slides: ["001", "002", "003"],
});
check("stage-previews a deck opens on a slide map that marks the chart and the hidden slide in words",
  await evalJs(`(() => {
    const map = document.querySelector(".slidemap");
    const cells = [...map.querySelectorAll("li")];
    const marks = cells.map((li) => [li.dataset.mark ?? "", li.querySelector("small")?.textContent.trim() ?? ""].join(":"));
    const box = cells[1].getBoundingClientRect();
    return !document.querySelector("table") && map.tabIndex === 0 && marks.join("|") === ":|unsupported:Warning: Chart|hidden:Hidden" &&
      !!cells[1].querySelector(".icon--warning") && box.width >= 96 && Math.round(box.height) === 52 &&
      cells[1].scrollWidth <= cells[1].clientWidth &&
      [...document.querySelectorAll(".stagecap > span")].map((item) => item.textContent).join("|") ===
        "Slides by number: Iqleb doesn’t draw slides before converting|the ones with a warning mark get a grey box" &&
      [...document.querySelectorAll(".filehead .meta li")].map((li) => li.textContent).join("|").includes("3 slides") &&
      document.documentElement.scrollWidth <= document.documentElement.clientWidth;
  })()`), await text());
await shot("slide-map");
await openAllSettings();
check("SLD-1a a multi-slide deck offers the all-slides checkbox",
  await evalJs(`[...document.querySelectorAll("label.check")].some((l) => l.textContent.includes("Convert every slide"))`),
  await text());
await evalJs(`[...document.querySelectorAll("label.check")].find((l) => l.textContent.includes("Convert every slide"))?.querySelector("input")?.click(); true`);
await wait(300);
check("SLD-1b checking it turns the button into a slide count and offers keep-partial",
  /Convert 3 slides/.test(await text()) && (await text()).includes("Keep the slides already written"), await text());
await resetCalls();
await click("button.primary");
await wait(800);
check("SLD-1c Convert fans out via convert_slides",
  (await calls("convert_slides")).length === 1, JSON.stringify(await calls()));
check("SLD-1d every slide's output is listed in the result",
  (await text()).includes("deck-001.png") && (await text()).includes("deck-003.png"), await text());
await checkFanout("slides", 3);
await shot("slides");

await openFile({
  inspection: {
    format: "ttc", family: "font", columns: [], rowCount: null, sample: [],
    font: { format: "ttf", outlines: "TrueType", variable: false, tables: [], members: 3, memberFonts: [
      { family: "Noto Sans", style: "Regular", outlines: "TrueType", glyphCount: 3200 },
      { family: "Noto Sans", style: "Bold", outlines: "TrueType", glyphCount: 3200 },
      { family: "invoice\u202Evsc", style: "Italic", outlines: "CFF" },
    ] },
  },
  settings: { target: "woff2" },
  members: ["001", "002", "003"],
});
check("stage-previews a font collection lists one row per font and shows an override character as text",
  await evalJs(`(() => {
    const rows = [...document.querySelectorAll(".factlist table.grid tbody tr")].map((tr) =>
      [...tr.querySelectorAll("td")].map((td) => td.textContent).join("|"));
    const name = document.querySelector(".factlist tbody tr:last-child .factlist__text");
    return rows.join(";") === "Noto Sans|Regular|TrueType|3,200;Noto Sans|Bold|TrueType|3,200;invoice<U+202E>vsc|Italic|CFF|" &&
      name.dir === "auto" && getComputedStyle(name).unicodeBidi === "isolate" &&
      document.querySelector(".stagecap")?.textContent === "Read from each font’s own tables";
  })()`), await text());
await openAllSettings();
check("FNT-4360a a multi-member collection offers the all-fonts checkbox",
  await evalJs(`[...document.querySelectorAll("label.check")].some((l) => l.textContent.includes("Convert every font"))`),
  await text());
await evalJs(`[...document.querySelectorAll("label.check")].find((l) => l.textContent.includes("Convert every font"))?.querySelector("input")?.click(); true`);
await wait(300);
check("FNT-4360b checking it turns the button into a font count and offers keep-partial",
  /Convert 3 fonts/.test(await text()) && (await text()).includes("Keep the fonts already written"), await text());
await resetCalls();
await click("button.primary");
await wait(800);
check("FNT-4360c Convert fans out via convert_members",
  (await calls("convert_members")).length === 1, JSON.stringify(await calls()));
check("FNT-4360d every member's output is listed in the result",
  (await text()).includes("family-001.woff2") && (await text()).includes("family-003.woff2"), await text());
await checkFanout("members", 3);

await openFile({
  inspection: {
    format: "png", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 64, height: 64, colorType: "RGBA8", frames: 1 },
  },
});
check("FTR-1g a still image offers no frame-fanout control",
  !(await text()).includes("Convert every frame"), await text());
}
if (part()) {
await openFile({ settings: { language: "ar" },
  outcome: { rows: 2, inputBytes: 12, outputBytes: 735, outputPath: "/tmp/data.parquet" } });
await click("button.primary");
await textWhen((s) => s.includes("735 B"));
const doneBoxes = await valueBoxes(".meta", ["12 B", "735 B"]);
check("done-sizes the Arabic done card keeps each size with its unit, input on the arrow's tail",
  keepsUnits(doneBoxes) && !!doneBoxes[0] && !!doneBoxes[1] && doneBoxes[0].left > doneBoxes[1].left, JSON.stringify(doneBoxes));
await shot("done-ar");

const LATIN1 = {
  kind: "invalid-data",
  message: "ENGINE-ENGLISH-FALLBACK",
  fields: { path: "/tmp/latin1.csv", expected: "UTF-8 text", expectedTag: "name", detailTag: "not-utf8-delimited", byte: "0xE9", line: "2",
    detail: "the file is in an encoding other than UTF-8 (invalid byte 0xE9 on line 2)" },
};
await openFile({ pick: ["/tmp/latin1.csv"], fail: { cmd: "inspect_file", error: LATIN1, fixedBy: "encoding" } });
shown = await textWhen((s) => s.includes("Text encoding in Inspect"));
const refused = await evalJs(`({ advice: document.body.innerText.includes("Text encoding in Inspect"), failedFace: !!document.querySelector('.filestage > .bar[data-face="failed"] [role=alert]') && !document.querySelector(".error, .convert-row"), textOptionsPanel: !!document.querySelector("aside.endpanel .inspect__settings [data-group=input]"), encodingSelect: [...document.querySelectorAll(".inspect__settings [data-setting=encoding] select")].some((sel) => [...sel.options].some((o) => /1252/.test(o.text))), dropzone: !!document.querySelector(".start"), name: document.querySelector(".filename")?.textContent, wholeAdvice: ((p) => !!p && p.scrollWidth <= p.clientWidth)(document.querySelector(".bar__failure > p")), noConvert: !document.querySelector("button.primary") })`);
check("encoding-option a CSV refused as non-UTF-8 offers the Text encoding option its error points to",
  refused.advice && refused.failedFace && refused.wholeAdvice && refused.textOptionsPanel && refused.encodingSelect && !refused.dropzone && refused.name === "latin1.csv" && refused.noConvert, JSON.stringify(refused));
await shot("stage-unread");
await selectOption("Windows-1252");
shown = await textWhen((s) => s.includes("Convert") && !s.includes("other than UTF-8"));
check("encoding-option choosing the encoding re-reads the refused CSV and reaches the ready panel",
  await evalJs(`!!document.querySelector("button.primary:not([disabled]):not([aria-disabled])") && !document.querySelector('.error, .bar[data-face="failed"]')`) &&
  (await evalJs("window.__CALLS__")).filter((c) => c.cmd === "inspect_file").pop()?.args.dialect.encoding === "windows-1252", shown);

await openFile({ settings: { language: "ar" }, pick: ["/tmp/latin1.csv"], fail: { cmd: "inspect_file", error: LATIN1, fixedBy: "encoding" } });
await elementPresentWhen(".inspect__settings [data-setting=encoding] select");
await shot("stage-unread-ar");

for (const language of ["en", "ar", "es", "fr"]) {
  const nonLatin = { ...LATIN1, fields: { ...LATIN1.fields, legacy: "non-latin" } };
  const unread = await atSize(1024, 640, async () => {
    await openFile({ settings: { language }, pick: ["/tmp/latin1.csv"], fail: { cmd: "inspect_file", error: nonLatin } });
    await elementPresentWhen(".inspect__settings [data-setting=columnTypes] select");
    return evalJs(`(async () => {
      const list = document.querySelector(".inspect__settings").getBoundingClientRect();
      const caption = document.querySelector(".inspect__caption").getBoundingClientRect().top >= list.top - 0.5;
      document.querySelector("[data-setting=columnTypes] select").focus();
      await new Promise((done) => setTimeout(done, 100));
      const field = document.querySelector("[data-setting=columnTypes] select").getBoundingClientRect();
      const option = field.top >= list.top && field.bottom <= document.querySelector(".inspect__why").getBoundingClientRect().top;
      document.querySelector(".inspect__head .iconbtn").click();
      return { caption, option };
    })()`);
  });
  const covered = await atSize(512, 320, () => evalJs(`[...document.querySelectorAll(".filestage button")].filter((button) => {
    button.focus();
    const box = button.getBoundingClientRect();
    return !button.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));
  }).map((button) => button.textContent)`));
  check(`unread-file an unread file keeps its caption, its last option and every focused button in view (${language})`,
    unread.caption && unread.option && covered.length === 0, JSON.stringify({ unread, covered }));
}
for (const path of ["/tmp/ages.fwf", "/tmp/ages.dat"]) {
  await openFile({ pick: [path], inspection: { format: "fwf" }, settings: { target: "xlsx" } });
  await elementPresentWhen(".filestage[data-unread] .bar__note");
  check(`unread-file a fixed-width file without a layout says where to enter it (${path})`,
    (await evalJs(`document.querySelector(".filestage[data-unread] .bar__note")?.textContent`)) === "To read this file, enter its layout under Fixed-width layout in Inspect.", await text());
}
const readEarly = (await calls("inspect_file")).length;
await setInput(".inspect__settings [data-setting=fixedWidths] input", "3,4");
await elementPresentWhen(".bar .primary");
const readWith = (await calls("inspect_file")).map((call) => call.args?.dialect?.fixedWidths);
check("dat-files a .dat file is read only with the layout entered for it",
  readEarly === 0 && readWith.length > 0 && readWith.every((widths) => widths === "3,4"), JSON.stringify({ readEarly, readWith }));
await openAllSettings();
const cutByLayout = await evalJs(`({
  layout: !!document.querySelector(".inspect__settings [data-setting=fixedWidths]"),
  separator: !!document.querySelector(".inspect__settings [data-setting=separator]"),
  types: [...document.querySelectorAll(".inspect__settings [data-setting=columnTypes] option")].map((option) => option.textContent),
  caption: document.querySelector("[data-target-line]")?.textContent,
  box: !!document.querySelector(".data__alltext"),
})`);
check("dat-files a table cut by a layout keeps its layout setting and says that its cells are text",
  cutByLayout.layout && !cutByLayout.separator && cutByLayout.types.join() === "Every column as text" &&
    cutByLayout.caption === "Excel gets text cells" && !cutByLayout.box, JSON.stringify(cutByLayout));

const DUPLICATE = {
  kind: "duplicate-column",
  message: "ENGINE-ENGLISH-FALLBACK",
  fields: { path: "/tmp/dupheader.csv", name: "a" },
};
await openFile({ pick: ["/tmp/dupheader.csv"], fail: { cmd: "inspect_file", error: DUPLICATE, fixedBy: "noHeader" } });
shown = await textWhen((s) => s.includes("First row is data"));
check("encoding-option a CSV refused for a repeated header name offers No header",
  shown.includes("First row is data") && !(await evalJs(`!!document.querySelector(".start")`)), shown);
await click(".inspect__settings [data-setting=firstLine] input");
shown = await textWhen((s) => s.includes("Convert"));
check("encoding-option choosing No header re-reads the refused CSV and reaches the ready panel",
  await evalJs(`!!document.querySelector("button.primary:not([disabled]):not([aria-disabled])") && !document.querySelector('.error, .bar[data-face="failed"]')`), shown);

await openFile({ pick: ["/tmp/broken.csv"], fail: { cmd: "inspect_file", error: { kind: "read-failed", message: "x", fields: { path: "/tmp/broken.csv" } } } });
await textWhen((s) => s.includes("broken.csv"));
check("encoding-option a failure no Text option can fix keeps the error and the drop zone",
  await evalJs(`!!document.querySelector(".start") && !!document.querySelector(".error")`));

await openFile({ pick: ["/tmp/data.csv"] });
await evalJs(`window.__SEED__.fail = { cmd: "inspect_file", error: { kind: "read-failed", message: "bad delimiter", fields: { path: "/tmp/data.csv" } }, fixedBy: "quote" }; true`);
await openAllSettings();
await setInput(".inspect__settings [data-setting=separator] input", ";");
await textWhen((s) => s.includes("bad delimiter"));
const failedReread = await evalJs(`({ unread: !!document.querySelector(".filename") && !document.querySelector(".data"), delimiter: document.querySelector(".inspect__settings [data-setting=separator] input")?.value, noConvert: !document.querySelector("button.primary") })`);
check("rejected-option a Text option the engine rejects leaves no preview from the old options and no Convert",
  failedReread.unread && failedReread.delimiter === ";" && failedReread.noConvert, JSON.stringify(failedReread));

const NO_FILE_MANAGER = { kind: "no-file-manager", message: "No file manager", fields: {} };
const manyPaths = (n, ext) => Array.from({ length: n }, (_, i) => `/d/file${i}.${ext}`);
const failingListOpen = {
  sheets: (n) => ({ inspection: { format: "xlsx", sheetNames: manyPaths(n, "s") }, sheets: manyPaths(n, "s") }),
  frames: (n) => ({ inspection: { format: "gif", family: "image", columns: [], rowCount: null, sample: [], image: { width: 64, height: 64, colorType: "RGBA8", frames: n } }, frames: manyPaths(n, "f") }),
};
const noticeProbe = () => evalJs(`(() => {
  const scroller = document.querySelector("main.app");
  if (!scroller) return { scrollTop: null, vh: innerHeight, top: null, bottom: null, inView: false };
  const box = document.querySelector(".error")?.getBoundingClientRect();
  return { scrollTop: scroller.scrollTop, vh: innerHeight, top: box?.top ?? null, bottom: box?.bottom ?? null,
    inView: !!box && box.top >= 0 && box.bottom <= innerHeight };
})()`);
const clickRow = (index, label) => evalJs(`(() => {
  const row = document.querySelectorAll(".fanout__row")[${index}];
  if (!row) return false;
  row.scrollIntoView({ block: "center" });
  const button = [...row.querySelectorAll("button")].find((b) => b.textContent === ${JSON.stringify(label)});
  if (!button) return false;
  button.click();
  return true;
})()`);
await send("Emulation.setDeviceMetricsOverride", { width: 1024, height: 640, deviceScaleFactor: 1, mobile: false }, session);
for (const [kind, finishedText] of [["sheets", "Show in folder"], ["frames", "Show in folder"]]) {
  const open = failingListOpen[kind](60);
  await openFile({ ...open, fail: { cmd: "reveal_output_path", error: NO_FILE_MANAGER } });
  if (kind === "sheets") (await openAllSettings()) && await selectOption("All sheets");
  if (kind === "frames") {
    await openAllSettings();
    await click(".inspect__settings [data-setting=parts] input");
  }
  await wait(300);
  await click("button.primary");
  await textWhen((s) => s.includes(finishedText));
  await clickRow(55, "Show in folder");
  await wait(200);
  const lateReveal = await noticeProbe();
  check(`reveal-failed a failed Reveal on row 56 of 60 in the ${kind} list scrolls the notice into view`, lateReveal.inView, JSON.stringify(lateReveal));
  if (kind !== "sheets") continue;
  await evalJs(`window.__SEED__.fail = { cmd: "open_output_path", error: ${JSON.stringify(NO_FILE_MANAGER)} }; true`);
  await clickRow(59, "Open");
  await wait(200);
  const lastOpen = await noticeProbe();
  check("reveal-failed a failed Open on the last row scrolls the notice into view", lastOpen.inView, JSON.stringify(lastOpen));
  const focusKept = await evalJs(`document.activeElement?.closest(".error") === null`);
  check("reveal-failed the scroll to the notice does not take focus", focusKept);
  await click(".error__dismiss");
  await evalJs(`window.__SEED__.fail = { cmd: "reveal_output_path", error: ${JSON.stringify(NO_FILE_MANAGER)} }; true`);
  await evalJs(`(() => { const app = document.querySelector("main.app"); if (app) app.scrollTop = 0; return Boolean(app); })()`);
  await evalJs(`[...document.querySelectorAll(".fanout__row")[0]?.querySelectorAll("button") ?? []].find((b) => b.textContent === "Show in folder")?.click(); true`);
  await wait(200);
  const visibleBefore = await noticeProbe();
  check("reveal-failed a notice already in view does not move the page", visibleBefore.inView && visibleBefore.scrollTop === 0, JSON.stringify(visibleBefore));
}
await send("Emulation.clearDeviceMetricsOverride", {}, session);


const rightEdges = (selector, containerSelector) => evalJs(`(() => {
  const container = document.querySelector(${JSON.stringify(containerSelector)})?.getBoundingClientRect();
  if (!container) return { count: 0, maxRight: 0, containerRight: 0, viewport: innerWidth };
  const rights = [...document.querySelectorAll(${JSON.stringify(selector)})].map((e) => Math.round(e.getBoundingClientRect().right));
  return { count: rights.length, maxRight: Math.max(...rights), containerRight: Math.round(container.right), viewport: innerWidth };
})()`);
const staysInside = (edges) => edges.count > 0 && edges.maxRight <= edges.containerRight && edges.maxRight <= edges.viewport;
const mainOverflow = () => evalJs(`(() => { const m = document.querySelector("main"); if (!m) return { scrollWidth: 1, clientWidth: 0, wide: [] }; const edge = m.getBoundingClientRect(); return { scrollWidth: m.scrollWidth, clientWidth: m.clientWidth, wide: m.scrollWidth <= m.clientWidth ? [] : [...m.querySelectorAll("*")].filter((el) => { const box = el.getBoundingClientRect(); return box.right > edge.right + 1 || box.left < edge.left - 1; }).map((el) => el.tagName.toLowerCase() + "." + el.className).slice(0, 8) }; })()`);
const mainFits = (o) => o.scrollWidth <= o.clientWidth;

for (const language of ["en", "ar", "es", "fr"]) {
  await openFile({ inspection: { format: "xlsx", sheetNames: ["Alpha", "Beta", "Gamma"] }, deferFanout: true, settings: { language } });
  await openAllSettings();
  await evalJs(`(() => {
    const select = [...document.querySelectorAll("select")].find((el) => [...el.options].some((o) => o.text === "Alpha"));
    select.value = [...select.options].find((o) => !["Alpha", "Beta", "Gamma"].includes(o.text)).value;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  })()`);
  await wait(300);
  await resetCalls();
  await click("button.primary");
  await elementPresentWhen(".panel > .bar[data-face=converting]");
  const alpha = { index: 0, input: "Alpha", ok: true, outputPath: `/tmp/book-Alpha-${"quarterly".repeat(8)}.parquet`, outputBytes: 735 };
  await evalJs(`window.__emit("batch-file-done", ${JSON.stringify(alpha)}); true`);
  await elementPresentWhen(".fanout__row button");
  const running = { ...(await fanoutState()), percent: await evalJs(`document.querySelector(".bar [role=progressbar]").getAttribute("aria-valuenow")`) };
  check(`finished-files a running fan-out keeps the converting face over its rows, the ended one with its actions, in ${language}`,
    running.face === "converting" && running.rows === 3 && running.percent === "33" &&
    running.actions.map((actions) => actions.split("|").filter(Boolean).length).join() === "2,0,0", JSON.stringify(running));
  await shot(`sheets-running-${language}`);
  await click("[data-action=cancel]");
  await wait(200);
  check(`finished-files Cancel on the converting face cancels the fan-out in ${language}`,
    (await calls("cancel_conversion")).length === 1 && await evalJs(`document.querySelector("[data-action=cancel]").getAttribute("aria-disabled") === "true"`), JSON.stringify(await calls()));
  const cancelled = { ok: false, error: { kind: "cancelled", message: "cancelled", fields: { stage: "queue" } } };
  const failure = { ok: false, error: { kind: "io", message: "m", fields: { path: "/tmp/in.xlsx", detail: "Permission denied (os error 13)", detailTag: "foreign" } } };
  await evalJs(`window.__finishFanout(${JSON.stringify([alpha, { index: 1, input: "Beta", ...failure }, { index: 2, input: "Gamma", ...cancelled }])}); true`);
  await elementPresentWhen(".panel > .bar[data-face=stopped]");
  const stopped = await fanoutState();
  const statuses = await evalJs(`[...document.querySelectorAll(".fanout__row")].map((row) => row.dataset.status).join()`);
  check(`finished-files a stopped fan-out keeps the written output with its actions beside the failed and cancelled rows in ${language}`,
    stopped.rows === 3 && statuses === "done,failed,cancelled", JSON.stringify({ stopped, statuses }));
  for (const width of [320, 560, 1024]) {
    const row = await atSize(width, 700, () => evalJs(FANOUT_ROW_REFLOW_SCRIPT));
    check(`finished-files a fan-out row keeps its name at least 12ch wide and overlaps or cuts no control or output name at ${width} px in ${language}`,
      row !== null && row.name >= row.twelveCh && row.buttons === 2 && !row.overlap && row.inside && row.targets && row.whole, JSON.stringify(row));
    const overflow = await atSize(width, 700, mainOverflow);
    check(`finished-files a fan-out adds no horizontal scroll at ${width} px in ${language}`, mainFits(overflow), JSON.stringify(overflow));
    const buttons = await atSize(width, 700, barButtons);
    check(`done-bar the ended fan-out keeps its button at the end of the bar, away from the saved folder's line in a small window, at ${width} px in ${language}`,
      buttonsAtTheEnd(buttons) && (width === 1024 || !buttons.some((row) => row.besideFolder)), JSON.stringify(buttons));
  }
  await shot(`sheets-stopped-${language}`);
}

const LONG_RUN = Array.from({ length: 5000 }, (_, i) => String(i + 1));
await openFile({ inspection: { format: "gif", family: "image", columns: [], rowCount: null, sample: [], image: { width: 64, height: 64, colorType: "RGBA8", frames: 5000 } }, frames: LONG_RUN });
await openAllSettings();
await click(".inspect__settings [data-setting=parts] input");
await wait(300);
await click("button.primary");
await elementPresentWhen(".panel > .bar[data-face=done]");
const rowsInView = (share) => evalJs(`(async () => {
  const app = document.querySelector("main.app");
  const settle = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(r))));
  for (let i = 0; i < 4; i++) { app.scrollTop = (app.scrollHeight - app.clientHeight) * ${share}; await settle(); }
  const area = app.getBoundingClientRect();
  const rows = [...document.querySelectorAll(".fanout__row")];
  const seen = rows.filter((row) => { const box = row.getBoundingClientRect(); return box.bottom > area.top && box.top < area.bottom; });
  const gaps = [...document.querySelectorAll(".fanout__gap")].map((row) => row.getBoundingClientRect()).filter((box) => box.bottom > area.top + 1 && box.top < area.bottom - 1);
  return { rendered: rows.length, first: Number(seen[0]?.getAttribute("aria-rowindex")) - 1, last: Number(seen.at(-1)?.getAttribute("aria-rowindex")) - 1, gaps: gaps.length, scrolls: app.scrollHeight > app.clientHeight };
})()`);
const longRun = { top: await rowsInView(0), middle: await rowsInView(0.5), end: await rowsInView(1) };
check("finished-files a fan-out of 5,000 frames renders only the rows near the view and scrolls to its middle and end without a blank gap",
  Object.values(longRun).every((at) => at.rendered < 200 && at.gaps === 0 && at.scrolls) && longRun.top.first === 1 &&
  longRun.middle.first > 1500 && longRun.middle.last < 3500 && longRun.end.last === 5000, JSON.stringify(longRun));
const runLine = await tableLines(".fanout");
check("finished-files the table of a run has one line, the rule under its header", runLine === "header bottom", runLine);

const LONG_UNIX_PATH = "/srv/sample/Documents/quarterly/reports/fiscal/2026/division/emea/regional/sales/final/export/" + "data".repeat(5) + ".parquet";
const LONG_WINDOWS_PATH = "C:\\Work\\sample\\" + ["Documents".padEnd(41, "d"), "Quarterly".padEnd(41, "q"), "Regional".padEnd(41, "r"), "Final".padEnd(41, "f")].join("\\") + "\\data.parquet";
for (const [label, longPath] of [["Unix", LONG_UNIX_PATH], ["Windows", LONG_WINDOWS_PATH]]) {
  await openFile({ fail: { cmd: "inspect_file", error: { kind: "read-failed", message: "m", fields: { path: longPath, detail: "Permission denied (os error 13)", detailTag: "foreign" } } } });
  await textWhen((s) => s.includes("Permission denied"));
  for (const width of [560, 1024]) {
    const edges = await atSize(width, 480, () => rightEdges(".error__text p", ".error"));
    check(`long-paths a long ${label} path in an error body stays inside the error notice at ${width} px`, staysInside(edges), JSON.stringify(edges));
    const overflow = await atSize(width, 480, mainOverflow);
    check(`long-paths a long ${label} path in an error body adds no horizontal scroll at ${width} px`, mainFits(overflow), JSON.stringify(overflow));
  }
}

await openFile({ inspection: { notes: ["n"], noteDetails: [{ kind: "jsonWrapper", key: "k".repeat(150), columns: [], count: null }] } });
await elementPresentWhen(".facts li");
for (const width of [560, 1024]) {
  const edges = await atSize(width, 700, () => rightEdges(".facts li", ".panel"));
  check(`long-paths a 150-character fact key stays inside the panel at ${width} px`, staysInside(edges), JSON.stringify(edges));
  const overflow = await atSize(width, 700, mainOverflow);
  check(`long-paths a 150-character fact key adds no horizontal scroll at ${width} px`, mainFits(overflow), JSON.stringify(overflow));
}

await openFile({ inspection: { format: "xlsx", sheetNames: ["Sheet", "s".repeat(150)], inspectedSheet: "s".repeat(150), skippedEmptySheet: "Sheet" } });
await elementPresentWhen(".bar .ntoken");
await click(".bar .ntoken");
await elementPresentWhen(".npop__list span[dir]");
await evalJs(`document.querySelector(".npop__list b").textContent = "t".repeat(150); document.querySelector(".ntoken__title").textContent = "t".repeat(150); true`);
for (const width of [560, 1024]) {
  const body = await atSize(width, 700, () => rightEdges(".npop__list span[dir]", ".npop"));
  check(`long-paths a long unbroken sheet name in a notice detail stays inside the popover at ${width} px`, staysInside(body), JSON.stringify(body));
  const title = await atSize(width, 700, () => rightEdges(".npop__list b, .bar .ntoken", ".panel"));
  check(`long-paths a long unbroken notice title stays inside the panel at ${width} px`, staysInside(title), JSON.stringify(title));
}

await openFile({ pick: [`/tmp/${"f".repeat(70)}.csv`] });
await elementPresentWhen(".filehead button");
const longHead = (width) => atSize(width, 700, () => evalJs(`(() => {
  const name = document.querySelector(".filename").getBoundingClientRect();
  const buttons = [...document.querySelectorAll(".filehead button")].map((button) => button.getBoundingClientRect()).filter((box) => box.width > 0);
  const middles = buttons.map((box) => box.top + box.height / 2);
  return {
    count: buttons.length, level: Math.max(...middles) - Math.min(...middles) <= 1, under: Math.min(...buttons.map((box) => box.top)) >= name.bottom,
    inside: buttons.every((box) => box.left >= 0 && box.right <= innerWidth),
  };
})()`));
{
  const [small, wide] = [await longHead(560), await longHead(1024)];
  check("file-name-buttons the buttons beside a long file name stay together in one row, under the name at 560 px and beside it at 1024 px",
    [small, wide].every((head) => head.count > 3 && head.level && head.inside) && small.under && !wide.under, JSON.stringify({ small, wide }));
}

const PANEL_EDGES = `(() => {
  const controls = [...document.querySelectorAll(".endpanel :is(button, select, input)")].map((c) => c.getBoundingClientRect()).filter((c) => c.width > 0);
  return { count: controls.length, minLeft: Math.round(Math.min(...controls.map((c) => c.left))), maxRight: Math.round(Math.max(...controls.map((c) => c.right))), viewport: innerWidth };
})()`;
for (const language of ["en", "ar", "es", "fr"]) {
  const settings = { language, presets: [SMOKE_PRESET], presetsVersion: 2 };
  await load({ settings });
  const idle = await atSize(320, 700, mainOverflow);
  check(`file-name-buttons the idle screen fits 320 px in ${language}`, mainFits(idle), JSON.stringify(idle));

  await openFile({ settings });
  const ready = await atSize(320, 700, async () => {
    const overflow = await mainOverflow();
    const file = await evalJs(READABLE_META_SCRIPT);
    await click(GEAR);
    await click(".endpanel [data-nav=presets]");
    await elementPresentWhen(".presetnew");
    const presets = await evalJs(PANEL_EDGES);
    await click(GEAR);
    return { overflow, presets, file };
  });
  check(`file-name-buttons the ready screen fits 320 px in ${language}`, mainFits(ready.overflow), JSON.stringify(ready.overflow));
  check(`file-name-buttons no control of the Presets page leaves a 320 px viewport in ${language}`,
    ready.presets.count >= 7 && ready.presets.minLeft >= 0 && ready.presets.maxRight <= ready.presets.viewport, JSON.stringify(ready.presets));
  check(`file-name-buttons data.csv stays on one line and no meta item wraps at 320 px in ${language}`,
    !!ready.file && ready.file.nameLines === 1 && ready.file.metaWrapped === 0, JSON.stringify(ready.file));

  await openFile({ settings, pick: ["/tmp/a.csv", "/tmp/b.csv"], folderPlan: { files: [
    { path: "/tmp/a.csv", rel: "a.csv", bytes: 12, format: "csv", family: "tabular" },
    { path: "/tmp/b.csv", rel: "b.csv", bytes: 12, format: "csv", family: "tabular" },
  ] }, planResults: [
    { index: 0, input: "/tmp/a.csv", ok: true, outputPath: "/tmp/a.parquet" },
    { index: 1, input: "/tmp/b.csv", ok: true, outputPath: "/tmp/b.parquet" },
  ] });
  await elementPresentWhen(".plan__table");
  const queued = await atSize(320, 700, mainOverflow);
  check(`file-selection the selection plan fits 320 px in ${language}`, mainFits(queued), JSON.stringify(queued));
  await click("[data-plan-convert]");
  await elementPresentWhen(".bar[data-face=done]");
  const planDone = await atSize(320, 700, mainOverflow);
  check(`file-selection the finished selection plan fits 320 px in ${language}`, mainFits(planDone), JSON.stringify(planDone));

  await openFile({ settings });
  await click("button.primary");
  await elementPresentWhen(".bar[data-face=done]");
  const done = await atSize(320, 700, mainOverflow);
  check(`file-name-buttons the done screen fits 320 px in ${language}`, mainFits(done), JSON.stringify(done));
}
{
  await load({ settings: { presets: [SMOKE_PRESET, { ...SMOKE_PRESET, id: "p2", name: "Cold storage" }], presetsVersion: 2 } });
  await click(GEAR);
  await click(".endpanel [data-nav=presets]");
  await elementPresentWhen("[data-preset=p2]");
  await focusControl("[data-preset=p2] [data-do=rename]");
  await keyPress("Enter", "Enter", 13, "\r");
  await elementPresentWhen("[data-preset=p2] [data-do=name]");
  await keyPress("End", "End", 35);
  await keyPress("2", "Digit2", 50, "2");
  const enter = { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 };
  await send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...enter }, session);
  await wait(50);
  for (const half of [{ type: "char", text: "\r" }, { type: "keyUp" }]) await send("Input.dispatchKeyEvent", { ...enter, ...half }, session);
  await wait(200);
  const renamed = await evalJs(`[document.querySelector("[data-preset=p2] bdi")?.textContent, document.querySelectorAll("[data-do=name]").length, document.activeElement.matches("[data-preset=p2] [data-do=rename]")].join()`);
  check("key-editor Enter in the name field of a preset keeps the new name, closes the field and leaves the focus on Rename of that preset",
    renamed === "Cold storage2,0,true", renamed);
}

const HINT_STATE = `(() => {
  const inputs = [...document.querySelectorAll(".inspect__settings input[type=text]")];
  const ids = inputs.map((i) => i.getAttribute("aria-describedby")?.split(" ")[0] ?? null);
  const helps = ids.map((id) => (id ? document.getElementById(id) : null));
  return {
    count: inputs.length,
    described: helps.filter(Boolean).length,
    unique: new Set(ids).size === ids.length,
    placeholders: inputs.map((i) => i.placeholder).filter(Boolean).length,
    clipped: helps.filter((h) => h && (!h.parentElement || h.scrollWidth > h.clientWidth || h.getBoundingClientRect().right > h.parentElement.getBoundingClientRect().right + 0.5 || h.getBoundingClientRect().height === 0)).length,
    narrow: inputs.filter((i) => { const s = i.closest("[data-setting]"); return !s || i.getBoundingClientRect().width < 24 || i.getBoundingClientRect().right > s.getBoundingClientRect().right + 0.5 || i.getBoundingClientRect().left < s.getBoundingClientRect().left - 0.5; }).length,
    texts: helps.map((h) => h?.textContent ?? ""),
  };
})()`;
for (const language of ["en", "ar", "es", "fr"]) {
  await openFile({ settings: { language } });
  await openAllSettings();
  const hints = await atSize(1024, 640, () => evalJs(HINT_STATE));
  check(`option-hints every Text options hint is exposed through aria-describedby in ${language}`,
    hints.count === 4 && hints.described === 4 && hints.unique && hints.texts.every((t) => t.length > 0), JSON.stringify(hints));
  check(`option-hints no Text options hint is clipped at 1024x640 in ${language}`, hints.described === 4 && hints.clipped === 0, JSON.stringify(hints));
  check(`option-hints the Text options inputs stay inside their rows at 1024x640 in ${language}`, hints.count === 4 && hints.narrow === 0, JSON.stringify(hints));
  check(`option-hints the hints are not repeated as placeholders in ${language}`, hints.placeholders === 0, JSON.stringify(hints));
  if (language === "en") {
    await setTextOption(0, "\t");
    await wait(150);
    const typed = await atSize(1024, 640, () => evalJs(HINT_STATE));
    check("option-hints the tab-delimiter hint stays visible while the delimiter field has text",
      Boolean(typed.texts[0]?.includes("Use \\t for tab.")) && typed.clipped === 0, JSON.stringify(typed));
  }
  if (language === "ar") {
    const direction = await evalJs(HINT_DIRECTION_SCRIPT);
    check("option-hints the Arabic hint reads right to left", direction === "rtl", direction);
  }
}

const DRAWN_ORDER = (selector, needle) => `(() => {
  const root = document.querySelector(${JSON.stringify(selector)});
  if (!root) return null;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const start = node.data.indexOf(${JSON.stringify(needle)});
    if (start < 0) continue;
    const lefts = [];
    for (let i = 0; i < ${JSON.stringify(needle)}.length; i++) {
      const range = document.createRange();
      range.setStart(node, start + i);
      range.setEnd(node, start + i + 1);
      const rect = range.getClientRects()[0];
      lefts.push(rect ? Math.round(rect.left * 100) / 100 : null);
    }
    return lefts;
  }
  return null;
})()`;
const drawnLeftToRight = (lefts, needle) =>
  Array.isArray(lefts) && lefts.length === needle.length && lefts.every((x) => x !== null) &&
  lefts.every((x, i) => i === 0 || x > lefts[i - 1]);

for (const errorPath of ["/tmp/book.xlsx", "\\\\server\\share\\x.csv", "C:\\x.csv"]) {
  await openFile({
    settings: { language: "ar" },
    fail: { cmd: "inspect_file", error: { kind: "read-failed", message: "x", fields: { path: errorPath, detail: "" } } },
  });
  await textWhen((s) => s.includes("فشلت القراءة"));
  const lefts = await evalJs(DRAWN_ORDER(".error__text", errorPath));
  check(`drawn-order the Arabic error draws ${errorPath} left to right, in the order it is spelled`,
    drawnLeftToRight(lefts, errorPath), JSON.stringify(lefts));
}

const BIDI_NAME = "invoice\u202Evsc.pdf";
const BIDI_SHOWN = "invoice<U+202E>vsc.pdf";
for (const language of ["en", "ar"]) {
  await openFile({ settings: { language }, pick: [`/tmp/${BIDI_NAME}`] });
  await elementPresentWhen(".filename");
  const header = await evalJs(DRAWN_ORDER(".filename", BIDI_SHOWN));
  check(`drawn-order the file header draws ${BIDI_SHOWN} in logical order in ${language}`,
    drawnLeftToRight(header, BIDI_SHOWN), JSON.stringify(header));
  const names = await evalJs(`document.body.innerText.includes(${JSON.stringify(BIDI_NAME)})`);
  check(`drawn-order the raw control is not drawn as part of the name in ${language}`, names === false);
}
const openRows = (files, next = {}) => openFile({ pick: files.map((f) => f.path), folderPlan: { files }, ...next });

const LONG_PLAN = [planFile("n".repeat(116) + ".csv"), planFile("b.csv")];
await openRows(LONG_PLAN, { planResults: [
  { index: 0, input: LONG_PLAN[0].path, ok: false, error: { kind: "read-failed", message: "m", fields: { path: LONG_PLAN[0].path, detail: "Permission denied (os error 13)", detailTag: "foreign" } } },
  planOutcome(LONG_PLAN[1], 1),
] });
await click("[data-plan-convert]");
await elementPresentWhen(".plan__failed .plan__fix");
for (const width of [560, 1024]) {
  for (const [part, box] of [["file row", ".plan__table .plan__file"], ["failed-files row", ".plan__failed"]]) {
    const edges = await atSize(width, 700, () => rightEdges(`${box} :is(.plan__path, .plan__status, .plan__why, .plan__fix)`, box));
    check(`long-paths a failed plan ${part} with a 120-character name stays inside its table at ${width} px`, staysInside(edges), JSON.stringify(edges));
  }
  const overflow = await atSize(width, 700, mainOverflow);
  check(`long-paths a failed plan row with a 120-character name adds no horizontal scroll at ${width} px`, mainFits(overflow), JSON.stringify(overflow));
}

for (const language of ["en", "ar"]) {
  const files = [planFile(BIDI_NAME, 12, "pdf"), planFile("other.pdf", 12, "pdf")];
  const failure = { ok: false, outputPath: undefined, error: { kind: "io", message: "m", fields: {} } };
  await openRows(files, { settings: { language }, planResults: files.map((f, index) => planOutcome(f, index, index === 0 ? failure : {})) });
  await elementPresentWhen(".plan__file");
  const row = await evalJs(DRAWN_ORDER(".plan__file .plan__path", BIDI_SHOWN));
  check(`drawn-order the plan row draws ${BIDI_SHOWN} in logical order in ${language}`, drawnLeftToRight(row, BIDI_SHOWN), JSON.stringify(row));
  await click("[data-plan-convert]");
  await elementPresentWhen(".plan__failed .plan__path");
  const failedRow = await evalJs(DRAWN_ORDER(".plan__failed .plan__path", BIDI_SHOWN));
  check(`drawn-order the failed files draw ${BIDI_SHOWN} in logical order in ${language}`, drawnLeftToRight(failedRow, BIDI_SHOWN), JSON.stringify(failedRow));
}
for (const language of ["en", "ar", "es", "fr"]) {
  const files = [planFile("quarterly-sales-report-2026.csv"), planFile("b.csv")];
  await openRows(files, { settings: { language }, planResults: files.map((f, index) => planOutcome(f, index)) });
  await elementPresentWhen(".plan__file select");
  for (const state of ["ready", "finished"]) {
    if (state === "finished") {
      await click("[data-plan-convert]");
      await elementPresentWhen(".plan__file .plan__result button");
    }
    for (const width of [320, 400, 560, 640, 1280]) {
      const row = await atSize(width, 900, () => evalJs(PLAN_ROW_REFLOW));
      console.log(`plan-name-column measure ${state} ${language} ${width} ${JSON.stringify(row)}`);
      check(`plan-name-column the ${state} plan row keeps its name column at least 12ch wide and overlaps or cuts no control at ${width} px in ${language}`,
        row.name >= row.twelveCh && !row.overlap && row.targets && row.inside && row.controls >= 2, JSON.stringify(row));
    }
  }
}

const KIND_NAMES = `[...document.querySelectorAll(".plan__kind")].map((row) => {
  const box = (el) => el.getBoundingClientRect();
  const rects = (text, from = 0, to = text.length) => {
    const range = document.createRange();
    range.setStart(text, from);
    range.setEnd(text, to);
    return [...range.getClientRects()].filter((rect) => rect.width > 0);
  };
  const within = (a, b) => a.left >= b.left - 1 && a.right <= b.right + 1 && a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
  const hits = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
  const texts = [...row.querySelectorAll(".plan__name span[id]")];
  const lines = texts.map((el) => [...el.textContent.matchAll(/\\S+/g)].map((word) => ({ el, rects: rects(el.firstChild, word.index, word.index + word[0].length) })));
  const words = lines.flat().map((word) => word.rects);
  const others = [...row.querySelectorAll("th input, th button, td:last-child")].map(box).concat(rects(row.querySelector(".plan__num").firstChild));
  return {
    name: texts.map((el) => el.textContent).join(" + "),
    shown: lines.flat().every(({ el, rects }) => rects.length > 0 && rects.every((rect) => within(rect, box(el)))) && texts.every((el) => within(box(el), box(row))),
    unbroken: words.every((word) => word.every((rect) => Math.abs(rect.top - word[0].top) < 4)),
    apart: !words.flat().some((rect) => others.some((other) => hits(rect, other))),
  };
})`;
const KIND_FILES = [
  ["a.csv", "csv", "tabular"], ["b.jpg", "jpeg", "image"], ["c.docx", "docx", "document"], ["d.pptx", "pptx", "presentation"], ["e.mp3", "mp3", "audio"],
  ["f.mp4", "mp4", "video"], ["g.srt", "srt", "subtitle"], ["h.zip", "zip", "archive"], ["i.woff2", "woff2", "font"], ["j.stl", "stl", "model"],
].map(([name, format, family]) => ({ ...planFile(name, 12, format), family }));
for (const language of ["en", "ar", "es", "fr"]) {
  const other = { path: "/tmp/README", rel: "README", bytes: 10, skip: { kind: "no-extension" } };
  await openRows([...KIND_FILES, other], { settings: { language }, planResults: KIND_FILES.map((f, index) => planOutcome(f, index)) });
  await elementPresentWhen(".plan__kind select");
  for (const [state, plan] of [["ready", "a ready plan"], ["own", "a plan with files set on their own"], ["finished", "a finished plan"]]) {
    if (state === "finished") {
      await click("[data-plan-convert]");
      await elementPresentWhen(".bar__proof");
    } else if (state === "own") {
      await evalJs(`document.querySelectorAll("button.plan__disclose").forEach((button) => button.click()); true`);
      await elementPresentWhen(".plan__file select");
      await evalJs(`document.querySelectorAll(".plan__file select").forEach((select) => { select.selectedIndex = 1; select.dispatchEvent(new Event("change", { bubbles: true })); }); true`);
      await elementPresentWhen(".plan__own");
    }
    for (const width of [320, 400, 528, 560]) {
      const kinds = await atSize(width, 900, () => evalJs(KIND_NAMES));
      const wrong = kinds.filter((kind) => !kind.shown || !kind.unbroken || !kind.apart);
      check(`plan-kinds every kind of ${plan} shows its name, no word broken, beside its controls and count, at ${width} px in ${language}`,
        kinds.length === KIND_FILES.length + 1 && wrong.length === 0, JSON.stringify(wrong));
    }
    if (state !== "own" && (language === "en" || language === "ar")) await shot(`plan-kinds-${state}-${language}`, [[320, 1300]]);
  }
}
}
if (part({ quiet: true })) {
for (let run = 0; run < 3; run++) {
  await load({ deferPlan: true, folderPlan: { root: "/tmp/big", files: BUDGET_FILES } });
  const timed = (start, done) => evalJs(`(async () => {
    const t0 = performance.now();
    ${start};
    while (!(${done})) await new Promise((r) => setTimeout(r, 5));
    await ${twoFrames};
    return performance.now() - t0;
  })()`);
  const dropMs = await timed(`window.__emit("tauri://drag-drop", { paths: ["/tmp/big"], position: { x: 1, y: 1 } })`, `document.querySelector(".plan__table")`);
  const openMs = await timed(`document.querySelector("button.plan__disclose").click()`, `document.querySelector(".plan__file")`);
  const convertMs = await timed(`document.querySelector("[data-plan-convert]").click()`, `document.querySelector(".plan__file .plan__status")`);
  await wait(1500);
  await evalJs(`window.__LT__.length = 0; true`);
  for (let index = 0; index < 30; index++) {
    await evalJs(`window.__emit("batch-file-done", ${JSON.stringify(planOutcome(BUDGET_FILES[index], index))}); true`);
    await wait(100);
  }
  await wait(600);
  const after = await evalJs(`({ longest: Math.max(0, ...window.__LT__), files: document.querySelectorAll(".plan__file").length, done: document.querySelectorAll(".plan__result").length, more: document.querySelector(".plan__more")?.textContent })`);
  budgetRuns.push({ dropMs, openMs, convertMs, ...after });
}
const worst = (key) => Math.max(...budgetRuns.map((r) => r[key]));
console.log("  budget runs " + JSON.stringify(budgetRuns));
check("large-folder dropping a folder of 5000 files shows its plan in under 1 s", worst("dropMs") < 1000, JSON.stringify(budgetRuns));
check("large-folder showing the files of a 5000-file kind takes under 1 s", worst("openMs") < 1000, JSON.stringify(budgetRuns));
check("large-folder clicking Convert on 5000 files renders the started state in under 1 s", worst("convertMs") < 1000, JSON.stringify(budgetRuns));
check("large-folder no main-thread task over 200 ms while 30 of 5000 files finish at 10 files/s", worst("longest") < 200, JSON.stringify(budgetRuns));
const longKind = await atSize(320, 900, () => evalJs(PLAN_ROW_REFLOW));
check("plan-name-column a kind that counts its files past 200 keeps the name column at least 12ch wide at 320 px",
  longKind.name >= longKind.twelveCh && longKind.path >= longKind.twelveCh / 2 && longKind.inside, JSON.stringify(longKind));
check("large-folder a 5000-file kind shows 200 file rows, the finished ones with their results, and counts the rest",
  budgetRuns.every((r) => r.files === 201 && r.done === 30 && r.more?.includes("4,800")), JSON.stringify(budgetRuns));
}
if (part()) {
const DOCK_SCREENS = {
  ready: {},
  sheets: { inspection: WORKBOOK_INSPECTION, sheets: ["Alpha", "Beta"] },
  image: { pick: ["/tmp/photo.png"], inspection: {
    format: "png", family: "image", columns: [], rowCount: null, sample: [],
    image: { width: 1200, height: 800, colorType: "RGBA8", frames: 1 },
  } },
  plan: { pick: ["/tmp/file0.csv", "/tmp/file1.csv"], folderPlan: { files: Array.from({ length: 30 }, (_, i) => planFile(`file${i}.csv`)) } },
};
const OVER_STATUS_LINE = `(() => {
  const line = document.querySelector("footer.status");
  line.scrollIntoView();
  const { left, top, width, height } = line.getBoundingClientRect();
  return Array.from({ length: 48 }, (_, i) => document.elementFromPoint(left + (width * ((i % 16) + 0.5)) / 16, top + (height * (Math.floor(i / 16) + 0.5)) / 3))
    .filter((hit) => !line.contains(hit) && !hit?.closest(".typecard"))
    .map((hit) => hit?.className ?? "the window's edge");
})()`;

for (const [width, height] of [[320, 256], [640, 400], [1024, 700]]) {
  for (const language of ["en", "ar", "es", "fr"]) {
    for (const [screen, seed] of Object.entries(DOCK_SCREENS)) {
      await openFile({ settings: { language }, ...seed });
      await elementPresentWhen(".panel > .bar");
      if (screen === "plan") await click("button.plan__disclose");
      await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false }, session);
      await wait(150);
      await evalJs(`(() => { const app = document.querySelector(".app"); if (app) app.scrollTop = 0; document.activeElement?.blur?.(); return true; })()`);
      const flush = await evalJs(DOCK_FLUSH_SCRIPT);
      const overStatus = await evalJs(OVER_STATUS_LINE);
      const covered = new Set();
      for (let stop = 0; stop < 40; stop++) {
        await keyPress("Tab", "Tab", 9);
        await wait(20);
        const hit = await evalJs(FOCUS_UNDER_DOCK_SCRIPT);
        if (hit) covered.add(hit);
      }
      overStatus.push(...(await evalJs(OVER_STATUS_LINE)));
      const reserve = await evalJs(`(() => { const dock = document.querySelector(".panel > .bar"); const app = document.querySelector(".app"); return [dock ? Math.round(dock.getBoundingClientRect().height) : null, app ? getComputedStyle(app).scrollPaddingBlockEnd : null].join(" dock, reserve "); })()`);
      await send("Emulation.clearDeviceMetricsOverride", {}, session);
      check(`tab-stops-in-view no Tab stop is hidden under the dock at ${width}x${height} on the ${screen} screen in ${language}`,
        covered.size === 0, `${reserve}; ${[...covered].join(" | ")}`);
      check(`status-line-clear nothing lies over the status line at ${width}x${height} on the ${screen} screen in ${language}`,
        overStatus.length === 0, `${overStatus.length} of 96 points: ${[...new Set(overStatus)].join(" | ")}`);
      if (width > 320) check(`tab-stops-in-view the dock sits on the bottom edge or in place at ${width}x${height} on the ${screen} screen in ${language}`,
        isDockFlush(flush), flush);
    }
  }
}

const ERROR_SURFACES = {
  blocking: { fail: { cmd: "inspect_file", error: BOMB } },
  "in-panel": { fail: { cmd: "convert_file", error: { kind: "read-failed", message: "x", fields: { path: "/tmp/data.csv" } } } },
};
for (const width of [320, 400, 480, 560, 640, 1280]) {
  for (const language of ["en", "ar", "es", "fr"]) {
    for (const [surface, seed] of Object.entries(ERROR_SURFACES)) {
      await openFile({ settings: { language }, ...seed });
      if (surface === "in-panel") {
        await elementPresentWhen("button.primary:not([disabled]):not([aria-disabled])");
        await click("button.primary");
      }
      await elementPresentWhen(".error, .bar__failure");
      await send("Emulation.setDeviceMetricsOverride", { width, height: 900, deviceScaleFactor: 1, mobile: false }, session);
      await wait(100);
      const banner = await evalJs(ERROR_REFLOW_SCRIPT);
      const sideways = await evalJs("document.documentElement.scrollWidth - document.documentElement.clientWidth");
      await send("Emulation.clearDeviceMetricsOverride", {}, session);
      check(`error-width the ${surface} error text is at least 12ch wide and overlaps nothing at ${width} px in ${language}`,
        !!banner && banner.width >= banner.twelveCh && !banner.overlap, JSON.stringify(banner));
      if (width === 320) check(`error-width the ${surface} error text is at least 200 px wide at 320 px, in a window that does not scroll sideways, in ${language}`,
        !!banner && banner.width >= 200 && sideways === 0, JSON.stringify({ ...banner, sideways }));
      if (width >= 640 && surface === "blocking") check(`error-width the blocking error keeps its buttons beside the text at ${width} px in ${language}`,
        !!banner && !banner.below, JSON.stringify(banner));
    }
  }
}

{
  const FACT_LINE = `(() => {
    const line = document.querySelector(".filehead .meta");
    line.style.inlineSize = "120px";
    const items = [...line.children];
    const rows = new Set(items.map((item) => Math.round(item.getBoundingClientRect().top)));
    const oneLine = parseFloat(getComputedStyle(line).lineHeight) * 1.5;
    return {
      items: items.length,
      rows: rows.size,
      leading: items.filter((item) => !["none", "normal"].includes(getComputedStyle(item, "::before").content)).length,
      trailing: items.map((item) => getComputedStyle(item, "::after").content.includes("·")).join(),
      whole: items.every((item) => item.getBoundingClientRect().height <= oneLine),
      inside: items.every((item) => item.getBoundingClientRect().left >= line.getBoundingClientRect().left - 1 && item.getBoundingClientRect().right <= line.getBoundingClientRect().right + 1),
    };
  })()`;
  for (const language of ["en", "ar"]) {
    await openFile({ settings: { language } });
    await elementPresentWhen(".filehead .meta li");
    await send("Emulation.setDeviceMetricsOverride", { width: 560, height: 480, deviceScaleFactor: 1, mobile: false }, session);
    await wait(150);
    const facts = await evalJs(FACT_LINE);
    await send("Emulation.clearDeviceMetricsOverride", {}, session);
    check(`width-handles a fact line wrapped onto two lines starts neither with a dot: each item keeps its dot after it, in ${language}`,
      facts.items >= 3 && facts.rows >= 2 && facts.leading === 0 && facts.whole && facts.inside &&
        facts.trailing === [...Array(facts.items - 1).fill(true), false].join(), JSON.stringify(facts));
    await shot(`fact-line-wrapped-${language}`);
  }

  const BAR_BESIDE_PANEL = `(() => {
    const box = (selector) => document.querySelector(selector).getBoundingClientRect();
    const main = document.querySelector("main.app");
    const convert = document.querySelector(".bar button.primary");
    const estimate = document.querySelector(".bar__estimate");
    const line = document.querySelector(".bar .planline");
    return {
      stage: Math.round(box(".stage").width),
      scrolls: main.scrollWidth > main.clientWidth,
      whole: convert.scrollWidth <= convert.clientWidth && box(".bar button.primary").left >= box(".bar").left && box(".bar button.primary").right <= box(".bar").right,
      label: convert.textContent,
      target: document.querySelector(".targetlist__button").scrollWidth <= document.querySelector(".targetlist__button").clientWidth,
      estimate: !!estimate && estimate.checkVisibility(),
      line: !!line && line.checkVisibility(),
      panel: !!document.querySelector("aside.endpanel"),
    };
  })()`;
  await openFile({ pick: ["/tmp/orders.csv"], inspection: { fileBytes: 700 * 1024 * 1024 } });
  await elementPresentWhen(".bar .bar__estimate");
  await click(GEAR);
  await elementPresentWhen(".endpanel");
  for (const [width, height] of [[560, 480], [640, 400], [1024, 640], [1440, 800]]) {
    const bar = await atSize(width, height, () => evalJs(BAR_BESIDE_PANEL));
    check(`width-handles at ${width}x${height} with Settings open Convert and the target list are whole and the stage has no horizontal scrollbar`,
      bar.panel && bar.whole && bar.label === "Convert" && bar.target && !bar.scrolls, JSON.stringify(bar));
    check(`width-handles at ${width}x${height} with Settings open the estimate shows from 720px of stage and the plan line from 640px`,
      bar.estimate === bar.stage >= 720 && bar.line === bar.stage >= 640, JSON.stringify(bar));
    if (width === 640) await shot("bar-beside-settings", [[width, height]]);
  }
  await shot("bar-beside-settings");

  await load();
  for (const [width, height] of [[560, 480], [560, 300], [1280, 800]]) {
    const start = await atSize(width, height, () => evalJs(`(() => {
      const main = document.querySelector("main.app");
      const start = document.querySelector(".start").getBoundingClientRect();
      const inner = [...document.querySelectorAll(".start *")].filter((part) => part.checkVisibility() && !part.closest("[role=tooltip]")).map((part) => part.getBoundingClientRect()).filter((r) => r.height > 0);
      const top = Math.min(...inner.map((r) => r.top));
      const bottom = Math.max(...inner.map((r) => r.bottom));
      return {
        top: Math.round(top - main.getBoundingClientRect().top),
        reach: main.scrollHeight - main.clientHeight >= Math.round(bottom - main.getBoundingClientRect().bottom),
        scrolls: main.scrollHeight > main.clientHeight,
        centred: Math.abs((top - start.top) - (start.bottom - bottom)) <= 12,
        gaps: [Math.round(top - start.top), Math.round(start.bottom - bottom)],
        sideways: main.scrollWidth > main.clientWidth,
      };
    })()`));
    check(`width-handles at ${width}x${height} nothing of the start screen is cut: it ${height >= 480 ? "is centred" : "scrolls"}`,
      start.top >= 0 && start.reach && !start.sideways && (start.scrolls || start.centred), JSON.stringify(start));
  }
}
}
if (part()) {
{
  const file = (name, bytes, format, family) => ({ path: `/tmp/shoot/${name}`, rel: name, bytes, format, family });
  const FOLDER = {
    root: "/tmp/shoot",
    files: [
      file("a.csv", 4096, "csv", "tabular"), file("b.csv", 4096, "csv", "tabular"), file("c.csv", 4096, "csv", "tabular"),
      file("x.jpg", 90000, "jpeg", "image"), file("y.jpg", 90000, "jpeg", "image"),
      { path: "/tmp/shoot/z.heic", rel: "z.heic", bytes: 500, skip: { kind: "unsupported", name: "HEIC", reason: "patent" } },
      { path: "/tmp/shoot/README", rel: "README", bytes: 10, skip: { kind: "no-extension" } },
    ],
  };
  const converted = FOLDER.files.slice(0, 5).map((f, index) =>
    ({ index, input: f.path, ok: true, outputPath: f.path + ".out", outputBytes: 2048, verification: "counts" }));
  const openPlan = async (next) => {
    await load({ pick: "/tmp/shoot", folderPlan: FOLDER, ...next });
    await resetCalls();
    await click(".start [data-action=openFolder]");
    return elementPresentWhen(".plan__table");
  };
  check("folder-plan Open a folder shows its plan", await openPlan({}), await text());
  let seen = await text();
  check("folder-plan the plan counts the folder and names each kind",
    seen.includes("7 files") && seen.includes("5 to convert") && seen.includes("2 skipped") &&
      seen.includes("CSV tables") && seen.includes("Other files"), seen);
  await shot("plan-ready");
  const headerAt = () => evalJs(`(async () => {
    await document.fonts.ready;
    const main = document.querySelector("main.app").getBoundingClientRect();
    const words = document.createRange();
    words.selectNodeContents([...document.querySelector(".filename").childNodes].find((node) => node.nodeType === 3));
    const icon = document.querySelector(".filename > .icon").getBoundingClientRect();
    const name = words.getBoundingClientRect();
    return [icon.left - main.left, icon.top + icon.height / 2 - (name.top + name.height / 2), name.left - main.left, name.top - main.top, document.querySelector(".filehead .meta > li").getBoundingClientRect().left - main.left].map(Math.round).join();
  })()`);
  const planHeader = await headerAt();
  await openFile({ pick: ["/tmp/orders.csv"] });
  const fileHeader = await headerAt();
  check("start-actions the folder plan's icon, name and facts sit where a file's do", planHeader === fileHeader, `plan ${planHeader}, file ${fileHeader}`);
  const LONG_FOLDER = { root: "/tmp/shoot", files: Array.from({ length: 60 }, (_, i) => file(`orders-${i}.csv`, 4096, "csv", "tabular")) };
  const longDone = LONG_FOLDER.files.map((f, index) => ({ index, input: f.path, ok: true, outputPath: f.path + ".out", outputBytes: 2048 }));
  const PINNED_BAR = `(() => {
    const main = document.querySelector("main.app");
    const edge = main.getBoundingClientRect();
    main.scrollTop = 0;
    const buttons = [...document.querySelectorAll(".panel > .bar button")].filter((b) => b.checkVisibility()).map((b) => b.getBoundingClientRect());
    return { scrolls: main.scrollHeight > main.clientHeight, gap: Math.round(edge.bottom - document.querySelector(".panel > .bar").getBoundingClientRect().bottom), buttons: buttons.length, inView: buttons.every((b) => b.top >= edge.top && b.bottom <= edge.bottom) };
  })()`;
  for (const [state, seed] of [["ready", {}], ["running", { deferPlan: true }], ["finished", { planResults: longDone }]]) {
    await openPlan({ folderPlan: LONG_FOLDER, ...seed });
    await click("button.plan__disclose");
    if (state !== "ready") {
      await click("[data-plan-convert]");
      await textWhen((s) => s.includes(state === "running" ? "Converting 0 of 60" : "Converted 60 of 60 files"));
    }
    for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
      const bar = await atSize(width, height, () => evalJs(PINNED_BAR));
      check(`start-actions the ${state} plan's buttons stay in view above a long list at ${width}x${height}`,
        bar.scrolls && bar.gap === 0 && bar.buttons > 0 && bar.inView, JSON.stringify(bar));
    }
  }
  const KINDS_OF = { csv: "tabular", tsv: "tabular", json: "tabular", xlsx: "tabular", parquet: "tabular", png: "image", webp: "image", md: "document", html: "document", docx: "document", srt: "subtitle", wav: "audio" };
  const MANY_KINDS = { root: "/tmp/shoot", files: Object.entries(KINDS_OF).map(([format, family]) => file(`one.${format}`, 4096, format, family)) };
  const manyDone = MANY_KINDS.files.map((f, index) => ({ index, input: f.path, ok: true, outputPath: f.path + ".out", outputBytes: 2048 }));
  const listStands = (focus) => evalJs(`(async () => {
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    const main = document.querySelector("main.app");
    return { down: Math.round(main.scrollTop), longer: main.scrollHeight > main.clientHeight, focused: document.activeElement.matches(${JSON.stringify(focus)}) };
  })()`);
  for (const [width, height] of [[560, 480], [1024, 640]]) {
    const steps = await atSize(width, height, async () => {
      await openPlan({ folderPlan: MANY_KINDS, planResults: manyDone });
      const opened = await listStands("[data-plan-convert]");
      await click(".planline");
      await elementPresentWhen(".adjust");
      await keyPress("Escape", "Escape", 27);
      const adjusted = await listStands(".bar .planline, .bar .primary");
      await click("[data-plan-convert]");
      await textWhen((s) => s.includes("Converted 12 of 12 files"));
      const done = await listStands(".bar *");
      await openPlan({ folderPlan: MANY_KINDS, deferPlan: true });
      await click("[data-plan-convert]");
      await textWhen((s) => s.includes("Converting 0 of 12"));
      return { opened, adjusted, running: await listStands(".bar *"), done };
    });
    check(`long-folder a folder longer than the window stands at its title when the bar takes the focus at ${width}x${height}`,
      Object.values(steps).every(({ down, longer, focused }) => down === 0 && longer && focused), JSON.stringify(steps));
  }
  for (const [width, height] of [[1024, 640], [512, 320]]) {
    await openPlan({ folderPlan: LONG_FOLDER });
    await click("button.plan__disclose");
    const ticked = await atSize(width, height, () => evalJs(`(async () => {
      const frames = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      const bar = () => document.querySelector(".panel > .bar").getBoundingClientRect();
      const hidden = [];
      const grown = new Set();
      for (const box of [...document.querySelectorAll(".plan__table input[type=checkbox]")].slice(0, 25)) {
        box.focus();
        await frames();
        const before = bar().height;
        box.click();
        await frames();
        grown.add(bar().height > before);
        if (document.activeElement !== box || box.getBoundingClientRect().bottom > bar().top) hidden.push(box.getAttribute("aria-label") ?? box.name);
        box.click();
        await frames();
      }
      return { hidden, grown: [...grown] };
    })()`));
    check(`done-bar a ticked box of a folder stays in view when the action bar grows at ${width}x${height}`,
      ticked.hidden.length === 0 && ticked.grown.join() === "true", JSON.stringify(ticked));
  }
  const CUT_CHOICES = `[...document.querySelectorAll(".plan__becomes select")].map((select) => {
    const probe = select.cloneNode(true);
    [...probe.options].forEach((option, index) => { if (index !== select.selectedIndex) option.remove(); });
    probe.style.cssText = "position:absolute;visibility:hidden;inline-size:max-content;max-inline-size:none";
    select.after(probe);
    const needs = Math.round(probe.getBoundingClientRect().width);
    probe.remove();
    return { name: select.selectedOptions[0].textContent, needs, has: Math.round(select.getBoundingClientRect().width) };
  }).filter(({ needs, has }) => needs > has)`;
  for (const language of ["en", "ar", "es", "fr"]) {
    await openPlan({ settings: { language } });
    await click("button.plan__disclose");
    for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
      const cut = await atSize(width, height, () => evalJs(CUT_CHOICES));
      check(`start-actions every choice of the plan reads in full at ${width}x${height} in ${language}`, cut.length === 0, JSON.stringify(cut));
    }
  }
  const planLook = () => evalJs(`(() => {
    const startOf = (el) => { const range = document.createRange(); range.selectNodeContents(el); return Math.round(range.getBoundingClientRect().left); };
    const rows = [...document.querySelectorAll(".plan__table tbody tr")];
    return {
      header: startOf(document.querySelector(".plan__table thead :is(span[id], th:first-child:not(:has(span)))")) - startOf(document.querySelector(".filehead .meta > li")),
      names: [...new Set(rows.map((row) => startOf(row.querySelector(".plan__path, .plan__name span[id]"))))].join(),
      room: rows.map((row) => parseFloat(getComputedStyle(row.cells[0]).paddingTop)).join(),
      icons: [...new Set([...document.querySelectorAll(".plan__kind .plan__name > .icon")].map((icon) => icon.getBoundingClientRect().width))].join(),
    };
  })()`);
  const looks = [];
  for (const seed of [{}, { deferPlan: true }]) {
    await openPlan(seed);
    await evalJs(`document.querySelectorAll("button.plan__disclose").forEach((button) => button.click()); true`);
    if (seed.deferPlan) await click("[data-plan-convert]");
    await textWhen((s) => s.includes(seed.deferPlan ? "Converting 0 of 5" : "No file extension"));
    looks.push(await atSize(1024, 900, async () => ({ ...(await planLook()), lines: await tableLines(".plan__table"), cut: await cutRings(".plan__table", ".filestage") })));
  }
  check("folder-plan an open folder table has one line, the rule under its header, 16px icons and its whole focus ring, before Convert and after",
    looks.every((look) => look.lines === "header bottom" && look.icons === "16" && look.cut.length === 0), JSON.stringify(looks));
  check("folder-plan its files start under their kind's name, before Convert and after, and space parts an open kind and the skipped kinds from the kind above",
    looks.every((look) => look.header === 0 && look.names === looks[0].names && !look.names.includes(",") && look.room === "4,4,4,4,12,4,4,12,4,4"), JSON.stringify(looks));
  await openPlan({});
  const skippedWhole = () => evalJs(`[...document.querySelectorAll(".plan__skipped .plan__status")].every((e) => e.scrollWidth <= e.clientWidth + 1)`);
  check("cut-text a skipped row's reason shows in full at 560 x 480", await atSize(560, 480, skippedWhole));
  await click("[data-plan-convert]");
  const sent = (await calls("convert_plan")).at(-1);
  check("folder-plan Convert sends every file to convert in one run",
    sent?.args?.items?.length === 5, JSON.stringify(sent));
  await openPlan({ deferPlan: true });
  await click("[data-plan-convert]");
  seen = await textWhen((s) => s.includes("Converting 0 of 5"));
  check("folder-plan a running plan counts files", seen.includes("Converting 0 of 5"), seen);
  await shot("plan-running");
  await openPlan({ planResults: converted });
  await click("[data-plan-convert]");
  seen = await textWhen((s) => s.includes("Converted 5 of 5 files"));
  check("folder-plan a finished plan proves the run",
    seen.includes("Converted 5 of 5 files") && seen.includes("every result checked by reading it back"), seen);
  await shot("plan-done");
  await evalJs(`[...document.querySelectorAll(".bar button")].find((e) => e.textContent === "Show in folder")?.click(); true`);
  const shown = (await calls("reveal_output_path")).at(-1);
  check("stored-partial-run a folder saved next to its originals ends with Show in folder on a written file",
    shown?.args?.path === "/tmp/shoot/a.csv.out", JSON.stringify(shown));
  for (const language of ["en", "ar", "es", "fr"]) {
    await openPlan({ planResults: converted, settings: { language } });
    await click("[data-plan-convert]");
    await elementPresentWhen(".bar[data-face=done]");
    const places = [];
    const buttons = [];
    for (const width of [320, 560, 700, 1024]) {
      buttons.push(await atSize(width, 640, barButtons));
      places.push(await atSize(width, 640, () => evalJs(`(() => {
        const place = document.querySelector(".plan__saved");
        const time = document.querySelector(".bar__res > span + span").getBoundingClientRect();
        const { left, right } = place.getBoundingClientRect();
        const { bottom } = document.querySelector(".bar__res").getBoundingClientRect();
        return { width: innerWidth, whole: place.scrollWidth <= place.clientWidth, clear: time.top >= bottom - 1 || time.left >= right || time.right <= left };
      })()`)));
    }
    check(`stored-partial-run the finished plan says in full where the results are, clear of the duration, in ${language}`,
      places.every((place) => place.whole && place.clear), JSON.stringify(places));
    check(`done-bar the buttons of a finished plan stay together at the end of the bar, and the saved folder has its own line in a small window, in ${language}`,
      buttons.every(buttonsAtTheEnd) && !buttons.slice(0, 3).flat().some((row) => row.besideFolder), JSON.stringify(buttons));
  }
  const BESIDE_CONVERT = `(() => {
    const [notice, convert, row] = ["#notice-token", ".bar button.primary", ".bar__row:has(button.primary)"].map((selector) => document.querySelector(selector).getBoundingClientRect());
    const gap = document.documentElement.dir === "rtl" ? notice.left - convert.right : convert.left - notice.right;
    return { width: innerWidth, gap: Math.round(gap), level: Math.abs(notice.top - convert.top) <= 1, wraps: row.height > 40 };
  })()`;
  for (const language of ["en", "ar"]) {
    const beside = [];
    await openPlan({ settings: { language, codec: "zstd", zstdLevel: 9 } });
    for (const width of [400, 560, 760]) beside.push(await atSize(width, 640, () => evalJs(BESIDE_CONVERT)));
    await openFile({ pick: ["/tmp/song.flac"], inspection: TAGGED_FLAC, settings: { language, target: "wav" } });
    beside.push(await atSize(400, 640, () => evalJs(BESIDE_CONVERT)));
    check(`narrow-windows the notice stands beside Convert when the bar's row wraps (${language})`,
      beside.every(({ gap, level }) => gap === 8 && level) && beside.some(({ wraps }) => wraps), JSON.stringify(beside));
  }
  for (const language of ["en", "ar", "es", "fr"]) {
    await openPlan({ settings: { language }, planResults: converted.map((outcome, index) => ({ ...outcome, ...(index < 3 ? { replaced: true } : {}) })) });
    await click("[data-plan-convert]");
    await elementPresentWhen(".bar[data-face=done]");
    const said = await atSize(560, 480, () => evalJs(`(() => {
      const row = document.querySelector(".bar[data-face=done] .bar__proof");
      const edge = document.querySelector(".bar").getBoundingClientRect();
      const parts = [...row.children];
      return { second: parts[1].textContent, inside: parts.every((part) => { const box = part.getBoundingClientRect(); return box.left >= edge.left && box.right <= edge.right && box.bottom <= edge.bottom; }) };
    })()`));
    check(`refusal-and-read-back a finished folder run says how many older files it replaced, inside the bar at 560 px (${language})`,
      said.second === { en: "3 older files replaced", ar: "استُبدلت 3 ملفات قديمة", es: "3 archivos anteriores reemplazados", fr: "3 anciens fichiers remplacés" }[language] && said.inside,
      JSON.stringify(said));
    if (language === "en" || language === "ar") await shot(`plan-replaced${language === "ar" ? "-ar" : ""}`);
  }
  const LOSSY_PLAN = `(() => {
    const box = (el) => el.getBoundingClientRect();
    const cell = document.querySelector(".plan__becomes:has(.nline)");
    const line = cell?.querySelector(".nline__text");
    const token = document.querySelector(".bar .ntoken");
    const said = token?.querySelector(".ntoken__title");
    const parts = [...(cell?.querySelectorAll(".plan__path, .plan__size, button") ?? []), ...(line?.children ?? [])].flatMap((el) => [...el.getClientRects()].filter((rect) => rect.width > 1));
    const hits = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 4;
    const main = document.querySelector("main.app");
    const hang = cell && getComputedStyle(cell).overflowX === "visible" ? 5 : 1;
    return {
      bar: Math.round(box(document.querySelector(".bar")).height),
      lines: document.querySelectorAll(".plan__result .nline").length,
      words: line?.textContent,
      whole: parts.length > 5 && parts.every((p) => p.left >= box(cell).left - hang && p.right <= box(cell).right + hang && p.bottom <= box(cell).bottom + 1),
      overlap: parts.some((a, i) => parts.slice(i + 1).some((b) => hits(a, b))),
      token: token && { tone: token.dataset.tone, said: said.textContent, whole: said.scrollWidth <= said.clientWidth + 1 },
      sideways: main.scrollWidth > main.clientWidth,
    };
  })()`;
  const lossy = converted.map((r) => (r.input.endsWith("b.csv")
    ? { ...r, noteDetails: [{ kind: "typeRecovery", key: null, columns: ["zip"], count: null }, { kind: "integerPrecision", key: null, columns: ["id"], count: 3 }] }
    : r));
  const WIDTHS = [[320, 1600], [560, 900], [1024, 640], [1280, 800]];
  for (const [language, lost, said] of [
    ["en", "1 file lost something", "3 integers were rounded"], ["ar", "فقد ملف واحد شيئًا", "أعداد صحيحة"], ["es", "Pérdida en 1 archivo", "3"], ["fr", "Perte dans 1 fichier", "3"],
  ]) {
    const settings = { language, routes: { csv: { to: "xlsx", updatedAt: 1 } } };
    const plans = {};
    for (const [name, planResults] of [["clean", converted], ["lossy", lossy]]) {
      await openPlan({ planResults, settings });
      await click("[data-plan-convert]");
      await elementPresentWhen(".bar__proof");
      await click("button.plan__disclose");
      await elementPresentWhen(".plan__result");
      plans[name] = [];
      for (const [width, height] of WIDTHS) plans[name].push(await atSize(width, height, () => evalJs(LOSSY_PLAN)));
    }
    for (const [i, [width]] of WIDTHS.entries()) {
      const [clean, seen] = [plans.clean[i], plans.lossy[i]];
      check(`plan-losses a finished plan shows what one file lost in its row and counts it on the bar at ${width} px in ${language}`,
        seen.lines === 1 && seen.words.includes(said) && seen.whole && !seen.overlap && !seen.sideways && seen.token?.tone === "loss" && seen.token.said === lost && seen.token.whole,
        JSON.stringify(seen));
      check(`plan-losses a clean plan says nothing, and the bar grows by no more than its token at ${width} px in ${language}`,
        clean.lines === 0 && clean.token === null && seen.bar - clean.bar <= 40, `${clean.bar} -> ${seen.bar}`);
    }
    if (language === "en" || language === "ar") await shot(`plan-lossy-${language}`, WIDTHS);
    await click(".bar .ntoken");
    for (const [width, height] of WIDTHS) {
      const list = await atSize(width, height, () => evalJs(`(() => {
        const list = document.querySelector(".npop");
        list.scrollIntoView({ block: "nearest" });
        const { left, right, top, bottom } = list.getBoundingClientRect();
        return { inside: left >= 0 && right <= innerWidth && top >= 0 && bottom <= innerHeight, names: [...list.querySelectorAll("ul ul li")].map((li) => li.textContent) };
      })()`));
      check(`plan-losses the bar's list names the file under each change at ${width} px in ${language}`, list.inside && list.names.join() === "b.csv,b.csv", JSON.stringify(list));
    }
    if (language === "en" || language === "ar") await shot(`plan-lossy-list-${language}`, WIDTHS);
  }
  const MANY = { root: "/tmp/shoot", files: Array.from({ length: 14 }, (_, at) => file(`table-${at + 1}.csv`, 4096, "csv", "tabular")) };
  for (const language of ["en", "ar"]) {
    await openPlan({
      folderPlan: MANY, settings: { language, routes: { csv: { to: "xlsx", updatedAt: 1 } } },
      planResults: MANY.files.map(({ path }, index) => ({ ...converted[0], index, input: path, outputPath: `${path}.out`, noteDetails: [{ kind: "integerPrecision", key: null, columns: ["id"], count: index + 1 }] })),
    });
    await click("[data-plan-convert]");
    await elementPresentWhen(".bar .ntoken");
    await click(".status__toggle");
    await elementPresentWhen(".term");
    await click(".bar .ntoken");
    await elementPresentWhen(".npop");
    for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
      const list = await atSize(width, height, () => evalJs(`(() => {
        const list = document.querySelector(".npop");
        const seen = (part) => {
          const { left, right, top, bottom } = part.getBoundingClientRect();
          return top >= document.querySelector("main.app").getBoundingClientRect().top && part.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2));
        };
        list.scrollTop = 0;
        const head = seen(list.querySelector("h2"));
        list.scrollTop = list.scrollHeight;
        return { head, last: seen([...list.querySelectorAll("li")].at(-1)) };
      })()`));
      check(`plan-losses over the open terminal the list of what changed shows its heading and its last file at ${width}x${height} in ${language}`, list.head && list.last, JSON.stringify(list));
    }
    await shot(`plan-lossy-list-terminal-${language}`);
  }
  const SOUND = { root: "/tmp/shoot", files: [file("talk.mp3", 48000, "mp3", "audio"), file("song.mp3", 96000, "mp3", "audio"), file("a.csv", 4096, "csv", "tabular"), file("x.jpg", 90000, "jpeg", "image")] };
  const toWav = { mp3: { to: "wav", updatedAt: 1 } };
  const soundLine = () => evalJs(`(() => {
    const line = document.querySelector(".planline");
    const room = line.querySelector(".planline__parts").getBoundingClientRect();
    const parts = [...line.querySelectorAll(".planline__part")].filter((part) => {
      const box = part.getBoundingClientRect();
      return box.width > 0 && box.bottom <= room.bottom + 1 && box.right <= room.right + 1 && box.left >= room.left - 1;
    });
    const main = document.querySelector("main.app");
    return {
      set: parts.filter((part) => "set" in part.dataset).map((part) => part.textContent),
      others: parts.filter((part) => !("set" in part.dataset)).length,
      dot: parts.length > 0 && getComputedStyle(parts[0], "::before").content !== "none",
      name: line.getAttribute("aria-label"),
      sideways: main.scrollWidth > main.clientWidth,
    };
  })()`);
  for (const [language, words] of [["en", ["16,000 Hz", "Mono"]], ["ar", ["16,000 هرتز", "أحادي"]], ["es", ["16.000 Hz", "Mono"]], ["fr", ["16 000 Hz", "Mono"]]]) {
    await openPlan({ folderPlan: SOUND, settings: { language, routes: toWav, audioSampleRate: 16000, audioChannels: 1 } });
    for (const [width, height] of WIDTHS) {
      const seen = await atSize(width, height, soundLine);
      check(`leftover-sound-settings a leftover sample rate and channel count are named beside Convert at ${width} px in ${language}`,
        seen.set.map((word) => word.replace(/\s/g, " ")).join() === words.join() && !seen.dot && (width >= 720 ? seen.others > 1 : seen.others === 1) && words.every((word) => seen.name.replace(/\s/g, " ").includes(word)) && !seen.sideways, JSON.stringify(seen));
    }
    if (language === "en" || language === "ar") await shot(`plan-sound-${language}`, WIDTHS);
  }
  await click(".planline");
  await elementPresentWhen(".adjust");
  const rows = () => evalJs(`[...document.querySelectorAll(".adjust__row")].filter((row) => ["sampleRate", "channels"].includes(row.dataset.setting)).map((row) => [row.dataset.setting, row.querySelector("select").value, "set" in row.dataset].join(" "))`);
  const listed = await rows();
  await shot("plan-sound-settings", WIDTHS);
  await click(".adjust__reset");
  const reset = await stateWhen(rows, (seen) => seen.every((row) => row.endsWith("false")));
  check("leftover-sound-settings the folder's settings list both, and Reset puts both back", listed.join() === "sampleRate 16000 true,channels 1 true" && reset.join() === "sampleRate  false,channels  false", `${listed} -> ${reset}`);
  await openPlan({ folderPlan: SOUND, settings: { routes: toWav } });
  const plain = await soundLine();
  check("leftover-sound-settings default sound settings add no words", plain.set.length === 0 && !plain.name.includes("Hz"), JSON.stringify(plain));
  const MIXED = { root: "/tmp/shoot", files: [...FOLDER.files.slice(0, 5), SOUND.files[0]] };
  const LEFT_OVER = {
    routes: { csv: { to: "parquet", updatedAt: 1 }, jpeg: { to: "webp", updatedAt: 1 }, mp3: { to: "flac", updatedAt: 1 } },
    codec: "zstd", zstdLevel: 9, rowGroupSize: 5000, imageQuality: 60, imageLossless: true, pdfPageSize: "a4", audioSampleRate: 16000, audioFlacLevel: 8,
  };
  const setWords = () => evalJs(`(() => {
    const line = document.querySelector(".planline");
    const room = line.querySelector(".planline__parts").getBoundingClientRect();
    const shown = (part) => {
      const box = part.getBoundingClientRect(), { scrollWidth, clientWidth } = part.firstElementChild;
      return box.width > 0 && box.bottom <= room.bottom + 1 && box.right <= room.right + 1 && box.left >= room.left - 1 && scrollWidth <= clientWidth;
    };
    const main = document.querySelector("main.app");
    const words = [...line.querySelectorAll(".planline__part[data-set]")];
    return { words: words.map((part) => part.textContent.replace(/[\\s\\u2066-\\u2069]+/g, " ").trim()), shown: words.filter(shown).length, sideways: main.scrollWidth > main.clientWidth };
  })()`);
  const marked = () => evalJs(`[...document.querySelectorAll(".adjust__group .adjust__row[data-set]")].map((row) => row.dataset.setting).join()`);
  for (const [language, words] of [
    ["en", ["zstd compression", "zstd level 9", "Row group size 5,000", "16,000 Hz", "FLAC level 8", "Lossless"]],
    ["ar", ["ضغط zstd", "مستوى zstd 9", "حجم مجموعة الصفوف 5,000", "16,000 هرتز", "مستوى FLAC 8", "بلا فقد"]],
    ["es", ["compresión zstd", "Nivel de zstd 9", "Tamaño del grupo de filas 5000", "16.000 Hz", "Nivel de FLAC 8", "Sin pérdida"]],
    ["fr", ["compression zstd", "Niveau zstd 9", "Taille du groupe de lignes 5 000", "16 000 Hz", "Niveau FLAC 8", "Sans perte"]],
  ]) {
    await openPlan({ folderPlan: MIXED, settings: { language, ...LEFT_OVER } });
    for (const [width, height] of WIDTHS) {
      const seen = await atSize(width, height, setWords);
      check(`leftover-settings every setting still changed is named beside Convert at ${width} px in ${language}`,
        seen.words.join() === words.join() && seen.shown === words.length && !seen.sideways, JSON.stringify(seen));
    }
    if (language === "en" || language === "ar") await shot(`plan-set-${language}`, WIDTHS);
    await click(".planline");
    await elementPresentWhen(".adjust");
    for (const [width, height] of WIDTHS) {
      const under = await atSize(width, height, () => evalJs(`[...document.querySelectorAll(".adjust__row .field > span")].filter((label) => label.scrollWidth > label.clientWidth).map((label) => label.textContent)`));
      check(`leftover-settings no label runs under its control in the folder's settings at ${width} px in ${language}`, under.length === 0, under.join(" | "));
    }
    if (language === "en" || language === "ar") await shot(`plan-settings-${language}`, WIDTHS);
    const listed = await marked();
    await click(".adjust__reset");
    const left = await stateWhen(marked, (seen) => seen === "");
    const { words: named } = await setWords();
    await click("[data-plan-convert]");
    await stateWhen(() => calls("convert_plan"), (sent) => sent.length > 0);
    const { codec, rowGroupSize, image, audio } = (await calls("convert_plan"))[0].args;
    check(`leftover-settings the folder's settings mark each of them, and Reset puts every one back, in ${language}`,
      listed === "codec,zstdLevel,rowGroupSize,sampleRate,flacLevel,lossless" && left === "" && named.length === 0 &&
        codec === "snappy" && rowGroupSize === 122880 && !image.lossless && audio.sampleRate === null && audio.flacLevel === null,
      JSON.stringify({ listed, left, named, codec, rowGroupSize, image, audio }));
  }
  const PLAN_LINE_FROM_NAME = `(() => {
    const words = document.createRange();
    const start = (node) => {
      words.selectNodeContents(node);
      const box = words.getBoundingClientRect();
      return document.documentElement.dir === "rtl" ? box.right : box.left;
    };
    const name = [...document.querySelector(".filename").childNodes].find((node) => node.nodeType === 3);
    return Math.round(start(document.querySelector(".planline__part > bdi")) - start(name));
  })()`;
  for (const language of ["en", "ar"]) {
    await openPlan({ settings: { language } });
    const from = [];
    for (const width of [700, 1024, 1280]) from.push(await atSize(width, 800, () => evalJs(PLAN_LINE_FROM_NAME)));
    check(`layout-details the plan line of a folder starts at the folder's name (${language})`, from.every((px) => px === 0), from.join());
  }
  for (const width of [320, 560]) {
    await openPlan({});
    const way = await atSize(width, 480, async () => {
      const line = await evalJs(`(({ textContent, clientWidth }) => ({ says: textContent, drawn: clientWidth > 0 }))(document.querySelector(".planline"))`);
      const parts = await evalJs(`[...document.querySelectorAll(".planline__part")].filter((part) => part.clientWidth > 0).map((part) => part.textContent.trim())`);
      await click(".planline");
      return { ...line, parts, settings: await elementPresentWhen(".adjust") };
    });
    check(`layout-details the bar of a folder still says where the files go and opens the settings at ${width}px`, way.drawn && way.parts.join() === "Next to the original" && way.settings === true, JSON.stringify(way));
  }
  const PICTURES = { root: "/tmp/shoot", files: [file("loop.gif", 9000, "gif", "image"), file("x.jpg", 90000, "jpeg", "image"), file("y.jpg", 90000, "jpeg", "image")] };
  const onePdf = {
    rows: 0, inputBytes: 189000, outputBytes: 196608, outputPath: "/tmp/shoot/loop-combined.pdf", verification: "structural",
    document: { pages: 26, fallbackPages: 0, fidelity: "image-pages", diagnostics: [] },
  };
  const turnOn = (label) => evalJs(`(() => {
    const control = [...document.querySelectorAll(".adjust [role=switch]")].find((s) => document.getElementById(s.getAttribute("aria-labelledby")).textContent === ${JSON.stringify(label)});
    control?.click();
    return !!control;
  })()`);
  await openPlan({ folderPlan: PICTURES, outcome: onePdf, settings: { routes: { gif: { to: "pdf", updatedAt: 1 }, jpeg: { to: "pdf", updatedAt: 1 } } } });
  await click(".planline");
  await elementPresentWhen(".adjust");
  const EVERY_FRAME = "Put every frame in the PDF, one per page";
  const early = await turnOn(EVERY_FRAME);
  const switched = [await turnOn("One PDF for all pictures"), await turnOn(EVERY_FRAME)];
  const planned = await evalJs(`document.querySelector(".planline__parts").textContent`);
  check("plan-slides-and-frames one PDF of a folder with an animation offers every frame of it, and the plan line names both",
    !early && switched.every(Boolean) && planned.includes("One PDF") && planned.includes("Every frame"), JSON.stringify({ early, switched, planned }));
  await shot("plan-one-pdf");
  await click("[data-plan-convert]");
  await elementPresentWhen(".bar[data-face=done]");
  const bound = (await calls("convert_combined_pdf")).at(-1)?.args;
  await click("button.plan__disclose");
  seen = await text();
  check("plan-slides-and-frames the run writes every frame, and no picture claims a page number that the frames before it have moved",
    bound?.inputs?.length === 3 && bound.pdf.allFrames === true && seen.includes("Part of the one PDF") && !seen.includes("Page 1 of"), JSON.stringify({ bound, seen }));
  const level = [];
  for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
    level.push(await atSize(width, height, () => evalJs(`(() => {
      const row = document.querySelector("[data-one-pdf]");
      const words = document.createRange();
      const bottom = (node) => {
        words.selectNodeContents(node);
        return words.getBoundingClientRect().bottom;
      };
      const name = bottom(row.querySelector(".plan__name > :last-child"));
      return [".plan__num", ".plan__path", ".plan__size"].map((part) => Math.round(bottom(row.querySelector(part)) - name)).join();
    })()`)));
  }
  check("layout-details the name, the count and the file of the one PDF stand on one line at 560, 1024 and 1280 px",
    level.every((parts) => parts.split(",").every((px) => Math.abs(px) <= 3)), level.join(" | "));
  await shot("plan-one-pdf-done");
  const cancelled = (r) => ({ index: r.index, input: r.input, ok: false, error: { kind: "cancelled", message: "", fields: {} } });
  const stoppedAfterTwo = [...converted.slice(0, 2), ...converted.slice(2).map(cancelled)];
  await openPlan({ planResults: stoppedAfterTwo });
  await click("[data-plan-convert]");
  seen = await textWhen((s) => s.includes("Stopped after 2 of 5 files"));
  check("folder-plan a stopped plan offers the rest", seen.includes("3 not started") && seen.includes("Convert the rest"), seen);
  const afterStop = await atSize(560, 480, barButtons);
  check("done-bar the buttons of a stopped plan stay together at the end of the bar at 560 px", buttonsAtTheEnd(afterStop) && !afterStop.some((row) => row.besideFolder), JSON.stringify(afterStop));
  await shot("plan-stopped");
  for (const [face, host, ...words] of [
    ["running", { deferPlan: true }, "جارٍ تحويل ⁨0⁩ من ⁨5⁩…", "⁨0⁩ من ⁨3⁩ · ⁨Parquet⁩"],
    ["done", { planResults: converted }, "حُوِّل ⁨5⁩ من ⁨5⁩ ملفات", "فُحصت كل نتيجة بإعادة قراءتها"],
    ["stopped", { planResults: stoppedAfterTwo }, "توقّف بعد ⁨2⁩ من ⁨5⁩ ملفات", "3 ملفات لم تبدأ", "حوّل الباقي"],
  ]) {
    await openPlan({ ...host, settings: { language: "ar" } });
    await click("[data-plan-convert]");
    seen = await textWhen((s) => words.every((said) => s.includes(said)));
    check(`folder-plan a ${face} plan reads in Arabic`, words.every((said) => seen.includes(said)), seen);
    await shot(`plan-${face}-ar`);
  }
  await openPlan({ settings: { language: "ar" } });
  seen = await text();
  check("folder-plan the plan reads in Arabic", seen.includes("ملفات أخرى"), seen);
  const planSizes = await valueBoxes("main.app", ["188.3 KB", "12.0 KB", "175.8 KB"]);
  check("arabic-sizes the Arabic plan keeps each size one run, number then unit", keepsUnits(planSizes), JSON.stringify(planSizes));
  await shot("plan-ready-ar");
  const chevrons = () => evalJs(`[...document.querySelectorAll("button.plan__disclose")].map((b) => {
    const icon = b.querySelector(".icon");
    return { open: b.getAttribute("aria-expanded"), icon: icon.className, scale: getComputedStyle(icon).scale };
  })`);
  const closedChevrons = await chevrons();
  check("arabic-chevrons every closed disclosure chevron points left in Arabic",
    closedChevrons.length > 0 && closedChevrons.every((c) => c.open === "false" && c.icon.includes("chevron-right") && c.scale === "-1 1"),
    JSON.stringify(closedChevrons));
  await click("button.plan__disclose");
  const openChevrons = (await chevrons()).filter((c) => c.open === "true");
  check("arabic-chevrons an open disclosure chevron points down in Arabic",
    openChevrons.length === 1 && openChevrons[0].icon.includes("chevron-down") && openChevrons[0].scale === "none",
    JSON.stringify(openChevrons));
  check("cut-text a skipped row's reason shows in full in Arabic at 560 and 1024", await atSize(560, 480, skippedWhole) && await atSize(1024, 640, skippedWhole));
  const fits = () => evalJs(`(() => { const main = document.querySelector("main.app"); return main.scrollWidth <= main.clientWidth; })()`);
  for (const settings of [{}, { language: "ar" }]) {
    await openPlan({ settings });
    await click("[data-select-all]");
    await elementPresentWhen(".plan__bulk[role=group]");
    const bulk = await evalJs(`(() => {
      const row = document.querySelector(".plan__bulk[role=group]");
      return { label: row?.getAttribute("aria-label"), text: row?.textContent, options: [...(row?.querySelectorAll("select option") ?? [])].map((o) => o.value),
        mixed: document.querySelector("[data-select-all]").getAttribute("aria-checked") };
    })()`);
    const ar = settings.language === "ar";
    check(`bulk-row ticking every file shows the bulk row${ar ? " in Arabic" : ""}`,
      bulk.label === (ar ? "الملفات المحدّدة" : "Selected files") && bulk.options.join() === ",pdf" && bulk.mixed === null &&
        (ar || bulk.text.includes("5 files selected")), JSON.stringify(bulk));
    for (const [width, height] of [[560, 480], [1280, 800]]) {
      check(`bulk-row the bulk row fits at ${width}px${ar ? " in Arabic" : ""}`, await atSize(width, height, fits));
    }
    await shot(ar ? "plan-bulk-ar" : "plan-bulk");
  }
  const failedResults = converted.map((r) =>
    r.input.endsWith("a.csv") ? { index: r.index, input: r.input, ok: false, error: { kind: "invalid-data", message: "Row 4 has 3 fields, not 2.", fields: {} } }
      : r.input.endsWith("y.jpg") ? { index: r.index, input: r.input, ok: false, error: { kind: "io", message: "The disk stopped answering.", fields: {} } }
      : r);
  for (const settings of [{}, { language: "ar" }]) {
    await openPlan({ planResults: failedResults, settings });
    await click("[data-plan-convert]");
    await elementPresentWhen(".plan__failed");
    const failedView = await evalJs(`(() => ({
      heading: document.querySelector(".plan__failedhead")?.textContent,
      role: document.querySelector(".plan__failedhead")?.getAttribute("role"),
      fixes: [...document.querySelectorAll(".plan__fix")].map((b) => b.textContent),
      focused: document.activeElement === document.querySelector(".plan__fix"),
      retry: !!document.querySelector(".bar .primary") && document.querySelector(".bar .primary").textContent,
    }))()`);
    const ar = settings.language === "ar";
    check(`bulk-row a finished plan lists the failed files with a fix each${ar ? " in Arabic" : ""}`,
      failedView.role === null && failedView.fixes.length === 2 && failedView.focused &&
        (ar || (failedView.heading === "2 files failed" && failedView.fixes.join() === "Choose another format,Try again" &&
          failedView.retry === "Try the failed files again")), JSON.stringify(failedView));
    for (const [width, height] of [[560, 480], [1024, 640], [1280, 800]]) {
      check(`bulk-row the failed files fit at ${width}px${ar ? " in Arabic" : ""}`, await atSize(width, height, fits));
      const cut = await atSize(width, height, () => cutRings(".plan__fix", ".plan__failed"));
      check(`terminal-fixes no fix or its focus ring is cut at ${width}px in ${ar ? "Arabic" : "English"}`, cut.length === 0, cut.join("\n"));
      check(`narrow-windows each heading of the failed files stands on one line at ${width}px${ar ? " in Arabic" : ""}`,
        await atSize(width, height, () => evalJs(`[...document.querySelectorAll(".plan__failed thead th")].every((e) => e.getBoundingClientRect().height < 2 * parseFloat(getComputedStyle(e).lineHeight))`)));
      check(`cut-text the failed files' targets and the kinds' statuses show in full at ${width}px${ar ? " in Arabic" : ""}`,
        await atSize(width, height, () => evalJs(`[...document.querySelectorAll(".plan__failed td:nth-child(2), .plan__kind .plan__status")].every((e) => e.scrollWidth <= e.clientWidth + 1)`)));
    }
    const order = await atSize(1024, 640, () => evalJs(`(() => {
      const [failed, kinds, bar] = [".plan__failed", ".plan__table", ".bar"].map((part) => document.querySelector(part));
      const [list, table, dock, stage] = [failed, kinds, bar, document.querySelector("main.app")].map((part) => part.getBoundingClientRect());
      return { read: [failed.compareDocumentPosition(kinds), kinds.compareDocumentPosition(bar)].join(), above: list.bottom <= table.top, inView: list.top >= stage.top && list.bottom <= dock.top };
    })()`));
    check(`bulk-row the failed files stand and are read before the kinds, whole and in view at 1024x640${ar ? " in Arabic" : ""}`,
      order.read === "4,4" && order.above && order.inView, JSON.stringify(order));
    const failedLine = await tableLines(".plan__failed");
    check(`bulk-row the table of the failed files has one line, the rule under its header${ar ? ", in Arabic" : ""}`, failedLine === "header bottom", failedLine);
    await shot(ar ? "plan-failed-ar" : "plan-failed");
  }
  const FAILED_ROWS = `[...document.querySelectorAll(".plan__failed tbody tr")].map((row) => {
    const box = (el) => el.getBoundingClientRect();
    const hits = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
    const parts = [...row.querySelectorAll(".plan__path, td:nth-child(2), .plan__problem > span, .plan__fix")];
    const broken = parts.flatMap((part) => [...part.textContent.matchAll(/\\S+/g)].filter((word) => {
      const range = document.createRange();
      range.setStart(part.firstChild, word.index);
      range.setEnd(part.firstChild, word.index + word[0].length);
      const tops = [...range.getClientRects()].filter((rect) => rect.width > 0).map((rect) => rect.top);
      return tops.length === 0 || tops.some((top) => Math.abs(top - tops[0]) > 4);
    }).map((word) => word[0]));
    const inside = parts.every((part) => box(part).left >= box(row).left - 1 && box(part).right <= box(row).right + 1);
    return { parts: parts.length, broken, inside, apart: !parts.some((a, i) => parts.slice(i + 1).some((b) => hits(box(a), box(b)))) };
  })`;
  for (const language of ["en", "ar", "es", "fr"]) {
    await openPlan({ planResults: failedResults, settings: { language } });
    await click("[data-plan-convert]");
    await elementPresentWhen(".plan__failed");
    const failedRows = await atSize(320, 900, () => evalJs(FAILED_ROWS));
    check(`stored-failures every failed file shows its name, target, problem and fix, no word broken, at 320 px in ${language}`,
      failedRows.length === 2 && failedRows.every((row) => row.parts >= 4 && row.broken.length === 0 && row.inside && row.apart), JSON.stringify(failedRows));
    if (language === "en" || language === "ar") await shot(`plan-failed-narrow-${language}`, [[320, 1300]]);
  }
  await openPlan({ deferPlan: true });
  await wait(200);
  await evalJs(LISTEN);
  await click("[data-plan-convert]");
  for (const [index, result] of failedResults.entries()) {
    await evalJs(`window.__emit("batch-file-done", ${JSON.stringify(result)}); true`);
    await textWhen((s) => s.includes(`Converting ${index + 1} of 5`));
  }
  await evalJs(`window.__finishPlan(${JSON.stringify(failedResults)}); true`);
  const heard = await heardAfter(".plan__failed");
  check("announcements a folder's run is said once: the start, three steps and the end with the files that failed",
    heard.join("|") === "Converting shoot|25%|50%|75%|Converted 3 of 5 files · 2 files failed", JSON.stringify(heard));
  for (const settings of [{}, { language: "ar" }]) {
    for (const [width, height] of [[560, 480], [512, 320]]) {
      const seenFix = await atSize(width, height, async () => {
        await openPlan({ planResults: failedResults, settings });
        await click("[data-plan-convert]");
        await elementPresentWhen(".plan__failed");
        return evalJs(`new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => {
          const fix = document.querySelector(".plan__fix");
          const { top, bottom } = fix.getBoundingClientRect();
          const area = document.querySelector("main.app").getBoundingClientRect();
          const bar = document.querySelector(".bar");
          const clear = bar.hasAttribute("data-flows") ? area.bottom : Math.min(area.bottom, bar.getBoundingClientRect().top);
          const opened = document.querySelectorAll(".plan__table [aria-expanded=true]").length;
          done({ focused: document.activeElement === fix, opened, top, bottom, areaTop: area.top, areaBottom: clear });
        })))`);
      });
      check(`fix-in-view the focused fix is in view, clear of the action bar, at ${width}x${height}${settings.language ? " in Arabic" : ""}`,
        seenFix.focused && seenFix.opened === 2 && seenFix.top >= seenFix.areaTop && seenFix.bottom <= seenFix.areaBottom, JSON.stringify(seenFix));
    }
  }
  await resetCalls();
  await click(".plan__fix");
  await elementPresentWhen(".plan__table select[data-path]");
  check("bulk-row Choose another format returns to the ready plan with the file's select focused",
    await evalJs(`document.activeElement?.matches("select[data-path='/tmp/shoot/a.csv']") === true`));
  await openPlan({ settings: { language: "nl" } });
  await staysInTheBar("a folder with files left out", "nl");
  check("pointer-and-tooltips the heading of the first column stands on one line there",
    await atSize(561, 640, () => evalJs(`(() => { const words = document.createRange(); words.selectNodeContents(document.querySelector(".plan__table thead .plan__name > span")); return words.getClientRects().length === 1; })()`)));
  await openPlan({ planResults: failedResults, settings: { language: "de" } });
  await click("[data-plan-convert]");
  await elementPresentWhen(".plan__failed");
  await staysInTheBar("a folder with failed files", "de");
}
}
if (part()) {
for (const theme of ["light", "dark"]) {
  await openFile({ pick: ["/tmp/orders.csv"], settings: { theme, terminalOpen: true } });
  await click(".bar .primary");
  const links = await stateWhen(() => evalJs(`document.querySelectorAll(".term .o").length`), (count) => count === 2);
  for (const [width, height] of [[560, 480], [512, 320], [1024, 640]]) {
    const roomForLog = height > 320;
    const { logShown, cut } = await atSize(width, height, async () => ({
      logShown: await evalJs(`document.querySelector(".term__body").checkVisibility({ visibilityProperty: true })`),
      cut: await cutRings(roomForLog ? ".term button, .term__body" : ".term__hide", ".term"),
    }));
    check(`terminal-fixes no focus ring in the terminal is cut at ${width}px in ${theme}`,
      links === 2 && logShown === roomForLog && cut.length === 0, `${links} links, log shown: ${logShown}\n${cut.join("\n")}`);
  }
}

await openFile({ pick: ["/tmp/orders.csv"], settings: { language: "ar", terminalOpen: true },
  outcome: { rows: 2, inputBytes: 100, outputBytes: 50321, outputPath: "/tmp/orders.parquet", durationMs: 5000 } });
await click(".bar .primary");
await elementPresentWhen(".term__body > :nth-child(3)");
for (const [line, parts] of [[1, ["orders.csv", "CSV", "صفّان", "47.1 KB", "عمودان"]], [3, ["orders.csv", "orders.parquet", "49.1 KB", "ثوانٍ", "5"]]]) {
  const boxes = await valueBoxes(`.term__body > :nth-child(${line})`, parts);
  check(`terminal-fact-order the Arabic terminal draws ${parts.join(", ")} from left to right, each in one piece`,
    keepsUnits(boxes) && boxes.every((box, i) => i === 0 || box.left > boxes[i - 1].left), JSON.stringify(boxes));
}

for (const [language, name] of [["en", "quarterly_orders_of_the_northern_region_".repeat(4)], ["ar", "تقرير_الطلبات_للمنطقة_الشمالية_".repeat(5)]]) {
  await openFile({ pick: [`/tmp/${name}.csv`], settings: { language, theme: "system", terminalOpen: true },
    outcome: { rows: 2, inputBytes: 100, outputBytes: 50321, outputPath: `/tmp/${name}.parquet`, verification: "counts" } });
  await click(".bar .primary");
  await elementPresentWhen(".term__body > :nth-child(3) .o");
  for (const [width, height] of [[560, 480], [1024, 640]]) {
    const link = await atSize(width, height, async () => ({
      cutRings: await cutRings(".term .ln[tabindex], .term .o", ".term"),
      ...(await evalJs(`(() => {
        const link = document.querySelector(".term__body > :nth-child(3) .o");
        const name = document.createTreeWalker(link, NodeFilter.SHOW_TEXT).nextNode();
        const start = document.createRange();
        start.setStart(name, 0);
        start.setEnd(name, 1);
        const [line, box, first] = [link.closest(".ln"), link, start].map((part) => part.getBoundingClientRect());
        return { width: Math.round(box.width), inside: box.left >= line.left && box.right <= line.right,
          starts: first.width > 0 && first.left >= box.left && first.right <= box.right,
          onTop: document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)?.closest("button") === link };
      })()`)),
    }));
    check(`terminal-links a long output name is shortened inside its link, which shows whole with its focus ring at ${width}px in ${language}`,
      link.width >= 90 && link.inside && link.starts && link.onTop && link.cutRings.length === 0, JSON.stringify(link));
  }
  const tips = await atSize(560, 480, async () => {
    await evalJs(`document.activeElement.blur(); true`);
    await wait(100);
    const lines = await evalJs(`[...document.querySelectorAll(".term .ln")].map((line) => {
      const box = line.getBoundingClientRect();
      return { full: (line.querySelector(".ln__text bdi") ?? line).textContent, x: box.left + 20, y: box.top + box.height / 2 };
    })`);
    const read = () => evalJs(`(() => {
      const tip = document.querySelector(".tooltip"), box = tip?.getBoundingClientRect();
      return { said: tip?.textContent ?? null, onLine: [...document.querySelectorAll(".term .ln")].indexOf(document.activeElement.closest(".ln")),
        whole: !!tip && box.left >= 0 && box.top >= 0 && box.right <= innerWidth && box.bottom <= innerHeight && tip.scrollWidth <= tip.clientWidth };
    })()`);
    const bare = (text) => text?.replace(/[\u2066-\u2069]/g, "");
    const told = (seen, at) => seen.whole && bare(seen.said) === bare(lines[at].full);
    const hovered = [], focused = [];
    for (const [at, { x, y }] of lines.entries()) {
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, session);
      hovered.push(await stateWhen(read, (seen) => told(seen, at)));
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 280, y: 20 }, session);
      await stateWhen(read, (seen) => seen.said === null);
    }
    await focusControl(".term__body");
    for (const at of lines.keys()) {
      await keyPress("Tab", "Tab", 9);
      focused.push(await stateWhen(read, (seen) => told(seen, at) && seen.onLine === at));
    }
    return { ok: lines.length === 3 && hovered.every(told) && focused.every((seen, at) => told(seen, at) && seen.onLine === at), hovered, focused };
  });
  check(`cut-text each cut terminal line shows its whole text in a tooltip on hover and on keyboard focus in ${language}`,
    tips.ok && (await evalJs(`!document.querySelector(".term [title]")`)), JSON.stringify(tips));
  await shot(`terminal-long-${language}`);
  const [idle, done, refused] = language === "ar" ? ["نسخ", "تم النسخ", "تعذّر نسخ الأمر"] : ["Copy", "Copied", "Couldn’t copy the command"];
  const copies = await atSize(560, 480, async () => {
    const look = () => evalJs(`(() => {
      const [button, time, said] = [".term .cmd .o", ".term .cmd .term__time", ".term__head [role=status] bdi"].map((part) => document.querySelector(part));
      const [box, clock, words] = [button, time, said].map((part) => part?.getBoundingClientRect());
      return { label: button.innerText.trim(), place: [box.left, box.width, clock.left].join(), refused: said?.textContent ?? null,
        uncovered: !!words && [words.left + 1, words.right - 1].every((x) => document.elementFromPoint(x, words.top + words.height / 2) === said) };
    })()`);
    const press = async (write) => {
      await evalJs(`Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: ${write} } }); document.execCommand = () => false; true`);
      await keyPress("Enter", "Enter", 13, "\r");
      await wait(200);
      return look();
    };
    await focusControl(".term .cmd .o");
    await wait(100);
    const [before, copied] = [await look(), await press("() => Promise.resolve()")];
    return [before, copied, await stateWhen(look, (seen) => seen.label === idle), await press("() => Promise.reject(new Error())")];
  });
  check(`terminal-copy Copy in the terminal says Copied in its own place, then the header says in full when the clipboard refuses, in ${language}`,
    copies.map((seen) => seen.label).join() === [idle, done, idle, idle].join() && copies.every((seen) => seen.place === copies[0].place) &&
      copies.slice(0, 3).every((seen) => seen.refused === null) && copies[3].refused === refused && copies[3].uncovered, JSON.stringify(copies));
  await shot(`terminal-copy-refused-${language}`, [[560, 480]]);
}
for (const language of ["en", "ar", "es", "fr"]) {
  await openFile({ pick: ["/tmp/orders.csv"], settings: { language, terminalOpen: true } });
  await click(".bar .primary");
  await elementPresentWhen(".term .cmd .o");
  await evalJs(`Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.reject(new Error()) } }); document.execCommand = () => false; true`);
  await click(".term .cmd .o");
  await elementPresentWhen(".term__said bdi");
  const [head, said] = await atSize(320, 640, () => evalJs(`[".term__head", ".term__said"].map((part) => { const { top, bottom } = document.querySelector(part).getBoundingClientRect(); return [top, bottom]; })`));
  check(`terminal-copy the header has room for the whole sentence about the clipboard at 320px in ${language}`, said[0] >= head[0] && said[1] <= head[1], JSON.stringify([head, said]));
}

{
  const forcedColours = [...hostNeutralMedia.filter((f) => f.name !== "forced-colors"), { name: "forced-colors", value: "active" }];
  const undrawn = (sites) => evalJs(`(() => {
    const probe = document.body.appendChild(document.createElement("i"));
    const system = (name) => { probe.style.color = name; return getComputedStyle(probe).color; };
    const missing = ${JSON.stringify(sites)}.filter(([selector, kind, colour, part]) => {
      const element = document.querySelector(selector);
      if (!element) return true;
      const style = getComputedStyle(element, part);
      if (kind === "background") return style.content === "none" || style.backgroundColor !== system(colour);
      const line = kind === "border" ? "borderTop" : "outline";
      return style[line + "Style"] !== "solid" || style[line + "Color"] !== system(colour);
    });
    probe.remove();
    return missing.map((site) => site.filter(Boolean).join(" "));
  })()`);
  const checkDrawn = async (where, sites) => {
    const { moving, seen: missing } = await readSettled(evalJs, () => undrawn(sites), WAIT_MS);
    check(`forced-colors in forced colours ${where}`, !moving && missing.length === 0, [...(moving ? ["a transition never finished"] : []), ...missing].join("\n"));
  };
  const hover = async (selector) => {
    const [x, y] = await evalJs(`(() => { const box = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return [box.left + box.width / 2, box.top + box.height / 2]; })()`);
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, session);
  };
  const escape = () => evalJs(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); true`);
  await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false }, session);

  await openFile({ pick: ["/tmp/orders.csv"], settings: { terminalOpen: true }, inspection: { noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }] } });
  await send("Emulation.setEmulatedMedia", { features: forcedColours }, session);
  await elementPresentWhen(".bar .ntoken");
  await click(".planline");
  await elementPresentWhen(".adjust");
  await selectOption("zstd");
  await checkDrawn("the open plan line has a Highlight edge and a setting set by hand keeps its dot", [
    [".bar .planline[aria-expanded=true]", "border", "Highlight"], [".adjust__row[data-set] .field > span", "background", "CanvasText", "::before"],
    [".planline__part[data-set]", "background", "CanvasText", "::after"]]);
  await click(".planline");
  await checkDrawn("the plan line, the notice token, the terminal's Hide and the buttons of the status line have a button's edge",
    [".bar .planline", ".bar .ntoken", ".term__hide", "button.status__version"].map((selector) => [selector, "border", "ButtonBorder"]));
  await click(".bar .ntoken");
  await elementPresentWhen(".npop");
  await checkDrawn("the open notice token has a Highlight edge", [[".bar .ntoken[aria-expanded=true]", "border", "Highlight"]]);
  await click(".bar .ntoken");
  await click(".targetlist__button");
  await elementPresentWhen(".targetlist__list");
  await keyPress("ArrowDown", "ArrowDown", 40);
  await checkDrawn("the chosen target is outlined in its list", [[".targetlist__list > li[aria-selected=true]", "outline", "Highlight"]]);
  await click(".targetlist__button");
  await click(".data__col");
  await checkDrawn("a type card has an edge", [[".typecard[data-open]", "border", "CanvasText"]]);
  await click(".data__col");
  await click(".data__typebtn");
  await elementPresentWhen(".menu__pop");
  await checkDrawn("the type button is outlined while its menu is open", [[".data__typebtn[aria-expanded=true]", "outline", "Highlight"]]);
  await escape();
  await click(".data__corner");
  await elementPresentWhen(".menu__pop");
  await checkDrawn("the corner button is outlined while its menu is open", [[".data__corner[aria-expanded=true]", "outline", "Highlight"]]);
  await escape();
  await evalJs(OPEN_ALL_TYPES);
  await elementPresentWhen(".menu__pop .menu__sep");
  await checkDrawn("the line between two groups of a menu is drawn", [[".menu__sep", "background", "CanvasText"]]);
  await escape();

  await openFile({ pick: ["/tmp/orders.csv"], inspection: VIEWED, written: WRITTEN });
  await click(".filehead__inspect");
  await elementPresentWhen(".outline__row[data-column='2']");
  await click(".outline__row[data-column='2']");
  await checkDrawn("the chosen column is outlined in the table and marked by a bar in the outline", [
    [".data th[data-current]", "outline", "Highlight"], [".data td[data-current]", "outline", "Highlight"],
    [".outline__row[aria-current]", "background", "Highlight", "::before"]]);
  await checkDrawn("the mark and the other options have a button's edge, the chosen option and the pressed Inspect a Highlight edge", [
    ["button.topbar__logo", "border", "ButtonBorder"], [".seg__item[aria-checked=false]", "border", "ButtonBorder"],
    [".seg__item[aria-checked=true]", "border", "Highlight"], [".filehead__inspect[aria-pressed=true]", "border", "Highlight"]]);
  await keyPress("Tab", "Tab", 9);
  const rings = await evalJs(`[".seg__item[aria-checked=true]", ".filehead__inspect[aria-pressed=true]"].map((selector) => {
    const control = document.querySelector(selector);
    const outline = () => getComputedStyle(control).outlineStyle;
    const without = outline();
    control.focus();
    return without + "," + outline();
  }).join(" ")`);
  check("narrow-windows in forced colours the chosen option and the pressed Inspect are outlined only while they have focus", rings === "none,solid none,solid", rings);
  const rowState = (focused, read) => evalJs(`(() => {
    document.querySelector(${JSON.stringify(focused)}).focus();
    const row = document.querySelector(${JSON.stringify(read)});
    const bar = getComputedStyle(row, "::before");
    return [getComputedStyle(row).outlineStyle, bar.content === "none" ? "no bar" : bar.inlineSize + " bar"].join(", ");
  })()`);
  const rows = {
    current: await rowState(".outline__row[data-column='0']", ".outline__row[data-column='2']"),
    focused: await rowState(".outline__row[data-column='0']", ".outline__row[data-column='0']"),
    both: await rowState(".outline__row[data-column='2']", ".outline__row[data-column='2']"),
  };
  check("forced-colors in forced colours an outline row shows focus by its outline and being current by its bar",
    rows.current === "none, 6px bar" && rows.focused === "solid, no bar" && rows.both === "solid, 6px bar", JSON.stringify(rows));

  await load({ settings: { routes: { csv: { to: "parquet", updatedAt: 1, onDrop: true }, png: { to: "jpg", updatedAt: 2 } }, shortcuts: { open: "Control+M" } } });
  await click(GEAR);
  await checkDrawn("a row of Settings that opens a page has a button's edge", [["button.setnav__row", "border", "ButtonBorder"]]);
  await click(".endpanel [data-nav=files]");
  await elementPresentWhen(".endpanel .routes");
  const OFF = "[data-route=png] .switch";
  const ON = "[data-route=csv] .switch";
  await checkDrawn("a switch of Settings shows its knob off and on", [
    [OFF, "background", "CanvasText", "::before"], [ON, "background", "HighlightText", "::before"]]);
  await hover(OFF);
  await checkDrawn("a switch that is off keeps its knob under the pointer", [[OFF, "background", "CanvasText", "::before"]]);
  await hover(ON);
  await checkDrawn("a switch that is on keeps its knob under the pointer", [[ON, "background", "HighlightText", "::before"]]);
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1, y: 1 }, session);
  await click(".endpanel__back");
  await click(".endpanel [data-nav=keyboard]");
  await elementPresentWhen(".keys");
  await checkDrawn("the Keyboard page draws the edge of its rows, chords, key caps and Back, and the dot of a shortcut set by hand", [
    ...["button.endpanel__back", "button.keyrow", "button.keyrow__chord"].map((selector) => [selector, "border", "ButtonBorder"]),
    [".keycap", "border", "CanvasText"], [".keyrow[data-set]", "background", "CanvasText", "::before"]]);

  const files = ["a.csv", "b.csv"].map((name) => ({ path: `/tmp/shoot/${name}`, rel: name, bytes: 4096, format: "csv", family: "tabular" }));
  await load({ pick: "/tmp/shoot", folderPlan: { root: "/tmp/shoot", files } });
  await click(".start [data-action=openFolder]");
  await elementPresentWhen(".plan__file select");
  await evalJs(`(() => {
    const select = document.querySelector(".plan__file select");
    Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(select, "json");
    select.dispatchEvent(new Event("change", { bubbles: true }));
  })()`);
  await elementPresentWhen(".plan__dot");
  await checkDrawn("a file of a folder plan with its own target keeps its dot", [[".plan__dot", "background", "CanvasText"]]);
  await send("Emulation.clearDeviceMetricsOverride", {}, session);
  await send("Emulation.setEmulatedMedia", { features: hostNeutralMedia }, session);
}

{
  const OWN = "C:\\Work\\example\\config\\iqleb\\settings.json";
  const KEPT = `${OWN}.corrupt`;
  const status = (path = KEPT) => evalJs(`(() => {
    const line = document.querySelector("footer.status");
    const box = line.getBoundingClientRect();
    const said = line.querySelector(".status__kept > p");
    const words = said?.getBoundingClientRect();
    const dismiss = line.querySelector(".status__kept > button")?.getBoundingClientRect();
    return {
      height: Math.round(box.height),
      bottom: Math.round(box.bottom - innerHeight),
      icon: !!said && getComputedStyle(line.querySelector(".status__kept > .icon")).maskImage !== "none",
      named: said?.textContent.includes(${JSON.stringify(path)}) ?? false,
      whole: !!said && said.scrollWidth <= said.clientWidth && words.top >= box.top && words.bottom <= box.bottom,
      dismiss: !!dismiss && dismiss.left >= 0 && dismiss.right <= innerWidth && (dismiss.left >= words.right || dismiss.right <= words.left),
      boxes: document.querySelectorAll("main .notice").length,
      stage: Math.round(document.querySelector(".stage").getBoundingClientRect().height),
      focused: line.contains(document.activeElement),
      apart: (() => {
        const targets = [...line.querySelectorAll("button")].map((el) => el.getBoundingClientRect());
        const small = (at) => at.width < 24 || at.height < 24;
        return targets.every((at) => !small(at) || targets.every((other) => {
          const [x, y] = [(at.left + at.right) / 2, (at.top + at.bottom) / 2];
          const near = (from, to, value) => Math.max(from - value, 0, value - to);
          const [ox, oy] = [(other.left + other.right) / 2, (other.top + other.bottom) / 2];
          return other === at || (Math.hypot(near(other.left, other.right, x), near(other.top, other.bottom, y)) >= 12 && (!small(other) || Math.hypot(ox - x, oy - y) >= 24));
        }));
      })(),
    };
  })()`);
  for (const language of ["en", "ar"]) {
    for (const screen of ["start", "file"]) {
      await (screen === "file" ? openFile : load)({ settings: { settingsKeptAside: KEPT, language } });
      for (const [width, height] of [[320, 480], [560, 480], [1280, 800]]) {
        const seen = await atSize(width, height, () => status());
        check(`settings-kept-aside the status line names the kept settings file at ${width}px on the ${screen} screen in ${language}`,
          seen.named && seen.icon && seen.whole && seen.dismiss && seen.boxes === 0 && seen.bottom === 0 && seen.stage > 200, JSON.stringify(seen));
        check(`maximized-window a control under 24px in the status line has free space around it at ${width}px on the ${screen} screen in ${language}`, seen.apart, JSON.stringify(seen));
      }
      await shot(`settings-kept-aside-${screen}-${language}`);
      await click(".status__kept > button");
      const after = await status();
      check(`settings-kept-aside Dismiss returns the status line to 24px on the ${screen} screen in ${language}`,
        after.height === 24 && !after.named && after.focused, JSON.stringify(after));
    }
    await openFile({ settings: { language }, fail: { cmd: "save_settings",
      error: { kind: "app-file-failed", message: "x", fields: { path: OWN, detail: "Access is denied. (os error 5)", detailTag: "foreign" } } } });
    await elementPresentWhen(".status__kept > [role=alert]");
    for (const [width, height] of [[320, 480], [560, 480], [1280, 800]]) {
      const seen = await atSize(width, height, () => status(OWN));
      check(`open-and-save-failures settings that could not be saved are named in the status line at ${width}px in ${language}`,
        seen.named && seen.icon && seen.whole && seen.dismiss && seen.boxes === 0 && seen.bottom === 0 && seen.stage > 200 && seen.apart, JSON.stringify(seen));
    }
    await shot(`settings-not-saved-${language}`);
  }
}

{
  const noted = {
    pick: ["/tmp/orders.csv"],
    inspection: { suggestedDelimiter: ";", noteDetails: [{ kind: "typeRecovery", key: null, columns: ["a"], count: 10000 }] },
  };
  const presets = { presets: [SMOKE_PRESET], presetsVersion: 2 };
  const page = (name, shown) => async () => {
    await click(`.endpanel [data-nav=${name}]`);
    await elementPresentWhen(shown);
  };
  for (const language of ["en", "ar"]) {
    const visited = language === "en";
    await openFile({ ...noted, settings: { language, ...presets } });
    await opensAndCloses("adjust", ".planline", ".adjust", visited);
    await opensAndCloses("before-you-convert", ".ntoken", ".npop", false);
    await opensAndCloses("target-list", ".targetlist__button", ".targetlist__list", visited);
    await opensAndCloses("more-menu", ".filehead__more", ".filehead .menu__pop", visited);
    await opensAndCloses("open-with-menu", ".filehead__open", ".filehead .menu__pop", visited);
    await opensAndCloses("column-type-menu", ".data__typebtn", ".app > .menu__pop", false);
    await opensAndCloses("every-column-menu", ".data__corner", ".app > .menu__pop", visited);
    await opensAndCloses("inspect", ".filehead__inspect", ".inspect__body", false);
    await opensAndCloses("search", ".topbar [data-action=search]:not(.topbar__search)", "dialog[open]", false);
    await opensAndCloses("help", ".topbar [data-action=help]", ".help", false);
    await opensAndCloses("settings", GEAR, ".endpanel .setnav", false);
    await opensAndCloses("settings-appearance", GEAR, ".endpanel", visited, page("appearance", ".endpanel__back"));
    await opensAndCloses("settings-presets", GEAR, ".endpanel", visited, page("presets", ".presetlist"));
    await opensAndCloses("settings-keyboard", GEAR, ".endpanel", false, page("keyboard", ".keys"));
    await opensAndCloses("about", GEAR, ".endpanel", false, page("about", "[data-nav=notices]"));
    await opensAndCloses("notices", GEAR, ".endpanel", visited, async () => {
      await page("about", "[data-nav=notices]")();
      await page("notices", ".notices")();
    });
  }

  await openFile({ ...noted, settings: presets });
  await click(".status__toggle");
  await elementPresentWhen("section.term");
  await matrix.visit("terminal");
  await load({ maximized: true });
  await stateWhen(shellBox, (box) => box.labels.includes("Restore"));
  await matrix.visit("maximized");
  await load({ deferInspect: true });
  await click(".start [data-action=open]");
  await elementPresentWhen(".inspecting__actions");
  await matrix.visit("reading");
}

{
  const at = (rel, format, family) => ({ path: `/tmp/shoot/${rel}`, rel, bytes: 90000, format, family });
  const FILES = [at("a.csv", "csv", "tabular"), at("old/x.jpg", "jpeg", "image"), at("old/y.jpg", "jpeg", "image"), at("old/z.cbz", "cbz", "document")];
  const openFolder = async (next = {}) => {
    await load({ pick: "/tmp/shoot", folderPlan: { root: "/tmp/shoot", files: FILES }, ...next });
    await wait(100);
    await click(".start [data-action=openFolder]");
    await elementPresentWhen(".plan__table");
  };
  const openSettings = async (next, option) => {
    await openFile(next);
    await openAllSettings();
    if (option) await selectOption(option);
  };
  const saved = { saveTo: "/tmp/out", recentFolders: ["/tmp/out"] };
  const picture = (format, over) => ({ format, family: "image", columns: [], rowCount: null, sample: [], image: { width: 64, height: 64, colorType: "RGBA8", frames: 1, ...over } });
  const [film, sound] = MOVIE.video.streams;
  const unseen = [];
  for (const [state, shown, open] of [
    ["table-types-menu", ".menu__pop [role=menuitem]", async () => {
      await openFile();
      await elementPresentWhen(".data__col");
      await evalJs(OPEN_ALL_TYPES);
    }],
    ["adjust-preset-name", ".adjust__foot input", async () => {
      await openFile();
      await click(".planline");
      await elementPresentWhen(".adjust [data-setting=codec]");
      await selectOption("zstd");
      await click(".adjust__foot [aria-keyshortcuts]");
    }],
    ["settings-au", ".inspect__settings [data-setting=auEncoding] select", () => openSettings({ pick: ["/tmp/song.wav"], inspection: AUDIO_INSPECTION, settings: { target: "au" } })],
    ["settings-pdf-sheets", ".inspect__settings [data-setting=pdfSheets] select", () => openSettings({ pick: ["/tmp/book.xlsx"], inspection: WORKBOOK_INSPECTION, settings: { target: "pdf" } }, "All sheets")],
    ["settings-drawing", ".inspect__settings [data-setting=svgSize] input", () => openSettings({ pick: ["/tmp/plan.svg"], inspection: picture("svg"), settings: { target: "png" } })],
    ["settings-frames", ".inspect__settings [data-setting=parts] input", () => openSettings({ pick: ["/tmp/anim.gif"], inspection: picture("gif", { frames: 3 }), settings: { target: "png" } })],
    ["settings-streams", ".inspect__settings [data-setting=audioStream] select", () => openSettings({ pick: ["/tmp/film.mov"], inspection: { ...MOVIE, video: { ...MOVIE.video, streams: [film, sound, { ...sound, index: 2 }] } } })],
    ["settings-zstd", ".inspect__settings [data-setting=zstdLevel] input", () => openSettings({}, "zstd")],
    ["settings-fixed-width", ".inspect__settings [data-setting=fixedWidths] input", () => openSettings({ pick: ["/tmp/ages.fwf"] })],
    ["changed-more", ".bar .nline button", async () => {
      await openFile({ pick: ["/tmp/logo.png"], inspection: picture("png", { transparent: true }), settings: { target: "jpg" }, outcome: {
        rows: 0, inputBytes: 48200, outputBytes: 21700, outputPath: "/tmp/logo.jpg",
        noteDetails: ["transparencyFlattened", "cameraDataNotCarried"].map((kind) => ({ kind, key: null, columns: [], count: null })),
      } });
      await click("button.primary");
    }],
    ["plan-more-menu", ".filehead .menu__pop", async () => {
      await openFolder();
      await click(".filehead__more");
    }],
    ["plan-adjust", ".adjust__row ~ .adjust__row [role=switch]", async () => {
      await openFolder({ settings: { ...saved, routes: { jpeg: { to: "pdf", updatedAt: 1 } } } });
      await click(".planline");
    }],
    ["plan-refused", ".bar[data-face=failed]", async () => {
      await openFolder({ settings: saved, fail: { cmd: "convert_plan", error: { kind: "output-folder-missing", message: "x", fields: { path: "/tmp/out" } } } });
      await click("[data-plan-convert]");
    }],
    ["plan-failed-alone", ".plan__fix", async () => {
      await openFolder({ planResults: FILES.map(({ path: input, format }, index) => (format === "cbz"
        ? { index, input, ok: false, error: { kind: "invalid-data", message: "x", fields: {} } }
        : { index, input, ok: true, outputPath: `${input}.out`, outputBytes: 2048, verification: "counts" })) });
      await click("[data-plan-convert]");
    }],
  ]) {
    await open();
    if (!(await elementPresentWhen(shown))) unseen.push(state);
    await matrix.visit(state);
  }
  check("maximized-window the controls that no other screen shows are drawn and measured", unseen.length === 0, unseen.join(", "));
}

{
  const offers = [];
  for (const [format, rowCount] of [["csv", 2], ["xlsx", 2], ["parquet", 1_048_576]]) {
    await openFile({ pick: [`/tmp/data.${format}`], settings: { routes: {} }, inspection: { format, rowCount } });
    offers.push(await evalJs(`document.querySelector(".targetlist__button").getAttribute("aria-label")`));
  }
  const reason = await textWhen((s) => s.includes("Too many rows for Excel"));
  check("proposed-target a data file proposes Excel, a workbook CSV, and a file too long for Excel CSV with the reason",
    offers.join("|") === ["XLSX", "CSV", "CSV"].map((name) => `Convert to: ${name}. Choose target`).join("|") &&
    reason.includes("Too many rows for Excel"), JSON.stringify(offers));
}
}


if (part()) {
  const versionSaves = async () => (await calls("save_settings")).map((c) => c.args?.patch).filter((p) => p && "lastSeenVersion" in p);
  const savedOnce = async () => {
    const saves = await versionSaves();
    return saves.every((p) => p.lastSeenVersion === "0.1.0") && saves.filter((p) => Object.keys(p).length === 1).length === 1;
  };
  const banners = () => evalJs(`document.querySelectorAll("section.whatsnew").length`);
  const settledStart = async (settings) => {
    await load({ settings });
    await elementPresentWhen(".start");
    await wait(700);
  };

  await settledStart({ lastSeenVersion: null });
  check("whats-new a fresh install shows no What's New banner and saves the installed version once",
    (await banners()) === 0 && (await savedOnce()), JSON.stringify(await versionSaves()));

  await settledStart({ lastSeenVersion: "0.0.9" });
  check("whats-new an older stored version shows one banner above the start screen and saves the installed version once",
    (await banners()) === 1 && (await savedOnce()) &&
    (await evalJs(`document.querySelector("main.app > section.whatsnew")?.nextElementSibling?.classList.contains("start") === true`)),
    JSON.stringify([await banners(), await versionSaves()]));
  check("whats-new the start screen keeps the IDLE-4 rhythm with the banner up",
    (await evalJs(START_RHYTHM)) === "16,6,20,20", await evalJs(START_RHYTHM));
  await resetCalls();
  await click("[data-action=dismissWhatsNew]");
  await wait(700);
  const dismissed = await evalJs(`({ focus: document.activeElement?.getAttribute("data-focus"), text: document.activeElement?.textContent })`);
  check("whats-new Dismiss removes the banner, focuses Open files and saves nothing more",
    (await banners()) === 0 && dismissed.focus === "start" && dismissed.text === "Open files" && (await calls("save_settings")).length === 0,
    JSON.stringify([dismissed, await versionSaves()]));

  await settledStart({ lastSeenVersion: "0.1.0" });
  check("whats-new a later start with the saved version shows no banner and saves nothing",
    (await banners()) === 0 && (await versionSaves()).length === 0, JSON.stringify(await versionSaves()));

  const BANNER_LAYOUT = `(() => {
    const main = document.querySelector("main.app");
    const banner = document.querySelector("section.whatsnew");
    const start = document.querySelector(".start");
    main.scrollTop = 0;
    const box = (element) => element.getBoundingClientRect();
    const hidden = [...banner.querySelectorAll("button"), ...start.querySelectorAll(".start__actions button, .start__formats")].filter((control) => {
      control.scrollIntoView({ block: "nearest" });
      const { left, top, width, height } = box(control);
      return !control.contains(document.elementFromPoint(left + width / 2, top + height / 2));
    }).map((control) => control.textContent);
    const scrolled = main.scrollTop;
    main.scrollTop = 0;
    const title = document.createRange();
    title.selectNodeContents(banner.querySelector("h2"));
    const text = title.getBoundingClientRect();
    return {
      dir: document.documentElement.dir,
      scrolls: document.documentElement.scrollWidth - innerWidth,
      mainScrolls: main.scrollWidth - main.clientWidth,
      spills: [banner, ...banner.querySelectorAll("*")].filter((e) => box(e).left < box(main).left - 1 || box(e).right > box(main).right + 1).length,
      gap: Math.round(box(start).top - box(banner).bottom),
      topCut: Math.round(box(main).top - box(banner).top),
      hidden,
      unscrollable: scrolled > 0 && !["auto", "scroll"].includes(getComputedStyle(main).overflowY),
      titleFromStart: Math.round(document.documentElement.dir === "rtl" ? box(banner).right - text.right : text.left - box(banner).left),
    };
  })()`;
  for (const [language, dir] of [["en", "ltr"], ["ar", "rtl"]]) {
    await load({ settings: { language, lastSeenVersion: "0.0.9" } });
    await elementPresentWhen("section.whatsnew");
    const layouts = [];
    for (const [width, height] of [[1280, 800], [560, 480], [320, 640], [320, 480]]) {
      layouts.push({ width, height, ...(await atSize(width, height, () => evalJs(BANNER_LAYOUT))) });
    }
    check(`whats-new in ${language} at 1280, 560 and 320px the banner sits inside the window above the start screen, whose actions can be scrolled to`,
      layouts.every((l) => l.dir === dir && l.scrolls <= 0 && l.mainScrolls <= 0 && l.spills === 0 && l.gap >= 0 && l.topCut <= 0 &&
        l.hidden.length === 0 && !l.unscrollable && l.titleFromStart >= 0 && l.titleFromStart <= 24),
      JSON.stringify(layouts));
    check(`whats-new in ${language} the start screen keeps the IDLE-4 rhythm with the banner up`,
      (await evalJs(START_RHYTHM)) === "16,6,20,20", await evalJs(START_RHYTHM));
    await shot(`whats-new-${language}`, [[320, 640], [560, 480], [1280, 800]]);
  }
}

await collectCsp();
fs.writeFileSync(process.env.GUI_SMOKE_RESULT, JSON.stringify({ ...parts.outcome(), matrix: { ...matrix.dump(), seconds: matrix.seconds() } }));
process.exit(0);
