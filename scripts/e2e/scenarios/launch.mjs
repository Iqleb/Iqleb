import { devUrl, installProblems } from "../checks.mjs";
import { check, invoke } from "../steps.mjs";

export default async function launch(ctx) {
  const app = await ctx.launch();
  const location = await app.driver.evaluate(() => location.href);
  check(!devUrl(location), `the window loads the dev server ${location}, not the bundled frontend`);
  const host = await app.driver.evaluate(() => typeof window.__TAURI_INTERNALS__?.invoke === "function");
  check(host, "window.__TAURI_INTERNALS__ is not the Tauri host");
  const info = await invoke(app.driver, "app_info");
  check(info?.version === ctx.version, `app_info version ${info?.version} is not the workspace version ${ctx.version}`);
  check(info.platform === ctx.platform, `app_info platform is ${info.platform}, not ${ctx.platform}`);
  for (const problem of installProblems(info, ctx.installKind)) check(false, problem);
  if (ctx.platform === "windows") console.log(`  app_info: platform ${info.platform}, installKind ${info.installKind}, cliInstalled ${info.cliInstalled}`);
  if (ctx.platform === "linux") {
    check(info.installKind === "deb", `app_info installKind is ${info.installKind}, not deb`);
    check(typeof info.distribution === "string" && info.distribution.length > 0, `app_info has no distribution: ${JSON.stringify(info.distribution)}`);
    console.log(`  app_info: platform ${info.platform}, installKind ${info.installKind}, distribution ${info.distribution}`);
  }
  await ctx.shot(app, "start");
}
