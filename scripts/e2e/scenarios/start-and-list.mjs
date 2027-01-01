import fs from "node:fs";
import path from "node:path";
import { settled } from "../checks.mjs";
import { check, choose, clickNamed, closeWindow, convert, english, face, listDir, recordCopies, same, savedSettings, texts, waitFace, writeCsv } from "../steps.mjs";

const COLUMN_TYPES = '.set select:has(option[value="byTarget"])';
const MENU_ITEM = '.menu__pop [role="menuitem"]';
const DAMAGED = '{ "theme": "dark",';

const count = (driver, selector) => driver.evaluate((sel) => document.querySelectorAll(sel).length, selector);

const isDark = (driver) => driver.waitFor(() => document.documentElement.dataset.theme === "dark", { what: "the saved dark theme" });

async function firstLight(ctx) {
  const configDir = ctx.freshConfigDir();
  const first = await ctx.launch({ configDir });
  await first.driver.waitFor(() => !!document.querySelector(".light"), { what: "the light of the first start" });
  await ctx.shot(first, "first-light");
  await closeWindow(first);
  fs.writeFileSync(path.join(configDir, "settings.json"), JSON.stringify({ ...savedSettings(configDir), theme: "dark" }));
  const second = await ctx.launch({ configDir });
  await isDark(second.driver);
  await second.driver.evaluate(settled);
  same(await count(second.driver, ".light"), 1, "lights on the second start");
  await closeWindow(second);
}

async function damagedSettings(ctx, orders) {
  const configDir = ctx.freshConfigDir();
  fs.writeFileSync(path.join(configDir, "settings.json"), DAMAGED);
  const first = await ctx.launch({ files: [orders], configDir });
  await waitFace(first.driver, "ready");
  const said = await first.driver.waitFor(() => document.querySelector(".status__kept p")?.innerText, { what: "the note about the damaged settings" });
  const kept = listDir(configDir).filter((name) => fs.readFileSync(path.join(configDir, name), "utf8") === DAMAGED);
  check(kept.length === 1 && said.includes(path.join(configDir, kept[0])), `the note says ${JSON.stringify(said)}, and the damaged settings are kept as ${JSON.stringify(kept)}`);
  await ctx.shot(first, "damaged-settings");
  await closeWindow(first);
  const second = await ctx.launch({ files: [orders], configDir });
  await waitFace(second.driver, "ready");
  await second.driver.evaluate(settled);
  same(await count(second.driver, ".status__kept"), 0, "notes about damaged settings on the second start");
  await closeWindow(second);
}

async function chooseColumnTypes(driver, value) {
  await driver.click('.topbar [data-action="settings"]');
  await driver.click('.endpanel [data-nav="files"]');
  await driver.waitFor((sel) => !!document.querySelector(sel), { args: [COLUMN_TYPES], what: "Column types in Settings" });
  check(await choose(driver, COLUMN_TYPES, value), `${value} cannot be chosen for Column types`);
}

async function everyColumnAsText(ctx, orders) {
  const configDir = english(ctx, { theme: "dark", ifExists: "replace", target: "xlsx" });
  const first = await ctx.launch({ configDir });
  await isDark(first.driver);
  await chooseColumnTypes(first.driver, "text");
  await closeWindow(first);
  const before = savedSettings(configDir);
  same(before.columnTypesDefault, "text", "the saved column types");
  const { driver, ...second } = await ctx.launch({ files: [orders], configDir });
  await waitFace(driver, "ready");
  same(await texts(driver, ".data tbody td"), ["1", "129.00", "2", "45.50"], "the cells after a restart");
  await driver.click("button.filehead__inspect");
  same(await texts(driver, ".viewbar__status"), ["Every column is read as text"], "what Inspect says");
  await chooseColumnTypes(driver, "byTarget");
  await driver.press("Escape");
  await driver.waitFor(() => document.querySelector(".data tbody td:last-child").innerText !== "129.00", { what: "the amounts to be numbers again" });
  await closeWindow({ driver, ...second });
  same(savedSettings(configDir), { ...before, columnTypesDefault: "byTarget", allStringsDefault: false }, "the settings after the choice was taken back");
}

