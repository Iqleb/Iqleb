import fs from "node:fs";
import path from "node:path";
import { newEntries } from "../checks.mjs";
import { writePng } from "../samples.mjs";
import { check, choose, clickNamed, closeWindow, convertWithCli, english, face, listDir, openPlan, same, sameBytes, showList, texts, waitFace, walk, writeCsv } from "../steps.mjs";

const PLANNED = [
  [path.join("below", "stock.csv"), "xlsx"],
  ["orders.csv", "xlsx"],
  ["people.csv", "parquet"],
  ["data.json", "csv"],
  [path.join("below", "scan.png"), "jpg"],
];
const KINDS = { csv: "id\n1\n", tsv: "id\n1\n", json: '[{"id":1}]', md: "# One\n", html: "<p>One</p>", srt: "1\n00:00:01,000 --> 00:00:02,000\nOne\n" };

const olderFiles = async (driver) => (await texts(driver, ".bar__proof span")).filter((part) => part.includes("older"));

async function convertPlan(driver) {
  await driver.click(`${face("ready")} [data-plan-convert]`);
  await waitFace(driver, "done", 60000);
}

async function changeAndConvert(driver, setting, value) {
  await clickNamed(driver, `${face("done")} button`, "Change and convert again");
  await waitFace(driver, "ready");
  await driver.click("button.planline");
  check(await choose(driver, `.adjust [data-setting="${setting}"] select`, value), `${setting} does not offer ${value}`);
  await driver.press("Escape");
  await convertPlan(driver);
}

function writeTree(dir) {
  fs.mkdirSync(path.join(dir, "below"), { recursive: true });
  writeCsv(path.join(dir, "orders.csv"), ["id", "amount"], [["0001", "129.00"], ["0002", "7.50"]]);
  writeCsv(path.join(dir, "people.csv"), ["name", "joined"], [["Ada", "2024-03-01"], ["Lin", "2025-11-30"]]);
  writeCsv(path.join(dir, "below", "stock.csv"), ["item", "count"], [["pen", "12"], ["ink", "3"]]);
  fs.writeFileSync(path.join(dir, "data.json"), '[{"id":1,"city":"Berlin"},{"id":2,"city":"Cairo"}]');
  writePng(path.join(dir, "below", "scan.png"), 40, 30, [31, 111, 139]);
  fs.writeFileSync(path.join(dir, "notes.xyz"), "skipped");
}

function sameFiles(dir, files, twin, when) {
  same(walk(dir), files, `files in ${path.basename(dir)} ${when}`);
  sameBytes(dir, twin, files.filter((name) => name !== "linked"), when);
}

async function afterRestart(ctx, configDir) {
  const app = await ctx.launch({ configDir });
  const { driver } = app;
  await driver.waitFor(() => !!document.querySelector(".start"), { what: "the start screen after a restart" });
  await driver.click("[data-run]");
  await driver.waitFor(() => !!document.querySelector('[data-past="done"] .bar__state'), { what: "the stored run" });
  await ctx.shot(app, "restarted");
  same(await driver.text(".bar__state"), "Converted 5 of 5 files", "end of the stored run");
  const [place] = await texts(driver, ".bar__res > span");
  check(/^Saved in\s+.*[\\/]saved$/.test(place), `the stored run says ${JSON.stringify(place)}, not the folder that holds all results`);
  const buttons = await texts(driver, ".bar button");
  check(buttons.includes("Show in folder") && !buttons.includes("Open"), `the stored run offers ${buttons.join(", ")}`);
  await closeWindow(app);
}

async function twoLevels(ctx) {
  const [tree, twin, outside, saved] = ["reports", "twin", "outside", "saved"].map((name) => path.join(ctx.work, name));
  writeTree(tree);
  writeTree(twin);
  fs.mkdirSync(saved);
  fs.mkdirSync(outside);
  writeCsv(path.join(outside, "behind-the-link.csv"), ["id"], [["1"]]);
  fs.symlinkSync(outside, path.join(tree, "linked"), "junction");
  const originals = walk(twin);
  for (const [file, target] of PLANNED) convertWithCli(ctx, path.join(twin, file), "--to", target);
  const beside = [...walk(twin), "linked"].sort();
  const written = newEntries(originals, walk(twin));

  const configDir = english(ctx, { recentFolders: [saved] });
  const app = await openPlan(ctx, tree, configDir);
  const { driver } = app;
  same(await texts(driver, "tr.plan__file:not(.plan__skipped) .plan__path"), PLANNED.map(([file]) => file), "files of the plan");
  check(await choose(driver, 'select[aria-label="What JSON tables become"]', "csv"), "no choice for the JSON tables");
  check(await choose(driver, 'select[aria-label="What people.csv becomes"]', "parquet"), "no choice for people.csv");
  await ctx.shot(app, "ready");
  await convertPlan(driver);
  await ctx.shot(app, "done");
  sameFiles(tree, beside, twin, "after the first run");

  await changeAndConvert(driver, "saveTo", saved);
  await ctx.shot(app, "saved");
  sameFiles(saved, written, twin, "after the run into a chosen folder");
  sameFiles(tree, beside, twin, "after the run into a chosen folder");
  same(await olderFiles(driver), [], "older files the bar names after the run into a new folder");

  for (const file of written) fs.writeFileSync(path.join(saved, file), "older");
  await changeAndConvert(driver, "ifExists", "replace");
  sameFiles(saved, written, twin, "after the older ones were replaced");
  same(await olderFiles(driver), ["5 older files replaced"], "older files the bar names after they were replaced");
  same(listDir(outside), ["behind-the-link.csv"], "files behind the link");
  await closeWindow(app);
  await afterRestart(ctx, configDir);
}

