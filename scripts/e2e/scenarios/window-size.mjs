import { becomes, check, closeWindow, invoke, same, savedSettings, seedConfig } from "../steps.mjs";

const RESTARTS = 3;
const FIRST = [1024, 640];
const SAVED = [900, 600];

const ask = (app, what) => invoke(app.driver, `plugin:window|${what}`, { label: "main" });
const inside = (app) => app.driver.evaluate(() => [innerWidth, innerHeight]);
const seeded = (ctx, [windowWidth, windowHeight]) => seedConfig(ctx, { windowWidth, windowHeight });

async function keepsItsSize(ctx, configDir, size) {
  const sizes = [];
  for (let start = 0; start <= RESTARTS; start++) {
    const app = await ctx.launch({ configDir });
    const { width, height } = await ask(app, "inner_size");
    sizes.push(`${width}x${height}`);
    if (ctx.platform === "windows") same(await inside(app), size, `the size inside at start ${start + 1}`);
    await closeWindow(app);
  }
  check(new Set(sizes).size === 1, `the window changes its size at each start: ${sizes.join(", ")}`);
  if (ctx.platform !== "windows") return;
  const { windowWidth, windowHeight } = savedSettings(configDir);
  same([windowWidth, windowHeight], size, "the size in settings.json after the restarts");
}

async function fitsTheScreen(ctx) {
  const app = await ctx.launch({ configDir: seeded(ctx, [8000, 8000]) });
  const at = await ask(app, "outer_position");
  const size = await ask(app, "outer_size");
  const { position, size: room } = (await ask(app, "current_monitor")).workArea;
  const fits = at.x >= position.x && at.y >= position.y && at.x + size.width <= position.x + room.width && at.y + size.height <= position.y + room.height;
  check(fits, `a saved size larger than the screen opens at ${JSON.stringify([at, size])}, and the screen has ${JSON.stringify([position, room])}`);
  await closeWindow(app);
}

async function staysMaximized(ctx, size) {
  const configDir = seeded(ctx, size);
  const first = await ctx.launch({ configDir });
  await first.driver.click('[data-window="maximize"]');
  await becomes(ctx, first.driver, { maximized: true }, "Maximize did not maximize");
  await closeWindow(first);
  const second = await ctx.launch({ configDir });
  await becomes(ctx, second.driver, { maximized: true }, "the restart did not maximize");
  await second.driver.click('[data-window="restore"]');
  await becomes(ctx, second.driver, { maximized: false }, "Restore did not restore");
  await second.driver.waitFor((width) => innerWidth === width, { args: [size[0]], what: `the restored window to be ${size[0]} px wide inside` });
  same(await inside(second), size, "the size inside after Restore");
  await closeWindow(second);
}

export default async function windowSize(ctx) {
  await keepsItsSize(ctx, ctx.freshConfigDir(), FIRST);
  await keepsItsSize(ctx, seeded(ctx, SAVED), SAVED);
  if (ctx.platform !== "windows") return;
  await fitsTheScreen(ctx);
  await staysMaximized(ctx, SAVED);
}
