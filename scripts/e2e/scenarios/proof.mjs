import fs from "node:fs";
import path from "node:path";
import { newEntries, settled } from "../checks.mjs";
import { check, choose, chooseTarget, closeWindow, convert, english, face, listDir, pressWhen, recordCopies, runCli, same, texts, waitFace, writeCsv, writeLargeCsv } from "../steps.mjs";

const LARGE_ROWS = 1_000_000;
const SAME_ROW_GROUPS = { IQLEB_MEMORY_BUDGET_MB: "640" };
const PHOTO = "core/fuzz/corpus/image_decode/chroma_plane.jpg";
const WORKBOOK = "core/tests/fixtures/xls/byte_order_marks_sheets.xls";
const AGAIN = "Control+Shift+Enter";
const COPY_COMMAND = ".term .ln.cmd > .o";
const SHEET = ".filestage .field select";

function inFolder(ctx, name, fixture) {
  const dir = path.join(ctx.work, path.parse(name).name);
  fs.mkdirSync(dir);
  if (fixture) fs.copyFileSync(path.join(ctx.root, fixture), path.join(dir, name));
  return path.join(dir, name);
}

function byCli(ctx, source, to, ...options) {
  const cli = runCli(ctx.cli, ["convert", source, "--to", to, "--json", "--overwrite", "--output-dir", path.join(path.dirname(ctx.work), "cli"), ...options], SAME_ROW_GROUPS);
  check(cli.status === 0, `iqleb convert to ${to} exited ${cli.status}: ${cli.stderr.trim()}`);
  const { output, verification } = JSON.parse(cli.stdout).results[0];
  return { bytes: fs.readFileSync(output), verification };
}

const isWritten = (file, bytes, how) => check(fs.readFileSync(file).equals(bytes), `${path.basename(file)} is not the file that the command line writes ${how}`);

async function open(ctx, source, to, settings) {
  const app = await ctx.launch({ files: [source], configDir: english(ctx, settings), env: SAME_ROW_GROUPS });
  await waitFace(app.driver, "ready", 60000);
  await chooseTarget(app.driver, to);
  return app;
}

async function finished(driver) {
  await waitFace(driver, "done", 300000);
  await driver.waitFor(() => !!document.querySelector("[data-readback]"), { what: "the result to be read back", timeoutMs: 60000 });
}

const declares = async (driver, level, claim) => {
  const said = await driver.evaluate(() => [document.querySelector(".bar__proof").dataset.proof, document.querySelector(".bar__claim").textContent]);
  same(said, [level, `${claim} checked by reading the file back`], "the check the app declares, with the level of the command line");
};

async function copySummary(driver) {
  await recordCopies(driver);
  await driver.click("button[data-copy]");
  await driver.waitFor(() => document.querySelector("[data-copied]").textContent === "Copied", { what: "Copy summary to say Copied" });
  return driver.evaluate(() => window.e2eCopied[0]);
}

const place = (driver, selector) =>
  driver.evaluate((sel) => {
    const { left, top, width } = document.querySelector(sel).getBoundingClientRect();
    return [left, top, width];
  }, selector);

const types = (driver) => driver.evaluate(() => [...document.querySelectorAll(".data thead th[data-type]")].map((th) => th.dataset.type));

