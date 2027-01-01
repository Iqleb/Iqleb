import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const BROWSER_RELS = [
  "chrome-linux64/chrome",
  "chrome-linux/chrome",
  "chrome-linux/headless_shell",
  "chrome",
];
const SYSTEM_BROWSERS = [
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
  "/usr/bin/google-chrome",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
];

export function findChrome(
  env = process.env,
  roots = [env.PLAYWRIGHT_BROWSERS_PATH, "/opt/pw-browsers"],
  system = SYSTEM_BROWSERS,
) {
  if (env.CHROME && fs.existsSync(env.CHROME)) return env.CHROME;
  for (const root of roots.filter((r) => r && fs.existsSync(r))) {
    for (const entry of fs.readdirSync(root)) {
      const direct = path.join(root, entry);
      if (entry === "chromium" && fs.statSync(direct).isFile()) return direct;
      for (const rel of BROWSER_RELS) {
        const candidate = path.join(direct, rel);
        if (fs.existsSync(candidate)) return candidate;
      }
    }
  }
  return system.find((p) => fs.existsSync(p)) ?? null;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const found = findChrome();
  if (found) console.log(found);
  process.exit(found ? 0 : 1);
}
