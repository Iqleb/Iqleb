import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { matrixReport } from "./gui-smoke-matrix.mjs";
import { SHOT_STATES } from "./gui-smoke-shots.mjs";

const GB = 1024 ** 3;
const BYTES_PER_WORKER = 1.5 * GB;
const BYTES_KEPT_FREE = 2 * GB;
const MOST_WORKERS = 4;
const LISTS = ["results", "deadControls", "unseenTexts", "fixedThemes", "shotStates", "cspViolations", "pageProblems", "shotProblems"];

export function workerCount(env, cpus = os.availableParallelism(), free = Math.min(os.freemem(), process.availableMemory?.() ?? Infinity)) {
  const asked = Number(env.GUI_SMOKE_WORKERS);
  if (Number.isInteger(asked) && asked > 0) return asked;
  return Math.max(1, Math.min(MOST_WORKERS, cpus, Math.floor((free - BYTES_KEPT_FREE) / BYTES_PER_WORKER)));
}

export function partClaimer(dir, take, lists, now = () => performance.now()) {
  let index = 0;
  const claimed = [];
  const timings = [];
  let running = null;
  const stop = () => {
    if (running) timings.push([running.at, Math.round(now() - running.since)]);
    running = null;
  };
  const claim = ({ quiet = false } = {}) => {
    stop();
    const at = index++;
    if (!take.includes(quiet ? "quiet" : "shared")) return false;
    try {
      fs.mkdirSync(path.join(dir, String(at)));
    } catch (error) {
      if (error.code === "EEXIST") return false;
      throw error;
    }
    claimed.push({ at, sizes: sizesOf(lists()) });
    running = { at, since: now() };
    return true;
  };
  const outcome = () => {
    stop();
    const now = lists();
    const sliced = Object.entries(now).map(([name, list]) => [name, claimed.flatMap(({ at, sizes }, i) => list
      .slice(i === 0 ? 0 : sizes[name], claimed[i + 1]?.sizes[name])
      .map((value) => [at, value]))]);
    if (claimed.length === 0) return { ...Object.fromEntries(LISTS.map((name) => [name, []])), parts: [], timings, total: index };
    return { ...Object.fromEntries(sliced), parts: claimed.map(({ at }) => [at, at]), timings, total: index };
  };
  return { claim, outcome };
}

const sizesOf = (lists) => Object.fromEntries(Object.entries(lists).map(([name, list]) => [name, list.length]));

export function mergeOutcomes(browsers) {
  const outcomes = browsers.filter(Boolean);
  const inOrder = (name) => outcomes.flatMap((outcome) => outcome[name]).sort(([a], [b]) => a - b).map(([, value]) => value);
  const merged = Object.fromEntries(LISTS.map((name) => [name, inOrder(name)]));
  const total = Math.max(0, ...outcomes.map((outcome) => outcome.total));
  const claims = inOrder("parts");
  const taken = new Set(claims);
  merged.duplicated = [...new Set(claims.filter((at, i) => claims.indexOf(at) !== i))];
  merged.missing = Array.from({ length: total }, (_, at) => at).filter((at) => !taken.has(at));
  merged.timings = browsers.flatMap((outcome, browser) => (outcome?.timings ?? []).map(([at, ms]) => [at, ms, browser])).sort(([a], [b]) => a - b);
  merged.matrix = outcomes.map((outcome) => outcome.matrix);
  return merged;
}

function runWorker(script, env, resultFile) {
  return new Promise((done) => {
    const worker = spawn(process.execPath, [script], { stdio: ["ignore", "pipe", "pipe"], env: { ...env, GUI_SMOKE_RESULT: resultFile } });
    for (const [from, to] of [[worker.stdout, process.stdout], [worker.stderr, process.stderr]]) {
      let rest = "";
      from.setEncoding("utf8");
      from.on("data", (chunk) => {
        const lines = (rest + chunk).split("\n");
        rest = lines.pop();
        for (const line of lines) to.write(`${line}\n`);
      });
      from.on("end", () => rest && to.write(`${rest}\n`));
    }
    worker.on("close", (code, signal) => done(code === 0 && fs.existsSync(resultFile) ? null : `a gui-smoke worker ended early (${signal ?? `exit ${code}`})`));
  });
}

