import fs from "node:fs";
import path from "node:path";
import { settled } from "../checks.mjs";
import { check, chooseTarget, closeWindow, convertWithCli, pressUntil, same, seedConfig, texts, waitFace, writeCsv } from "../steps.mjs";

const PARTS = 40;
const DECK_ROWS = 12_000;
const RAIL_WINDOW = 200;
const LONG_NOTES = `# Notes

| Quarter | Total |
| --- | --- |
| Q1 | 12 |
| Q2 | 17 |

\`\`\`
first line of code
second line of code
\`\`\`
${Array.from({ length: PARTS }, (_, i) => `\nParagraph ${i + 1} of the notes.\n`).join("")}`;
const LONG_FILES = [
  { name: "notes.md", scrolls: ".document-preview", parts: ".reading__table, pre", count: 2 },
  { name: "notes.docx", scrolls: ".document-preview", parts: ".reading__table", count: 1 },
  { name: "cities.pdf", target: "xlsx", scrolls: ".pdftables .data__scroll", parts: ".pdftables__table", count: 3 },
];
const CASES = [
  { name: "report.pdf", from: "core/tests/fixtures/pdf/interop-libreoffice-writer.pdf", drawn: { ".document-preview": 1 }, second: { ".kvfacts dt": 1 } },
  { name: "letter.docx", from: "core/tests/fixtures/docx/interop-libreoffice-writer.docx", drawn: { ".document-preview table": 1 }, second: { ".kvfacts dt": 3 } },
  { name: "deck.pptx", from: "core/tests/fixtures/deck-render/decks/hidden-slide.pptx", drawn: { ".slidemap li": 3, '.slidemap li:nth-child(2)[data-mark="hidden"]': 1 } },
  { name: "chart.pptx", from: "core/tests/fixtures/deck-render/decks/unsupported-chart.pptx", drawn: { '.slidemap li[data-mark="unsupported"]': 1 } },
  { name: "clip.mov", from: "core/tests/fixtures/video/mov-hevc-aac-rotated.mov", drawn: { ".factlist tbody tr": 2 } },
  { name: "tagged.flac", from: "core/fuzz/corpus/flac_decode/flac_ffmpeg_tags", drawn: { ".factlist tbody tr": 1 }, second: { ".kvfacts dt": 3 } },
  { name: "captions.ass", from: "core/fuzz/corpus/ass_read/arabic.ass", drawn: { ".factlist tbody tr": 2 } },
  { name: "bundle.zip", from: "core/tests/fixtures/archives/windows/explorer.zip", drawn: { ".factlist tbody tr": 1 } },
  { name: "faces.ttc", from: "core/tests/fixtures/fonts/cjk-pair.ttc", drawn: { ".factlist tbody tr": 2 } },
  { name: "face.otf", from: "core/tests/fixtures/fonts/cff.otf", drawn: { ".kvfacts dt": 4 } },
  { name: "cube.obj", from: "core/tests/fixtures/models/cube.obj", drawn: { ".kvfacts dt": 4 } },
  { name: "photo.jpg", from: "core/fuzz/corpus/image_decode/chroma_plane.jpg", drawn: { ".image-preview canvas:not([hidden])": 1 }, paper: { ".paperpages__page": 1 } },
];

const outlineDrawn = () => document.querySelector(".outline")?.offsetWidth > 0;
const outlineHidden = () => document.querySelector(".outline")?.offsetWidth === 0;
const frameWidth = (driver) => driver.evaluate(() => document.querySelector(".frame").getBoundingClientRect().width);

async function openFile(ctx, file, settings) {
  const app = await ctx.launch({ files: [file], configDir: seedConfig(ctx, { language: "en", windowWidth: 1280, windowHeight: 800, ...settings }) });
  await waitFace(app.driver, "ready");
  return app;
}

async function draws(driver, wanted, what) {
  for (const [selector, count] of Object.entries(wanted)) {
    const drawn = `.filestage ${selector}`;
    await driver.waitFor((sel) => !!document.querySelector(sel), { args: [drawn], what: `${what} to draw ${selector}` });
    const found = await driver.evaluate((sel) => document.querySelectorAll(sel).length, drawn);
    check(found === count, `${what} draws ${found} of ${selector}, not ${count}`);
  }
}

