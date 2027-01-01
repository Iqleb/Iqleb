import fs from "node:fs";
import path from "node:path";
import { settled } from "../checks.mjs";
import { check, choose, closeWindow, english, face, pressUntil, same, texts, waitFace, writeCsv, writeLargeCsv } from "../steps.mjs";

const LARGE_ROWS = 12_000_000;
const SHORT_ROWS = 300_000;
const LIVE = '[role="status"], [role="alert"], [aria-live="polite"], [aria-live="assertive"]';
const TYPE = ".data__typebtn";
const MORE = ".filehead__more";
const CONVERT = '[data-action="convert"]';
const CANCEL = '[data-focus="progress"]';
const SHOW_IN_FOLDER = '[data-focus="done"]';
const ENCODING = '[data-region="panel"] select:has(option[value="windows-1250"])';

const listen = (driver) =>
  driver.evaluate((live) => {
    const texts = () => new Map([...document.querySelectorAll(live)].map((region) => [region, region.innerText.replace(/\s+/g, " ").trim()]));
    let before = texts();
    window.e2eSaid = [];
    new MutationObserver(() => {
      const now = texts();
      for (const [region, text] of now) if (text && text !== before.get(region)) window.e2eSaid.push(text);
      before = now;
    }).observe(document.body, { attributes: true, characterData: true, childList: true, subtree: true });
    return true;
  }, LIVE);

const isStep = (text) => /^(\d+%|Checking the file…)$/.test(text);

const hiddenFocus = (driver) =>
  driver.evaluate(() => {
    const focused = document.activeElement;
    const shown = document.getElementById(focused.dataset.currentRow ?? focused.getAttribute("aria-activedescendant")) ?? focused;
    const { left, top, width, height } = shown.getBoundingClientRect();
    if (!shown.contains(document.elementFromPoint(left + width / 2, top + height / 2))) return "covered or outside the window";
    return shown === focused && getComputedStyle(focused).outlineStyle === "none" ? "without a ring" : null;
  });

async function after(driver, action, focus, said = [], timeoutMs = 30000) {
  if (said.length) await driver.waitFor((last) => window.e2eSaid.includes(last), { args: [said.at(-1)], what: `the page to say ${JSON.stringify(said.at(-1))} after ${action}`, timeoutMs });
  await driver.waitFor((selector) => !!document.activeElement.closest(selector), { args: [focus], what: `the focus on ${focus} after ${action}` });
  await driver.evaluate(settled);
  const heard = await driver.evaluate(() => window.e2eSaid.splice(0));
  same(said.some(isStep) ? heard : heard.filter((text) => !isStep(text)), said, `what the page says after ${action}`);
  same(await hiddenFocus(driver), null, `how the focus on ${focus} is hidden after ${action}`);
}

async function step(driver, chords, ...expected) {
  for (const chord of chords) {
    await driver.press(chord);
    await driver.evaluate(settled);
  }
  await after(driver, chords.join(", "), ...expected);
}

async function open(ctx, file, settings) {
  const app = await ctx.launch({ files: [file], configDir: english(ctx, settings) });
  await waitFace(app.driver, "ready", 60000);
  await listen(app.driver);
  return app;
}

async function oneFile(ctx) {
  const file = path.join(ctx.work, "orders.csv");
  writeCsv(file, ["id", "amount"], [["1", "129.00"], ["2", "45.50"]]);
  const app = await open(ctx, file);
  const { driver } = app;
  await pressUntil(driver, "Tab", TYPE);
  await step(driver, ["ArrowRight"], `th:last-child ${TYPE}`);
  await step(driver, ["Enter"], ".menu__item");
  await step(driver, ["Home", "Enter"], `th:last-child ${TYPE}`, ["Reading orders.csv…", "amount is now Text"]);
  await step(driver, ["Control+t"], ".targetlist__list");
  await step(driver, [..."parq", "Enter"], ".targetlist__button");
  const run = ["Converting orders.csv", "Converted orders.csv to Parquet."];
  await step(driver, ["Control+Enter"], SHOW_IN_FOLDER, run);
  await step(driver, ["Control+Shift+Enter"], SHOW_IN_FOLDER, run);
  await driver.waitFor(() => document.querySelectorAll("[data-run]").length === 2, { what: "two conversions in the list" });
  await pressUntil(driver, "Tab", MORE);
  await step(driver, ["Enter"], ".menu__item");
  await step(driver, ["End", "Enter"], MORE, ["Removed orders.csv"]);
  await ctx.shot(app, "more");
  await step(driver, ["Enter", "Home", "Enter"], MORE, ["Copied the file name"]);
  await step(driver, ["Enter", "Home", "Enter"], MORE, ["Copied the file name"]);
  await step(driver, ["Enter", "End", "Enter"], '[data-focus="start"]', ["Removed orders.csv"]);
  await ctx.shot(app, "start");
  await closeWindow(app);
}

