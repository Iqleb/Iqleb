import { storedZip } from "./marker-sheets-bytes.mjs";

function record(type, ...parts) {
  const data = Buffer.concat(parts);
  const head = type < 128 ? [type] : [(type & 0x7f) | 0x80, type >> 7];
  let size = data.length;
  do {
    head.push(size > 127 ? (size & 0x7f) | 0x80 : size);
    size >>= 7;
  } while (size > 0);
  return Buffer.concat([Buffer.from(head), data]);
}

const u8 = (...values) => Buffer.from(values);
const u16 = (...values) => Buffer.concat(values.map((v) => u8(v & 255, (v >> 8) & 255)));
const u32 = (...values) => Buffer.concat(values.map((v) => u16(v & 0xffff, v >>> 16)));
const f64 = (value) => {
  const out = Buffer.alloc(8);
  out.writeDoubleLE(value);
  return out;
};
const wide = (text) => Buffer.concat([u32(text.length), Buffer.from(text, "utf16le")]);

const cell = (column, style = 0) => u32(column, style);
const formula = (tokens) => Buffer.concat([u16(0), u32(tokens.length), tokens, u32(0)]);
const sum = u8(0x1e, 1, 0, 0x1e, 2, 0, 0x03);
const quotient = u8(0x1e, 1, 0, 0x1e, 0, 0, 0x06);

const text = (column, value) => record(6, cell(column), wide(value));
const number = (column, value, style) => record(5, cell(column, style), f64(value));
const row = (index, hidden, ...cells) => Buffer.concat([record(0, u32(index, 0), u16(300), u8(0, hidden ? 0x10 : 0, 0), u32(0)), ...cells]);

const COLUMNS = ["shared", "inline", "rich", "boolean", "percent", "currency", "date", "time", "formula", "failed", "merged", "covered", "padded", "long", "linked"];
const RELS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE = "http://schemas.openxmlformats.org/package/2006";
const XML_HEAD = '<?xml version="1.0" encoding="UTF-8"?>';

function worksheet() {
  const values = row(
    1,
    false,
    record(7, cell(0), u32(0)),
    text(1, "in line"),
    record(7, cell(2), u32(1)),
    record(4, cell(3), u8(1)),
    number(4, 0.5, 1),
    number(5, 1200, 2),
    number(6, 45351, 3),
    number(7, 0.5, 4),
    record(9, cell(8), f64(3), formula(sum)),
    record(11, cell(9), u8(0x07), formula(quotient)),
    text(10, "across"),
    number(12, 123, 5),
    number(13, 9007199254740992, 0),
    text(14, "site"),
  );
  return Buffer.concat([
    record(129),
    record(148, u32(0, 3, 0, COLUMNS.length - 1)),
    record(145),
    row(0, false, ...COLUMNS.map((name, column) => text(column, name))),
    values,
    row(2, true, text(0, "hidden row")),
    row(3, false, text(0, "Total"), number(4, 0.5, 1)),
    record(146),
    record(177, u32(1)),
    record(176, u32(1, 1, 10, 11)),
    record(178),
    record(494, u32(1, 1, 14, 14), wide("rId1"), wide(""), wide(""), wide("")),
    record(130),
  ]);
}

function styles() {
  const font = (script) => record(43, u16(220, 0, 400, script), u8(0, 2, 0, 0), u8(0, 0, 0, 0, 0, 0, 0, 255), u8(0), wide("Calibri"));
  const format = (id, code) => record(44, u16(id), wide(code));
  const xf = (parent, numberFormat) => record(47, u16(parent, numberFormat, 0, 0, 0), u8(0, 0), u16(0x1008), u8(numberFormat ? 1 : 0, 0));
  return Buffer.concat([
    record(278),
    record(615, u32(2)),
    format(164, '"$"#,##0'),
    format(165, "00000"),
    record(616),
    record(611, u32(2)),
    font(0),
    font(1),
    record(612),
    record(617, u32(6)),
    ...[0, 9, 164, 14, 21, 165].map((id) => xf(0, id)),
    record(618),
    record(279),
  ]);
}

const sharedStrings = () =>
  Buffer.concat([
    record(159, u32(2, 2)),
    record(19, u8(0), wide("shared text")),
    record(19, u8(1), wide("103"), u32(2), u16(0, 0), u16(2, 1)),
    record(160),
  ]);

const workbook = () =>
  Buffer.concat([
    record(131),
    record(143),
    record(156, u32(0, 1), wide("rId1"), wide("Marker")),
    record(156, u32(0, 2), wide("rId4"), wide("Second")),
    record(144),
    record(132),
  ]);

const second = () =>
  Buffer.concat([record(129), record(145), row(0, false, text(0, "other sheet")), record(146), record(130)]);

export function xlsbBytes() {
  const override = (name, type) => `<Override PartName="/xl/${name}" ContentType="application/vnd.ms-excel.${type}"/>`;
  const relation = (id, type, target, extra = "") => `<Relationship Id="${id}" Type="${RELS}/${type}" Target="${target}"${extra}/>`;
  const relations = (...items) => `${XML_HEAD}<Relationships xmlns="${PACKAGE}/relationships">${items.join("")}</Relationships>`;
  return storedZip([
    [
      "[Content_Types].xml",
      `${XML_HEAD}<Types xmlns="${PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>${override("workbook.bin", "sheet.binary.macroEnabled.main")}${override("worksheets/sheet1.bin", "worksheet")}${override("worksheets/sheet2.bin", "worksheet")}${override("styles.bin", "styles")}${override("sharedStrings.bin", "sharedStrings")}</Types>`,
    ],
    ["_rels/.rels", relations(relation("rId1", "officeDocument", "xl/workbook.bin"))],
    ["xl/workbook.bin", workbook()],
    [
      "xl/_rels/workbook.bin.rels",
      relations(relation("rId1", "worksheet", "worksheets/sheet1.bin"), relation("rId2", "styles", "styles.bin"), relation("rId3", "sharedStrings", "sharedStrings.bin"), relation("rId4", "worksheet", "worksheets/sheet2.bin")),
    ],
    ["xl/styles.bin", styles()],
    ["xl/sharedStrings.bin", sharedStrings()],
    ["xl/worksheets/sheet1.bin", worksheet()],
    ["xl/worksheets/sheet2.bin", second()],
    ["xl/worksheets/_rels/sheet1.bin.rels", relations(relation("rId1", "hyperlink", "https://example.com", ' TargetMode="External"'))],
  ]);
}
