import fs from "node:fs";
import path from "node:path";
import { check, chooseTarget, closeWindow, convert, face, seedConfig, waitFace, writeCsv, writeLargeCsv } from "../steps.mjs";

const LARGE_ROWS = 24_000_000;
const SIZES = [[560, 480], [1024, 640], [1280, 800]];
const COLUMNS = ["order_id", "order_date", "shipped_at", "customer", "postcode", "country", "quantity", "unit_price", "paid", "note"];
const ORDERS = [
  ["100245", "2026-01-02", "2026-01-03T08:14:22", "Halvorsen & Lie AS", "0150", "NO", "12", "4.95", "true", "gift"],
  ["100246", "2026-01-02", "", "Café Lindeboom", "1000", "BE", "3", "129.00", "false", ""],
  ["100247", "2026-01-02", "2026-01-04T16:40:05", "Nordlicht GmbH", "01067", "DE", "48", "2.10", "true", "two parcels"],
  ["100248", "2026-01-03", "2026-01-05T09:02:51", "Atelier Moreau", "75011", "FR", "1", "1240.00", "true", ""],
  ["100249", "2026-01-03", "2026-01-03T17:25:10", "Bakkerij de Vries", "1012", "NL", "200", "0.35", "true", ""],
  ["100250", "2026-01-04", "", "Ferreira Têxteis Lda", "4000", "PT", "6", "18.75", "false", "call first"],
  ["100251", "2026-01-04", "2026-01-06T11:47:33", "Kowalski i Syn", "00-950", "PL", "24", "7.40", "true", ""],
  ["100252", "2026-01-05", "2026-01-07T14:05:09", "Studio Nørrebro", "2200", "DK", "2", "315.00", "true", ""],
];

function writeInputs(ctx) {
  const dir = fs.mkdtempSync(path.join(ctx.work, "pass-"));
  const [orders, longCell, survey] = ["orders_2026.csv", "long-cell.csv", "Field survey 2026"].map((name) => path.join(dir, name));
  writeCsv(orders, COLUMNS, ORDERS);
  writeCsv(longCell, ["id", "remarks"], [["1", "short"], ["2", "x".repeat(40000)]]);
  for (const part of ["plots", "sensors"]) fs.mkdirSync(path.join(survey, part), { recursive: true });
  for (const month of ["june", "july"]) writeCsv(path.join(survey, "sensors", `${month}.csv`), COLUMNS, ORDERS);
  fs.writeFileSync(path.join(survey, "sensors", "august.csv"), "");
  fs.writeFileSync(path.join(survey, "notes.xyz"), "not a data file\n");
  fs.copyFileSync(path.join(ctx.root, "core/fuzz/corpus/image_decode/chroma_plane.jpg"), path.join(survey, "plots", "north.jpg"));
  fs.copyFileSync(path.join(ctx.root, "core/fuzz/corpus/image_decode/progressive.jpg"), path.join(survey, "plots", "south.jpg"));
  fs.copyFileSync(path.join(ctx.root, "core/tests/fixtures/pdf/interop-libreoffice-writer.pdf"), path.join(survey, "report.pdf"));
  return { orders, longCell, survey };
}

const outside = (driver) =>
  driver.evaluate(() =>
    [...document.querySelectorAll(".topbar button, .bar button, .status button")]
      .filter((button) => button.checkVisibility())
      .filter((button) => {
        const box = button.getBoundingClientRect();
        return box.left < 0 || box.top < 0 || box.right > innerWidth || box.bottom > innerHeight;
      })
      .map((button) => button.getAttribute("aria-label") ?? button.innerText),
  );

const rowsHiddenAboveRoom = (driver) =>
  driver.evaluate(() => {
    const rows = document.querySelector(".filestage > .data .data__scroll");
    if (!rows) return 0;
    const room = document.querySelector(".filestage > .bar").getBoundingClientRect().top - rows.closest(".data").getBoundingClientRect().bottom;
    return Math.min(rows.scrollHeight - rows.clientHeight, Math.round(room) - 16);
  });

