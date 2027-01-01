import { crc32 } from "node:zlib";

export function storedZip(parts) {
  const local = [];
  const central = [];
  let offset = 0;
  for (const [name, content] of parts) {
    const data = Buffer.from(content);
    const label = Buffer.from(name);
    const head = Buffer.alloc(30);
    head.writeUInt32LE(0x04034b50, 0);
    head.writeUInt16LE(20, 4);
    head.writeUInt32LE(crc32(data), 14);
    head.writeUInt32LE(data.length, 18);
    head.writeUInt32LE(data.length, 22);
    head.writeUInt16LE(label.length, 26);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0);
    entry.writeUInt16LE(20, 4);
    entry.writeUInt16LE(20, 6);
    entry.writeUInt32LE(crc32(data), 16);
    entry.writeUInt32LE(data.length, 20);
    entry.writeUInt32LE(data.length, 24);
    entry.writeUInt16LE(label.length, 28);
    entry.writeUInt32LE(offset, 42);
    local.push(head, label, data);
    central.push(entry, label);
    offset += 30 + label.length + data.length;
  }
  const directory = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(parts.length, 8);
  end.writeUInt16LE(parts.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...local, directory, end]);
}

const be = (bytes, write) => {
  const out = Buffer.alloc(bytes);
  write(out);
  return out;
};

export function msgpack(value) {
  if (value === null) return Buffer.from([0xc0]);
  if (typeof value === "boolean") return Buffer.from([value ? 0xc3 : 0xc2]);
  if (typeof value === "bigint") return Buffer.concat([Buffer.from([0xd3]), be(8, (b) => b.writeBigInt64BE(value))]);
  if (typeof value === "number") return Buffer.concat([Buffer.from([0xcb]), be(8, (b) => b.writeDoubleBE(value))]);
  if (typeof value === "string") {
    const text = Buffer.from(value);
    return Buffer.concat([Buffer.from([0xd9, text.length]), text]);
  }
  if (value instanceof Date) return Buffer.concat([Buffer.from([0xd6, 0xff]), be(4, (b) => b.writeUInt32BE(value.getTime() / 1000))]);
  if (Buffer.isBuffer(value)) return Buffer.concat([Buffer.from([0xc4, value.length]), value]);
  if (Array.isArray(value)) return Buffer.concat([Buffer.from([0x90 | value.length]), ...value.map(msgpack)]);
  const entries = Object.entries(value);
  return Buffer.concat([be(3, (b) => { b[0] = 0xde; b.writeUInt16BE(entries.length, 1); }), ...entries.flatMap(([k, v]) => [msgpack(k), msgpack(v)])]);
}

function cborHead(major, length) {
  if (length < 24) return Buffer.from([(major << 5) | length]);
  return Buffer.from([(major << 5) | 24, length]);
}

export function cbor(value) {
  if (value === null) return Buffer.from([0xf6]);
  if (typeof value === "boolean") return Buffer.from([value ? 0xf5 : 0xf4]);
  if (typeof value === "bigint") return Buffer.concat([Buffer.from([0x1b]), be(8, (b) => b.writeBigUInt64BE(value))]);
  if (typeof value === "number") return Buffer.concat([Buffer.from([0xfb]), be(8, (b) => b.writeDoubleBE(value))]);
  if (typeof value === "string") return Buffer.concat([cborHead(3, Buffer.byteLength(value)), Buffer.from(value)]);
  if (value instanceof Date) return Buffer.concat([Buffer.from([0xc0]), cbor(value.toISOString().replace(".000", ""))]);
  if (Buffer.isBuffer(value)) return Buffer.concat([cborHead(2, value.length), value]);
  if (Array.isArray(value)) return Buffer.concat([cborHead(4, value.length), ...value.map(cbor)]);
  const entries = Object.entries(value);
  return Buffer.concat([cborHead(5, entries.length), ...entries.flatMap(([k, v]) => [cbor(k), cbor(v)])]);
}

export function bson(document) {
  const parts = Object.entries(document).map(([key, value]) => {
    const name = Buffer.from(`${key}\0`);
    const element = (type, body) => Buffer.concat([Buffer.from([type]), name, body]);
    const int32 = (n) => be(4, (b) => b.writeInt32LE(n));
    if (value === null) return element(0x0a, Buffer.alloc(0));
    if (typeof value === "boolean") return element(0x08, Buffer.from([value ? 1 : 0]));
    if (typeof value === "bigint") return element(0x12, be(8, (b) => b.writeBigInt64LE(value)));
    if (typeof value === "number") return element(0x01, be(8, (b) => b.writeDoubleLE(value)));
    if (typeof value === "string") return element(0x02, Buffer.concat([int32(Buffer.byteLength(value) + 1), Buffer.from(`${value}\0`)]));
    if (value instanceof Date) return element(0x09, be(8, (b) => b.writeBigInt64LE(BigInt(value.getTime()))));
    if (value.objectId) return element(0x07, Buffer.from(value.objectId, "hex"));
    if (Buffer.isBuffer(value)) return element(0x05, Buffer.concat([int32(value.length), Buffer.from([0]), value]));
    if (Array.isArray(value)) return element(0x04, bson(Object.fromEntries(value.map((v, i) => [String(i), v]))));
    return element(0x03, bson(value));
  });
  const body = Buffer.concat(parts);
  return Buffer.concat([be(4, (b) => b.writeInt32LE(body.length + 5)), body, Buffer.from([0])]);
}

export function avroLong(n) {
  let z = BigInt.asUintN(64, (BigInt(n) << 1n) ^ (BigInt(n) >> 63n));
  const out = [];
  while (z > 127n) {
    out.push(Number(z & 127n) | 128);
    z >>= 7n;
  }
  out.push(Number(z));
  return Buffer.from(out);
}

export const avroBytes = (value) => Buffer.concat([avroLong(Buffer.byteLength(value)), Buffer.from(value)]);

export function avroFile(schema, rows) {
  const sync = Buffer.alloc(16, 7);
  const body = Buffer.concat(rows);
  return Buffer.concat([
    Buffer.from("Obj\x01"),
    avroLong(2),
    avroBytes("avro.schema"),
    avroBytes(JSON.stringify(schema)),
    avroBytes("avro.codec"),
    avroBytes("null"),
    avroLong(0),
    sync,
    avroLong(rows.length),
    avroLong(body.length),
    body,
    sync,
  ]);
}

export function dbf(fields, records) {
  const width = 1 + fields.reduce((sum, [, , length]) => sum + length, 0);
  const headerLength = 32 + 32 * fields.length + 1;
  const header = Buffer.alloc(32);
  header[0] = 3;
  header.set([124, 1, 1], 1);
  header.writeUInt32LE(records.length, 4);
  header.writeUInt16LE(headerLength, 8);
  header.writeUInt16LE(width, 10);
  header[29] = 0x03;
  const descriptors = fields.map(([name, type, length, decimals = 0]) => {
    const field = Buffer.alloc(32);
    field.write(name, 0, "latin1");
    field.write(type, 11);
    field[16] = length;
    field[17] = decimals;
    return field;
  });
  const rows = records.map(([flag, ...values]) =>
    Buffer.concat([Buffer.from(flag), ...values.map((value, i) => Buffer.from(value.padEnd(fields[i][2]).slice(0, fields[i][2]), "latin1"))]),
  );
  return Buffer.concat([header, ...descriptors, Buffer.from([0x0d]), ...rows, Buffer.from([0x1a])]);
}
