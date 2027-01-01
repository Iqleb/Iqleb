import zlib from "node:zlib";

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const CHANNELS = { 2: 3, 6: 4 };

export const DEFAULT_TOLERANCE = 8;
export const DEFAULT_MAX_RATIO = 0.002;

function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  return pb <= pc ? b : c;
}

export function decodePng(buf) {
  if (buf.length < SIGNATURE.length || !buf.subarray(0, 8).equals(SIGNATURE)) {
    throw new Error("not a PNG: bad signature");
  }
  let header = null;
  const idat = [];
  let sawEnd = false;
  for (let pos = 8; pos + 12 <= buf.length && !sawEnd;) {
    const length = buf.readUInt32BE(pos);
    const type = buf.toString("latin1", pos + 4, pos + 8);
    const end = pos + 8 + length;
    if (end + 4 > buf.length) throw new Error(`truncated PNG: chunk ${type} runs past the end`);
    const body = buf.subarray(pos + 8, end);
    if (buf.readUInt32BE(end) !== zlib.crc32(buf.subarray(pos + 4, end))) {
      throw new Error(`corrupt PNG: bad CRC in chunk ${type}`);
    }
    if (type === "IHDR") {
      header = {
        width: body.readUInt32BE(0),
        height: body.readUInt32BE(4),
        bitDepth: body[8],
        colorType: body[9],
        interlace: body[12],
      };
    } else if (type === "IDAT") idat.push(body);
    else if (type === "IEND") sawEnd = true;
    pos = end + 4;
  }
  if (!header) throw new Error("not a PNG: missing IHDR");
  if (!sawEnd) throw new Error("truncated PNG: missing IEND");
  if (header.interlace !== 0) {
    throw new Error("unsupported PNG: interlaced images are not supported");
  }
  const channels = CHANNELS[header.colorType];
  if (header.bitDepth !== 8 || !channels) {
    throw new Error(
      `unsupported PNG: only 8-bit RGB and RGBA are supported (bit depth ${header.bitDepth}, colour type ${header.colorType})`,
    );
  }
  const { width, height } = header;
  const stride = width * channels;
  const raw = zlib.inflateSync(Buffer.concat(idat));
  if (raw.length !== (stride + 1) * height) {
    throw new Error("corrupt PNG: decompressed size does not match the header");
  }
  const rows = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const src = y * (stride + 1) + 1;
    const dst = y * stride;
    for (let x = 0; x < stride; x++) {
      const left = x >= channels ? rows[dst + x - channels] : 0;
      const up = y > 0 ? rows[dst - stride + x] : 0;
      const upLeft = y > 0 && x >= channels ? rows[dst - stride + x - channels] : 0;
      let predicted;
      switch (filter) {
        case 0: predicted = 0; break;
        case 1: predicted = left; break;
        case 2: predicted = up; break;
        case 3: predicted = (left + up) >> 1; break;
        case 4: predicted = paeth(left, up, upLeft); break;
        default: throw new Error(`corrupt PNG: unknown filter type ${filter}`);
      }
      rows[dst + x] = (raw[src + x] + predicted) & 0xff;
    }
  }
  if (channels === 4) return { width, height, data: rows };
  const data = Buffer.alloc(width * height * 4, 0xff);
  for (let i = 0; i < width * height; i++) rows.copy(data, i * 4, i * 3, i * 3 + 3);
  return { width, height, data };
}

function chunk(type, body) {
  const out = Buffer.alloc(body.length + 12);
  out.writeUInt32BE(body.length, 0);
  out.write(type, 4, "latin1");
  body.copy(out, 8);
  out.writeUInt32BE(zlib.crc32(out.subarray(4, 8 + body.length)), 8 + body.length);
  return out;
}

export function encodePng({ width, height, data }) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = 6;
  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    Buffer.from(data.buffer, data.byteOffset + y * stride, stride).copy(raw, y * (stride + 1) + 1);
  }
  return Buffer.concat([
    SIGNATURE,
    chunk("IHDR", header),
    chunk("IDAT", zlib.deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

export function diffPng(baseline, actual, {
  tolerance = DEFAULT_TOLERANCE,
  maxRatio = DEFAULT_MAX_RATIO,
} = {}) {
  if (baseline.width !== actual.width || baseline.height !== actual.height) {
    return {
      ok: false,
      reason: `size mismatch: baseline ${baseline.width}x${baseline.height}, actual ${actual.width}x${actual.height}`,
      changed: null,
      total: null,
      ratio: null,
      diff: null,
    };
  }
  const total = baseline.width * baseline.height;
  const diffData = Buffer.alloc(total * 4);
  let changed = 0;
  for (let i = 0; i < total; i++) {
    const o = i * 4;
    let moved = false;
    for (let c = 0; c < 4; c++) {
      if (Math.abs(baseline.data[o + c] - actual.data[o + c]) > tolerance) moved = true;
    }
    if (moved) {
      changed++;
      diffData[o] = 255;
      diffData[o + 3] = 255;
    } else {
      const grey = Math.round((actual.data[o] + actual.data[o + 1] + actual.data[o + 2]) / 3 * 0.35 + 165);
      diffData[o] = diffData[o + 1] = diffData[o + 2] = grey;
      diffData[o + 3] = 255;
    }
  }
  const ratio = total === 0 ? 0 : changed / total;
  const ok = ratio <= maxRatio;
  return {
    ok,
    reason: ok ? null : `${changed} of ${total} pixels changed (${(ratio * 100).toFixed(3)}% > ${(maxRatio * 100).toFixed(3)}%)`,
    changed,
    total,
    ratio,
    diff: { width: baseline.width, height: baseline.height, data: diffData },
  };
}
