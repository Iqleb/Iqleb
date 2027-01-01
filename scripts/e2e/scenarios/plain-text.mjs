import fs from "node:fs";
import path from "node:path";
import { readFile } from "../../locales.mjs";
import { newEntries } from "../checks.mjs";
import { check, chooseTarget, convert, face, listDir, runCli, same, waitFace } from "../steps.mjs";

const LIST = "id\nA100\nA101\nA102\n";
const PROSE = "Meeting notes\n\nWe met on Monday and agreed on the plan.\nThe next step is a longer test of the reader.\n";
const PLAN_ROWS = ".plan__table tr.plan__file";

function launchEnglish(ctx, files) {
  const configDir = ctx.freshConfigDir();
  fs.writeFileSync(path.join(configDir, "settings.json"), JSON.stringify({ language: "en" }));
  return ctx.launch({ configDir, files });
}

function cliRun(ctx, args) {
  const result = runCli(ctx.cli, args);
  check(result.status === 0, `iqleb ${args[0]} exited ${result.status}: ${result.stderr.trim()}`);
  return result;
}

function cliInspect(ctx, source) {
  const inspection = JSON.parse(cliRun(ctx, ["inspect", source, "--json"]).stdout);
  const { formats } = JSON.parse(cliRun(ctx, ["formats", "--json"]).stdout);
  const outputs = (family) => formats.find((entry) => entry.family === family && entry.acceptedExtensions.includes("txt")).allowedOutputs;
  return { inspection, outputs };
}

function cliOutputs(ctx, sources, target) {
  const dir = fs.mkdtempSync(path.join(path.dirname(ctx.work), "cli-"));
  cliRun(ctx, ["convert", ...sources, "--to", target, "--output-dir", dir]);
  return new Map(listDir(dir).map((name) => [name, fs.readFileSync(path.join(dir, name))]));
}

function sameFiles(ctx, before, expected) {
  same(newEntries(before, listDir(ctx.work)), [...expected.keys()], "files written");
  for (const [name, bytes] of expected) check(fs.readFileSync(path.join(ctx.work, name)).equals(bytes), `${name} differs from the CLI's output`);
}

const stage = (driver) =>
  driver.evaluate(() => ({
    columns: [...document.querySelectorAll(".data thead th[data-type] .data__name")].map((name) => name.innerText.trim()),
    rows: [...document.querySelectorAll(".data tbody tr")].map((row) => [...row.querySelectorAll("td")].map((cell) => cell.innerText.trim())),
    document: document.querySelector(".document-preview")?.innerText ?? null,
    notice: document.querySelector("#notice-token .ntoken__title")?.innerText ?? null,
  }));

async function offeredTargets(driver) {
  await driver.click(".targetlist__button");
  const offered = await driver.waitFor(
    () => {
      const options = [...document.querySelectorAll(".targetlist__list li")];
      return options.length > 0 && options.map((option) => option.dataset.value);
    },
    { what: "the target list" },
  );
  await driver.click(".targetlist__button");
  await driver.waitFor(() => !document.querySelector(".targetlist__list"), { what: "the target list to close" });
  return offered;
}

async function convertAlone(ctx, app, source, target) {
  const before = listDir(ctx.work);
  const expected = cliOutputs(ctx, [source], target);
  await chooseTarget(app.driver, target);
  await convert(app.driver);
  await waitFace(app.driver, "done");
  sameFiles(ctx, before, expected);
}

async function listAlone(ctx, source, notTable) {
  const { inspection, outputs } = cliInspect(ctx, source);
  same([inspection.format, inspection.looksNonTabular], ["txt", true], "the inspected list");
  const app = await launchEnglish(ctx, [source]);
  await waitFace(app.driver, "ready");
  const shown = await stage(app.driver);
  same(shown.columns, ["id"], "columns of the list");
  same(shown.columns, inspection.columns.map((column) => column.name), "columns of the list");
  same(shown.rows, [["A100"], ["A101"], ["A102"]], "rows of the list");
  same(shown.rows, inspection.sample, "rows of the list");
  check(shown.document === null, "the list shows a document preview");
  check(shown.notice === notTable, `the list's notice reads ${JSON.stringify(shown.notice)}, not ${JSON.stringify(notTable)}`);
  same(await offeredTargets(app.driver), outputs(inspection.family), "targets of the list");
  await ctx.shot(app, "list");
  await convertAlone(ctx, app, source, "csv");
}

async function proseAlone(ctx, source) {
  const { inspection, outputs } = cliInspect(ctx, source);
  const app = await launchEnglish(ctx, [source]);
  await waitFace(app.driver, "ready");
  const shown = await stage(app.driver);
  const words = (text) => text?.split(/\s+/).filter(Boolean);
  same(words(shown.document), words(PROSE), "document preview of the prose");
  same(words(shown.document), words(inspection.document?.textPreview), "document preview of the prose");
  same(shown.columns, [], "columns of the prose");
  check(shown.notice === null, `the prose shows the notice ${JSON.stringify(shown.notice)}`);
  same(await offeredTargets(app.driver), outputs(inspection.family), "targets of the prose");
  await ctx.shot(app, "prose");
  await convertAlone(ctx, app, source, "markdown");
}

async function batch(ctx, sources, notTable) {
  const { outputs } = cliInspect(ctx, sources[0]);
  const expected = cliOutputs(ctx, sources, "xlsx");
  const before = listDir(ctx.work);
  const app = await launchEnglish(ctx, sources);
  await waitFace(app.driver, "ready");
  const planned = await app.driver.evaluate(
    (rows) =>
      [...document.querySelectorAll(rows)].map((row) => [
        row.querySelector(".plan__path").innerText,
        [...row.querySelectorAll("select option")].map((option) => option.value).filter((value) => value && value !== "skip"),
      ]),
    PLAN_ROWS,
  );
  same(planned, sources.map((source) => [path.basename(source), outputs("tabular")]), "the planned batch");
  const target = await app.driver.evaluate(() => document.querySelector("tr.plan__kind select").value);
  check(target === "xlsx", `the batch proposes ${target}, not xlsx`);
  await ctx.shot(app, "batch-ready");
  await app.driver.click(`${face("ready")} [data-plan-convert]`);
  await waitFace(app.driver, "done");
  const results = await app.driver.evaluate(
    (rows) =>
      [...document.querySelectorAll(rows)].map((row) => [
        row.querySelector(".plan__result .plan__path")?.innerText ?? row.innerText,
        ...[...row.querySelectorAll(".nline__title")].map((title) => title.innerText),
      ]),
    PLAN_ROWS,
  );
  same(results, [...expected.keys()].map((name) => [name, notTable]), "the batch rows with their notes");
  sameFiles(ctx, before, expected);
  await ctx.shot(app, "batch-done");
}

export default async function plainText(ctx) {
  const notTable = readFile(path.join(ctx.root, "src", "locales"), "en", "noticeTexts").noticeNotTableTitle;
  const list = path.join(ctx.work, "ids.txt");
  const prose = path.join(ctx.work, "notes.txt");
  fs.writeFileSync(list, LIST);
  fs.writeFileSync(prose, PROSE);
  await listAlone(ctx, list, notTable);
  await proseAlone(ctx, prose);
  await batch(ctx, [list, prose], notTable);
}
