import fs from "node:fs";
import path from "node:path";
import { newEntries } from "../checks.mjs";
import { writeDeck, writeTiff } from "../samples.mjs";
import { check, choose, chooseTarget, closeWindow, convert, convertWithCli, english, face, listDir, pressWhen, same, sameBytes, showList, texts, waitFace } from "../steps.mjs";

const PARTS_TO_STOP = 400;

function ownFolder(ctx, name) {
  const dir = path.join(ctx.work, name);
  fs.mkdirSync(dir);
  return dir;
}

async function convertEveryPart(ctx, source, target, end) {
  const dir = path.dirname(source);
  const before = listDir(dir);
  const app = await ctx.launch({ files: [source], configDir: english(ctx) });
  const { driver } = app;
  await waitFace(driver, "ready");
  await chooseTarget(driver, target);
  await driver.click("button.planline");
  same(await texts(driver, ".adjust__fixed"), [], `Adjust for ${path.basename(source)} to ${target}, where Inspect lets you choose every part`);
  await driver.press("Escape");
  await driver.click(".filehead__inspect");
  await driver.click('.inspect__tools [role="radio"][aria-checked="false"]');
  if (!(await choose(driver, '.inspect__settings [data-setting="sheet"] select', "\0all"))) await driver.click('.inspect__settings [data-setting="parts"] input');
  await driver.click('.inspect__head [data-action="closePanel"]');
  if (end === "stopped") await pressWhen(driver, '.fanout__row[data-status="done"]', `${face("converting")} button[data-focus="progress"]`);
  await convert(driver);
  await waitFace(driver, end, 60000);
  await ctx.shot(app, `${path.basename(dir)}-${end}`);
  const files = newEntries(before, listDir(dir));
  same((await texts(driver, ".fanout__row .plan__path")).sort(), files, `results the app lists for ${path.basename(source)}`);
  const said = await driver.evaluate(() => window.e2ePressed);
  await showList(driver);
  same((await texts(driver, ".bar__proof span, [data-run] .visually-hidden")).filter((part) => part.includes("failed")), [], `failures the bar and the list name for ${path.basename(source)}, ${end}`);
  await closeWindow(app);
  return { files, said };
}

async function stopPages(ctx) {
  const dir = ownFolder(ctx, "pages");
  const source = path.join(dir, "pages.tif");
  const page = path.join(ctx.work, "page.webp");
  writeTiff(source, Array(PARTS_TO_STOP).fill([1200, 900]));
  convertWithCli(ctx, source, "--to", "webp", "--page", "1", "-o", page);
  const { files, said } = await convertEveryPart(ctx, source, "webp", "stopped");
  check(/finish and are kept/.test(said), `Cancel says ${JSON.stringify(said)}, but the pages already converting are kept`);
  check(files.length > 0, "Cancel left no page");
  for (const file of files) check(fs.readFileSync(path.join(dir, file)).equals(fs.readFileSync(page)), `${file} after Cancel is not a whole page`);
}

async function stopSlides(ctx) {
  const deck = path.join(ownFolder(ctx, "slides"), "deck.fodp");
  writeDeck(deck, PARTS_TO_STOP);
  convertWithCli(ctx, deck, "--to", "pptx");
  const { files, said } = await convertEveryPart(ctx, deck.replace(".fodp", ".pptx"), "png", "stopped");
  check(/^Stops and removes/.test(said), `Cancel says ${JSON.stringify(said)}, but the slides already written are removed`);
  same(files, [], "slides left after Cancel");
}

async function convertAll(ctx, name, fixture, target) {
  const dir = ownFolder(ctx, name);
  const twin = `${dir}-cli`;
  const source = path.join(dir, path.basename(fixture));
  fs.copyFileSync(fixture, source);
  convertWithCli(ctx, source, "--to", target, "--page", "all", "--output-dir", twin);
  const { files } = await convertEveryPart(ctx, source, target, "done");
  same(files, listDir(twin), `results of every part of ${path.basename(source)}`);
  sameBytes(dir, twin, files, "after the run");
}

export default async function everyPart(ctx) {
  await stopPages(ctx);
  await stopSlides(ctx);
  await convertAll(ctx, "workbook", path.join(ctx.root, "core", "tests", "fixtures", "producer-interop", "libreoffice-24.2.xlsx"), "csv");
  await convertAll(ctx, "deck", path.join(ctx.root, "core", "tests", "fixtures", "deck-render", "decks", "multi-slide.pptx"), "jpg");
  await convertAll(ctx, "fonts", path.join(ctx.root, "core", "tests", "fixtures", "fonts", "cjk-pair.ttc"), "ttf");
}
