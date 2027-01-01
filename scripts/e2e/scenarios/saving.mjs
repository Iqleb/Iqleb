import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { check, choose, chooseTarget, clickNamed, closeWindow, convert, convertWithCli, english, face, listDir, same, shows, texts, waitFace, walk } from "../steps.mjs";

const ORDERS = "id,amount\n1,129.00\n2,7.50\n";
const EVERYONE = "*S-1-1-0";

function lockedFolder(ctx) {
  if (ctx.platform === "linux") return "/sys";
  const dir = path.join(path.dirname(ctx.work), "locked");
  fs.mkdirSync(dir);
  const { status, stdout, stderr } = spawnSync("icacls", [dir, "/deny", `${EVERYONE}:(WD,AD)`], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  check(status === 0, `icacls exited ${status}: ${stdout}${stderr}`);
  return dir;
}

async function setSaving(driver, settings) {
  await driver.click("button.planline");
  for (const [id, value] of Object.entries(settings)) check(await choose(driver, `.adjust [data-setting="${id}"] select`, value), `${id} does not offer ${value}`);
  await driver.press("Escape");
}

async function refused(ctx, app, reason, picture) {
  await convert(app.driver);
  await shows(app.driver, face("failed"), reason);
  await ctx.shot(app, picture);
  await clickNamed(app.driver, `${face("failed")} button`, "Dismiss");
}

export default async function saving(ctx) {
  const source = path.join(ctx.work, "orders.csv");
  const saved = path.join(ctx.work, "saved");
  const inSaved = path.join("saved", "orders.xlsx");
  const own = path.join(path.dirname(ctx.work), "orders.xlsx");
  const locked = lockedFolder(ctx);
  fs.writeFileSync(source, ORDERS);
  convertWithCli(ctx, source, "--to", "xlsx", "-o", own);
  fs.mkdirSync(saved);
  for (const file of ["orders.xlsx", inSaved]) fs.writeFileSync(path.join(ctx.work, file), "older");

  const files = () =>
    walk(ctx.work).map((file) => {
      const bytes = fs.readFileSync(path.join(ctx.work, file));
      return [file, bytes.equals(fs.readFileSync(own)) ? "new" : bytes.toString()];
    });
  const configDir = english(ctx, { recentFolders: [saved, locked] });
  const open = async () => {
    const app = await ctx.launch({ files: [source], configDir });
    await waitFace(app.driver, "ready");
    await chooseTarget(app.driver, "xlsx");
    return app;
  };
  const converted = async (app, replaced) => {
    await convert(app.driver);
    await waitFace(app.driver, "done", 60000);
    const proof = await app.driver.text(".bar__proof");
    check(proof.includes("older file was replaced") === replaced, `the finished bar ${replaced ? "does not say" : "says"} that an older file was replaced: ${JSON.stringify(proof)}`);
    await closeWindow(app);
  };

  let app = await open();
  await shows(app.driver, face("ready"), "Saved as orders (1).xlsx");
  await ctx.shot(app, "number");
  await converted(app, false);
  const beside = [["orders (1).xlsx", "new"], ["orders.csv", ORDERS], ["orders.xlsx", "older"]];
  same(files(), [...beside, [inSaved, "older"]], "files after Add a number");

  app = await open();
  await setSaving(app.driver, { saveTo: saved });
  await shows(app.driver, face("ready"), "In saved");
  await setSaving(app.driver, { ifExists: "replace" });
  await shows(app.driver, "button.planline", "Replaces orders.xlsx");
  same(await texts(app.driver, ".planline__part"), ["Replaces orders.xlsx", "In saved"], "what the plan line says with a chosen folder and Replace");
  await ctx.shot(app, "replace");
  await converted(app, true);
  same(files(), [...beside, [inSaved, "new"]], "files after Replace in another folder");

  app = await open();
  await app.driver.click("button.planline");
  same(await app.driver.evaluate(() => ["saveTo", "ifExists"].map((id) => document.querySelector(`.adjust [data-setting="${id}"] select`)?.value)), [saved, "replace"], "Save to and If it exists after a restart");
  await app.driver.press("Escape");
  fs.rmSync(saved, { recursive: true });
  await refused(ctx, app, "The folder to save in is gone", "folder-gone");
  await setSaving(app.driver, { saveTo: locked });
  await shows(app.driver, face("ready"), "The folder to save in can’t be written to");
  const before = listDir(locked);
  await refused(ctx, app, "The folder to save in can’t be written to", "folder-locked");
  same(listDir(locked), before, "files in the folder that can't be written to");
  same(files(), beside, "files after two refusals");
  fs.mkdirSync(saved);
  await setSaving(app.driver, { saveTo: saved });
  await converted(app, false);
  same(files(), [...beside, [inSaved, "new"]], "files once the folder is back");
}
