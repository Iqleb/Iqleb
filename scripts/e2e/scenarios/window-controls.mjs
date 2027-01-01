import { becomes, check, closeWindow, windowState } from "../steps.mjs";

export default async function windowControls(ctx) {
  const app = await ctx.launch();
  check((await windowState(app.driver)).maximized === false, "the window starts maximized");
  await app.driver.click('[data-window="maximize"]');
  await becomes(ctx, app.driver, { maximized: true }, "Maximize did not maximize");
  await ctx.shot(app, "maximized");
  await app.driver.click('[data-window="restore"]');
  await becomes(ctx, app.driver, { maximized: false }, "Restore did not restore");
  await app.driver.click('[data-window="minimize"]');
  await becomes(ctx, app.driver, { minimized: true }, "Minimize did not minimize");
  await closeWindow(app, { click: false });
}
