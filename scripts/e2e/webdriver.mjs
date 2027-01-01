import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { dragPath, pageHelpers, parseChord, sleep } from "./driver.mjs";
import { isAlive } from "./launch.mjs";

const WEBDRIVER_BINARY = "WebKitWebDriver";
const KEY_VALUES = {
  Enter: "\uE007",
  Escape: "\uE00C",
  Tab: "\uE004",
  End: "\uE010",
  Home: "\uE011",
  ArrowLeft: "\uE012",
  ArrowUp: "\uE013",
  ArrowRight: "\uE014",
  ArrowDown: "\uE015",
  F1: "\uE031",
  F6: "\uE036",
};
const MODIFIER_VALUES = { Control: "\uE009", Shift: "\uE008", Alt: "\uE00A", Meta: "\uE03D" };

export function keyActions(chord) {
  const { key } = parseChord(chord);
  const modifiers = chord.split("+").slice(0, -1).map((name) => MODIFIER_VALUES[name]);
  const value = KEY_VALUES[key] ?? key;
  return [
    {
      type: "key",
      id: "keyboard",
      actions: [
        ...modifiers.map((modifier) => ({ type: "keyDown", value: modifier })),
        { type: "keyDown", value },
        { type: "keyUp", value },
        ...modifiers.reverse().map((modifier) => ({ type: "keyUp", value: modifier })),
      ],
    },
  ];
}

const MOVE_MS = 20;
const moveTo = ({ x, y }, duration = 0) => ({ type: "pointerMove", origin: "viewport", x: Math.round(x), y: Math.round(y), duration });

const mouseActions = (actions) => [{ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions }];

export const dragActions = (from, moves) =>
  mouseActions([moveTo(from), { type: "pointerDown", button: 0 }, ...moves.map((point) => moveTo(point, MOVE_MS)), { type: "pointerUp", button: 0 }]);

export const clickActions = (at) => dragActions(at, []);

export const hoverActions = (at) => mouseActions([moveTo(at)]);

export function watchPage() {
  const seen = (globalThis.__PROBLEMS__ = []);
  const print = console.error;
  console.error = (...parts) => {
    seen.push(`console.error: ${parts.join(" ")}`);
    print(...parts);
  };
  addEventListener("error", ({ message, filename, lineno, target }) => seen.push(message ? `Uncaught at ${filename}:${lineno}: ${message}` : `Failed to load ${target.src ?? target.href}`), true);
  addEventListener("unhandledrejection", ({ reason }) => seen.push(`Unhandled rejection: ${reason?.stack ?? JSON.stringify(reason)}`));
}

export function asyncScript(code, args) {
  const call = typeof code === "function" ? `(${code})(...${JSON.stringify(args)})` : `(0, eval)(${JSON.stringify(code)})`;
  return [
    "const answer = arguments[arguments.length - 1];",
    "const done = (result) => answer({ ...result, problems: globalThis.__PROBLEMS__?.splice(0) ?? [] });",
    `Promise.resolve().then(() => ${call}).then(`,
    "  (value) => done({ ok: true, value: value === undefined ? null : value }),",
    "  (error) => done({ ok: false, thrown: String((error && error.stack) || error) }),",
    ");",
  ].join("\n");
}

export function sessionCapabilities(binary, args) {
  return { capabilities: { alwaysMatch: { "webkitgtk:browserOptions": { binary, args } } } };
}

export function exitWrapper(exe, exitFile) {
  return `#!/bin/sh\n"${exe}" "$@"\necho "$?" > "${exitFile}"\n`;
}

export function createClient(base, { fetchImpl = fetch, timeoutMs = 60000 } = {}) {
  return async (method, route, body) => {
    const response = await fetchImpl(`${base}${route}`, {
      method,
      headers: body === undefined ? undefined : { "content-type": "application/json; charset=utf-8" },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(timeoutMs),
    });
    const data = await response.json().catch(() => ({}));
    const error = data?.value?.error;
    if (!response.ok || error) throw new Error(`WebDriver ${method} ${route}: ${error ?? `HTTP ${response.status}`}: ${data?.value?.message ?? ""}`.trim());
    return data.value;
  };
}

export function createWebDriver(call, sessionId, problems = []) {
  const at = (route) => `/session/${sessionId}${route}`;
  const evaluate = async (code, ...args) => {
    const result = await call("POST", at("/execute/async"), { script: asyncScript(code, args), args: [] });
    problems.push(...(result?.problems ?? []));
    if (!result?.ok) throw new Error(`page threw: ${result?.thrown ?? "no result"}`);
    return result.value;
  };
  const { waitFor, settledCentre, text } = pageHelpers(evaluate);
  const perform = (actions) => call("POST", at("/actions"), { actions });
  const click = async (selector) => perform(clickActions(await settledCentre(selector)));
  const hover = async (selector) => perform(hoverActions(await settledCentre(selector)));
  const drag = async (selector, dx, dy) => {
    const from = await settledCentre(selector);
    return perform(dragActions(from, dragPath(from, dx, dy)));
  };
  const press = async (chord) => perform(keyActions(chord));
  const screenshot = async (file) => {
    fs.writeFileSync(file, Buffer.from(await call("GET", at("/screenshot")), "base64"));
  };
  return { evaluate, click, hover, drag, press, waitFor, text, screenshot };
}

async function waitForStatus(call, { alive, timeoutMs = 20000 }) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const state = alive();
    if (state !== true) throw new Error(`${WEBDRIVER_BINARY} exited before it answered (${state})`);
    try {
      if ((await call("GET", "/status"))?.ready) return;
    } catch {}
    if (Date.now() > deadline) throw new Error(`${WEBDRIVER_BINARY} did not answer /status within ${timeoutMs}ms`);
    await sleep(100);
  }
}

function exitOf(exitFile, driverPid) {
  return new Promise((resolve) => {
    const timer = setInterval(() => {
      if (fs.existsSync(exitFile)) {
        const code = fs.readFileSync(exitFile, "utf8").trim();
        if (!code) return;
        clearInterval(timer);
        resolve(Number(code));
      } else if (!isAlive(driverPid)) {
        clearInterval(timer);
        resolve(`${WEBDRIVER_BINARY} ended`);
      }
    }, 100);
    timer.unref();
  });
}

export async function launchWebDriver({ exe, files, env, dir, port, track }) {
  const exitFile = path.join(dir, "exit-code");
  const wrapper = path.join(dir, "iqleb-app");
  fs.writeFileSync(wrapper, exitWrapper(exe, exitFile), { mode: 0o755 });
  const child = spawn(WEBDRIVER_BINARY, [`--port=${port}`, "--host=127.0.0.1"], { env, stdio: "ignore", detached: true });
  const spawned = new Promise((resolve) => child.on("error", (error) => resolve(`spawn failed: ${error.message}`)));
  let failed;
  spawned.then((reason) => (failed = reason));
  const app = { pid: child.pid, exit: exitOf(exitFile, child.pid), exitCode: undefined, problems: [], disconnect: () => {} };
  app.exit.then((code) => (app.exitCode = code));
  track(app);
  const call = createClient(`http://127.0.0.1:${port}`);
  await waitForStatus(call, { alive: () => failed ?? (app.exitCode === undefined ? true : `exit ${app.exitCode}`) });
  const session = await call("POST", "/session", sessionCapabilities(wrapper, files));
  app.driver = createWebDriver(call, session.sessionId, app.problems);
  app.watch = () => app.driver.evaluate(watchPage);
  return app;
}
