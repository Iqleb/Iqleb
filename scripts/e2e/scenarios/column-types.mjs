import fs from "node:fs";
import path from "node:path";
import { newEntries } from "../checks.mjs";
import { check, chooseTarget, closeWindow, convert, convertWithCli, face, inFocus, isInside, listDir, pressUntil, runCli, seedConfig, waitFace, writeCsv } from "../steps.mjs";

const TYPES = ["text", "int64", "float64", "boolean", "date32", "timestamp"];
const HEADER = ["id", "when", "note"];
const ROWS = [["1", "2024-03-01", "first"], ["2", "2025-11-30", "second"], ["3", "2026-01-15", "third"]];
const SIZES = [[560, 480], [1024, 640], [1280, 800]];
const typeButton = (column) => `thead th[data-type]:nth-child(${column + 2}) .data__typebtn`;
const choice = (type) => `.menu__pop .menu__item:nth-of-type(${TYPES.indexOf(type) + 1})`;

const openMenu = (driver) =>
  driver.waitFor(
    () => {
      const at = [...document.querySelectorAll('.menu__pop [role="menuitemradio"]')].indexOf(document.activeElement);
      return at < 0 ? null : { at, checked: document.activeElement.getAttribute("aria-checked") };
    },
    { what: "the type menu to open with the focus inside" },
  );

async function chosen(driver, column, type, how) {
  await driver.waitFor(() => !document.querySelector('.menu__pop, [aria-busy="true"]'), { what: `the table after ${type} was chosen` });
  check(await inFocus(driver, typeButton(column)), `after ${type} was chosen ${how} the focus is not on the column's type button`);
}

async function chooseByKeyboard(driver, column, type) {
  await driver.press("Enter");
  const before = await openMenu(driver);
  await driver.press("Home");
  for (let step = 0; step < TYPES.indexOf(type); step++) await driver.press("ArrowDown");
  await driver.press("Enter");
  await chosen(driver, column, type, "with the keyboard");
  return before;
}

async function chooseByMouse(driver, column, type) {
  await driver.click(typeButton(column));
  const before = await openMenu(driver);
  await driver.click(choice(type));
  await chosen(driver, column, type, "with the mouse");
  return before;
}

async function sameAsTheCli(ctx, name, separator) {
  const source = path.join(ctx.work, `${name}.csv`);
  fs.writeFileSync(source, [HEADER, ...ROWS].map((row) => `${row.join(separator ?? ",")}\n`).join(""));
  const before = listDir(ctx.work);
  const app = await ctx.launch({ files: [source], configDir: seedConfig(ctx, {}) });
  const { driver } = app;
  await waitFace(driver, "ready");
  if (separator) {
    await driver.click(".filehead__inspect");
    await driver.click('[data-setting="separator"] input');
    await driver.press(separator);
    await driver.press("Enter");
    await driver.waitFor((columns) => document.querySelectorAll("thead th[data-type]").length === columns, { args: [HEADER.length], what: "the columns of the chosen separator" });
  }
  await chooseTarget(driver, "json");
  await convert(driver);
  await waitFace(driver, "done");
  await ctx.shot(app, name);
  await closeWindow(app);
  const written = newEntries(before, listDir(ctx.work));
  check(written.length === 1, `expected one output beside ${name}.csv, found ${JSON.stringify(written)}`);
  const cliOut = path.join(ctx.freshConfigDir(), written[0]);
  convertWithCli(ctx, source, "--to", "json", ...(separator ? ["--delimiter", separator] : []), "-o", cliOut);
  check(fs.readFileSync(path.join(ctx.work, written[0])).equals(fs.readFileSync(cliOut)), `${written[0]} differs from the CLI's output`);
}

