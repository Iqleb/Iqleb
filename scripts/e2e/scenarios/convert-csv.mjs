import fs from "node:fs";
import path from "node:path";
import { newEntries } from "../checks.mjs";
import { check, chooseTarget, convert, convertWithCli, listDir, waitFace, writeCsv } from "../steps.mjs";

const TARGET = "json";

export default async function convertCsv(ctx) {
  const source = path.join(ctx.work, "people.csv");
  writeCsv(source, ["id", "name", "joined", "score"], [
    ["1", "Ada", "2024-03-01", "9.5"],
    ["2", "Lin", "2025-11-30", "7"],
    ["3", "Omar", "2026-01-15", ""],
  ]);
  const before = listDir(ctx.work);
  const app = await ctx.launch({ files: [source] });
  await waitFace(app.driver, "ready");
  await chooseTarget(app.driver, TARGET);
  await ctx.shot(app, "ready");
  await convert(app.driver);
  await waitFace(app.driver, "done");
  await ctx.shot(app, "done");
  const written = newEntries(before, listDir(ctx.work));
  check(written.length === 1, `expected one output beside the source, found ${JSON.stringify(written)}`);
  const cliDir = path.join(path.dirname(ctx.work), "cli");
  fs.mkdirSync(cliDir);
  const cliOut = path.join(cliDir, written[0]);
  convertWithCli(ctx, source, "--to", TARGET, "-o", cliOut);
  const appBytes = fs.readFileSync(path.join(ctx.work, written[0]));
  const cliBytes = fs.readFileSync(cliOut);
  check(appBytes.equals(cliBytes), `${written[0]} differs from the CLI's output (${appBytes.length} vs ${cliBytes.length} bytes)`);
}
