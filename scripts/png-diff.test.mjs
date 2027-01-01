import assert from "node:assert/strict";
import { test } from "node:test";
import zlib from "node:zlib";
import { decodePng, diffPng, encodePng } from "./png-diff.mjs";

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function chunk(type, body) {
  const out = Buffer.alloc(body.length + 12);
  out.writeUInt32BE(body.length, 0);
  out.write(type, 4, "latin1");
  body.copy(out, 8);
  out.writeUInt32BE(zlib.crc32(out.subarray(4, 8 + body.length)), 8 + body.length);
  return out;
}

function paeth(a, b, c) {
  const p = a + b - c;
  const [pa, pb, pc] = [a, b, c].map((v) => Math.abs(p - v));
  if (pa <= pb && pa <= pc) return a;
  return pb <= pc ? b : c;
}

function filterRow(type, row, prev, bpp) {
  return Buffer.from(row.map((v, i) => {
    const left = i >= bpp ? row[i - bpp] : 0;
    const up = prev ? prev[i] : 0;
    const upLeft = prev && i >= bpp ? prev[i - bpp] : 0;
    const predicted = [0, left, up, (left + up) >> 1, paeth(left, up, upLeft)][type];
    return (v - predicted) & 0xff;
  }));
}

function handBuiltPng({ width, height, colorType, bitDepth = 8, interlace = 0, pixels, filters }) {
  const bpp = colorType === 6 ? 4 : 3;
  const stride = width * bpp;
  const rows = [];
  for (let y = 0; y < height; y++) {
    const row = pixels.subarray(y * stride, (y + 1) * stride);
    const prev = y > 0 ? pixels.subarray((y - 1) * stride, y * stride) : null;
    const type = filters[y % filters.length];
    rows.push(Buffer.from([type]), filterRow(type, row, prev, bpp));
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = bitDepth;
  header[9] = colorType;
  header[12] = interlace;
  return Buffer.concat([
    SIGNATURE,
    chunk("IHDR", header),
    chunk("IDAT", zlib.deflateSync(Buffer.concat(rows))),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

function gradient(width, height, channels) {
  const out = Buffer.alloc(width * height * channels);
  for (let i = 0; i < out.length; i++) out[i] = (i * 7 + (i >> 3) * 3) & 0xff;
  return out;
}

function solid(width, height, [r, g, b, a]) {
  const data = Buffer.alloc(width * height * 4);
  for (let i = 0; i < width * height; i++) data.set([r, g, b, a], i * 4);
  return { width, height, data };
}

test("every filter type decodes RGBA back to the original pixels", () => {
  const pixels = gradient(6, 5, 4);
  const png = handBuiltPng({ width: 6, height: 5, colorType: 6, pixels, filters: [0, 1, 2, 3, 4] });
  const decoded = decodePng(png);
  assert.equal(decoded.width, 6);
  assert.equal(decoded.height, 5);
  assert.deepEqual(decoded.data, pixels);
});

test("RGB decodes with an opaque alpha channel", () => {
  const pixels = gradient(5, 5, 3);
  const png = handBuiltPng({ width: 5, height: 5, colorType: 2, pixels, filters: [4, 3, 2, 1, 0] });
  const { data } = decodePng(png);
  for (let i = 0; i < 25; i++) {
    assert.deepEqual([...data.subarray(i * 4, i * 4 + 4)], [...pixels.subarray(i * 3, i * 3 + 3), 255]);
  }
});

test("interlaced PNGs are rejected with a clear error", () => {
  const png = handBuiltPng({
    width: 2, height: 2, colorType: 6, interlace: 1, pixels: gradient(2, 2, 4), filters: [0],
  });
  assert.throws(() => decodePng(png), /interlaced/);
});

test("other colour types and bit depths are rejected with a clear error", () => {
  const sixteen = handBuiltPng({
    width: 2, height: 2, colorType: 6, bitDepth: 16, pixels: gradient(2, 2, 4), filters: [0],
  });
  assert.throws(() => decodePng(sixteen), /only 8-bit RGB and RGBA/);
  const grey = handBuiltPng({
    width: 2, height: 2, colorType: 6, pixels: gradient(2, 2, 4), filters: [0],
  });
  grey[25] = 0;
  grey.writeUInt32BE(zlib.crc32(grey.subarray(12, 29)), 29);
  assert.throws(() => decodePng(grey), /only 8-bit RGB and RGBA/);
});

test("non-PNG input is rejected", () => {
  assert.throws(() => decodePng(Buffer.from("not a png at all")), /bad signature/);
});

test("encode then decode round-trips", () => {
  const image = { width: 7, height: 4, data: gradient(7, 4, 4) };
  const decoded = decodePng(encodePng(image));
  assert.equal(decoded.width, 7);
  assert.equal(decoded.height, 4);
  assert.deepEqual(decoded.data, image.data);
});

test("identical images pass with no changed pixels", () => {
  const image = solid(40, 30, [20, 120, 80, 255]);
  const result = diffPng(image, solid(40, 30, [20, 120, 80, 255]));
  assert.equal(result.ok, true);
  assert.equal(result.changed, 0);
  assert.equal(result.reason, null);
});

test("one changed pixel stays under the default ratio", () => {
  const baseline = solid(100, 100, [20, 120, 80, 255]);
  const actual = solid(100, 100, [20, 120, 80, 255]);
  actual.data.set([255, 0, 0, 255], 4 * 55);
  const result = diffPng(baseline, actual);
  assert.equal(result.ok, true);
  assert.equal(result.changed, 1);
});

test("a per-channel shift within tolerance is not a change", () => {
  const result = diffPng(solid(20, 20, [100, 100, 100, 255]), solid(20, 20, [108, 92, 100, 255]));
  assert.equal(result.ok, true);
  assert.equal(result.changed, 0);
  const past = diffPng(solid(20, 20, [100, 100, 100, 255]), solid(20, 20, [109, 100, 100, 255]));
  assert.equal(past.ok, false);
});

test("a colour shift across the image fails and draws every changed pixel red", () => {
  const result = diffPng(solid(30, 30, [20, 120, 80, 255]), solid(30, 30, [60, 160, 120, 255]));
  assert.equal(result.ok, false);
  assert.equal(result.changed, 900);
  assert.match(result.reason, /900 of 900 pixels changed/);
  assert.deepEqual([...result.diff.data.subarray(0, 4)], [255, 0, 0, 255]);
});

test("the tolerance and ratio options are honoured", () => {
  const baseline = solid(10, 10, [20, 120, 80, 255]);
  const actual = solid(10, 10, [60, 120, 80, 255]);
  assert.equal(diffPng(baseline, actual, { tolerance: 50 }).ok, true);
  assert.equal(diffPng(baseline, actual, { maxRatio: 1 }).ok, true);
  assert.equal(diffPng(baseline, actual).ok, false);
});

test("a size mismatch fails without a diff image", () => {
  const result = diffPng(solid(10, 10, [0, 0, 0, 255]), solid(10, 11, [0, 0, 0, 255]));
  assert.equal(result.ok, false);
  assert.match(result.reason, /size mismatch: baseline 10x10, actual 10x11/);
  assert.equal(result.diff, null);
});

test("one RGBA pixel has the standard header and end checksums", () => {
  const png = encodePng(solid(1, 1, [1, 2, 3, 255]));
  assert.equal(png.readUInt32BE(29), 0x1f15c489);
  assert.equal(png.readUInt32BE(png.length - 4), 0xae426082);
});

test("a changed compressed byte fails the IDAT checksum before inflation", () => {
  const png = encodePng(solid(1, 1, [1, 2, 3, 255]));
  png[41] ^= 1;
  assert.throws(() => decodePng(png), /bad CRC in chunk IDAT/);
});