async function textAndDateByKeyboard(ctx, language) {
  const source = path.join(ctx.work, `people-${language}.csv`);
  writeCsv(source, HEADER, ROWS);
  const app = await ctx.launch({ files: [source], configDir: seedConfig(ctx, { language, windowWidth: 1280, windowHeight: 800 }) });
  const { driver } = app;
  await waitFace(driver, "ready");
  await pressUntil(driver, "Tab", typeButton(0));
  await chooseByKeyboard(driver, 0, "text");
  await driver.press(language === "ar" ? "ArrowLeft" : "ArrowRight");
  check(await inFocus(driver, typeButton(1)), `the arrow key did not reach the second column's type button in ${language}`);
  await chooseByKeyboard(driver, 1, "text");
  await chooseByKeyboard(driver, 1, "date32");
  await ctx.shot(app, `${language}-chosen`);
  await pressUntil(driver, "Tab", ".targetlist__button");
  for (const key of ["Enter", "p", "a", "Enter"]) await driver.press(key);
  await pressUntil(driver, "Tab", `${face("ready")} button.primary`);
  await driver.press("Enter");
  await waitFace(driver, "done");
  await closeWindow(app);
  const written = path.join(ctx.work, `people-${language}.parquet`);
  const cli = runCli(ctx.cli, ["inspect", "--json", written]);
  check(cli.status === 0, `iqleb inspect exited ${cli.status}: ${cli.stderr.trim()}`);
  const types = JSON.parse(cli.stdout).columns.map((column) => `${column.name} ${column.arrowType}`).join(", ");
  check(types === "id Utf8, when Date32, note Utf8", `the Parquet file written in ${language} holds ${types}`);
}

async function everyType(ctx) {
  const source = path.join(ctx.work, "every-type.csv");
  writeCsv(source, HEADER, ROWS);
  const app = await ctx.launch({ files: [source], configDir: seedConfig(ctx, {}) });
  const { driver } = app;
  await waitFace(driver, "ready");
  const label = () => driver.evaluate((selector) => document.querySelector(selector).getAttribute("aria-label"), typeButton(1));
  const detected = await label();
  for (const choose of [chooseByMouse, chooseByKeyboard]) {
    let last = "date32";
    for (const type of [...TYPES, "date32"]) {
      const shown = await choose(driver, 1, type);
      check(shown.at === TYPES.indexOf(last) && shown.checked === "true", `the type menu opened on item ${shown.at} (${shown.checked}), not on ${last}`);
      last = type;
    }
    check((await label()) === detected, `after the six types and back the button reads "${await label()}", not "${detected}"`);
  }
  await closeWindow(app);
}

const pastTheEdge = (driver, opener) =>
  driver.evaluate((selector) => {
    const [menu, button] = [".menu__pop", selector].map((sel) => document.querySelector(sel).getBoundingClientRect());
    return Math.round(document.documentElement.dir === "rtl" ? button.right - menu.right : menu.left - button.left);
  }, opener);

async function menusInsideTheStage(ctx, language) {
  const source = path.join(ctx.work, `menus-${language}.csv`);
  writeCsv(source, HEADER, ROWS);
  for (const [windowWidth, windowHeight] of SIZES) {
    const app = await ctx.launch({ files: [source], configDir: seedConfig(ctx, { language, windowWidth, windowHeight }) });
    const { driver } = app;
    await waitFace(driver, "ready");
    for (const [name, opener] of [["type", typeButton(0)], ["all", ".data__corner"]]) {
      await driver.click(opener);
      await openMenu(driver);
      await ctx.shot(app, `menu-${name}-${language}-${windowWidth}`);
      check(await isInside(driver, ".menu__pop", ".filestage"), `the ${name} menu leaves the stage at ${windowWidth} px in ${language}`);
      const past = await pastTheEdge(driver, opener);
      check(past === 0, `the ${name} menu opens ${past} px past the start edge of its button at ${windowWidth} px in ${language}`);
      await driver.press("Escape");
      check(await inFocus(driver, opener), `Escape did not return the focus from the ${name} menu at ${windowWidth} px in ${language}`);
    }
    await closeWindow(app);
  }
}

export default async function columnTypes(ctx) {
  await sameAsTheCli(ctx, "untouched");
  await sameAsTheCli(ctx, "separator", "~");
  for (const language of ["en", "ar"]) await textAndDateByKeyboard(ctx, language);
  await everyType(ctx);
  for (const language of ["en", "ar"]) await menusInsideTheStage(ctx, language);
}