export function summarize(run, { compare, baseline, timings }, print = console.log, complain = console.error) {
  const results = [...run.results];
  const check = (name, ok, detail = "") => {
    results.push({ name, ok });
    print(`${ok ? "  ok  " : "FAIL  "}${name}`);
    if (!ok && detail) print("        " + String(detail).replace(/\n/g, "\n        ").slice(0, 600));
  };
  const taken = [...new Set(run.shotStates)];
  const at = taken.concat(SHOT_STATES).findIndex((_, i) => taken[i] !== SHOT_STATES[i]);
  check("layout-details the screenshot states are the ones scripts/gui-smoke-shots.mjs lists, in the same order",
    taken.join() === SHOT_STATES.join(), `first difference at ${at}: taken ${taken[at]}, listed ${SHOT_STATES[at]}`);
  check("DEAD-1 every button in every screenshot state has an action",
    run.deadControls.length === 0, run.deadControls.join("\n"));
  check("cut-text a cut text in every screenshot state, at 560, 1024 and 1280px, shows whole in a tooltip on hover, can take the focus and has no title",
    run.unseenTexts.length === 0, run.unseenTexts.join("\n"));
  check("layout-details every screenshot state follows the system's theme, so its light and dark pictures differ",
    run.fixedThemes.length === 0, run.fixedThemes.join("\n"));
  print(`      accessibility matrix: ${run.matrix.reduce((sum, { seconds }) => sum + seconds, 0)} s over all browsers`);
  for (const { name, screens, unmet, failures } of matrixReport(run.matrix)) {
    check(`${name} (${screens} screens)`, unmet.length === 0 && failures.length === 0, [...unmet.map((state) => `did not meet ${state}`), `${failures.length} different failures`].join(", "));
    for (const failure of failures) print(`        ${failure}`);
  }
  check("CSP-1 no Content-Security-Policy violation on any screen",
    run.cspViolations.length === 0, run.cspViolations.join("\n"));
  const problems = Map.groupBy(run.pageProblems, ([problem]) => problem);
  check("GUARD-1 no console error, uncaught exception, unhandled rejection or failed request on any screen",
    problems.size === 0, `${problems.size} different, listed at the end`);
  const failed = results.filter((r) => !r.ok).length;
  print(`\n${results.length - failed}/${results.length} checks passed`);
  for (const r of results) if (!r.ok) print(`FAIL  ${r.name}`);
  if (compare) {
    for (const p of run.shotProblems) complain(`  SHOT ${p}`);
    print(run.shotProblems.length
      ? `${run.shotProblems.length} screenshot(s) failed against the baseline in ${baseline}`
      : `screenshots match the baseline in ${baseline}`);
  }
  for (const [problem, places] of problems) complain(`  PAGE ${problem}\n        ${places.length}x, first ${places[0][1]}`);
  for (const [at, ms, browser] of timings ? run.timings : []) complain(`  TIME part ${at} ${(ms / 1000).toFixed(1)} s, browser ${browser}`);
  if (run.missing.length) complain(`gui-smoke: no browser ran part ${run.missing.join(", ")}`);
  if (run.duplicated.length) complain(`gui-smoke: more than one browser ran part ${run.duplicated.join(", ")}`);
  for (const broken of run.broken) complain(`gui-smoke: ${broken}`);
  return failed || run.missing.length || run.duplicated.length || run.broken.length || (compare && run.shotProblems.length) ? 1 : 0;
}

export async function coordinate(script, options, env = process.env) {
  return summarize(await runParts(script, env), { ...options, timings: env.GUI_SMOKE_TIMINGS === "1" });
}

export async function runParts(script, env = process.env) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-gui-smoke-parts-"));
  try {
    const count = workerCount(env);
    console.log(`gui-smoke: ${count} browser${count === 1 ? "" : "s"}`);
    const resultFiles = [];
    const start = (take) => {
      const resultFile = path.join(dir, `result-${resultFiles.length}.json`);
      resultFiles.push(resultFile);
      return runWorker(script, { ...env, GUI_SMOKE_PARTS: dir, GUI_SMOKE_TAKE: take }, resultFile);
    };
    const broken = await Promise.all(Array.from({ length: count }, () => start(count === 1 ? "shared,quiet" : "shared")));
    if (count > 1) broken.push(await start("quiet"));
    const outcomes = resultFiles.map((file) => (fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")) : null));
    return { ...mergeOutcomes(outcomes), broken: broken.filter(Boolean) };
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
