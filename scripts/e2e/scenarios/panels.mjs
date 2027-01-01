import fs from "node:fs";
import path from "node:path";
import { check, closeWindow, english, invoke, pressUntil, same, texts, waitFace, writeCsv } from "../steps.mjs";

const UPDATE = {
  "windows-installer": "Then run the new installer here.",
  "windows-zip": "Then unpack the new zip and use that folder in place of this one.",
  deb: "Then install the new .deb package here.",
};

async function scrollsToItsEnd(driver, selector) {
  await driver.press("End");
  await driver.waitFor(
    (sel) => {
      let box = document.querySelector(sel);
      while (box && box.scrollHeight <= box.clientHeight) box = box.parentElement;
      return !!box && box.scrollTop > 0 && box.scrollHeight - box.clientHeight - box.scrollTop <= 1;
    },
    { args: [selector], what: `${selector} to scroll to its end with the End key` },
  );
}

async function help(ctx, app) {
  const { driver } = app;
  await driver.press("F1");
  for (const tab of ["start", "cli", "formats"]) {
    await driver.waitFor((name) => document.querySelector(".help")?.dataset.help === name, { args: [tab], what: `the ${tab} tab of Help` });
    await pressUntil(driver, "Tab", ".help", 6);
    if (tab === "formats") await scrollsToItsEnd(driver, ".help");
    await ctx.shot(app, `help-${tab}`);
    await pressUntil(driver, "Shift+Tab", '.endpanel [role="tab"]', 3);
    await driver.press("ArrowRight");
  }
  await driver.press("Escape");
}

async function about(ctx, app) {
  const { driver } = app;
  await driver.click(".status__version");
  const said = await driver.waitFor(() => document.querySelector('[data-about="update"] p')?.innerText, { what: "About" });
  const { arch, commit, installKind, publisher, updatePageUrl, version } = await invoke(driver, "app_info");
  same((await texts(driver, ".about__name"))[0].split("\n")[0], `Iqleb ${version}`, "the version in About");
  const [build, signed] = await texts(driver, ".about__facts > dd");
  same([build, signed], [[version, arch, commit].filter(Boolean).join(" · "), publisher ? `Signed · ${publisher}` : "Not signed"], "the build and its publisher in About");
  if (installKind === "microsoft-store") {
    same(
      said,
      "Iqleb never checks for updates. Iqleb’s own code contains no networking. Updates for this copy come through Microsoft Store.",
      "how About says to update the microsoft-store copy",
    );
    same(await texts(driver, '[data-about="update"] button'), [], "no update button for a microsoft-store install");
    same(updatePageUrl, undefined, "no updatePageUrl for a microsoft-store install");
  } else {
    same(Object.values(UPDATE).filter((step) => said.includes(step)), [UPDATE[installKind]].filter(Boolean), `how About says to update the kind ${installKind}`);
  }
  await ctx.shot(app, "about");
  if (installKind !== "microsoft-store") {
    await driver.click('[data-about="update"] button');
    await driver.waitFor(() => !!document.querySelector("dialog.updatecheck[open]"), { what: "the question before the update page opens" });
    same(await texts(driver, ".updatecheck__url"), [updatePageUrl], "the address Iqleb offers to open");
    await driver.press("Escape");
    await driver.waitFor(() => !document.querySelector("dialog.updatecheck") && !!document.querySelector('[data-about="update"]'), { what: "About after Escape" });
  }
  await driver.click('[data-nav="notices"]');
  const shown = await driver.waitFor(() => document.querySelector("pre.notices")?.textContent, { what: "the third-party notices" });
  const file = fs.readFileSync(path.join(ctx.root, "THIRD-PARTY-NOTICES.md"), "utf8");
  const bundled = file.slice(file.indexOf("Iqleb is released"));
  check(shown.replaceAll("\r\n", "\n") === bundled.replaceAll("\r\n", "\n"), `the notices page holds ${shown.length} characters, which are not the ${bundled.length} of THIRD-PARTY-NOTICES.md after its title and its line for developers`);
  await pressUntil(driver, "Tab", "pre.notices", 6);
  await scrollsToItsEnd(driver, "pre.notices");
  await ctx.shot(app, "notices");
  await driver.click('[data-nav="back"]');
  await driver.waitFor(() => !!document.querySelector('[data-about="update"]'), { what: "About after Back" });
  await driver.press("Escape");
}

async function search(ctx, app) {
  const { driver } = app;
  await driver.press("Control+k");
  for (const key of "zzz") await driver.press(key);
  same(await texts(driver, ".palette__option, .palette__none"), ["Nothing matches “zzz”."], "what the search shows for zzz");
  const empty = await driver.evaluate(() => {
    const words = document.createRange();
    words.selectNodeContents(document.querySelector(".palette__none"));
    return Math.round(document.querySelector(".palette__foot").getBoundingClientRect().top - words.getBoundingClientRect().bottom);
  });
  check(empty <= 20, `the search leaves ${empty} px empty under its only line`);
  await ctx.shot(app, "search-nothing");
  await driver.press("Escape");
  await driver.press("Control+k");
  for (const key of "parq") await driver.press(key);
  same(await texts(driver, ".palette__option"), ["Convert to Parquet"], "what the search finds for parq");
  await ctx.shot(app, "search");
  await driver.press("Enter");
  await driver.waitFor(() => !document.querySelector(".palette") && document.querySelector(".targetlist__button").textContent.includes("Parquet"), { what: "Parquet to be the target" });
}

export default async function panels(ctx) {
  const source = path.join(ctx.work, "orders.csv");
  writeCsv(source, ["id", "amount"], [["1", "2.50"]]);
  const app = await ctx.launch({ files: [source], configDir: english(ctx) });
  await waitFace(app.driver, "ready");
  await help(ctx, app);
  await about(ctx, app);
  await search(ctx, app);
  await closeWindow(app);
}