const inSight = (driver, selector) =>
  driver.evaluate((sel) => {
    const target = document.querySelector(sel);
    const { left, top } = target.getBoundingClientRect();
    return target.contains(document.elementFromPoint(left + 4, top + 4));
  }, selector);

async function chooseLastRow(driver, name) {
  await pressUntil(driver, "F6", '[data-region="outline"]', 8);
  const rows = [];
  for (const key of ["End", "Home", "ArrowDown", "ArrowUp", "End"]) {
    await driver.press(key);
    rows.push(await driver.evaluate(() => Number(document.activeElement.dataset.row)));
  }
  const last = await driver.evaluate(() => document.querySelectorAll(".outline__row").length - 1);
  check(rows.join() === [last, 0, 1, 0, last].join(), `End, Home, Down, Up and End go to the rows ${rows.join(", ")} of the ${last + 1} in the outline of ${name}`);
  await driver.press("Enter");
  await driver.waitFor(() => document.activeElement.getAttribute("aria-current") === "true", { what: `the last row of the outline of ${name} to be the current one` });
  check(await inSight(driver, ".filestage [data-outline-current]"), `the last row of the outline of ${name} does not bring its target into sight`);
}

async function standsStill(driver, name, when) {
  const changes = await driver.evaluate(
    () =>
      new Promise((resolve) => {
        let seen = 0;
        const observer = new MutationObserver((records) => (seen += records.length));
        observer.observe(document.querySelector(".outline"), { attributes: true, childList: true, subtree: true });
        setTimeout(() => resolve(seen), 1000);
      }),
  );
  check(changes === 0, `the outline of ${name} changes ${changes} times within a second ${when}`);
}

async function preview(ctx, { name, from, drawn, second, paper }, theme) {
  const file = path.join(ctx.work, name);
  fs.copyFileSync(path.join(ctx.root, from), file);
  const app = await openFile(ctx, file, { theme });
  const { driver } = app;
  const shot = (what) => ctx.shot(app, `${name.replace(".", "-")}-${what}${theme}`);
  await draws(driver, drawn, name);
  await driver.click("button.filehead__inspect");
  await driver.waitFor(outlineDrawn, { what: `the outline of ${name}` });
  const views = await texts(driver, '.viewbar [role="radio"]');
  check(views.length === (second ? 2 : 0), `${name} offers the views ${JSON.stringify(views)}`);
  if (await driver.evaluate(() => document.querySelectorAll(".outline__row[data-row]").length > 1)) await chooseLastRow(driver, name);
  await shot("");
  if (second) {
    await driver.click('.viewbar [role="radio"][aria-checked="false"]');
    await draws(driver, second, `the view ${views[1]} of ${name}`);
    await shot("second-");
  }
  if (paper) {
    await chooseTarget(driver, "pdf");
    await draws(driver, paper, `${name} with the target PDF`);
    await shot("paper-");
  }
  await closeWindow(app);
}

async function farAway(ctx) {
  const file = path.join(ctx.work, "parts.md");
  fs.writeFileSync(file, Array.from({ length: PARTS }, (_, i) => `## Part ${i + 1}\n\nWords of part ${i + 1}.\n`).join("\n"));
  const app = await openFile(ctx, file);
  const { driver } = app;
  await driver.click("button.filehead__inspect");
  await driver.waitFor(outlineDrawn, { what: "the outline of parts.md" });
  check(!(await inSight(driver, ".reading__h:nth-last-child(2)")), "the last heading of parts.md is in sight before it is chosen");
  const wide = await frameWidth(driver);
  check(wide >= 1280, `the frame with the outline is ${wide} px wide, not 1280 or more`);
  await chooseLastRow(driver, "parts.md");
  const [marked] = await texts(driver, ".filestage [data-outline-current]");
  check(marked === `Part ${PARTS}`, `the last row of the outline of parts.md marks ${JSON.stringify(marked)}`);
  await ctx.shot(app, "parts-md");
  await closeWindow(app);
  const narrow = await openFile(ctx, file, { windowWidth: 1278 });
  await narrow.driver.click("button.filehead__inspect");
  await narrow.driver.waitFor(() => !!document.querySelector(".viewbar"), { what: "Inspect" });
  const width = await frameWidth(narrow.driver);
  check(width >= 1278 && width < 1280, `the narrow frame is ${width} px wide, not just under 1280`);
  check(await narrow.driver.evaluate(outlineHidden), `the outline is drawn at ${width} px`);
  await closeWindow(narrow);
}

