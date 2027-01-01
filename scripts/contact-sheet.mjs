#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";
import { fileURLToPath } from "node:url";
import { statesIn } from "./gui-smoke-shots.mjs";

export const MAPPING = "docs/design/contact-sheet.md";
const USAGE = `usage: node scripts/contact-sheet.mjs --app <dir> --canvas <dir> --out <dir> [--map <file>]`;
const WIDTHS = [560, 1024, 1280];
const PICTURE = /^(.+)-(\d+)x\d+(?:-(light|dark))?\.png$/;
const LEFT_OUT = /^\[left out\]\(canvas-items-left-out\.md(#[\w-]+)?\)$/;

export function readMapping(markdown) {
  const states = new Map();
  const leftOut = new Set();
  for (const line of markdown.split(/\r?\n/)) {
    if (!line.startsWith("| `")) continue;
    const [names, first, ...rest] = line.split("|").slice(1, -1).map((cell) => cell.trim());
    const boards = rest.map((cell) => (LEFT_OUT.test(cell) ? null : cell.replaceAll("`", "")));
    for (const name of statesIn(names)) {
      if (boards.length) states.set(name, { screen: first, boards });
      else if (LEFT_OUT.test(first)) leftOut.add(name);
    }
  }
  return { states, leftOut };
}

function readPictures(dir) {
  return fs.readdirSync(dir).sort().flatMap((file) => {
    const match = PICTURE.exec(file);
    if (!match) return [];
    const head = fs.readFileSync(path.join(dir, file)).subarray(0, 24);
    if (head.length < 24 || head.toString("latin1", 1, 4) !== "PNG") throw new Error(`${file} is not a PNG`);
    return [{ file, name: match[1], width: Number(match[2]), scheme: match[3] ?? "light", size: `${head.readUInt32BE(16)} × ${head.readUInt32BE(20)} px` }];
  });
}

function pairPictures(app, canvas, { states, leftOut }) {
  const pairs = [];
  const loose = app.filter(({ name }) => !states.has(name)).map(({ file, name }) => `${file}: no row for the state ${name}`);
  for (const [state, { screen, boards }] of states) {
    for (const shot of app.filter(({ name }) => name === state)) {
      const title = boards[Math.max(0, WIDTHS.findLastIndex((width) => width <= shot.width))];
      if (title === null) continue;
      const board = canvas.find(({ name, scheme }) => name === title && scheme === shot.scheme);
      if (board) pairs.push({ screen, app: shot, canvas: board });
      else loose.push(`${shot.file}: no ${shot.scheme} capture of the artboard ${title}`);
    }
  }
  const drawn = new Set([...states.values()].flatMap(({ boards }) => boards).concat(...leftOut));
  for (const { file, name } of canvas) if (!drawn.has(name)) loose.push(`${file}: no state shows the artboard ${name}`);
  return { pairs, loose };
}

const text = (value) => value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll('"', "&quot;");
const cell = (dir, picture) => `<td><img src="${dir}/${encodeURIComponent(picture.file)}" alt="" loading="lazy"><p>${text(picture.file)}<br>${picture.size}</p></td>`;

function sheetPage({ pairs, loose }) {
  const screens = [...new Set(pairs.map((pair) => pair.screen))];
  return `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Iqleb contact sheet</title>
<style>
body { font: 14px/1.4 system-ui, sans-serif; margin: 24px; }
table { border-collapse: collapse; width: 100%; table-layout: fixed; }
td, th { border: 1px solid #999; padding: 8px; text-align: start; vertical-align: top; }
img { max-width: 100%; }
</style>
<h1>Iqleb contact sheet</h1>
<p>${pairs.length} pairs, ${loose.length} without a partner.</p>
${loose.length ? `<h2>Without a partner</h2>\n<ul>\n${loose.map((line) => `<li>${text(line)}</li>`).join("\n")}\n</ul>` : ""}
${screens.map((screen) => `<h2>${text(screen)}</h2>
<table>
<thead><tr><th>Canvas</th><th>App</th></tr></thead>
<tbody>
${pairs.filter((pair) => pair.screen === screen).map((pair) => `<tr>${cell("canvas", pair.canvas)}${cell("app", pair.app)}</tr>`).join("\n")}
</tbody>
</table>`).join("\n")}
</html>
`;
}

function writeSheet({ app, canvas, out, map }) {
  const result = pairPictures(readPictures(app), readPictures(canvas), readMapping(fs.readFileSync(map, "utf8")));
  for (const [side, dir] of [["app", app], ["canvas", canvas]]) {
    fs.mkdirSync(path.join(out, side), { recursive: true });
    for (const pair of result.pairs) fs.copyFileSync(path.join(dir, pair[side].file), path.join(out, side, pair[side].file));
  }
  fs.writeFileSync(path.join(out, "index.html"), sheetPage(result));
  return result;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const option = { type: "string" };
  const { values } = parseArgs({ options: { app: option, canvas: option, out: option, map: { ...option, default: MAPPING } } });
  if (!values.app || !values.canvas || !values.out) {
    console.error(USAGE);
    process.exit(2);
  }
  const { pairs, loose } = writeSheet(values);
  loose.forEach((line) => console.error(line));
  console.log(`${pairs.length} pairs, ${loose.length} without a partner: ${path.join(values.out, "index.html")}`);
  process.exitCode = loose.length || !pairs.length ? 1 : 0;
}
