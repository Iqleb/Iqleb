import fs from "node:fs";
import path from "node:path";
import { check, clickNamed, closeWindow, inFocus, isInside, islandWidth, pressUntil, same, seedConfig, waitFace, widthHandle, writeCsv } from "../steps.mjs";

const LOOKS = { dark: { theme: "dark" }, light: { theme: "light" }, arabic: { theme: "light", language: "ar" } };
const SIZES = [[560, 480], [1024, 640], [1280, 800]];
const WIDE = 40;

async function open(ctx, file, settings) {
  const app = await ctx.launch({ files: [file], configDir: seedConfig(ctx, { windowWidth: 1280, windowHeight: 800, ...settings }) });
  await waitFace(app.driver, "ready");
  await app.driver.click("button.filehead__inspect");
  await app.driver.waitFor(() => !!document.activeElement?.matches('.inspect__head [role="tab"]'), { what: "the Inspect panel with the focus on its tab" });
  return app;
}

const shows = (driver, selector, key, name) =>
  driver.waitFor((sel, data, value) => document.querySelector(sel)?.dataset[data] === value, { args: [selector, key, name], what: `${selector} to show ${name}` });

async function looks(ctx, orders, picture) {
  for (const [look, settings] of Object.entries(LOOKS)) {
    for (const [windowWidth, windowHeight] of SIZES) {
      const app = await open(ctx, orders, { ...settings, windowWidth, windowHeight });
      const { driver } = app;
      const onward = settings.language === "ar" ? "ArrowLeft" : "ArrowRight";
      for (const name of ["settings", "changes", "file"]) {
        await shows(driver, ".inspect__body", "inspect", name);
        check(await isInside(driver, ".endpanel"), `the panel leaves the window at ${windowWidth} px on the ${name} tab in ${look}`);
        await ctx.shot(app, `${look}-${windowWidth}-${name}`);
        await driver.press(onward);
      }
      const outline = await driver.evaluate(() => document.querySelector(".outline").offsetWidth > 0);
      check(outline === windowWidth >= 1280, `at ${windowWidth} px in ${look} the outline is ${outline ? "there" : "missing"}`);
      if (windowWidth > 560) await driver.click('.viewbar [role="radio"]');
      for (const name of windowWidth > 560 ? ["stored", "written", "differences"] : []) {
        await shows(driver, ".data", "view", name);
        await ctx.shot(app, `${look}-${windowWidth}-${name}`);
        await driver.press(onward);
      }
      await closeWindow(app);
    }
    const app = await open(ctx, picture, settings);
    check(await app.driver.evaluate(() => document.querySelectorAll(".outline__facts dt").length >= 4), `the picture's outline lists too few facts in ${look}`);
    await ctx.shot(app, `${look}-1280-picture`);
    await closeWindow(app);
  }
}

async function counts(ctx, samples) {
  for (const { name, csv, columns, total } of samples) {
    const file = path.join(ctx.work, `counts-${name}.csv`);
    fs.writeFileSync(file, csv);
    const app = await open(ctx, file, { language: "en" });
    const { driver } = app;
    const shown = await driver.waitFor(
      () => {
        const status = document.querySelector(".viewbar__status");
        const rows = [...document.querySelectorAll(".outline__row")];
        return status?.dataset.differ && { total: Number(status.dataset.differ), columns: rows.map((row) => Number(row.querySelector(".outline__differ")?.textContent.match(/\d+/)[0] ?? 0)) };
      },
      { what: "the count of the differences" },
    );
    same([shown.total, shown.columns], [total, columns], `the differences of ${name}.csv beside the engine's readings`);
    await clickNamed(driver, '.viewbar [role="radio"]', "Differences");
    await shows(driver, ".data", "view", "differences");
    const marked = await driver.evaluate(() => document.querySelectorAll(".data td[data-diff]").length);
    check(marked === total, `the Differences view of ${name}.csv marks ${marked} cells, not ${total}`);
    await closeWindow(app);
  }
}

async function regionsAndHandles(ctx, orders, language) {
  const app = await open(ctx, orders, { language });
  const { driver } = app;
  for (const region of ["stage", "panel", "outline"]) await pressUntil(driver, "F6", `[data-region="${region}"]`, 8);
  for (const [side, island] of [["list", ".outline"], ["panel", ".endpanel"]]) {
    const grows = (side === "list") === (language === "en") ? 1 : -1;
    const start = await islandWidth(driver, side, island);
    const expect = async (now, what) => {
      const shown = await islandWidth(driver, side, island);
      check(shown.now === now && shown.drawn === now, `${what}, the ${side} handle in ${language} says ${shown.now} and the island is ${shown.drawn} px wide, not ${now}`);
    };
    await driver.drag(widthHandle(side), grows * 60);
    await expect(start.now + 60, "after a drag of 60 px");
    await driver.press(grows > 0 ? "ArrowRight" : "ArrowLeft");
    await expect(start.now + 76, "after an arrow key");
    await driver.press("Home");
    await expect(start.min, "after Home");
    await driver.press("End");
    await expect(start.max, "after End");
    await driver.press("Enter");
    await expect(start.now, "after Enter");
  }
  await closeWindow(app);
}

async function lastColumn(ctx, wide, language) {
  const app = await open(ctx, wide, { language });
  const { driver } = app;
  const last = `thead th[data-type]:nth-child(${WIDE + 1})`;
  check(!(await isInside(driver, last, ".data__scroll")), `column ${WIDE} is in sight before it is chosen`);
  await pressUntil(driver, "F6", '[data-region="outline"]', 8);
  await driver.press("End");
  check(await inFocus(driver, `.outline__row[data-column="${WIDE - 1}"]`), `End did not reach the last row of the outline in ${language}`);
  await driver.press("Enter");
  await driver.waitFor(() => document.activeElement.getAttribute("aria-current") === "true", { what: "the chosen row of the outline" });
  check(await isInside(driver, last, ".data__scroll"), `choosing column ${WIDE} in the outline did not bring it into sight in ${language}`);
  await ctx.shot(app, `last-column-${language}`);
  await closeWindow(app);
}

export default async function inspect(ctx) {
  const samples = JSON.parse(fs.readFileSync(path.join(ctx.root, "src", "testing", "writtenSamples.json"), "utf8"));
  const orders = path.join(ctx.work, "orders.csv");
  fs.writeFileSync(orders, samples[0].csv);
  const wide = path.join(ctx.work, "wide.csv");
  const names = Array.from({ length: WIDE }, (_, i) => `column ${i + 1}`);
  writeCsv(wide, names, [1, 2, 3].map((row) => names.map((_, i) => row * 100 + i)));
  const picture = path.join(ctx.work, "picture.png");
  const start = await ctx.launch({ configDir: seedConfig(ctx, {}) });
  await start.driver.screenshot(picture);
  await closeWindow(start);

  await counts(ctx, samples);
  for (const language of ["en", "ar"]) {
    await regionsAndHandles(ctx, orders, language);
    await lastColumn(ctx, wide, language);
  }
  await looks(ctx, orders, picture);
}