async function pass(ctx, theme, [windowWidth, windowHeight], large) {
  const size = `${windowWidth}x${windowHeight}`;
  const { orders, longCell, survey } = writeInputs(ctx);
  const open = (...files) => ctx.launch({ files, configDir: seedConfig(ctx, { language: "en", theme, windowWidth, windowHeight }) });
  const shot = async (app, state) => {
    await app.driver.hover(".status");
    if (state !== "plan-done") await app.driver.evaluate(() => document.querySelector("main.app").scrollTo(0, 0));
    const cut = await outside(app.driver);
    check(cut.length === 0, `${state} at ${size}: ${cut.join(", ")} outside the window`);
    const hidden = await rowsHiddenAboveRoom(app.driver);
    check(hidden <= 1, `${state} at ${size}: the table hides ${hidden} px of its rows above free room`);
    await ctx.shot(app, `${state}-${size}-${theme}`);
  };

  const start = await open();
  const seen = await start.driver.evaluate(() => ({ inside: `${innerWidth}x${innerHeight}`, wide: screen.availWidth, high: screen.availHeight, forced: matchMedia("(forced-colors: active)").matches }));
  const leftOut = seen.wide < windowWidth || seen.high < windowHeight ? "does not fit this screen" : seen.forced && theme === "dark" && "looks as in light under a contrast theme";
  if (leftOut) {
    console.log(`  ${theme} at ${size} ${leftOut}`);
    return closeWindow(start);
  }
  check(seen.inside === size, `the window is ${seen.inside} px inside, not ${size}`);
  await shot(start, "idle");
  await start.driver.click('.topbar [data-action="settings"]');
  await start.driver.waitFor(() => !!document.querySelector('[data-nav="appearance"]'), { what: "Settings" });
  await shot(start, "settings");
  await closeWindow(start);

  const table = await open(orders);
  await waitFace(table.driver, "ready");
  await shot(table, "ready-table");
  await table.driver.click("button.filehead__inspect");
  await table.driver.waitFor(() => !!document.querySelector("[data-inspect]"), { what: "Inspect" });
  await shot(table, "inspect-settings");
  await closeWindow(table);

  const done = await open(orders);
  await waitFace(done.driver, "ready");
  await chooseTarget(done.driver, "parquet");
  await convert(done.driver);
  await done.driver.waitFor(() => !!document.querySelector('[data-readback="file"]'), { what: "the written file to be read back", timeoutMs: 60000 });
  await shot(done, "done-proof");
  await closeWindow(done);

  const failed = await open(longCell);
  await waitFace(failed.driver, "ready");
  await chooseTarget(failed.driver, "xlsx");
  await convert(failed.driver);
  await waitFace(failed.driver, "failed", 60000);
  await shot(failed, "failed");
  await closeWindow(failed);

  const running = await open(large);
  await waitFace(running.driver, "ready", 60000);
  await chooseTarget(running.driver, "json");
  await convert(running.driver);
  await running.driver.waitFor((bar) => Number(document.querySelector(`${bar} [role="progressbar"]`)?.getAttribute("aria-valuenow")) > 0, { args: [face("converting")], what: "the progress bar to move", timeoutMs: 60000 });
  await shot(running, "converting");
  await running.driver.click(`${face("converting")} button[data-focus="progress"]`);
  await waitFace(running.driver, "stopped", 60000);
  await shot(running, "stopped");
  await closeWindow(running);

  const plan = await open(survey);
  await waitFace(plan.driver, "ready");
  await shot(plan, "plan-ready");
  await plan.driver.click(`${face("ready")} [data-plan-convert]`);
  await waitFace(plan.driver, "done", 60000);
  await shot(plan, "plan-done");
  await closeWindow(plan);
}

export default async function looks(ctx) {
  const large = path.join(ctx.work, "large.csv");
  writeLargeCsv(large, LARGE_ROWS);
  for (const theme of ["light", "dark"]) for (const size of SIZES) await pass(ctx, theme, size, large);
}