async function longRun(ctx) {
  const file = path.join(ctx.work, "large.csv");
  writeLargeCsv(file, LARGE_ROWS);
  const app = await open(ctx, file, { target: "json" });
  const { driver } = app;
  await step(driver, ["Control+Enter"], CANCEL, ["Converting large.csv"]);
  same(await driver.evaluate(() => document.activeElement.getAttribute("aria-description")), "Stops and removes the unfinished file. The original is untouched.", "the description of Cancel");
  await step(driver, ["Enter"], CONVERT, ["Stopped. No new file was saved; the original is unchanged."]);
  await ctx.shot(app, "stopped");
  await step(driver, ["Enter"], SHOW_IN_FOLDER, ["Converting large.csv", "25%", "50%", "75%", "Checking the file…", "Converted large.csv to JSON."], 180000);
  await closeWindow(app);
}

async function refused(ctx) {
  const file = path.join(ctx.work, "long-cell.csv");
  const short = Array.from({ length: SHORT_ROWS }, (_, i) => [`${i}`, "short"]);
  writeCsv(file, ["id", "note"], [...short, ["last", "x".repeat(32768)]]);
  const app = await open(ctx, file, { target: "xlsx" });
  await step(app.driver, ["Control+Enter"], `${face("failed")} .targetlist__button`, [
    "Converting long-cell.csv",
    "Couldn’t convert to XLSX Column “note” holds 32,768 characters on line 300,002 An Excel cell holds 32,767 characters",
  ]);
  await ctx.shot(app, "refused");
  await closeWindow(app);
}

async function unreadable(ctx) {
  const file = path.join(ctx.work, "polish.csv");
  fs.writeFileSync(file, Buffer.from([...Buffer.from("id,city\n1,"), 0xb3, 0xf3, 0x64, 0x9f, 0x0a]));
  const app = await ctx.launch({ files: [file], configDir: english(ctx) });
  const { driver } = app;
  await waitFace(driver, "failed");
  const alerts = await driver.evaluate(() => [...document.querySelectorAll('[role="alert"]')].map((alert) => alert.innerText.replace(/\s+/g, " ").trim()));
  check(alerts.length === 1 && alerts[0].includes("invalid byte 0xB3 on line 2"), `the alerts about a file that cannot be read: ${JSON.stringify(alerts)}`);
  await listen(driver);
  await pressUntil(driver, "Tab", ENCODING);
  await choose(driver, ENCODING, "utf-8");
  await after(driver, "choosing UTF-8", ENCODING, ["Reading polish.csv…", alerts[0]]);
  await choose(driver, ENCODING, "windows-1250");
  await driver.waitFor(() => !!document.querySelector(".data tbody td"), { what: "the rows of polish.csv" });
  await after(driver, "choosing Windows-1250", ENCODING, ["Reading polish.csv…", "Opened polish.csv"]);
  same(await texts(driver, ".data tbody td"), ["1", "łódź"], "the cells read as Windows-1250");
  await ctx.shot(app, "unreadable");
  await closeWindow(app);
}

async function folderWithAFailure(ctx, windowHeight) {
  const dir = path.join(ctx.work, String(windowHeight), "reports");
  for (const part of ["plots", "sensors"]) fs.mkdirSync(path.join(dir, part), { recursive: true });
  for (const month of ["june", "july"]) writeCsv(path.join(dir, "sensors", `${month}.csv`), ["id", "city"], [["1", "Berlin"]]);
  fs.writeFileSync(path.join(dir, "sensors", "august.csv"), "");
  fs.writeFileSync(path.join(dir, "notes.xyz"), "skipped");
  fs.copyFileSync(path.join(ctx.root, "core/fuzz/corpus/image_decode/progressive.jpg"), path.join(dir, "plots", "south.jpg"));
  fs.copyFileSync(path.join(ctx.root, "core/tests/fixtures/pdf/interop-libreoffice-writer.pdf"), path.join(dir, "report.pdf"));
  const app = await ctx.launch({ files: [dir], configDir: english(ctx, { windowWidth: 1024, windowHeight }) });
  const { driver } = app;
  await waitFace(driver, "ready");
  await driver.press("Control+Enter");
  await waitFace(driver, "done", 60000);
  await driver.waitFor(() => !!document.activeElement.closest(".plan__fix"), { what: "the focus on the first fix of the failed files" });
  await driver.evaluate(settled);
  await ctx.shot(app, `folder-${windowHeight}`);
  same(await hiddenFocus(driver), null, `how the focus on the first fix is hidden after a folder run at 1024 by ${windowHeight} px`);
  await closeWindow(app);
}

export default async function keyboard(ctx) {
  await oneFile(ctx);
  await longRun(ctx);
  await refused(ctx);
  await unreadable(ctx);
  for (const windowHeight of [600, 640, 660]) await folderWithAFailure(ctx, windowHeight);
}
