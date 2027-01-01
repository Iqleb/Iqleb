import fs from "node:fs";
import path from "node:path";
import { xlsbBytes } from "./marker-sheets-xlsb.mjs";

const item = (id, ...cells) => ({ id, cells });
const at = (row, column, want) => [row, column, want];
const first = (id, column, want) => item(id, at(0, column, want));
const noted = (entry, note, reads) => ({ ...entry, note, reads, noteColumn: note === "sheetChosen" || reads === undefined ? undefined : entry.cells[0][1] });
const documented = (entry, file, phrase, reads) => ({ ...entry, doc: [`docs/reference/${file}`, phrase], reads });
const bytes = (name) => fs.readFileSync(new URL(`./fixtures/${name}`, import.meta.url));
const fixture = (name, beside = []) => (input) => {
  for (const other of beside) fs.writeFileSync(path.join(path.dirname(input), other), bytes(other));
  return bytes(name);
};
const sheet = (format, file, spec, items, rest = {}) => ({ format, file, spec, build: fixture(file, rest.beside), items, ...rest });

const LONG = "#9007199254740993";
const BYTES = "base64:AP8=";
const STAMP = "2024-02-29T12:34:56.789012";

const NO_METADATA = "Outputs with no place for metadata drop it with no note";

const sharedColumnar = [
  first("integer-past-2-53", "long", LONG),
  first("int8", "small", -128),
  noted(first("float32", "single", 0.1), "typeNormalized", 0.10000000149011612),
  first("boolean", "flag", false),
  first("decimal", "amount", "-1.50"),
  first("date", "day", "2024-02-29"),
  first("timestamp", "naive", STAMP),
  noted(first("zoned-timestamp", "zoned", "2024-02-29T12:34:56.789012Z"), "valueDetailLost", STAMP),
  noted(first("nanosecond-timestamp", "nanos", "2024-02-29T12:34:56.789012345"), "valueDetailLost", STAMP),
  first("unicode-text", "text", "عربي 🙂"),
  first("empty-string", "empty", ""),
  first("binary", "raw", BYTES),
  first("list-with-null", "list", [1, null, 3]),
  first("struct", "nested", { a: "b", n: null }),
  first("map", "map", { k: 3 }),
  item("null-row", at(1, "long", null), at(1, "text", null), at(1, "empty", null), at(1, "list", null), at(1, "nested", null), at(1, "amount", null)),
];

const metadata = [
  documented(first("field-metadata", "unit", "metre"), "formats/tabular/parquet-arrow.md", NO_METADATA),
  documented(first("schema-metadata", "made-by", "marker"), "formats/tabular/parquet-arrow.md", NO_METADATA),
];

const arrowOnly = [
  first("unsigned-64-bit-maximum", "unsigned", "#18446744073709551615"),
  first("float16", "half", 1.5),
  first("not-a-number", "nan", "NaN"),
  first("negative-infinity", "inf", "-inf"),
  first("decimal256", "huge", "12345678901234567890123456789012345678901.5"),
  first("time-of-day", "clock", "23:59:59.000005"),
  first("second-timestamp", "seconds", "2024-02-29T12:34:56"),
  first("large-string-with-spaces", "spaces", "  007  "),
  first("fixed-size-binary", "fixed", BYTES),
  first("null-type", "nothing", null),
];

const logical = [
  first("dictionary", "category", "blue"),
  noted(first("uuid", "identifier", "00000000-0000-0000-0000-000000000001"), "typeNormalized", "base64:AAAAAAAAAAAAAAAAAAAAAQ=="),
  first("json-type", "document", '{"a": [1]}'),
  first("duration", "elapsed", "PT25H1M1.000001S"),
  first("fixed-size-list", "triple", [1, 2, 3]),
];

const arrowItems = [
  ...sharedColumnar,
  ...arrowOnly,
  ...logical,
  ...metadata,
  first("month-day-nanosecond-interval", "interval", "P1M2DT0.000003S"),
  first("string-view", "view", "a view of a longer text"),
];

const ARROW_SPEC = "https://arrow.apache.org/docs/format/Columnar.html";

const workbookItems = [
  first("shared-string", "shared", "shared text"),
  documented(first("superscript-run", "rich", "10³"), "formats/tabular/spreadsheets.md", "every `.xls` and `.xlsb` cell read as plain text too", "103"),
  first("boolean-cell", "boolean", true),
  first("percent-format", "percent", 0.5),
  first("currency-format", "currency", 1200),
  first("date-format", "date", "2024-02-29"),
  first("time-format", "time", "12:00:00"),
  first("formula-result", "formula", 3),
  documented(first("error-value", "failed", "#DIV/0!"), "formats/tabular/spreadsheets.md", "reads as null from `.xlsx`, `.xls`, `.xlsb` and `.ods`", null),
  item("merged-cells", at(0, "merged", "across"), at(0, "covered", null)),
  documented(first("zero-padding-format", "padded", "00123"), "formats/tabular/spreadsheets.md", "an `.ods` currency or percentage cell, and every `.xls` and `.xlsb` cell", 123),
  first("sixteen-digit-number", "long", "#9007199254740992"),
  first("hyperlink-text", "linked", "site"),
  documented(first("hyperlink-target", "linked", "https://example.com"), "formats/tabular/spreadsheets.md", "A hyperlink cell keeps its display text and drops its target", "site"),
  item("hidden-row", at(1, "shared", "hidden row")),
  item("total-row-stays-last", at(2, "shared", "Total"), at(2, "percent", 0.5)),
  noted(first("second-sheet", "shared", "other sheet"), "sheetChosen", "shared text"),
];

