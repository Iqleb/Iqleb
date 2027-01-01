import fs from "node:fs";
import path from "node:path";
import { closeDialog, readDialog } from "../launch.mjs";
import { Skip, check } from "../steps.mjs";

async function refusal(ctx, folder, title) {
  const app = ctx.start({ env: { WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: folder } });
  const dialog = await readDialog(app);
  check(dialog.title.includes(title), `the window is titled "${dialog.title}", not "${title}"`);
  for (const phrase of ["Microsoft Edge WebView2 Runtime", "Evergreen Standalone Installer"]) {
    check(dialog.text.includes(phrase), `the message does not name the ${phrase}: ${dialog.text}`);
  }
  check(!/https?:|www\./i.test(dialog.text), `the message holds a link: ${dialog.text}`);
  closeDialog(app.pid);
  const code = await Promise.race([app.exit, new Promise((resolve) => setTimeout(() => resolve("still running"), 10000))]);
  check(code === 1, `the app did not exit with code 1 after the message (exit: ${code})`);
}

function installedRuntime() {
  for (const base of [process.env["ProgramFiles(x86)"], process.env.ProgramFiles, process.env.LOCALAPPDATA].filter(Boolean)) {
    const root = path.join(base, "Microsoft", "EdgeWebView", "Application");
    const version = fs.existsSync(root) && fs.readdirSync(root).find((name) => fs.existsSync(path.join(root, name, "EBWebView", "x64")));
    if (version) return path.join(root, version);
  }
  throw new Error("no installed WebView2 runtime to copy the damaged one from");
}

export default async function missingWebview2(ctx) {
  if (ctx.platform !== "windows") throw new Skip("WebView2 is the Windows web view");
  const absent = path.join(ctx.work, "absent");
  fs.mkdirSync(absent);
  await refusal(ctx, absent, "WebView2 Runtime missing");

  const damaged = path.join(ctx.work, "damaged");
  const runtime = installedRuntime();
  fs.cpSync(path.join(runtime, "EBWebView", "x64"), path.join(damaged, "EBWebView", "x64"), { recursive: true });
  fs.copyFileSync(path.join(runtime, "msedgewebview2.exe"), path.join(damaged, "msedgewebview2.exe"));
  await refusal(ctx, damaged, "WebView2 Runtime did not start");
}
