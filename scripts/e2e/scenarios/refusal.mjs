import fs from "node:fs";
import path from "node:path";
import { check, chooseTarget, closeWindow, convert, convertWithCli, english, face, listDir, runCli, same, texts, waitFace, writeCsv } from "../steps.mjs";

const LONG = "x".repeat(40000);
const lines = (file) => fs.readFileSync(file, "utf8").trimEnd().split(/\r?\n/);

function underTooltip(selector) {
  const [tip, box] = ["div.tooltip", selector].map((part) => document.querySelector(part)?.getBoundingClientRect());
  const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
  const covered = !!tip && x > tip.left && x < tip.right && y > tip.top && y < tip.bottom;
  return covered && document.querySelector(selector).contains(document.elementFromPoint(x, y));
}

function factUnderHeading() {
  const [heading, fact] = [".bar__state", ".bar__res"].map((part) => document.querySelector(`.bar__refused > ${part}`).getBoundingClientRect());
  return fact.top >= heading.bottom;
}

async function readAsText(ctx, app, name) {
  await app.driver.click("[data-read-as-text]");
  await waitFace(app.driver, "done");
  const readBack = path.join(path.dirname(ctx.work), `${name}-read-back.csv`);
  convertWithCli(ctx, path.join(ctx.work, `${name}.xlsx`), "--to", "csv", "-o", readBack);
  same(lines(readBack), ["id,born", "1,1850-03-14", "2,1901-07-02"], `the Excel file written after Read every column as text for ${name}`);
}

function refusedDates(ctx, name, settings) {
  return refused(ctx, name, ["id", "born"], [["1", "1850-03-14"], ["2", "1901-07-02"]], ["Column “born” holds 1850-03-14", "Excel dates start at 1900-01-01"], settings);
}

async function refused(ctx, name, header, rows, says, settings) {
  const source = path.join(ctx.work, `${name}.csv`);
  writeCsv(source, header, rows);
  const cliDir = path.join(path.dirname(ctx.work), `cli-${name}`);
  fs.mkdirSync(cliDir);
  const cli = runCli(ctx.cli, ["convert", source, "--to", "xlsx", "--output-dir", cliDir]);
  check(cli.status !== 0, "the CLI converted the file the scenario expects the engine to refuse");
  const before = listDir(ctx.work);
  const app = await ctx.launch({ files: [source], configDir: english(ctx, settings) });
  await waitFace(app.driver, "ready");
  await chooseTarget(app.driver, "xlsx");
  await convert(app.driver);
  await waitFace(app.driver, "failed");
  await ctx.shot(app, `failed-${name}`);
  same(await texts(app.driver, `${face("failed")} [role="alert"] .bar__res > span`), says, "what the failed face says of the refusal");
  same(listDir(ctx.work), before, "the files after the refusal");
  return app;
}

async function refusedDatesUnderPointer(ctx, settings) {
  const app = await refusedDates(ctx, "old-date", settings);
  await app.driver.hover(".filehead");
  await app.driver.hover(`${face("failed")} .targetlist__button`);
  return app;
}

async function datesOnWindows(ctx) {
  const wrapped = await refusedDates(ctx, "old-date-wrapped");
  check(await wrapped.driver.evaluate(factUnderHeading), "the default window does not wrap the refusal under its heading");
  await readAsText(ctx, wrapped, "old-date-wrapped");
  await closeWindow(wrapped, { click: false });

  const covered = await refusedDatesUnderPointer(ctx, { windowWidth: 1280, windowHeight: 800 });
  await covered.driver.waitFor(underTooltip, { args: ["[data-read-as-text]"], what: "the tooltip of Choose another format over Read every column as text" });
  await readAsText(ctx, covered, "old-date");
}

async function datesOnLinux(ctx) {
  const shown = await refusedDatesUnderPointer(ctx);
  await shown.driver.waitFor(() => !!document.querySelector("div.tooltip"), { what: "the tooltip of Choose another format" });
  await readAsText(ctx, shown, "old-date");
}

export default async function refusal(ctx) {
  const cell = await refused(ctx, "long-cell", ["id", "remarks"], [["1", "short"], ["2", LONG]], ["Column “remarks” holds 40,000 characters on line 3", "An Excel cell holds 32,767 characters"]);
  await chooseTarget(cell.driver, "tsv");
  await convert(cell.driver);
  await waitFace(cell.driver, "done");
  same(lines(path.join(ctx.work, "long-cell.tsv")), ["id\tremarks", "1\tshort", `2\t${LONG}`], "the table written after Choose another format");
  await closeWindow(cell, { click: false });

  await (ctx.platform === "windows" ? datesOnWindows : datesOnLinux)(ctx);
}