const geodataItems = [
  first("unicode-text", "name", "عربي"),
  first("text-with-zeros", "zeros", "007"),
  first("integer-past-2-53", "count", LONG),
  first("real", "ratio", 0.1),
  first("date", "day", "2024-02-29"),
  first("null", "note", null),
  noted(first("coordinate-system", "crs", "EPSG:4326"), "geodataReport"),
  first("point-with-altitude", "geometry", "POINT Z (2.5 1.5 3)"),
  item("second-row", at(1, "name", "hole"), at(1, "count", -1), at(1, "day", "1959-12-31")),
];

export const PRODUCER_SHEETS = [
  sheet("arrow-file", "marker.arrow", ARROW_SPEC, arrowItems),
  sheet("arrow-stream", "marker-stream.arrow", ARROW_SPEC, arrowItems, { refusal: "the reader reads the IPC file format only and names the stream format" }),
  sheet("arrow-union", "marker-union.arrow", ARROW_SPEC, [item("dense-union", at(0, "choice", 5), at(1, "choice", "five"))], { refusal: "a union column is refused by name" }),
  sheet("parquet", "marker.parquet", "https://parquet.apache.org/docs/file-format/", [...sharedColumnar, ...arrowOnly, ...logical]),
  sheet("parquet-int96", "marker-int96.parquet", "https://parquet.apache.org/docs/file-format/types/", [first("int96-timestamp", "int96", STAMP)]),
  sheet("orc", "marker.orc", "https://orc.apache.org/specification/ORCv1/", [
    ...sharedColumnar.filter((entry) => !["zoned-timestamp", "nanosecond-timestamp"].includes(entry.id)),
    documented(first("zoned-timestamp", "zoned", "2024-02-29T12:34:56.789012Z"), "formats/tabular/orc.md", "Text shows that instant without a zone", STAMP),
    documented(first("nanosecond-timestamp", "nanos", "2024-02-29T12:34:56.789012345"), "formats/tabular/orc.md", "An ORC timestamp is read to the microsecond", STAMP),
    first("not-a-number", "nan", "NaN"),
  ]),
  sheet("xls", "marker.xls", "[MS-XLS] https://learn.microsoft.com/openspecs/office_file_formats/ms-xls/", [
    ...workbookItems,
    first("line-break-in-cell", "lines", "one\ntwo"),
  ]),
  { format: "xlsb", file: "marker.xlsb", spec: "[MS-XLSB] https://learn.microsoft.com/openspecs/office_file_formats/ms-xlsb/", build: xlsbBytes, items: [...workbookItems, first("inline-string", "inline", "in line")] },
  sheet("dta", "marker.dta", "https://www.stata.com/help.cgi?dta", [
    first("long-maximum", "count", 2147483620),
    first("double", "ratio", 0.1),
    first("float", "single", 0.1),
    first("outer-spaces", "name", "  عربي  "),
    item("long-string", at(0, "long_text", "é".repeat(3000))),
    first("date", "day", "2024-02-29"),
    first("date-time", "moment", "2024-02-29T12:34:56.789"),
    first("value-label-code", "grade", 0),
    noted(first("value-label-text", "grade", "low"), "labelsLeftOut", 0),
    { ...noted(first("variable-label", "How many", 2147483620), "labelsLeftOut"), noteColumn: "count" },
    documented(first("data-label", "label", "Marker data"), "formats/tabular/stata-sas.md", "The data label of the file is not read"),
    item("missing-value", at(1, "ratio", null)),
    item("date-before-1960", at(1, "day", "1959-12-31")),
  ]),
  sheet("xpt", "marker.xpt", "https://support.sas.com/content/dam/SAS/support/en/technical-papers/record-layout-of-a-sas-version-5-or-6-data-set-in-sas-transport-xport-format.pdf", [
    first("negative-fraction", "NUMBER", -0.1),
    first("integer-2-to-53", "BIG", 9007199254740992),
    first("leading-spaces", "TEXT", "  lead trail"),
    item("text-of-200-characters", at(0, "WIDE", "y".repeat(200))),
    first("date", "DAY", "2024-02-29"),
    first("date-time", "MOMENT", "2024-02-29T12:34:56"),
    documented(first("time-of-day", "CLOCK", "23:59:59"), "formats/tabular/stata-sas.md", "a time stays its seconds since midnight", 86399),
    { ...noted(first("variable-label", "A number", -0.1), "labelsLeftOut"), noteColumn: "NUMBER" },
    documented(first("data-set-label", "label", "Marker file"), "formats/tabular/stata-sas.md", "The label of the data set is not read"),
    item("missing-value", at(1, "NUMBER", null)),
    item("date-before-1960", at(1, "DAY", "1959-12-31")),
  ]),
  sheet("gpkg", "marker.gpkg", "https://www.geopackage.org/spec/", [
    ...geodataItems,
    documented(first("boolean", "flag", true), "formats/tabular/geodata.md", "A `BOOLEAN` column reads as the number stored, 0 or 1", 1),
    first("date-time", "moment", "2024-02-29T12:34:56.789"),
    noted(first("second-layer", "label", "path"), "sheetChosen"),
  ]),
  sheet("shp", "marker.shp", "https://www.esri.com/content/dam/esrisites/sitecore-archive/Files/Pdfs/library/whitepapers/pdfs/shapefile.pdf", [
    ...geodataItems.filter((entry) => !["real", "null"].includes(entry.id)),
    documented(first("real", "ratio", 0.1), "formats/tabular/dbf-fixed-width.md", "The digits exactly as stored, trimmed", "0.100000000000000"),
    documented(first("null", "note", null), "formats/tabular/dbf-fixed-width.md", "A blank field is the empty string", ""),
    first("boolean-stored-as-number", "flag", 1),
    first("date-time-stored-as-date", "moment", "2024-02-29"),
  ], { beside: ["marker.shx", "marker.dbf", "marker.prj", "marker.cpg"] }),
];
