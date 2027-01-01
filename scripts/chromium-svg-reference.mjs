import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");

const [outDir, ...jobs] = process.argv.slice(2);
if (!outDir || jobs.length === 0 || jobs.some((job) => ![3, 4].includes(job.split(":").length))) {
  console.error("usage: node scripts/chromium-svg-reference.mjs <out-dir> <file.svg:width:height[:scale]>...");
  process.exit(2);
}

const browser = await chromium.launch();
try {
  for (const job of jobs) {
    const [file, width, height, scale = "1"] = job.split(":");
    const svg = fs.readFileSync(file);
    const page = await browser.newPage({
      viewport: { width: Number(width), height: Number(height) },
      deviceScaleFactor: Number(scale),
    });
    const source = `data:image/svg+xml;base64,${svg.toString("base64")}`;
    await page.setContent(
      `<!doctype html><body style="margin:0;background:transparent"><img id="p" src="${source}" style="display:block;width:${width}px;height:${height}px"></body>`,
    );
    await page.waitForFunction(() => document.getElementById("p").complete);
    const suffix = scale === "1" ? "" : `@${scale}x`;
    const target = path.join(outDir, `${path.basename(file, ".svg")}${suffix}.png`);
    await page.screenshot({ path: target, omitBackground: true, clip: { x: 0, y: 0, width: Number(width), height: Number(height) } });
    await page.close();
  }
} finally {
  await browser.close();
}
