import fs from "node:fs";
import path from "node:path";
import { decodePng } from "../png.mjs";
import { withExif, writePng } from "../samples.mjs";
import { check, choose, chooseTarget, clickNamed, closeWindow, convert, convertWithCli, english, face, same, shows, waitFace } from "../steps.mjs";

const LOSSES = [
  { name: "labelled.dta", target: "xlsx", after: [/^loss 2 columns lost their labels$/] },
  { name: "labelled.dta", target: "parquet", after: [] },
  { name: "dates.dta", target: "xlsx", after: [] },
  { name: "details.jpg", target: "png", after: [/^note Picture details \(EXIF\) were left out$/] },
  { name: "clear.png", target: "jpg", before: [/^loss Transparency becomes white$/], after: [/^loss Transparency was written as white$/] },
  { name: "solid.png", target: "jpg", before: [], after: [] },
  { name: "partly.png", target: "gif", after: [/^loss Part.* over white$/] },
];

async function says(driver, title, expected, when) {
  const said = await driver.evaluate((selector) => [...document.querySelectorAll(selector)].map((element) => `${element.closest("[data-tone]").dataset.tone} ${element.innerText}`), title);
  check(said.length === expected.length && said.every((line, i) => expected[i].test(line)), `${when} the bar says ${JSON.stringify(said)}, not ${expected.join(" and ") || "nothing"}`);
}

export default async function messages(ctx) {
  const inWork = (name) => path.join(ctx.work, name);
  const read = (name) => fs.readFileSync(inWork(name));
  const configDir = english(ctx);
  const open = (name) => ctx.launch({ files: [inWork(name)], configDir });

  for (const [name, alpha] of [["clear.png", 0], ["solid.png", 255], ["partly.png", 128]]) writePng(inWork(name), 40, 30, [31, 111, 139, alpha]);
  convertWithCli(ctx, inWork("solid.png"), "--to", "jpg", "-o", inWork("plain.jpg"));
  fs.writeFileSync(inWork("details.jpg"), withExif(read("plain.jpg")));
  fs.copyFileSync(path.join(ctx.root, "core", "tests", "fixtures", "stata", "labelled_118_le.dta"), inWork("labelled.dta"));
  fs.copyFileSync(path.join(ctx.root, "core", "tests", "fixtures", "stata", "dates_118_le.dta"), inWork("dates.dta"));

  for (const { name, target, before, after } of LOSSES) {
    const app = await open(name);
    await waitFace(app.driver, "ready");
    await chooseTarget(app.driver, target);
    if (before) {
      await says(app.driver, ".ntoken__title", before, `${name} to ${target}: before Convert`);
      await ctx.shot(app, `before-${path.parse(name).name}`);
    }
    await convert(app.driver);
    await waitFace(app.driver, "done", 60000);
    await says(app.driver, ".nline__title", after, `${name} to ${target}: after Convert`);
    const early = await app.driver.evaluate(() =>
      [...document.querySelectorAll(".nline__text")].filter((text) => {
        const free = text.parentElement.clientWidth - [...text.parentElement.children].reduce((sum, part) => sum + part.offsetWidth, 0);
        return text.offsetHeight > 28 && free > 60;
      }).length,
    );
    check(early === 0, `${name} to ${target}: the line in the bar breaks although it has room`);
    if (after.length) await ctx.shot(app, `after-${path.parse(name).name}`);
    await closeWindow(app, { click: false });
  }
  convertWithCli(ctx, inWork("labelled.parquet"), "--to", "arrow", "-o", inWork("labels.arrow"));
  check(read("labels.arrow").includes("female"), "labelled.parquet lost the labels and the bar did not say so");
  convertWithCli(ctx, inWork("clear.jpg"), "--to", "png", "-o", inWork("white.png"));
  check(decodePng(read("white.png")).pixels.every((value) => value === 255), "clear.jpg is not white where clear.png is transparent");
  check(!read("details.png").includes("eXIf"), "details.png holds the picture details that the bar says were left out");

  fs.writeFileSync(inWork("photo.heic"), "\0\0\0\x18ftypheic");
  fs.writeFileSync(inWork("broken.json"), '[{"id": 1},\n {"id": 2 "name": "two"}]');
  for (const [name, selector, words] of [["photo.heic", '.refusal[data-reason="patent"]', "Iqleb doesn’t convert HEIC"], ["broken.json", '.error [role="alert"]', "line 2, col 11"]]) {
    const app = await open(name);
    await shows(app.driver, selector, words);
    await ctx.shot(app, path.parse(name).name);
    await closeWindow(app, { click: false });
  }

  fs.writeFileSync(inWork("polish.csv"), Buffer.from("imie,miasto\n£ucja,£ód\x9f\nPawe³,Gdañsk\n", "latin1"));
  fs.writeFileSync(inWork("hungarian.csv"), Buffer.from("nev,varos\nErdõs,Gyõr\nÁrvíz,Pécs\n", "latin1"));
  const readings = {
    polish: {
      rows: [{ imie: "Łucja", miasto: "Łódź" }, { imie: "Paweł", miasto: "Gdańsk" }],
      async choose(driver) {
        await shows(driver, face("failed"), "encoding other than UTF-8");
        await shows(driver, '.inspect__settings [data-setting="encoding"]', "Text encoding");
        check(await choose(driver, '.inspect__settings [data-setting="encoding"] select', "windows-1250"), "Windows-1250 is not among the text encodings");
      },
    },
    hungarian: {
      rows: [{ nev: "Erdős", varos: "Győr" }, { nev: "Árvíz", varos: "Pécs" }],
      async choose(driver) {
        await clickNamed(driver, ".ntoken", "Before you convert: Windows-1252 or Windows-1250?");
        await clickNamed(driver, ".npop button", "Read as Windows-1250");
      },
    },
  };
  for (const [name, { rows, choose: pick }] of Object.entries(readings)) {
    const app = await open(`${name}.csv`);
    await pick(app.driver);
    await shows(app.driver, ".data tbody", Object.values(rows[0])[0]);
    await chooseTarget(app.driver, "json");
    await ctx.shot(app, name);
    await convert(app.driver);
    await waitFace(app.driver, "done", 60000);
    same(JSON.parse(read(`${name}.json`)), rows, `rows of ${name}.json read as Windows-1250`);
    await closeWindow(app, { click: false });
  }
}