async function table(ctx) {
  const source = inFolder(ctx, "orders.csv");
  writeCsv(source, ["id", "code"], [["1", "12345678901234567"], ["2", "4"]]);
  const { verification } = byCli(ctx, source, "xlsx", "--verify");
  const app = await open(ctx, source, "xlsx");
  const { driver } = app;
  same(await texts(driver, ".data tbody td"), ["1", "12345678901234567", "2", "4"], "the cells before Convert");
  same(await types(driver), ["integer", "integer"], "the types before Convert");
  await convert(driver);
  await finished(driver);
  same(await texts(driver, ".data tbody td"), ["1", "12345678901234567", "2", "4"], "the cells of the workbook, which keeps every digit of the long number");
  same(await types(driver), ["integer", "string"], "the types in the workbook, which holds the long number as text");
  await declares(driver, verification, "rows and columns");
  same(await driver.text(".bar__proof [data-written]"), "All 2 rows written", "the first fact of the proof");
  await driver.click("button.bar__claim");
  same(await texts(driver, ".bar__checks b"), ["The new file opens", "The row count matches", "The column count matches", "Not checked"], "what the check covers");
  await ctx.shot(app, "checks");

  const lines = (await copySummary(driver)).split("\n");
  same([lines[0], lines.at(-1)], ["orders.xlsx, from orders.csv", `Iqleb ${ctx.version}`], "the first and the last line of the summary");
  check(lines[1].startsWith("All 2 rows written") && lines[2].startsWith("Check: rows and columns"), `the summary lacks the rows or the check: ${lines.join(" | ")}`);
  check(!lines.join().includes(path.basename(path.dirname(ctx.work))), `the summary names a folder: ${lines.join(" | ")}`);
  await driver.press("Control+k");
  await driver.press("Control+v");
  const pasted = await driver.evaluate(() => document.querySelector(".palette input").value);
  check(pasted === lines.join(" "), `the clipboard, pasted into the search field, holds ${pasted.length} characters that are not the summary`);
  await driver.press("Escape");

  await driver.press("Control+`");
  await driver.waitFor((sel) => !!document.querySelector(sel), { args: [COPY_COMMAND], what: "the command in the terminal" });
  await driver.evaluate(settled);
  await driver.hover(COPY_COMMAND);
  const before = await place(driver, COPY_COMMAND);
  await driver.click(COPY_COMMAND);
  await driver.waitFor((sel) => document.querySelector(`${sel} .bar__swap > :not([data-off])`).textContent === "Copied", { args: [COPY_COMMAND], what: "Copy in the terminal to say Copied" });
  same(await place(driver, COPY_COMMAND), before, "the place of Copy in the terminal while it says Copied");
  const command = await driver.evaluate(() => window.e2eCopied.at(-1));
  check(command.startsWith("iqleb convert ") && command.endsWith("orders.xlsx"), `Copy in the terminal copied ${JSON.stringify(command)}`);
  await ctx.shot(app, "terminal-copied");

  await driver.press(AGAIN);
  await driver.waitFor(() => document.querySelectorAll("[data-run]").length === 2, { what: "a second conversion in the list" });
  await finished(driver);
  same(listDir(path.dirname(source)), ["orders (1).xlsx", "orders.csv", "orders.xlsx"], "files after Convert again");
  await closeWindow(app);
}

async function largeTable(ctx) {
  const source = inFolder(ctx, "large.csv");
  writeLargeCsv(source, LARGE_ROWS);
  const [snappy, gzip] = ["snappy", "gzip"].map((codec) => byCli(ctx, source, "parquet", "--codec", codec).bytes);
  const written = () => newEntries(["large.csv"], listDir(path.dirname(source)));
  const app = await open(ctx, source, "parquet", { windowWidth: 1280, windowHeight: 800 });
  const { driver } = app;
  await driver.evaluate(() => {
    window.e2eStates = new Set();
    new MutationObserver(() => window.e2eStates.add(document.querySelector(".bar__state")?.textContent)).observe(document.body, { subtree: true, childList: true, characterData: true });
    return true;
  });
  await convert(driver);
  await finished(driver);
  const states = await driver.evaluate(() => [...window.e2eStates].filter(Boolean));
  same(states, ["Converting to Parquet", "Checking the file…", "Converted to Parquet"], "what the bar said on the way");
  isWritten(source.replace(".csv", ".parquet"), snappy, "with snappy");

  await pressWhen(driver, face("converting"), `${face("converting")} button[data-focus="progress"]`);
  await driver.press(AGAIN);
  await waitFace(driver, "stopped", 60000);
  same(written(), ["large.parquet"], "files after Convert again from the finished conversion was cancelled");
  await driver.click(`${face("stopped")} .plan button`);
  check(await choose(driver, '.adjust [data-setting="codec"] select', "gzip"), "gzip cannot be chosen");
  await driver.press("Escape");
  await driver.press(AGAIN);
  await finished(driver);
  same(written(), ["large (1).parquet", "large.parquet"], "files after Convert again from the stopped conversion");
  isWritten(source.replace(".csv", " (1).parquet"), gzip, "with gzip, the setting of now");

  await driver.press("Alt+ArrowDown");
  await driver.waitFor(() => document.querySelector(".filehead").innerText.startsWith("large.parquet"), { what: "the first conversion to be shown again" });
  const summary = await copySummary(driver);
  check(summary.includes("Options: codec: snappy"), `the summary of the file written with snappy, copied after gzip was chosen: ${summary}`);
  await closeWindow(app);
}

