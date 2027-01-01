import fs from "node:fs";
import path from "node:path";
import { check, closeWindow, islandWidth, savedSettings, seedConfig, widthHandle } from "../steps.mjs";

const ISLANDS = { list: { selector: ".runlist", key: "listWidth", by: 60 }, panel: { selector: ".endpanel", key: "panelWidth", by: -40 } };

function writeHistory(configDir, work) {
  const entries = ["orders", "people"].map((name, i) => ({
    id: `${i + 1}`,
    name: `${name}.csv`,
    inputs: [path.join(work, `${name}.csv`)],
    inputCount: 1,
    outputs: [path.join(work, `${name}.json`)],
    outputCount: 1,
    failedCount: 0,
    from: "csv",
    to: "json",
    status: "done",
    startedAt: 1766400000000 + i,
    finishedAt: 1766400001000 + i,
    durationMs: 1000,
    inputBytes: 100,
    outputBytes: 200,
    error: null,
    options: {},
    verification: null,
  }));
  fs.writeFileSync(path.join(configDir, "history.json"), JSON.stringify({ schemaVersion: 1, entries }));
}

async function openBoth(ctx, configDir) {
  const app = await ctx.launch({ configDir });
  await app.driver.waitFor(() => document.querySelectorAll("[data-run]").length === 2, { what: "the list with its two conversions" });
  await app.driver.click('.topbar [data-action="settings"]');
  await app.driver.waitFor(() => document.querySelectorAll(".widthhandle").length === 2, { what: "a handle beside the list and one beside the panel" });
  return app;
}

async function dragAndRestart(ctx, language) {
  const configDir = seedConfig(ctx, { language, windowWidth: 1280, windowHeight: 800 });
  writeHistory(configDir, ctx.work);
  const first = await openBoth(ctx, configDir);
  const wanted = {};
  for (const [side, { selector, by }] of Object.entries(ISLANDS)) {
    const { now } = await islandWidth(first.driver, side, selector);
    wanted[side] = now + Math.abs(by);
    await first.driver.drag(widthHandle(side), language === "ar" ? -by : by);
  }
  const expect = async (app, when) => {
    for (const [side, { selector }] of Object.entries(ISLANDS)) {
      const { now, drawn } = await islandWidth(app.driver, side, selector);
      check(now === wanted[side] && drawn === wanted[side], `${when} in ${language} the ${side} handle says ${now} and the island is ${drawn} px wide, not ${wanted[side]}`);
    }
  };
  await expect(first, "after the drag");
  await ctx.shot(first, `dragged-${language}`);
  await closeWindow(first);
  const saved = savedSettings(configDir);
  for (const [side, { key }] of Object.entries(ISLANDS)) check(saved[key] === wanted[side], `${key} is ${saved[key]} in settings.json, not ${wanted[side]}`);
  const second = await openBoth(ctx, configDir);
  await expect(second, "after a restart");
  await ctx.shot(second, `restarted-${language}`);
  await closeWindow(second);
}

export default async function widthHandles(ctx) {
  for (const language of ["en", "ar"]) await dragAndRestart(ctx, language);
}