async function someFail(ctx) {
  const [mixed, broken] = ["mixed", "broken"].map((name) => path.join(ctx.work, name));
  fs.mkdirSync(mixed);
  fs.mkdirSync(broken);
  writeCsv(path.join(mixed, "a.csv"), ["id"], [["1"]]);
  writeCsv(path.join(mixed, "b.csv"), ["id"], [["2"]]);
  writeCsv(path.join(mixed, "rates.csv"), ["rate"], [["0.12345678901234567890"], ["1.23456789012345678901"]]);
  for (const file of [path.join(mixed, "c.json"), path.join(broken, "first.json"), path.join(broken, "second.json")]) fs.writeFileSync(file, '[{"id": 1,,}]');
  const configDir = english(ctx);

  let app = await openPlan(ctx, mixed, configDir);
  await convertPlan(app.driver);
  await ctx.shot(app, "one-failed");
  same(await app.driver.text(".bar__state"), "Converted 3 of 4 files", "end of the run in which one file fails");
  same(await texts(app.driver, "tr.plan__kind[data-failed] th"), ["JSON tables"], "kinds marked as failed");
  same(await texts(app.driver, ".plan__changed .ntoken__title, .plan__result .nline__title"), ["2 decimals were rounded", "1 file lost something"], "losses the plan names");
  const buttons = await texts(app.driver, `${face("done")} button`);
  check(buttons.includes("Show in folder"), `the bar offers no way to the folder, only ${buttons.join(", ")}`);
  same(listDir(mixed), ["a.csv", "a.xlsx", "b.csv", "b.xlsx", "c.json", "rates.csv", "rates.xlsx"], "files after the run in which one file fails");
  await showList(app.driver);
  same(await texts(app.driver, "[data-run] .visually-hidden"), ["3 of 4 converted"], "states in the list");
  await closeWindow(app);

  app = await openPlan(ctx, broken, configDir);
  await convertPlan(app.driver);
  await ctx.shot(app, "all-failed");
  same((await texts(app.driver, ".bar__res > span")).filter((part) => part.startsWith("Saved")), [], "where the bar says the results are saved after every file failed");
  same(await texts(app.driver, "[data-run] .visually-hidden"), ["Failed", "3 of 4 converted"], "states in the list after a restart and a run in which every file fails");
  same(await texts(app.driver, ".runlist__name"), ["broken", "mixed"], "names in the list after a restart");
  for (const [i, name] of ["first", "second"].entries()) {
    fs.writeFileSync(path.join(broken, `${name}.json`), '[{"id": 1}]');
    await clickNamed(app.driver, `${face("done")} button`, "Try the failed files again");
    await app.driver.waitFor((state) => document.querySelector(".bar__state")?.textContent === state, { args: [`Converted ${i + 1} of 2 files`], timeoutMs: 60000, what: `the end of try ${i + 1}` });
  }
  same(listDir(broken), ["first.json", "first.xlsx", "second.json", "second.xlsx"], "files after both were repaired and tried again");
  await closeWindow(app);
}

async function longList(ctx) {
  const dir = path.join(ctx.work, "kinds");
  fs.mkdirSync(dir);
  for (const [extension, text] of Object.entries(KINDS)) fs.writeFileSync(path.join(dir, `one.${extension}`), text);
  const app = await ctx.launch({ files: [dir], configDir: english(ctx, { windowWidth: 560, windowHeight: 480 }) });
  const { driver } = app;
  const titleInSight = async (button, when) => {
    await driver.waitFor((sel) => !!document.activeElement?.matches(sel), { args: [button], what: `the focus on ${button} ${when}`, timeoutMs: 60000 });
    const down = await driver.evaluate(() => Math.round(document.querySelector(".app").scrollTop));
    check(down === 0, `the list of the folder stands ${down} px down ${when}, so its title is out of sight`);
  };
  await titleInSight("[data-plan-convert]", "when it opens");
  await driver.press("Control+Enter");
  await titleInSight('[data-focus="done"]', "after the run");
  await closeWindow(app);
}

export default async function folderPlan(ctx) {
  await longList(ctx);
  await twoLevels(ctx);
  await someFail(ctx);
}
