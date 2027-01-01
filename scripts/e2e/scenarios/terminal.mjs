import path from "node:path";
import { settled } from "../checks.mjs";
import { check, closeWindow, convert, isInside, pressUntil, same, seedConfig, waitFace, writeCsv } from "../steps.mjs";

const LOOKS = { dark: { theme: "dark" }, light: { theme: "light" }, arabic: { theme: "light", language: "ar" } };
const SIZES = [[560, 480], [1280, 800]];
const CHORD = "Control+`";

const isOpen = async (driver, open, when) => {
  await driver.waitFor((wanted) => (wanted ? !!document.querySelector(".term:not([data-closing])") : !document.querySelector(".term")), {
    args: [open],
    what: `the terminal to be ${open ? "open" : "closed"} ${when}`,
  });
  await driver.evaluate(settled);
};

const scrolledTo = (driver, where) =>
  driver.waitFor(
    (wanted) => {
      const { scrollTop, scrollHeight, clientHeight } = document.querySelector(".term__body");
      const end = scrollHeight - clientHeight;
      return { start: scrollTop === 0, "past the start": scrollTop > 0, end: end - scrollTop <= 1 }[wanted];
    },
    { args: [where], what: `the log to scroll to ${where}` },
  );

const covered = (driver, selector) =>
  driver.evaluate((all) => {
    const isCovered = (one) => {
      const { left, top, width, height } = one.getBoundingClientRect();
      return !one.contains(document.elementFromPoint(left + width / 2, top + height / 2));
    };
    const drawn = [...document.querySelectorAll(all)];
    return drawn.length ? drawn.filter(isCovered).map((one) => one.innerText) : "nothing is open";
  }, selector);

async function menusOverTheTerminal(driver, windowWidth, where) {
  const choices = '.menu__pop [role^="menuitem"]';
  for (const opener of [".filehead__open", ".filehead__more", ".data__corner", ".data__typebtn"]) {
    await driver.click(opener);
    same(await covered(driver, choices), [], `covered choices in the menu of ${opener} ${where}`);
    await driver.press("Escape");
  }
  await driver.evaluate(() => {
    const heading = document.querySelector(".data th[data-type]");
    const { left, bottom } = heading.getBoundingClientRect();
    return heading.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: left + 4, clientY: bottom - 4 }));
  });
  await driver.waitFor((sel) => !!document.querySelector(sel), { args: [choices], what: `the menu of a right click ${where}` });
  same(await covered(driver, choices), [], `covered choices after a right click ${where}`);
  await driver.press("Escape");
  if (windowWidth === 560) return;
  await driver.click("button.planline");
  same(await covered(driver, ".adjust__head"), [], `covered heading of the settings beside Convert ${where}`);
  await driver.press("Escape");
}

async function fillTheLog(driver) {
  await convert(driver);
  let log = { lines: 0, full: false };
  while (!log.full) {
    if (log.lines) await driver.press("Control+Shift+Enter");
    await driver.waitFor((before) => document.querySelector(".term__body").childElementCount > before && !!document.querySelector("[data-readback]"), {
      args: [log.lines],
      what: "the next conversion to finish and its file to be read back",
    });
    await driver.evaluate(settled);
    log = await driver.evaluate(() => {
      const { childElementCount, scrollHeight, clientHeight } = document.querySelector(".term__body");
      return { lines: childElementCount, full: scrollHeight > clientHeight * 1.5 };
    });
  }
}

async function look(ctx, orders, name, settings, [windowWidth, windowHeight]) {
  const app = await ctx.launch({ files: [orders], configDir: seedConfig(ctx, { ...settings, windowWidth, windowHeight }) });
  const { driver } = app;
  await waitFace(driver, "ready");
  await driver.press(CHORD);
  await isOpen(driver, true, `after ${CHORD}`);
  const where = `at ${windowWidth} px in ${name} with the terminal open`;
  if (settings.theme === "light") await menusOverTheTerminal(driver, windowWidth, where);
  await fillTheLog(driver);
  for (const [inner, outer] of [[".app"], [".term"], [".bar", ".app"]]) check(await isInside(driver, inner, outer), `${inner} is cut off ${where}`);
  await ctx.shot(app, `${name}-${windowWidth}`);
  await pressUntil(driver, "F6", ".term", 8);
  await pressUntil(driver, "Tab", ".term__body", 3);
  await driver.press("Home");
  await scrolledTo(driver, "start");
  await driver.press("ArrowDown");
  await scrolledTo(driver, "past the start");
  await driver.press("End");
  await scrolledTo(driver, "end");
  await driver.press(CHORD);
  await isOpen(driver, false, `after ${CHORD}`);
  await closeWindow(app);
}

async function restarts(ctx) {
  const configDir = seedConfig(ctx, {});
  const first = await ctx.launch({ configDir });
  await isOpen(first.driver, false, "on the first start");
  await first.driver.click('.topbar [data-action="settings"]');
  await first.driver.click('[data-nav="keyboard"]');
  await first.driver.click('button[data-key="toggleTerminal"]');
  await first.driver.waitFor(() => document.activeElement.hasAttribute("data-capture"), { what: "the shortcut editor" });
  await first.driver.press("Control+l");
  await first.driver.waitFor(() => [...document.querySelectorAll('[data-key="toggleTerminal"] .keycap')].at(-1).textContent === "L", { what: "the row to show the new shortcut" });
  await ctx.shot(first, "new-shortcut");
  await first.driver.press("Control+l");
  await isOpen(first.driver, true, "after the new shortcut");
  await closeWindow(first);

  const second = await ctx.launch({ configDir });
  await isOpen(second.driver, true, "after a restart that left it open");
  await ctx.shot(second, "open-after-restart");
  await second.driver.press("Control+l");
  await isOpen(second.driver, false, "after the new shortcut, kept over the restart");
  await second.driver.press(CHORD);
  await second.driver.press("Control+l");
  await isOpen(second.driver, true, "after the old shortcut, which does nothing, and the new one");
  await second.driver.press("Control+l");
  await isOpen(second.driver, false, "after the new shortcut");
  await closeWindow(second);

  const third = await ctx.launch({ configDir });
  await isOpen(third.driver, false, "after a restart that left it closed");
  await closeWindow(third);
}

export default async function terminal(ctx) {
  const orders = path.join(ctx.work, "orders.csv");
  writeCsv(orders, ["id", "city"], [["1", "Berlin"], ["2", "Cairo"], ["3", "Lyon"]]);
  for (const [name, settings] of Object.entries(LOOKS)) for (const size of SIZES) await look(ctx, orders, name, settings, size);
  await restarts(ctx);
}
