import assert from "node:assert/strict";
import { test } from "node:test";
import zlib from "node:zlib";
import { blankReason, decodePng, pixelStats } from "./png.mjs";

function chunk(type, body) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(body.length);
  return Buffer.concat([length, Buffer.from(type, "latin1"), body, Buffer.alloc(4)]);
}

function png(width, height, channels, rows, filter = 0) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = { 3: 2, 4: 6 }[channels];
  const raw = Buffer.concat(rows.map((row) => Buffer.from([filter, ...row])));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", zlib.deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const solid = (value) => png(2, 2, 4, [[value, value, value, 255, value, value, value, 255], [value, value, value, 255, value, value, value, 255]]);

test("an RGBA PNG decodes to its pixels", () => {
  const image = decodePng(png(2, 1, 4, [[1, 2, 3, 255, 4, 5, 6, 255]]));
  assert.deepEqual([image.width, image.height, image.channels], [2, 1, 4]);
  assert.deepEqual([...image.pixels], [1, 2, 3, 255, 4, 5, 6, 255]);
});

test("the Sub and Up filters are undone", () => {
  const sub = decodePng(png(2, 1, 3, [[10, 10, 10, 5, 5, 5]], 1));
  assert.deepEqual([...sub.pixels], [10, 10, 10, 15, 15, 15]);
  const up = decodePng(png(1, 2, 3, [[7, 7, 7], [1, 2, 3]], 2));
  assert.deepEqual([...up.pixels], [7, 7, 7, 8, 9, 10]);
});

test("the Paeth filter predicts from the left, upper or upper-left pixel", () => {
  const image = decodePng(png(2, 2, 3, [[15, 15, 15, 5, 5, 5], [251, 251, 251, 1, 1, 1]], 4));
  assert.deepEqual([...image.pixels], [15, 15, 15, 20, 20, 20, 10, 10, 10, 16, 16, 16]);
});

test("the mean and spread ignore the alpha channel", () => {
  const stats = pixelStats(decodePng(png(2, 1, 4, [[0, 0, 0, 0, 255, 255, 255, 0]])));
  assert.equal(stats.mean, 127.5);
  assert.equal(stats.stdev, 127.5);
});

test("a single-colour screenshot is blank and a drawn one is not", () => {
  assert.match(blankReason(solid(255)), /blank: every pixel is about 255\.0/);
  assert.match(blankReason(solid(0)), /blank: every pixel is about 0\.0/);
  assert.equal(blankReason(png(2, 1, 3, [[250, 250, 250, 20, 20, 20]])), null);
});

test("a file that is not a PNG is refused", () => {
  assert.throws(() => decodePng(Buffer.from("not a png at all")), /not a PNG file/);
});
