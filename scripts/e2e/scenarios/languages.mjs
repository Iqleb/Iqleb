import fs from "node:fs";
import path from "node:path";
import { languages as languageCodes, readFile } from "../../locales.mjs";
import { fillPlaceholders, missingKeyText } from "../checks.mjs";
import { check, chooseTarget, closeWindow, convert, face, pageStrings, waitFace, writeCsv } from "../steps.mjs";

async function noMissingKeys(driver, where) {
  const missing = missingKeyText(await pageStrings(driver));
  check(missing.length === 0, `${where} shows untranslated text: ${missing.slice(0, 8).join(" | ")}`);
}

function wording(ctx, language) {
  const locales = path.join(ctx.root, "src", "locales");
  const shell = readFile(locales, language, "shell");
  const stage = readFile(locales, language, "stage");
  const linux = ctx.platform === "linux";
  return {
    runsOn: shell[linux ? "statusRunsOnLinux" : "statusRunsOn"],
    reveal: linux ? fillPlaceholders(stage.showInFolderTitleLinux, { folder: ctx.work }) : null,
  };
}

async function platformWording(ctx, language, start, done) {
  const expected = wording(ctx, language);
  const statusItems = await start.driver.evaluate(() => [...document.querySelectorAll(".status__item")].map((item) => item.innerText));
  check(
    statusItems.some((text) => text.includes(expected.runsOn)),
    `the ${language} status line does not show "${expected.runsOn}": ${JSON.stringify(statusItems)}`,
  );
  const shown = await done.driver.text(`${face("done")} .bar__path`);
  const separator = ctx.platform === "linux" ? "/" : "\\";
  const other = ctx.platform === "linux" ? "\\" : "/";
  check(shown?.includes(separator) && !shown.includes(other), `the ${language} done face shows the folder ${JSON.stringify(shown)}, not with ${separator}`);
  if (expected.reveal) {
    const reveal = await done.driver.evaluate(
      (selector) => document.querySelector(selector)?.getAttribute("aria-description"),
      `${face("done")} button[data-focus="done"]`,
    );
    check(reveal === expected.reveal, `the ${language} reveal action reads ${JSON.stringify(reveal)}, not ${JSON.stringify(expected.reveal)}`);
  }
}

export default async function languages(ctx) {
  for (const language of languageCodes(path.join(ctx.root, "src", "locales"))) {
    const configDir = ctx.freshConfigDir();
    fs.writeFileSync(path.join(configDir, "settings.json"), JSON.stringify({ language }));
    const start = await ctx.launch({ configDir });
    await start.driver.waitFor((lang) => document.documentElement.lang === lang, { args: [language], what: `the ${language} start screen` });
    await noMissingKeys(start.driver, `the ${language} start screen`);
    await ctx.shot(start, `${language}-start`);
    const source = path.join(ctx.work, `${language}.csv`);
    writeCsv(source, ["id", "city"], [["1", "Dimashq"], ["2", "Sevilla"]]);
    const done = await ctx.launch({ configDir, files: [source] });
    await waitFace(done.driver, "ready");
    await chooseTarget(done.driver, "tsv");
    await convert(done.driver);
    await waitFace(done.driver, "done");
    await done.driver.waitFor((lang) => document.documentElement.lang === lang, { args: [language], what: `the ${language} done face` });
    await noMissingKeys(done.driver, `the ${language} done face`);
    await platformWording(ctx, language, start, done);
    await ctx.shot(done, `${language}-done`);
    for (const app of [start, done]) await closeWindow(app);
  }
}