async function longTexts(ctx) {
  fs.writeFileSync(path.join(ctx.work, "notes.md"), LONG_NOTES);
  convertWithCli(ctx, path.join(ctx.work, "notes.md"), "--to", "docx");
  writeCsv(path.join(ctx.work, "cities.csv"), ["id", "city"], Array.from({ length: 120 }, (_, i) => [i, `city ${i}`]));
  convertWithCli(ctx, path.join(ctx.work, "cities.csv"), "--to", "pdf");
  for (const [windowWidth, windowHeight] of [[1280, 800], [560, 480]]) {
    for (const { name, target, scrolls, parts, count } of LONG_FILES) {
      const app = await openFile(ctx, path.join(ctx.work, name), { windowWidth, windowHeight });
      const { driver } = app;
      if (target) await chooseTarget(driver, target);
      await draws(driver, { [`${scrolls} :is(${parts})`]: count }, name);
      await ctx.shot(app, `long-${name.replace(".", "-")}-${windowWidth}`);
      const { below, heights } = await driver.evaluate(
        (scroller, inner) => {
          const box = document.querySelector(`.filestage ${scroller}`);
          return { below: box.scrollHeight - box.clientHeight, heights: [...box.querySelectorAll(inner)].map((part) => [part.clientHeight, part.scrollHeight]) };
        },
        scrolls,
        parts,
      );
      check(below > 0, `${name} is not longer than its view at ${windowWidth} px`);
      check(heights.every(([shown, whole]) => shown >= whole && whole > 40), `tables and code of ${name} at ${windowWidth} px show ${heights.map((pair) => pair.join(" of ")).join(", ")} px`);
      await closeWindow(app);
    }
  }
}

async function videoTargets(ctx) {
  const app = await openFile(ctx, path.join(ctx.work, "clip.mov"));
  const { driver } = app;
  for (const target of [null, "mkv", "m4a", "wav"]) {
    if (target) await chooseTarget(driver, target, { refused: target === "wav" });
    await driver.evaluate(settled);
    await driver.waitFor(() => !document.querySelector(".filestage").innerText.includes("Checking which streams"), { what: `the check of clip.mov for the target ${target}` });
    await ctx.shot(app, `clip-mov-to-${target}`);
    same((await texts(driver, '.filestage [role="status"]')).filter(Boolean), [], `what the stage says about clip.mov with the target ${target}`);
  }
  await closeWindow(app);
}

async function longDeck(ctx) {
  const rows = path.join(ctx.work, "rows.csv");
  fs.writeFileSync(rows, `id,name\n${Array.from({ length: DECK_ROWS }, (_, i) => `${i},name ${i}\n`).join("")}`);
  for (const [from, to] of [["csv", "pdf"], ["pdf", "pptx"]]) convertWithCli(ctx, path.join(ctx.work, `rows.${from}`), "--to", to);
  const app = await openFile(ctx, path.join(ctx.work, "rows.pptx"));
  const { driver } = app;
  await driver.click("button.filehead__inspect");
  await driver.waitFor(outlineDrawn, { what: "the outline of rows.pptx" });
  const slides = await driver.evaluate(() => Number(document.querySelector(".outline__rows li").getAttribute("aria-setsize")));
  check(slides > RAIL_WINDOW, `rows.pptx has ${slides} slides, not more than ${RAIL_WINDOW}`);
  await standsStill(driver, "rows.pptx", "without a key");
  await pressUntil(driver, "F6", '[data-region="outline"]', 8);
  await driver.press("End");
  await driver.press("Enter");
  await standsStill(driver, "rows.pptx", "after End and Enter");
  const focused = await driver.evaluate(() => [document.activeElement.dataset.row, document.activeElement.getAttribute("aria-current")]);
  check(focused.join() === `${slides - 1},true`, `the focus in the outline of rows.pptx is on the row ${focused.join()}, not on the last of ${slides}`);
  check(await inSight(driver, ".filestage [data-outline-current]"), "the last slide of rows.pptx is not in sight");
  await ctx.shot(app, "rows-pptx");
  await closeWindow(app);
}

export default async function previews(ctx) {
  for (const theme of ["light", "dark"]) for (const one of CASES) await preview(ctx, one, theme);
  await farAway(ctx);
  await longTexts(ctx);
  await longDeck(ctx);
  await videoTargets(ctx);
}
