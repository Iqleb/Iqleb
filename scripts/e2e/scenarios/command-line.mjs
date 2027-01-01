import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { check, choose, chooseTarget, closeWindow, convert, english, invoke, recordCopies, same, waitFace, writeCsv } from "../steps.mjs";

const NAME = "R&D's orders";
const COMMAND = ".inspect__command code";
const SHELLS = {
  windows: {
    PowerShell: (text) => ["powershell.exe", ["-NoProfile", "-Command", text]],
    "Command Prompt": (text) => ["cmd.exe", ["/d", "/s", "/c", `"${text}"`], { windowsVerbatimArguments: true }],
    "Git Bash": (text) => [path.join(process.env.ProgramFiles, "Git", "bin", "bash.exe"), ["-c", text]],
  },
  linux: { sh: (text) => ["/bin/sh", ["-c", text]], bash: (text) => ["/bin/bash", ["-c", text]] },
};

function withCliOnPath(ctx) {
  const bin = path.join(path.dirname(ctx.work), "bin");
  fs.mkdirSync(bin);
  fs.copyFileSync(ctx.cli, path.join(bin, ctx.platform === "windows" ? "iqleb.exe" : "iqleb"));
  const name = Object.keys(process.env).find((key) => key.toUpperCase() === "PATH");
  return { ...process.env, [name]: `${bin}${path.delimiter}${process.env[name]}` };
}

export default async function commandLine(ctx) {
  const source = path.join(ctx.work, `${NAME}.csv`);
  const output = path.join(ctx.work, `${NAME}.parquet`);
  writeCsv(source, ["id", "amount"], [["1", "2.50"], ["2", "3.75"]]);
  const app = await ctx.launch({ files: [source], configDir: english(ctx, { windowWidth: 1280, windowHeight: 800 }) });
  const { driver } = app;
  await waitFace(driver, "ready");
  await chooseTarget(driver, "parquet");
  await driver.click("button.filehead__inspect");
  check(await choose(driver, '[data-region="panel"] [data-setting="codec"] select', "gzip"), "gzip cannot be chosen in Inspect");
  await driver.waitFor((sel) => document.querySelector(sel).textContent.includes("--codec gzip"), { args: [COMMAND], what: "the command to name gzip" });
  const command = await driver.text(COMMAND);
  await recordCopies(driver);
  await driver.click(".inspect__command button");
  same(await driver.evaluate(() => window.e2eCopied), [command], "what Copy as command copies");

  for (const chord of ["Tab", "Shift+Tab", "Shift+Tab"]) await driver.press(chord);
  const tooltip = await driver.waitFor(() => document.querySelector("div.tooltip")?.innerText, { what: "the tooltip of the command" });
  const { cliInstalled } = await invoke(driver, "app_info");
  same(tooltip, cliInstalled ? command : `${command} · Needs the Iqleb command-line tool, which is not part of this install`, `the tooltip of the command with cliInstalled ${cliInstalled}`);
  await ctx.shot(app, "tooltip");

  const env = withCliOnPath(ctx);
  const written = Object.entries(SHELLS[ctx.platform]).map(([shell, call]) => {
    const [program, args, options] = call(command);
    const { status, error, stderr } = spawnSync(program, args, { ...options, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    check(status === 0 && fs.existsSync(output), `the command ended with ${error?.message ?? status} in ${shell}: ${stderr}`);
    const bytes = fs.readFileSync(output);
    fs.rmSync(output);
    return [shell, bytes];
  });
  await convert(driver);
  await waitFace(driver, "done");
  for (const [shell, bytes] of written) check(bytes.equals(fs.readFileSync(output)), `the command wrote another file in ${shell} than the window`);
  await closeWindow(app);
}
