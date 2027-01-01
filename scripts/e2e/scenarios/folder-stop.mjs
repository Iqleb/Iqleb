import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { newEntries } from "../checks.mjs";
import { check, clickNamed, closeWindow, convertWithCli, english, face, listDir, openPlan, pressWhen, same, sameBytes, waitFace, writeCsv, writeLargeCsv } from "../steps.mjs";

const LARGE_ROWS = 100_000;
const LARGE_FILES = os.availableParallelism() + 4;

export default async function folderStop(ctx) {
  const [dir, twin] = ["many", "twin"].map((name) => path.join(ctx.work, name));
  const inDir = (name) => path.join(dir, name);
  const writeSmall = (name) => writeCsv(inDir(name), ["id"], [["1"]]);
  const convertTwins = (names) => convertWithCli(ctx, ...names.map(inDir), "--to", "xlsx", "--output-dir", twin);
  fs.mkdirSync(dir);
  writeSmall("first.csv");
  const large = Array.from({ length: LARGE_FILES }, (_, i) => `table-${String(i + 1).padStart(3, "0")}.csv`);
  writeLargeCsv(inDir(large[0]), LARGE_ROWS);
  for (const name of large.slice(1)) fs.linkSync(inDir(large[0]), inDir(name));
  const before = listDir(dir);

  const app = await openPlan(ctx, dir, english(ctx));
  const { driver } = app;
  await pressWhen(driver, ".plan__result", `${face("converting")} button[data-focus="progress"]`);
  await driver.click(`${face("ready")} [data-plan-convert]`);
  await waitFace(driver, "stopped", 60000);
  await ctx.shot(app, "stopped");
  const said = await driver.evaluate(() => window.e2ePressed);
  check(/finish and are kept/.test(said), `Cancel says ${JSON.stringify(said)}, but the files already converting are kept`);
  const kept = newEntries(before, listDir(dir));
  check(kept.length > 0 && kept.length < before.length, `Cancel left ${kept.length} results of ${before.length} files`);
  const isKept = (name) => kept.includes(name.replace(".csv", ".xlsx"));
  convertTwins(before.filter(isKept));
  same(kept, listDir(twin), "results after Cancel");
  sameBytes(dir, twin, kept, "after Cancel");
  same(await driver.text(".bar__state"), `Stopped after ${kept.length} of ${before.length} files`, "what the bar says after Cancel");

  const rest = before.filter((name) => !isKept(name));
  for (const name of rest) {
    fs.rmSync(inDir(name));
    writeSmall(name);
  }
  convertTwins(rest);
  await clickNamed(driver, `${face("stopped")} button`, "Convert the rest");
  await waitFace(driver, "done", 60000);
  same(newEntries(before, listDir(dir)), listDir(twin), "results after Convert the rest");
  sameBytes(dir, twin, listDir(twin), "after Convert the rest");
  await closeWindow(app);
}
