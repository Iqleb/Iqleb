import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { MAPPING, readMapping } from "./contact-sheet.mjs";
import { SHOT_STATES } from "./gui-smoke-shots.mjs";
import { encodePng } from "./png-diff.mjs";

const SCRIPT = fileURLToPath(new URL("./contact-sheet.mjs", import.meta.url));
const png = (width, height) => encodePng({ width, height, data: Buffer.alloc(width * height * 4, 0xff) });
const LEFT_OUT = "[left out](canvas-items-left-out.md)";
const ROWS = ["| `idle`, `menu` | Start | `Main` | `Main` | `Main` |", "| `done` (also `-ar`) | Done | `Flow-Done` | `Flow-Done` | `Flow-Done` |"];

function sheet(t, { app, canvas, rows = ROWS }) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "contact-sheet-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  for (const [dir, files] of [["app", app], ["canvas", canvas]]) {
    fs.mkdirSync(path.join(root, dir));
    for (const file of files) fs.writeFileSync(path.join(root, dir, file), png(4, 3));
  }
  fs.writeFileSync(path.join(root, "map.md"), ["| State | Screen | 560 px | 1024 px | 1280 px |", "|---|---|---|---|---|", ...rows].join("\n"));
  const out = path.join(root, "out");
  const run = spawnSync(process.execPath, [SCRIPT, ...["app", "canvas", "out"].flatMap((name) => [`--${name}`, path.join(root, name)]), "--map", path.join(root, "map.md")], { encoding: "utf8" });
  return { code: run.status, errors: run.stderr, page: fs.readFileSync(path.join(out, "index.html"), "utf8"), out };
}

const APP = ["idle-560x480-light.png", "idle-560x480-dark.png", "done-ar-1024x640-light.png"];
const CANVAS = ["Main-1024x640-light.png", "Main-1024x640-dark.png", "Flow-Done-1024x640-light.png"];

test("pairs each picture with the artboard of its state and scheme, one row per pair", (t) => {
  const { code, errors, page, out } = sheet(t, { app: APP, canvas: CANVAS });
  assert.equal(errors, "");
  assert.equal(code, 0);
  assert.equal(page.match(/<tr><td>/g).length, APP.length);
  for (const [canvas, app] of [[CANVAS[0], APP[0]], [CANVAS[1], APP[1]], [CANVAS[2], APP[2]]]) {
    const row = page.split("\n").find((line) => line.includes(app));
    assert.ok(row.includes(`src="canvas/${canvas}"`) && row.includes(`src="app/${app}"`), row);
    assert.ok(row.includes("4 × 3 px"), row);
    assert.ok(fs.existsSync(path.join(out, "canvas", canvas)) && fs.existsSync(path.join(out, "app", app)));
  }
  assert.ok(page.indexOf("<h2>Start</h2>") > 0 && page.indexOf("<h2>Start</h2>") < page.indexOf("<h2>Done</h2>"));
});

test("a picture goes with the widest column it fills, and one without a theme in its name is light", (t) => {
  const { code, errors, page } = sheet(t, {
    app: ["idle-320x480-light.png", "idle-640x400-light.png", "idle-1024x640.png", "idle-1440x900-light.png"],
    canvas: ["Small-560x480-light.png", "Main-1024x640-light.png", "Wide-1280x800-light.png"],
    rows: ["| `idle` | Start | `Small` | `Main` | `Wide` |"],
  });
  assert.equal(errors, "");
  assert.equal(code, 0);
  for (const [app, canvas] of [["idle-320x480", "Small"], ["idle-640x400", "Small"], ["idle-1024x640", "Main"], ["idle-1440x900", "Wide"]]) {
    assert.ok(page.split("\n").find((line) => line.includes(app)).includes(`canvas/${canvas}-`), app);
  }
});

test("the page needs no script and no network", (t) => {
  const { page } = sheet(t, { app: APP, canvas: CANVAS });
  assert.doesNotMatch(page, /http|<script/i);
});

test("a state without an artboard and an artboard without a state are named at the top and fail the run", (t) => {
  const { code, errors, page } = sheet(t, { app: [...APP, "about-560x480-light.png"], canvas: [...CANVAS, "Glow-1024x640-light.png"] });
  assert.equal(code, 1);
  for (const file of ["about-560x480-light.png", "Glow-1024x640-light.png"]) {
    assert.ok(errors.includes(file), errors);
    assert.ok(page.indexOf(file) > 0 && page.indexOf(file) < page.indexOf("<table>"), file);
  }
});

test("an artboard without a capture in the picture's scheme fails the run", (t) => {
  const { code, errors } = sheet(t, { app: APP, canvas: CANVAS.filter((file) => !file.endsWith("dark.png")) });
  assert.equal(code, 1);
  assert.match(errors, /idle-560x480-dark\.png: no dark capture of the artboard Main/);
});

test("both pass once the mapping marks them left out", (t) => {
  const { code, errors, page } = sheet(t, {
    app: [...APP, "about-560x480-light.png"],
    canvas: [...CANVAS, "Glow-1024x640-light.png"],
    rows: [...ROWS, `| \`about\`, \`help\` | Help | ${LEFT_OUT} | ${LEFT_OUT} | ${LEFT_OUT} |`, "", "| Artboard | Mark |", "|---|---|", `| \`Glow\`, \`Motion\` | ${LEFT_OUT} |`],
  });
  assert.equal(errors, "");
  assert.equal(code, 0);
  assert.doesNotMatch(page, /about-|Glow-/);
});

test("the mapping has a row for each state gui-smoke captures, and none for a state that is gone", () => {
  const read = (file) => fs.readFileSync(new URL(`../${file}`, import.meta.url), "utf8");
  const { states } = readMapping(read(MAPPING));
  assert.deepEqual([...states.keys()].sort(), [...SHOT_STATES].sort());
  const written = [...read("scripts/gui-smoke.mjs").matchAll(/\bshot\("([\w-]+)"/g)].map(([, name]) => name);
  assert.ok(written.length > 0);
  assert.deepEqual(written.filter((name) => !states.has(name)), []);
});

test("folders without pictures fail the run", (t) => {
  assert.equal(sheet(t, { app: ["notes.txt"], canvas: [] }).code, 1);
});