async function afterFailure(ctx) {
  const source = inFolder(ctx, "retry.csv");
  writeCsv(source, ["id", "name"], [["1", "Ada"]]);
  const app = await open(ctx, source, "xlsx");
  const { driver } = app;
  fs.renameSync(source, `${source}.away`);
  await convert(driver);
  await waitFace(driver, "failed");
  fs.renameSync(`${source}.away`, source);
  await driver.press(AGAIN);
  await finished(driver);
  same(listDir(path.dirname(source)), ["retry.csv", "retry.xlsx"], "files after Convert again from the failed conversion");
  await closeWindow(app);
}

async function secondSheet(ctx) {
  const source = inFolder(ctx, "book.xls", WORKBOOK);
  const output = source.replace(".xls", ".csv");
  const { bytes } = byCli(ctx, source, "csv", "--sheet", "second");
  const chooseSheet = async (driver) => {
    check(await choose(driver, SHEET, "second"), "the second sheet cannot be chosen");
    await driver.waitFor((sel) => document.querySelector(sel)?.value === "second", { args: [SHEET], what: "the second sheet to be read" });
    await waitFace(driver, "ready");
    await convert(driver);
    await finished(driver);
    isWritten(output, bytes, "for the second sheet");
  };
  const configDir = english(ctx, { ifExists: "replace" });
  const first = await ctx.launch({ files: [source], configDir });
  await waitFace(first.driver, "ready");
  await chooseTarget(first.driver, "csv");
  await chooseSheet(first.driver);
  await closeWindow(first);

  const app = await ctx.launch({ configDir });
  const { driver } = app;
  await driver.waitFor(() => !!document.querySelector(".start"), { what: "the start screen" });
  if (!(await driver.evaluate(() => !!document.querySelector("nav.runlist")))) await driver.press("Control+b");
  await driver.waitFor(() => !!document.querySelector("[data-run]"), { what: "a conversion in the list" });
  await driver.click("[data-run]");
  await driver.waitFor(() => !!document.querySelector('[data-past="done"] [data-action="convertAgain"]'), { what: "Convert again on the past conversion" });
  await ctx.shot(app, "past");
  await driver.press(AGAIN);
  await waitFace(driver, "ready");
  await ctx.shot(app, "past-again");
  same(await driver.evaluate((sel) => document.querySelector(sel).value, SHEET), "first", "the sheet a workbook opens on");
  isWritten(output, bytes, "for the second sheet, after Convert again on the past conversion");
  await chooseSheet(driver);
  same((await texts(driver, "[data-run]")).length, 2, "conversions in the list");
  await closeWindow(app);
}

async function hiddenFirstSheet(ctx) {
  const source = inFolder(ctx, "hidden.xls", "core/tests/fixtures/hidden-sheets/hidden_first.xls");
  const app = await ctx.launch({ files: [source], configDir: english(ctx) });
  const { driver } = app;
  const shows = async (sheet, columns) => {
    await driver.waitFor((first) => document.querySelector(".data__name")?.innerText === first, { args: [columns[0]], what: `the sheet ${sheet} on the stage` });
    await waitFace(driver, "ready");
    same(await texts(driver, ".data__name"), columns, `the columns of the sheet ${sheet}`);
    same(await driver.evaluate((sel) => document.querySelector(sel).value, SHEET), sheet, "the sheet that the Sheet control names");
  };
  await shows("Orders", ["order", "total"]);
  check(await choose(driver, SHEET, "lookup"), "the hidden sheet cannot be chosen");
  await shows("lookup", ["code", "rate"]);
  await closeWindow(app);
}

async function pictures(ctx) {
  const photo = inFolder(ctx, "photo.jpg", PHOTO);
  const source = path.join(path.dirname(photo), "photo.png");
  check(runCli(ctx.cli, ["convert", photo, "--to", "png"]).status === 0, "the command line cannot turn the photo into a PNG");
  for (const [to, claim] of [["jpg", "Size"], ["bmp", "Every pixel"]]) {
    const { verification } = byCli(ctx, source, to, "--verify");
    const app = await open(ctx, source, to);
    await convert(app.driver);
    await finished(app.driver);
    await declares(app.driver, verification, claim);
    const said = await app.driver.text("body");
    check(to !== "jpg" || !/lossless|identical/i.test(said), `a JPG is called lossless or identical: ${said}`);
    await ctx.shot(app, to);
    await closeWindow(app);
  }
}

export default async function proof(ctx) {
  await table(ctx);
  await largeTable(ctx);
  await afterFailure(ctx);
  await secondSheet(ctx);
  await hiddenFirstSheet(ctx);
  await pictures(ctx);
}
