import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

export const face = (name) => `.bar[data-face="${name}"]`;

export function check(condition, message) {
  if (!condition) throw new Error(message);
}

export const same = (actual, expected, what) =>
  check(JSON.stringify(actual) === JSON.stringify(expected), `${what}: ${JSON.stringify(actual)}, not ${JSON.stringify(expected)}`);

export class Skip extends Error {}

export function waitFace(driver, name, timeoutMs = 30000) {
  return driver.waitFor((selector) => !!document.querySelector(selector), {
    args: [face(name)],
    what: `the ${name} face`,
    timeoutMs,
  });
}

export const shows = (driver, selector, words) =>
  driver.waitFor((sel, wanted) => document.querySelector(sel)?.innerText.includes(wanted), { args: [selector, words], what: `${JSON.stringify(words)} in ${selector}`, timeoutMs: 30000 });

export function invoke(driver, command, args = {}) {
  return driver.evaluate((cmd, payload) => window.__TAURI_INTERNALS__.invoke(cmd, payload), command, args);
}

export const windowState = async (driver) => ({
  maximized: await invoke(driver, "plugin:window|is_maximized", { label: "main" }),
  minimized: await invoke(driver, "plugin:window|is_minimized", { label: "main" }),
});

export async function becomes(ctx, driver, wanted, what) {
  const deadline = Date.now() + 10000;
  let now;
  while (Date.now() < deadline) {
    now = await windowState(driver);
    if (Object.entries(wanted).every(([key, value]) => now[key] === value)) return;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  const message = `${what}: the window is ${JSON.stringify(now)}`;
  if (ctx.platform === "linux") throw new Skip(`${message}; the Xvfb window manager did not report the change`);
  throw new Error(message);
}

export async function chooseTarget(driver, value, { refused = false } = {}) {
  await driver.click(".targetlist__button");
  await driver.click(`.targetlist__list li[data-value="${value}"]`);
  await driver.waitFor(
    (selector, disabled) => document.querySelector(selector)?.hasAttribute("aria-disabled") === disabled,
    { args: [`${face("ready")} button.primary`, refused], what: `Convert to be ${refused ? "disabled" : "enabled"} for ${value}` },
  );
}

export async function convert(driver) {
  await driver.click(`${face("ready")} button.primary`);
}

export function seedConfig(ctx, settings) {
  const dir = ctx.freshConfigDir();
  fs.writeFileSync(path.join(dir, "settings.json"), JSON.stringify({ firstLightSeen: true, ...settings }));
  return dir;
}

export const savedSettings = (configDir) => JSON.parse(fs.readFileSync(path.join(configDir, "settings.json"), "utf8"));

export const english = (ctx, settings) => seedConfig(ctx, { language: "en", ...settings });

export const isInside = (driver, inner, outer) =>
  driver.evaluate(
    (innerSelector, outerSelector) => {
      const box = document.querySelector(innerSelector).getBoundingClientRect();
      const room = outerSelector ? document.querySelector(outerSelector).getBoundingClientRect() : { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
      return box.width > 0 && box.left >= room.left - 1 && box.top >= room.top - 1 && box.right <= room.right + 1 && box.bottom <= room.bottom + 1;
    },
    inner,
    outer,
  );

export const widthHandle = (side) => `.widthhandle[data-side="${side}"]`;

export const islandWidth = (driver, side, island) =>
  driver.evaluate(
    (handle, selector) => {
      const [min, max, now] = ["min", "max", "now"].map((key) => Number(document.querySelector(handle).getAttribute(`aria-value${key}`)));
      return { min, max, now, drawn: Math.round(document.querySelector(selector).getBoundingClientRect().width) };
    },
    widthHandle(side),
    island,
  );

export const inFocus = (driver, selector) => driver.evaluate((sel) => !!document.activeElement?.closest(sel), selector);

export async function pressUntil(driver, chord, selector, most = 60) {
  for (let presses = 0; !(await inFocus(driver, selector)); presses++) {
    if (presses === most) throw new Error(`${most} presses of ${chord} left the focus on ${await driver.evaluate(() => document.activeElement?.outerHTML.slice(0, 160))}, not on ${selector}`);
    await driver.press(chord);
  }
}

export function writeCsv(file, header, rows) {
  fs.writeFileSync(file, [header, ...rows].map((row) => row.join(",")).join("\n") + "\n");
}

export function writeLargeCsv(file, rows) {
  const fd = fs.openSync(file, "w");
  fs.writeSync(fd, "id,name,amount,when,note\n");
  const chunk = 50000;
  for (let start = 0; start < rows; start += chunk) {
    let text = "";
    for (let i = start; i < Math.min(rows, start + chunk); i++) {
      text += `${i},name ${i},${(i * 1.25).toFixed(2)},2026-01-${String((i % 28) + 1).padStart(2, "0")},row ${i} of the stop scenario\n`;
    }
    fs.writeSync(fd, text);
  }
  fs.closeSync(fd);
}

export const listDir = (dir) => fs.readdirSync(dir).sort();

export function runCli(cli, args, env = {}) {
  check(fs.existsSync(cli), `no CLI at ${cli}; pass --cli <path to the iqleb CLI>`);
  return spawnSync(cli, args, { env: { ...process.env, ...env }, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

export function convertWithCli(ctx, ...args) {
  const { status, stderr } = runCli(ctx.cli, ["convert", ...args]);
  check(status === 0, `iqleb convert ${args.join(" ")} exited ${status}: ${stderr.trim()}`);
}

export async function closeWindow(app, { click = true } = {}) {
  const selector = '[data-window="close"]';
  await app.driver.waitFor((sel) => !!document.querySelector(sel), { args: [selector], what: "Close" });
  const asked = click ? app.driver.click(selector) : app.driver.evaluate((sel) => document.querySelector(sel).click(), selector);
  const unanswered = await asked.then(() => "", (error) => `; ${error.message}`);
  app.disconnect();
  const code = await Promise.race([app.exit, new Promise((resolve) => setTimeout(() => resolve("still running"), 15000))]);
  check(code === 0, `the app did not exit cleanly after Close (exit: ${code}${unanswered})`);
}

export function pageStrings(driver) {
  return driver.evaluate(() => {
    const strings = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) strings.push(walker.currentNode.nodeValue);
    for (const element of document.body.querySelectorAll("[aria-label],[title],[placeholder],[aria-description],[alt]")) {
      for (const name of ["aria-label", "title", "placeholder", "aria-description", "alt"]) {
        const value = element.getAttribute(name);
        if (value) strings.push(value);
      }
    }
    return strings;
  });
}

export const choose = (driver, selector, value) =>
  driver.evaluate(
    (sel, val) => {
      const select = document.querySelector(sel);
      if (!select || ![...select.options].some((option) => option.value === val)) return false;
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(select, val);
      select.dispatchEvent(new Event("change", { bubbles: true }));
      return true;
    },
    selector,
    value,
  );

export const fill = (driver, selector, value) =>
  driver.evaluate(
    (sel, val) => {
      const input = document.querySelector(sel);
      if (!input) return false;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, val);
      input.dispatchEvent(new Event("input", { bubbles: true }));
      return true;
    },
    selector,
    String(value),
  );

export const texts = (driver, selector) =>
  driver.evaluate((sel) => [...document.querySelectorAll(sel)].map((element) => element.innerText.trim()), selector);

export async function clickNamed(driver, selector, name) {
  await driver.waitFor(
    (sel, wanted) => {
      const labelled = (element) => (element.getAttribute("aria-labelledby") ?? "").split(" ").map((id) => document.getElementById(id)?.textContent ?? "").join(" ").trim();
      const found = [...document.querySelectorAll(sel)].find((element) => [element.getAttribute("aria-label"), labelled(element), element.textContent.trim()].includes(wanted));
      if (!found) return false;
      for (const old of document.querySelectorAll("[data-e2e]")) old.removeAttribute("data-e2e");
      found.setAttribute("data-e2e", "");
      return true;
    },
    { args: [selector, name], what: `${selector} named ${JSON.stringify(name)}` },
  );
  await driver.click("[data-e2e]");
}

export const recordCopies = (driver) =>
  driver.evaluate(() => {
    const write = navigator.clipboard.writeText.bind(navigator.clipboard);
    window.e2eCopied = [];
    navigator.clipboard.writeText = (text) => {
      window.e2eCopied.push(text);
      return write(text);
    };
    return true;
  });

export const pressWhen = (driver, seen, button) =>
  driver.evaluate(
    (first, target) => {
      const press = () => {
        const element = document.querySelector(first) && document.querySelector(target);
        if (!element) return false;
        window.e2ePressed = element.getAttribute("aria-description");
        element.click();
        return true;
      };
      if (press()) return true;
      new MutationObserver((_, observer) => press() && observer.disconnect()).observe(document.body, { subtree: true, childList: true, attributes: true });
      return true;
    },
    seen,
    button,
  );

export function walk(dir, under = "") {
  return fs
    .readdirSync(path.join(dir, under), { withFileTypes: true })
    .flatMap((entry) => (entry.isDirectory() ? walk(dir, path.join(under, entry.name)) : [path.join(under, entry.name)]))
    .sort();
}

export function sameBytes(dir, twin, files, when) {
  for (const file of files) check(fs.readFileSync(path.join(dir, file)).equals(fs.readFileSync(path.join(twin, file))), `${file} in ${path.basename(dir)} ${when} is not the file of the command line`);
}

export async function showList(driver) {
  if (!(await driver.evaluate(() => !!document.querySelector("nav.runlist")))) await driver.click('.topbar [data-action="toggleConversions"]');
  await driver.waitFor(() => document.querySelector("nav.runlist [data-run]")?.offsetWidth > 0, { what: "the conversions list" });
}

export async function openPlan(ctx, folder, configDir) {
  const app = await ctx.launch({ files: [folder], configDir });
  await waitFace(app.driver, "ready");
  await app.driver.click(".filehead__more");
  await clickNamed(app.driver, '.menu__pop [role="menuitem"]', "Show every file");
  return app;
}
