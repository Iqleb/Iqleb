import path from "node:path";
import { check, chooseTarget, convert, face, listDir, waitFace, writeLargeCsv } from "../steps.mjs";

export default async function stop(ctx) {
  const source = path.join(ctx.work, "large.csv");
  writeLargeCsv(source, 20_000_000);
  const before = listDir(ctx.work);
  const app = await ctx.launch({ files: [source] });
  await waitFace(app.driver, "ready", 60000);
  await chooseTarget(app.driver, "json");
  await convert(app.driver);
  await waitFace(app.driver, "converting");
  await ctx.shot(app, "converting");
  await app.driver.click(`${face("converting")} button[data-focus="progress"]`);
  await waitFace(app.driver, "stopped", 60000);
  await ctx.shot(app, "stopped");
  const after = listDir(ctx.work);
  check(JSON.stringify(after) === JSON.stringify(before), `a partial output was left after Stop: ${after.join(", ")}`);
}
