#!/usr/bin/env node
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { USAGE, parseArgs } from "./args.mjs";
import { connectCdp } from "./cdp.mjs";
import { PROBLEM_EVENTS, devUrl, pageProblem, renameOnPage, settled } from "./checks.mjs";
import { createDriver } from "./driver.mjs";
import {
  freePort,
  killTree,
  launchEnv,
  listProcesses,
  ownedLeftovers,
  ownedPids,
  removeDir,
  spawnApp,
  waitForPage,
} from "./launch.mjs";
import { blankReason } from "./png.mjs";
import { Skip, check } from "./steps.mjs";
import { launchWebDriver } from "./webdriver.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
export const SCENARIOS = [
  "launch",
  "convert-csv",
  "plain-text",
  "refusal",
  "stop",
  "folder-plan",
  "folder-stop",
  "every-part",
  "pictures",
  "saving",
  "messages",
  "settings-persist",
  "window-controls",
  "window-size",
  "languages",
  "column-types",
  "inspect",
  "width-handles",
  "terminal",
  "looks",
  "previews",
  "proof",
  "command-line",
  "start-and-list",
  "panels",
  "keyboard",
  "missing-webview2",
  "no-network",
];

const fail = (message) => {
  console.error(`e2e: ${message}`);
  process.exit(2);
};

function workspaceVersion() {
  const manifest = fs.readFileSync(path.join(ROOT, "Cargo.toml"), "utf8");
  const match = /^\[workspace\.package\][^[]*?^version = "([^"]+)"/m.exec(manifest);
  if (!match) throw new Error("no [workspace.package] version in Cargo.toml");
  return match[1];
}

async function launchCdp({ exe, files, configDir, extraEnv, freshDir, track, requests }) {
  const port = await freePort();
  const env = launchEnv({ ...process.env, ...extraEnv }, { port, userDataDir: freshDir("webview"), configDir });
  const { child, exit } = spawnApp(exe, files, env);
  const app = { pid: child.pid, exit, exitCode: undefined, problems: [], disconnect: () => app.cdp?.close() };
  exit.then((code) => (app.exitCode = code));
  track(app);
  const page = await waitForPage(port, { alive: () => (app.exitCode === undefined ? true : `exit ${app.exitCode}`) });
  if (devUrl(page.url)) throw new Error(`the window loads the dev server ${page.url}, not the bundled frontend; build with --features iqleb/custom-protocol`);
  app.cdp = await connectCdp(page.webSocketDebuggerUrl);
  app.cdp.on("Network.requestWillBeSent", ({ request }) => requests.push(request.url));
  for (const method of PROBLEM_EVENTS) {
    app.cdp.on(method, (params) => {
      const problem = pageProblem(method, params);
      if (problem) app.problems.push(problem);
    });
  }
  for (const domain of ["Network", "Runtime", "Log"]) await app.cdp.send(`${domain}.enable`);
  app.driver = createDriver(app.cdp);
  return app;
}

async function launchLinux({ exe, files, configDir, extraEnv, freshDir, track }) {
  const env = {
    ...process.env,
    ...extraEnv,
    IQLEB_CONFIG_DIR: configDir,
    TAURI_WEBVIEW_AUTOMATION: "true",
    XDG_DATA_HOME: freshDir("data"),
    XDG_CACHE_HOME: freshDir("cache"),
  };
  return launchWebDriver({ exe, files, env, dir: freshDir("webdriver"), port: await freePort(), track });
}

