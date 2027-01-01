import fs from "node:fs";
import path from "node:path";
import { strayRequests } from "../checks.mjs";
import { check, chooseTarget, convert, listDir, waitFace, writeCsv } from "../steps.mjs";

async function convertsWithoutNetwork(ctx) {
  const interfaces = fs.readdirSync("/sys/class/net").filter((name) => name !== "lo");
  check(interfaces.length === 0, `the container has network interfaces besides lo: ${interfaces.join(", ")}`);
  const source = path.join(ctx.work, "offline.csv");
  writeCsv(source, ["id", "name"], [["1", "Ada"], ["2", "Lin"]]);
  const app = await ctx.launch({ files: [source] });
  await waitFace(app.driver, "ready");
  await chooseTarget(app.driver, "json");
  await convert(app.driver);
  await waitFace(app.driver, "done");
  check(listDir(ctx.work).includes("offline.json"), `no offline.json beside the source: ${listDir(ctx.work).join(", ")}`);
  return app;
}

export default async function noNetwork(ctx) {
  const app = ctx.platform === "linux" ? await convertsWithoutNetwork(ctx) : await ctx.launch();
  await new Promise((resolve) => setTimeout(resolve, 2000));
  const stray = strayRequests(ctx.requests, app.origin);
  check(ctx.requests.length > 0, "the run recorded no request at all, so it saw nothing");
  check(stray.length === 0, `requests left the app origin ${app.origin}: ${stray.slice(0, 8).join(", ")}`);
}
