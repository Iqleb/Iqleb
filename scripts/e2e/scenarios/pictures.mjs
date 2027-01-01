import fs from "node:fs";
import path from "node:path";
import { newEntries } from "../checks.mjs";
import { pdfPictures, writePng, writeTiff } from "../samples.mjs";
import { check, choose, chooseTarget, clickNamed, closeWindow, convertWithCli, english, face, fill, listDir, same, texts, waitFace, writeCsv } from "../steps.mjs";

const NAMED_PICTURES = { "a-fourth.png": [200, 800], "b-third.png": [800, 200], "c-second.png": [480, 640], "d-first.png": [640, 480] };
const PAGES = [[1003, 1517], [1900, 1300], [120, 90], [3200, 2400]];
const DPI = 150;

function sameAsCli(ctx, file, ...args) {
  const own = path.join(ctx.work, `cli-${path.basename(file)}`);
  convertWithCli(ctx, ...args, "-o", own);
  check(fs.readFileSync(file).equals(fs.readFileSync(own)), `${path.basename(file)} is not the PDF of the command line`);
}

async function onePdf(ctx) {
  const dir = path.join(ctx.work, "five");
  fs.mkdirSync(dir);
  const names = Object.keys(NAMED_PICTURES);
  for (const name of names) writePng(path.join(dir, name), ...NAMED_PICTURES[name], [31, 111, 139]);
  writeCsv(path.join(dir, "orders.csv"), ["id"], [["1"]]);
  const before = listDir(dir);
  const app = await ctx.launch({ files: before.toReversed().map((name) => path.join(dir, name)), configDir: english(ctx) });
  const { driver } = app;
  await waitFace(driver, "ready");
  check(await choose(driver, 'select[aria-label="What PNG pictures become"]', "pdf"), "no PDF for the pictures");
  await driver.click("button.planline");
  await clickNamed(driver, '.adjust [role="switch"]', "One PDF for all pictures");
  await driver.press("Escape");
  await driver.click(`${face("ready")} [data-plan-convert]`);
  await waitFace(driver, "done", 60000);
  await ctx.shot(app, "one-pdf");
  const [name, file] = await driver.evaluate(() => [".plan__name > :last-child", ".plan__result .plan__path"].map((part) => document.querySelector(`[data-one-pdf] ${part}`).getBoundingClientRect().bottom));
  check(Math.abs(name - file) < 5, `One PDF stands ${Math.round(file - name)} px above the name of its file`);
  await closeWindow(app);
  same(newEntries(before, listDir(dir)), ["a-fourth-combined.pdf", "orders.xlsx"], "files written for a table and four pictures");
  sameAsCli(ctx, path.join(dir, "a-fourth-combined.pdf"), ...names.map((name) => path.join(dir, name)), "--combine");
}

const drawnPages = (driver) =>
  driver.evaluate(() =>
    [...document.querySelectorAll(".paper")].map((paper) => {
      const [sheet, picture] = [paper, paper.querySelector(".paper__pic")].map((element) => element.getBoundingClientRect());
      const canvas = paper.querySelector("canvas");
      return {
        box: [sheet.width / sheet.height, (picture.left - sheet.left) / sheet.width, (sheet.bottom - picture.bottom) / sheet.height, picture.width / sheet.width, picture.height / sheet.height],
        middle: canvas && [...canvas.getContext("2d").getImageData(canvas.width / 2, canvas.height / 2, 1, 1).data],
      };
    }),
  );

async function paper(ctx) {
  const source = path.join(ctx.work, "pages.tif");
  const pdf = path.join(ctx.work, "pages.pdf");
  writeTiff(source, PAGES, DPI);
  const app = await ctx.launch({ files: [source], configDir: english(ctx, { windowWidth: 1280, windowHeight: 800 }) });
  const { driver } = app;
  const margins = (count, when) => driver.waitFor((wanted) => document.querySelectorAll(".paper__margin").length === wanted, { args: [count], what: `${count} margin lines ${when}` });
  await waitFace(driver, "ready");
  await chooseTarget(driver, "pdf");
  await driver.click("button.planline");
  check(await choose(driver, '.adjust [data-setting="pageSize"] select', "a4"), "no page size A4");
  check(await fill(driver, '.adjust [data-setting="margin"] input', 20), "no margin to set");
  await margins(PAGES.length, "while the settings are open");
  await driver.press("Escape");
  await margins(0, "after the settings closed");
  await driver.click("button.filehead__inspect");
  await margins(PAGES.length, "while Inspect is open");
  await ctx.shot(app, "paper");
  const drawn = await drawnPages(driver);
  const labels = await texts(driver, ".paperpages__page figcaption span");
  await driver.press("Control+Enter");
  await waitFace(driver, "done", 60000);
  await closeWindow(app);

  sameAsCli(ctx, pdf, source, "--to", "pdf", "--page-size", "a4", "--margin", "20");
  const written = pdfPictures(pdf);
  const scaled = (page) => `Scaled to ${Math.round((100 * written[page].width) / ((PAGES[page][0] * 72) / DPI))}%`;
  same(labels, ["Fills the page", scaled(1), "Its own size", scaled(3)], "words under the pages");
  same(drawn.map(({ middle }) => middle), PAGES.map(() => [128, 128, 128, 255]), "colour in the middle of each page");
  for (const [page, { box }] of drawn.entries()) {
    const { pageWidth, pageHeight, width, height, left, bottom } = written[page];
    const expected = [pageWidth / pageHeight, left / pageWidth, bottom / pageHeight, width / pageWidth, height / pageHeight];
    check(box.every((share, i) => Math.abs(share - expected[i]) < 0.01), `page ${page + 1} is drawn as ${box}, the PDF has ${expected}`);
  }
}

export default async function pictures(ctx) {
  await onePdf(ctx);
  await paper(ctx);
}
