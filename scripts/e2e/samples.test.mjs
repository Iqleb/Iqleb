import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { decodePng } from "./png.mjs";
import { pdfPictures, withExif, writeDeck, writePng, writeTiff } from "./samples.mjs";

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "iqleb-samples-"));
after(() => fs.rmSync(dir, { recursive: true, force: true }));

test("a written PNG has the size, the colour and the alpha it was given", () => {
  const file = path.join(dir, "picture.png");
  writePng(file, 3, 2, [10, 20, 30, 128]);
  const { width, height, channels, pixels } = decodePng(fs.readFileSync(file));
  assert.deepEqual([width, height, channels], [3, 2, 4]);
  assert.deepEqual([...pixels], Array(6).fill([10, 20, 30, 128]).flat());
});

test("a written TIFF chains one directory per page, each with its own size", () => {
  const file = path.join(dir, "pages.tif");
  writeTiff(file, [[3, 2], [5, 4]]);
  const bytes = fs.readFileSync(file);
  const sizes = [];
  for (let at = bytes.readUInt32LE(4); at; at = bytes.readUInt32LE(at + 2 + bytes.readUInt16LE(at) * 12)) sizes.push([bytes.readUInt32LE(at + 10), bytes.readUInt32LE(at + 22)]);
  assert.deepEqual(sizes, [[3, 2], [5, 4]]);
});

test("a written deck holds the number of slides it was given", () => {
  const file = path.join(dir, "deck.fodp");
  writeDeck(file, 3);
  assert.deepEqual(fs.readFileSync(file, "utf8").match(/<text:p>[^<]+/g), ["<text:p>Slide 1", "<text:p>Slide 2", "<text:p>Slide 3"]);
});

test("the pictures of a PDF are read with their page and their place on it", () => {
  const file = path.join(dir, "pages.pdf");
  fs.writeFileSync(file, "<< /Type /Pages /Count 1 >> << /Type /Page /Parent 1 0 R /MediaBox [0 0 595.5 842] >> stream q 481.4 0 0 728.1 56.9 -3 cm /Im0 Do Q endstream");
  assert.deepEqual(pdfPictures(file), [{ pageWidth: 595.5, pageHeight: 842, width: 481.4, height: 728.1, left: 56.9, bottom: -3 }]);
});

test("the picture details stand in a segment of their own behind the start of the JPG", () => {
  const jpeg = Buffer.from([0xff, 0xd8, 0xff, 0xdb, 0, 2]);
  const made = withExif(jpeg);
  assert.equal(made.toString("latin1", 6, 12), "Exif\0\0");
  assert.deepEqual([made.readUInt16BE(2), made.readUInt16BE(made.readUInt16BE(4) + 4)], [0xffe1, 0xffdb]);
  assert.deepEqual(Buffer.concat([made.subarray(0, 2), made.subarray(-4)]), jpeg);
});