async function removeFromList(ctx, orders) {
  const configDir = english(ctx, { target: "xlsx" });
  const first = await ctx.launch({ files: [orders], configDir });
  const { driver } = first;
  await waitFace(driver, "ready");
  await convert(driver);
  await waitFace(driver, "done");
  await driver.press("Control+Shift+Enter");
  await driver.waitFor(() => document.querySelectorAll("[data-run]").length === 2 && !!document.querySelector("[data-readback]"), { what: "two conversions in the list" });
  await recordCopies(driver);
  await driver.click(".filehead__more");
  await clickNamed(driver, MENU_ITEM, "Copy the file name");
  same(await driver.evaluate(() => window.e2eCopied), ["orders (1).xlsx"], "the copied file name");
  await driver.click(".filehead__more");
  await clickNamed(driver, MENU_ITEM, "Remove from the list");
  await driver.waitFor(() => document.querySelector(".filehead").innerText.startsWith("orders.xlsx"), { what: "the other conversion to be shown" });
  if (!(await driver.evaluate(() => !!document.querySelector("nav.runlist")))) await driver.press("Control+b");
  await driver.waitFor(() => !!document.querySelector("[data-run]"), { what: "the conversions list after the removal" });
  same(await count(driver, "[data-run]"), 1, "conversions in the list after the removal");
  await ctx.shot(first, "removed");
  await closeWindow(first);
  const second = await ctx.launch({ configDir });
  await second.driver.waitFor(() => !!document.querySelector(".start"), { what: "the start screen after a restart" });
  if (!(await second.driver.evaluate(() => !!document.querySelector("nav.runlist")))) await second.driver.press("Control+b");
  await second.driver.waitFor(() => !!document.querySelector("[data-run]"), { what: "the conversions list after a restart" });
  same(await count(second.driver, "[data-run]"), 1, "conversions in the list after a restart");
  await ctx.shot(second, "removed-restart");
  await closeWindow(second);
  same(listDir(ctx.work), ["orders (1).xlsx", "orders.csv", "orders.xlsx"], "files after the removal");
}

async function goneOriginal(ctx) {
  const source = path.join(ctx.work, "delete-me.csv");
  writeCsv(source, ["id"], [["1"]]);
  const app = await ctx.launch({ files: [source], configDir: english(ctx) });
  const { driver } = app;
  await waitFace(driver, "ready");
  fs.rmSync(source);
  for (const name of ["Default app", ...(ctx.platform === "windows" ? ["Choose another app…"] : [])]) {
    await driver.click(".filehead__open");
    await clickNamed(driver, MENU_ITEM, name);
    await waitFace(driver, "failed");
    const said = await driver.text(".bar__failure");
    check(said.startsWith("That file is no longer there") && said.includes(`delete-me.csv is no longer in ${ctx.work}`), `${name} says ${JSON.stringify(said)} about a deleted file`);
    await ctx.shot(app, name === "Default app" ? "gone" : "gone-choose");
    const bar = await driver.text(face("failed"));
    check(!bar.includes("the original is unchanged"), `${name} also says this about a deleted file: ${JSON.stringify(bar)}`);
    await clickNamed(driver, `${face("failed")} button`, "Dismiss");
    await waitFace(driver, "ready");
  }
  await closeWindow(app);
}

export default async function startAndList(ctx) {
  const orders = path.join(ctx.work, "orders.csv");
  writeCsv(orders, ["id", "amount"], [["1", "129.00"], ["2", "45.50"]]);
  await firstLight(ctx);
  await damagedSettings(ctx, orders);
  await everyColumnAsText(ctx, orders);
  await removeFromList(ctx, orders);
  await goneOriginal(ctx);
}
