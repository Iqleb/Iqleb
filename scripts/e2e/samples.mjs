import fs from "node:fs";
import zlib from "node:zlib";

const PNG_SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

function pngChunk(type, data) {
  const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
  const frame = Buffer.alloc(8);
  frame.writeUInt32BE(data.length, 0);
  frame.writeUInt32BE(zlib.crc32(body), 4);
  return Buffer.concat([frame.subarray(0, 4), body, frame.subarray(4)]);
}

export function writePng(file, width, height, [red, green, blue, alpha = 255]) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 6, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(width * 4, Buffer.from([red, green, blue, alpha]))]);
  const pixels = zlib.deflateSync(Buffer.concat(Array(height).fill(row)));
  fs.writeFileSync(file, Buffer.concat([PNG_SIGNATURE, pngChunk("IHDR", header), pngChunk("IDAT", pixels), pngChunk("IEND", Buffer.alloc(0))]));
}

export function writeTiff(file, sizes, dpi = 150) {
  const pixels = Buffer.alloc(2 * Math.ceil(Math.max(...sizes.map(([width, height]) => width * height)) / 2), 128);
  const head = Buffer.from("II*\0".padEnd(16, "\0"), "latin1");
  const [resolution, strip, first] = [8, head.length, head.length + pixels.length];
  head.writeUInt32LE(first, 4);
  head.writeUInt32LE(dpi, resolution);
  head.writeUInt32LE(1, resolution + 4);
  const pages = sizes.map(([width, height], page) => {
    const fields = [
      [256, 4, width],
      [257, 4, height],
      [258, 3, 8],
      [259, 3, 1],
      [262, 3, 1],
      [273, 4, strip],
      [277, 3, 1],
      [278, 4, height],
      [279, 4, width * height],
      [282, 5, resolution],
      [283, 5, resolution],
      [296, 3, 2],
    ];
    const directory = Buffer.alloc(2 + fields.length * 12 + 4);
    directory.writeUInt16LE(fields.length, 0);
    for (const [i, [tag, type, value]] of fields.entries()) {
      directory.writeUInt16LE(tag, 2 + i * 12);
      directory.writeUInt16LE(type, 4 + i * 12);
      directory.writeUInt32LE(1, 6 + i * 12);
      directory.writeUInt32LE(value, 10 + i * 12);
    }
    if (page < sizes.length - 1) directory.writeUInt32LE(first + (page + 1) * directory.length, directory.length - 4);
    return directory;
  });
  fs.writeFileSync(file, Buffer.concat([head, pixels, ...pages]));
}

export function writeDeck(file, slides) {
  const spaces = Object.entries({ office: "office", draw: "drawing", text: "text", svg: "svg-compatible" }).map(([prefix, name]) => `xmlns:${prefix}="urn:oasis:names:tc:opendocument:xmlns:${name}:1.0"`);
  const pages = Array.from({ length: slides }, (_, i) => `<draw:page draw:name="page${i + 1}"><draw:frame svg:x="2cm" svg:y="2cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p>Slide ${i + 1}</text:p></draw:text-box></draw:frame></draw:page>`);
  fs.writeFileSync(file, `<?xml version="1.0" encoding="UTF-8"?><office:document ${spaces.join(" ")} office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.presentation"><office:body><office:presentation>${pages.join("")}</office:presentation></office:body></office:document>`);
}

export function pdfPictures(file) {
  const text = fs.readFileSync(file, "latin1");
  const numbers = ([, list]) => list.trim().split(/\s+/).map(Number);
  const placed = [...text.matchAll(/q ([\d.\- ]+) cm \/Im0 Do Q/g)].map(numbers);
  return [...text.matchAll(/\/Type \/Page [^>]*?\/MediaBox \[([^\]]+)\]/g)].map(numbers).map(([, , pageWidth, pageHeight], page) => {
    const [width, , , height, left, bottom] = placed[page];
    return { pageWidth, pageHeight, width, height, left, bottom };
  });
}

export function withExif(jpeg) {
  const tiff = Buffer.alloc(26);
  tiff.write("II*\0", 0, "latin1");
  tiff.writeUInt32LE(8, 4);
  tiff.writeUInt16LE(1, 8);
  tiff.writeUInt16LE(0x010f, 10);
  tiff.writeUInt16LE(2, 12);
  tiff.writeUInt32LE(4, 14);
  tiff.write("e2e\0", 18, "latin1");
  const body = Buffer.concat([Buffer.from("Exif\0\0", "latin1"), tiff]);
  const head = Buffer.from([0xff, 0xe1, 0, 0]);
  head.writeUInt16BE(body.length + 2, 2);
  return Buffer.concat([jpeg.subarray(0, 2), head, body, jpeg.subarray(2)]);
}