async function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2), SCENARIOS);
  } catch (error) {
    fail(`${error.message}\n\n${USAGE}`);
  }
  if (options.help) {
    console.log(USAGE);
    return 0;
  }
  const platform = options.transport === "cdp" ? "windows" : "linux";
  const exe = path.resolve(options.exe);
  if (!fs.existsSync(exe)) fail(`no app at ${exe}; build it first (see --help)`);
  const cli = path.resolve(options.cli ?? path.join(path.dirname(exe), platform === "windows" ? "iqleb.exe" : "iqleb"));
  const shots = options.shots && path.resolve(options.shots);
  if (shots) fs.mkdirSync(shots, { recursive: true });

  const root = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-e2e-")));
  const launched = [];
  const requests = [];
  let finished = false;
  const sweep = () => {
    for (const pid of ownedPids(launched)) killTree(pid);
  };
  process.on("exit", () => {
    if (finished) return;
    sweep();
    removeDir(root, { attempts: 8 });
  });
  for (const signal of ["SIGINT", "SIGTERM", "SIGBREAK"]) process.on(signal, () => process.exit(130));

  const version = workspaceVersion();
  const names = options.only ? [options.only] : SCENARIOS;
  const results = [];
  for (const name of names) {
    const scenarioRoot = fs.mkdtempSync(path.join(root, `${name}-`));
    const work = path.join(scenarioRoot, "work");
    fs.mkdirSync(work);
    let dirs = 0;
    const freshDir = (label) => {
      const dir = path.join(scenarioRoot, `${label}-${++dirs}`);
      fs.mkdirSync(dir);
      return dir;
    };
    const mine = [];
    const track = (app) => {
      launched.push(app);
      mine.push(app);
    };
    const ctx = {
      cli,
      version,
      platform,
      installKind: options.installKind,
      root: ROOT,
      work,
      requests,
      freshConfigDir: () => freshDir("config"),
      start({ env = {} } = {}) {
        const { child, exit } = spawnApp(exe, [], { ...process.env, IQLEB_CONFIG_DIR: freshDir("config"), WEBVIEW2_USER_DATA_FOLDER: freshDir("webview"), ...env });
        const app = { pid: child.pid, exit, exitCode: undefined, problems: [] };
        exit.then((code) => (app.exitCode = code));
        track(app);
        return app;
      },
      async launch({ files = [], configDir = freshDir("config"), env = {} } = {}) {
        const launchApp = options.transport === "cdp" ? launchCdp : launchLinux;
        const app = await launchApp({ exe, files, configDir, extraEnv: env, freshDir, track, requests });
        await app.driver.waitFor(() => document.readyState === "complete" && document.getElementById("root")?.childElementCount > 0, {
          what: "the frontend to render",
          timeoutMs: 30000,
        });
        await app.watch?.();
        const location = await app.driver.evaluate(() => location.href);
        if (devUrl(location)) throw new Error(`the window loads the dev server ${location}, not the bundled frontend`);
        requests.push(...(await app.driver.evaluate(() => performance.getEntries().map((entry) => entry.name).filter((n) => /^[a-z]+:/i.test(n)))));
        app.origin = await app.driver.evaluate(() => location.origin);
        return app;
      },
      async shot(app, face) {
        if (!shots) return;
        const file = path.join(shots, `${name}-${face}.png`);
        const home = os.homedir();
        await app.driver.evaluate(settled);
        if (root.startsWith(home + path.sep)) await app.driver.evaluate(renameOnPage, home, path.join(path.dirname(home), "user"));
        await app.driver.screenshot(file);
        const blank = blankReason(fs.readFileSync(file));
        if (blank) throw new Error(`${path.basename(file)}: ${blank}`);
      },
    };
    const reported = () => mine.flatMap(({ problems }, i) => problems.map((problem) => `\n  window ${i + 1}: ${problem}`)).join("");
    const started = Date.now();
    try {
      const { default: scenario } = await import(pathToFileURL(path.join(ROOT, "scripts", "e2e", "scenarios", `${name}.mjs`)));
      await scenario(ctx);
      check(!reported(), "the page reported a problem");
      results.push({ name, status: "PASS" });
      console.log(`PASS ${name} (${Date.now() - started} ms)`);
    } catch (error) {
      const status = error instanceof Skip && !reported() ? "SKIP" : "FAIL";
      results.push({ name, status });
      console.log(`${status} ${name}: ${error.message}${reported()}`);
      for (const [i, app] of mine.entries()) if (app.driver && app.exitCode === undefined) await ctx.shot(app, `failed-${i + 1}`).catch(() => {});
    } finally {
      for (const app of mine) {
        app.disconnect?.();
        for (const pid of ownedPids([app])) killTree(pid);
        await Promise.race([app.exit, new Promise((resolve) => setTimeout(resolve, 5000))]);
      }
    }
  }

  const problems = await cleanUp(root, launched);
  finished = true;
  for (const problem of problems) console.log(`FAIL cleanup: ${problem}`);
  const named = (status) => results.filter((result) => result.status === status).map((result) => result.name);
  const failed = named("FAIL");
  const skipped = named("SKIP");
  console.log(
    `e2e: ${named("PASS").length} passed, ${failed.length} failed, ${skipped.length} skipped of ${results.length} scenarios (${options.transport}, ${platform})` +
      (failed.length ? `; failed: ${failed.join(", ")}` : "") +
      (skipped.length ? `; skipped: ${skipped.join(", ")}` : ""),
  );
  return failed.length || problems.length ? 1 : 0;
}

async function cleanUp(root, launched) {
  const problems = [];
  for (const pid of ownedPids(launched)) killTree(pid);
  let left = [];
  for (let attempt = 0; attempt < 40; attempt++) {
    left = ownedLeftovers(listProcesses(), { roots: [root], pids: ownedPids(launched) });
    if (left.length === 0) break;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  if (left.length > 0) {
    problems.push(`still running after the run: ${left.map((proc) => `${proc.Name} ${proc.ProcessId}`).join(", ")}`);
    for (const proc of left) killTree(proc.ProcessId);
  }
  if (!removeDir(root)) problems.push(`could not remove ${root}`);
  return problems;
}

process.exitCode = await main();
