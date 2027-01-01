import fs from "node:fs";
import path from "node:path";
import { check, choose, closeWindow } from "../steps.mjs";

const offering = (value) => `.setp select:has(option[value="${value}"])`;

const darkArabic = (driver, what) =>
  driver.waitFor(
    () => {
      const root = document.documentElement;
      return root.getAttribute("data-theme") === "dark" && root.lang === "ar" && root.dir === "rtl";
    },
    { what },
  );

export default async function settingsPersist(ctx) {
  const configDir = ctx.freshConfigDir();
  const first = await ctx.launch({ configDir });
  await first.driver.press("Control+,");
  await first.driver.click('[data-nav="appearance"]');
  await first.driver.waitFor(() => document.querySelectorAll(".setp select").length >= 2, { what: "the appearance page" });
  check(await choose(first.driver, offering("dark"), "dark"), "no theme select on the appearance page");
  check(await choose(first.driver, offering("ar"), "ar"), "no language select on the appearance page");
  await darkArabic(first.driver, "the dark theme and right-to-left Arabic after the change");
  await ctx.shot(first, "changed");
  await closeWindow(first);
  const saved = JSON.parse(fs.readFileSync(path.join(configDir, "settings.json"), "utf8"));
  check(saved.theme === "dark" && saved.language === "ar", `settings.json holds theme ${saved.theme} and language ${saved.language}`);
  const second = await ctx.launch({ configDir });
  await darkArabic(second.driver, "the kept dark theme and right-to-left Arabic after relaunch");
  await ctx.shot(second, "relaunched");
}
