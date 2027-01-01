import fs from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { avroBytes, avroFile, avroLong, bson, cbor, dbf, msgpack, storedZip } from "./marker-sheets-bytes.mjs";

const item = (id, ...cells) => ({ id, cells });
const at = (row, column, want) => [row, column, want];
const documented = (entry, file, phrase) => ({ ...entry, doc: [`docs/reference/${file}`, phrase] });
const noted = (entry, note) => ({ ...entry, note });
const LONG = "#9007199254740993";
const first = (id, column, want) => item(id, at(0, column, want));

const delimited = (delimiter) => {
  const line = (cells) => cells.join(delimiter);
  return [
    line(["joined", "quote", "lines", "zeros", "long", "power", "date", "flag", "spaces", "script", "share", "money", "owed", "code"]),
    line([`"a${delimiter}b"`, '"say ""hi"""', '"one\ntwo"', "00123", "9007199254740993", "10³", "2024-02-29", "true", '"  pad  "', "عربي 🙂", "50%", "$1,200", "(5)", "1E5"].map((cell) => (delimiter === "," && cell === "$1,200" ? `"${cell}"` : cell))),
    line(["x", "y", "z", "1", "2", "3", "2024-03-01", "false", "", "w", "5%", "$3", "6", "2E3"]),
    line(["Total", "", "", "", "", "", "", "", "", "", "55%", "", "", ""]),
    "",
  ].join("\r\n");
};

const delimitedItems = (delimiter) => [
  first("quoted-delimiter", "joined", `a${delimiter}b`),
  first("doubled-quote", "quote", 'say "hi"'),
  first("quoted-line-break", "lines", "one\ntwo"),
  first("leading-zeros", "zeros", "00123"),
  first("long-integer", "long", LONG),
  first("superscript-digit", "power", "10³"),
  first("iso-date", "date", "2024-02-29"),
  first("boolean-word", "flag", true),
  first("outer-spaces", "spaces", "  pad  "),
  first("non-latin-text", "script", "عربي 🙂"),
  first("percent-text", "share", "50%"),
  first("currency-text", "money", "$1,200"),
  first("accounting-negative", "owed", "(5)"),
  documented(first("digit-e-digit-code", "code", "1E5"), "formats/tabular/delimited.md", "A float is the same with a decimal point or exponent"),
  item("total-row-stays-last", at(2, "joined", "Total"), at(2, "share", "55%")),
];

const delimitedSheet = (format, file, delimiter, spec) => ({
  format,
  file,
  spec,
  build: () => delimited(delimiter),
  items: delimitedItems(delimiter),
});

const FWF_SPEC = "no public specification; docs/reference/formats/tabular/dbf-fixed-width.md";

const fwf = {
  format: "fwf",
  file: "marker.fwf",
  spec: FWF_SPEC,
  args: ["--fixed-widths", "6,10,10,5"],
  build: () => ["id    name      zeros     total", "1     Ana       00123     5", "2     عربي      00001     6", "Total                     11", ""].join("\n"),
  items: [
    first("aligned-column", "name", "Ana"),
    first("leading-zeros", "zeros", "00123"),
    item("non-latin-text", at(1, "name", "عربي")),
    item("total-row-stays-last", at(2, "id", "Total"), at(2, "total", "11")),
  ],
};

const jsonRow = '{"nested":{"a":1},"list":[1,"two"],"nothing":null,"empty":"","flag":false,"long":9007199254740993,"fine":0.1234567890123456789,"big":1.5e3,"text":"\\u0041\\ud83d\\ude42 \\"q\\"\\n\\t","object":{},"only":1}';

const jsonItems = [
  first("nested-object", "nested", { a: 1 }),
  documented(first("mixed-array", "list", [1, "two"]), "formats/tabular/json.md", '`[1, "x", true]` becomes `["1", "x", "true"]`'),
  first("null", "nothing", null),
  first("empty-string", "empty", ""),
  first("boolean", "flag", false),
  first("integer-past-2-53", "long", LONG),
  first("decimal-of-19-digits", "fine", 0.12345678901234568),
  first("exponent-number", "big", 1500),
  first("string-escapes", "text", 'A🙂 "q"\n\t'),
  first("empty-object", "object", {}),
  item("member-missing-from-a-row", at(0, "only", 1), at(1, "only", null)),
];

const RFC8259 = "https://www.rfc-editor.org/rfc/rfc8259";

const json = { format: "json", file: "marker.json", spec: RFC8259, build: () => `[${jsonRow},{"nested":null}]`, items: jsonItems };
const jsonl = { format: "jsonl", file: "marker.ndjson", to: "json", spec: "https://github.com/ndjson/ndjson-spec", build: () => `${jsonRow}\n\n{"nested":null}\n`, items: jsonItems };

const xml = {
  format: "xml",
  file: "marker.xml",
  spec: "https://www.w3.org/TR/xml/ and https://www.w3.org/TR/xml-names/",
  build: () => `<?xml version="1.0" encoding="UTF-8"?>
<rows xmlns:x="urn:x"><row id="007"><plain>a</plain><cdata><![CDATA[<b> & c]]></cdata><entity>&lt;&amp;&gt;</entity><reference>&#x41;&#178;</reference><x:spaced>n</x:spaced><mixed>one <em>two</em> three</mixed><tag>p</tag><tag>q</tag><none/><deep><child k="v">d</child></deep><keep xml:space="preserve">  s  </keep><!-- note --></row><row id="2"><plain>b</plain></row></rows>`,
  items: [
    first("attribute", "@id", "007"),
    first("element-text", "plain", "a"),
    first("cdata-section", "cdata", "<b> & c"),
    first("predefined-entities", "entity", "<&>"),
    first("character-reference", "reference", "A²"),
    first("namespace-prefix", "x:spaced", "n"),
    documented(first("mixed-content", "mixed", "one two three"), "formats/tabular/xml.md", "Mixed content, text beside child elements"),
    first("repeated-element", "tag", ["p", "q"]),
    documented(first("empty-element", "none", null), "formats/tabular/xml.md", "Elements that are empty in every record"),
    item("nested-element", at(0, "deep/child", "d"), at(0, "deep/child@k", "v")),
    documented(first("preserved-space", "keep", "  s  "), "formats/tabular/xml.md", "its text, trimmed"),
    item("second-record", at(1, "plain", "b")),
  ],
};

const vcard = {
  format: "vcard",
  file: "marker.vcf",
  spec: "https://www.rfc-editor.org/rfc/rfc6350",
  build: () =>
    [
      "BEGIN:VCARD",
      "VERSION:4.0",
      "FN:Ana Test",
      "N:Test;Ana;Mid;Dr.;Jr.",
      "TEL;TYPE=home:+1 111",
      "TEL;TYPE=work:+1 222",
      "NOTE:line one\\nline two\\, and\\; more that goes on and",
      "  on after a fold",
      "ORG:Acme;Lab",
      "BDAY:19900131",
      "item1.EMAIL:a@example.com",
      "item1.X-ABLabel:Private",
      "X-CUSTOM:kept",
      "PHOTO:data:image/png;base64,iVBORw0KGgo=",
      "END:VCARD",
      "BEGIN:VCARD",
      "VERSION:4.0",
      "FN:Ben Test",
      "END:VCARD",
      "",
    ].join("\r\n"),
  items: [
    first("formatted-name", "full_name", "Ana Test"),
    item("structured-name", at(0, "family_name", "Test"), at(0, "given_name", "Ana"), at(0, "additional_names", "Mid"), at(0, "honorific_prefixes", "Dr."), at(0, "honorific_suffixes", "Jr.")),
    first("repeated-property", "telephones", ["+1 111", "+1 222"]),
    first("escapes-and-folding", "note", "line one\nline two, and; more that goes on and on after a fold"),
    first("structured-organisation", "organization", "Acme; Lab"),
    first("birthday", "birthday", "19900131"),
    first("grouped-property", "emails", ["a@example.com"]),
    first("extension-property", "other", "VERSION:4.0\nTEL;TYPE=home:+1 111\nTEL;TYPE=work:+1 222\nitem1.EMAIL:a@example.com\nitem1.X-ABLabel:Private\nX-CUSTOM:kept"),
    noted(first("data-uri-value", "photo", "data:image/png;base64,iVBORw0KGgo="), "embeddedBinaryNotCarried"),
    item("second-card", at(1, "full_name", "Ben Test")),
  ],
};

const OTHER_PROPERTIES = "EXDATE:20240307T110000Z,20240314T110000Z\nCATEGORIES:a,b\nGEO:48.85;2.35\nX-EXTRA:kept";

const icalendar = {
  format: "icalendar",
  file: "marker.ics",
  spec: "https://www.rfc-editor.org/rfc/rfc5545",
  build: () =>
    [
      "BEGIN:VCALENDAR",
      "VERSION:2.0",
      "PRODID:marker",
      "BEGIN:VEVENT",
      "UID:1",
      "SUMMARY:Plan\\, review\\; done",
      "DESCRIPTION:first\\nsecond",
      "DTSTART;TZID=Europe/Paris:20240229T120000",
      "DTEND:20240229T130000Z",
      "RRULE:FREQ=WEEKLY;COUNT=3",
      "EXDATE:20240307T110000Z,20240314T110000Z",
      "CATEGORIES:a,b",
      "ATTENDEE;CN=Ben;ROLE=CHAIR:mailto:ben@example.com",
      "GEO:48.85;2.35",
      "X-EXTRA:kept",
      "BEGIN:VALARM",
      "ACTION:DISPLAY",
      "DESCRIPTION:ring",
      "TRIGGER:-PT15M",
      "END:VALARM",
      "END:VEVENT",
      "BEGIN:VTODO",
      "UID:2",
      "SUMMARY:Task",
      "END:VTODO",
      "END:VCALENDAR",
      "",
    ].join("\r\n"),
  items: [
    first("escaped-text", "summary", "Plan, review; done"),
    first("escaped-line-break", "description", "first\nsecond"),
    first("zoned-start", "start", "2024-02-29T12:00:00"),
    first("zone-name", "start_tzid", "Europe/Paris"),
    first("utc-end", "end", "2024-02-29T13:00:00Z"),
    first("recurrence-rule", "recurrence_rule", "FREQ=WEEKLY;COUNT=3"),
    first("excluded-dates", "other", OTHER_PROPERTIES),
    first("category-list", "other", OTHER_PROPERTIES),
    first("attendee", "attendees", ["ben@example.com"]),
    first("position", "other", OTHER_PROPERTIES),
    first("extension-property", "other", OTHER_PROPERTIES),
    noted(first("alarm-trigger", "trigger", "-PT15M"), "calendarPartsDropped"),
    documented(item("to-do-component", at(1, "summary", "Task")), "formats/tabular/vcard.md", "Without `--table`, Iqleb converts the first of `events`, `todos` and `journals` that the file holds"),
  ],
};

const geojson = {
  format: "geojson",
  file: "marker.geojson",
  spec: "https://www.rfc-editor.org/rfc/rfc7946",
  build: () =>
    JSON.stringify({
      type: "FeatureCollection",
      bbox: [0, 0, 5, 5],
      title: "foreign",
      features: [
        { type: "Feature", id: "f1", extra: "member", geometry: { type: "Point", coordinates: [1, 2, 3] }, properties: { name: "p", zeros: "007", nested: { a: 1 }, flag: true, nothing: null } },
        { type: "Feature", geometry: { type: "Polygon", coordinates: [[[0, 0], [4, 0], [4, 4], [0, 0]], [[1, 1], [2, 1], [2, 2], [1, 1]]] }, properties: { name: "hole" } },
        { type: "Feature", geometry: { type: "GeometryCollection", geometries: [{ type: "Point", coordinates: [1, 1] }, { type: "LineString", coordinates: [[0, 0], [1, 1]] }] }, properties: { name: "both" } },
        { type: "Feature", geometry: null, properties: { name: "none" } },
      ],
    }),
  items: [
    first("string-property", "name", "p"),
    first("text-with-zeros", "zeros", "007"),
    documented(first("nested-property", "nested", { a: 1 }), "formats/tabular/geodata.md", "a nested object or array becomes JSON text"),
    first("boolean-property", "flag", true),
    first("feature-identifier", "id", "f1"),
    first("point-with-altitude", "geometry", "POINT Z (1 2 3)"),
    item("polygon-with-hole", at(1, "geometry", "POLYGON ((0 0, 4 0, 4 4, 0 0), (1 1, 2 1, 2 2, 1 1))")),
    item("geometry-collection", at(2, "geometry", "GEOMETRYCOLLECTION (POINT (1 1), LINESTRING (0 0, 1 1))")),
    item("null-geometry", at(3, "name", "none"), at(3, "geometry", null)),
    noted(first("feature-foreign-member", "extra", "member"), "geodataDropped"),
    noted(first("collection-foreign-member", "title", "foreign"), "geodataDropped"),
  ],
};

const gpx = {
  format: "gpx",
  file: "marker.gpx",
  spec: "https://www.topografix.com/GPX/1/1/",
  build: () => `<?xml version="1.0"?><gpx version="1.1" creator="marker" xmlns="http://www.topografix.com/GPX/1/1"><metadata><name>File name</name></metadata>
<wpt lat="1" lon="2"><ele>3.5</ele><time>2024-02-29T12:00:00Z</time><name>spot</name><cmt>comment</cmt><desc>detail</desc><link href="https://example.com"><text>site</text></link><sym>Flag</sym><type>kind</type><extensions><a>extra</a></extensions></wpt>
<rte><name>way</name><rtept lat="0" lon="0"/><rtept lat="1" lon="1"/></rte>
<trk><name>path</name><trkseg><trkpt lat="0" lon="0"/><trkpt lat="1" lon="1"/></trkseg><trkseg><trkpt lat="2" lon="2"/><trkpt lat="3" lon="3"/></trkseg></trk></gpx>`,
  items: [
    first("waypoint-position", "geometry", "POINT Z (2 1 3.5)"),
    first("name", "name", "spot"),
    first("time", "time", "2024-02-29T12:00:00Z"),
    first("comment", "cmt", "comment"),
    first("description", "desc", "detail"),
    first("symbol", "sym", "Flag"),
    first("type", "type", "kind"),
    first("link-address", "link", "https://example.com"),
    first("extension-element", "a", "extra"),
    noted(item("route", at(1, "name", "way"), at(1, "geometry", "LINESTRING (0 0, 1 1)")), "sheetChosen"),
    noted(item("track-segments", at(2, "name", "path"), at(2, "geometry", "MULTILINESTRING ((0 0, 1 1), (2 2, 3 3))")), "sheetChosen"),
  ],
};

const KML = `<?xml version="1.0"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document><name>Doc</name><Style id="s"><IconStyle><scale>2</scale></IconStyle></Style><Folder><name>Folder A</name>
<Placemark id="m1"><name>spot</name><description><![CDATA[<b>bold</b>]]></description><styleUrl>#s</styleUrl><TimeStamp><when>2024-02-29T12:00:00Z</when></TimeStamp><ExtendedData><Data name="code"><value>007</value></Data></ExtendedData><Point><coordinates>2,1,3</coordinates></Point></Placemark></Folder>
<Placemark><name>area</name><Polygon><outerBoundaryIs><LinearRing><coordinates>0,0 4,0 4,4 0,0</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>
<Placemark><name>many</name><MultiGeometry><Point><coordinates>1,1</coordinates></Point><LineString><coordinates>0,0 1,1</coordinates></LineString></MultiGeometry></Placemark></Document></kml>`;

const kmlItems = [
  first("placemark-name", "name", "spot"),
  first("markup-description", "description", "<b>bold</b>"),
  noted(first("style-reference", "styleUrl", "#s"), "geodataDropped"),
  first("time-stamp", "timestamp", "2024-02-29T12:00:00Z"),
  first("extended-data", "code", "007"),
  first("folder-name", "folder", "Doc/Folder A"),
  first("point-with-altitude", "geometry", "POINT Z (2 1 3)"),
  item("polygon", at(1, "geometry", "POLYGON ((0 0, 4 0, 4 4, 0 0))")),
  item("multi-geometry", at(2, "geometry", "GEOMETRYCOLLECTION (POINT (1 1), LINESTRING (0 0, 1 1))")),
];

const KML_SPEC = "https://docs.ogc.org/is/12-007r2/12-007r2.html";
const kml = { format: "kml", file: "marker.kml", spec: KML_SPEC, build: () => KML, items: kmlItems };
const kmz = { format: "kmz", file: "marker.kmz", spec: KML_SPEC, build: () => storedZip([["doc.kml", KML]]), items: kmlItems };

const XML_HEAD = '<?xml version="1.0" encoding="UTF-8"?>';
const SML = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

function xlsxBytes() {
  const columns = ["shared", "inline", "rich", "boolean", "percent", "currency", "date", "time", "formula", "failed", "merged", "covered", "padded", "long", "linked"];
  const letter = (i) => String.fromCharCode(65 + i);
  const inline = (ref, text) => `<c r="${ref}" t="inlineStr"><is><t xml:space="preserve">${text}</t></is></c>`;
  const header = columns.map((name, i) => inline(`${letter(i)}1`, name)).join("");
  const values = [
    '<c r="A2" t="s"><v>0</v></c>',
    inline("B2", "in line"),
    '<c r="C2" t="s"><v>1</v></c>',
    '<c r="D2" t="b"><v>1</v></c>',
    '<c r="E2" s="1"><v>0.5</v></c>',
    '<c r="F2" s="2"><v>1200</v></c>',
    '<c r="G2" s="3"><v>45351</v></c>',
    '<c r="H2" s="4"><v>0.5</v></c>',
    '<c r="I2"><f>1+2</f><v>3</v></c>',
    '<c r="J2" t="e"><v>#DIV/0!</v></c>',
    inline("K2", "across"),
    '<c r="M2" s="5"><v>123</v></c>',
    '<c r="N2"><v>9007199254740992</v></c>',
    inline("O2", "site"),
  ].join("");
  const sheet = `${XML_HEAD}<worksheet xmlns="${SML}" xmlns:r="${RELS}"><sheetData><row r="1">${header}</row><row r="2">${values}</row><row r="3" hidden="1">${inline("A3", "hidden row")}</row><row r="4">${inline("A4", "Total")}<c r="E4" s="1"><f>E2</f><v>0.5</v></c></row></sheetData><mergeCells count="1"><mergeCell ref="K2:L2"/></mergeCells><hyperlinks><hyperlink ref="O2" r:id="rId1"/></hyperlinks></worksheet>`;
  const style = (id) => `<xf numFmtId="${id}" applyNumberFormat="1"/>`;
  return storedZip([
    ["[Content_Types].xml", `${XML_HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/></Types>`],
    ["_rels/.rels", `${XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${RELS}/officeDocument" Target="xl/workbook.xml"/></Relationships>`],
    ["xl/workbook.xml", `${XML_HEAD}<workbook xmlns="${SML}" xmlns:r="${RELS}"><sheets><sheet name="Marker" sheetId="1" r:id="rId1"/></sheets></workbook>`],
    ["xl/_rels/workbook.xml.rels", `${XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${RELS}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="${RELS}/styles" Target="styles.xml"/><Relationship Id="rId3" Type="${RELS}/sharedStrings" Target="sharedStrings.xml"/></Relationships>`],
    ["xl/styles.xml", `${XML_HEAD}<styleSheet xmlns="${SML}"><numFmts count="2"><numFmt numFmtId="164" formatCode="&quot;$&quot;#,##0"/><numFmt numFmtId="165" formatCode="00000"/></numFmts><cellXfs count="6">${[0, 9, 164, 14, 21, 165].map(style).join("")}</cellXfs></styleSheet>`],
    ["xl/sharedStrings.xml", `${XML_HEAD}<sst xmlns="${SML}"><si><t>shared text</t></si><si><r><t>10</t></r><r><rPr><vertAlign val="superscript"/></rPr><t>3</t></r></si></sst>`],
    ["xl/worksheets/sheet1.xml", sheet],
    ["xl/worksheets/_rels/sheet1.xml.rels", `${XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${RELS}/hyperlink" Target="https://example.com" TargetMode="External"/></Relationships>`],
  ]);
}

const spreadsheetItems = [
  first("shared-string", "shared", "shared text"),
  first("inline-string", "inline", "in line"),
  first("superscript-run", "rich", "10³"),
  first("boolean-cell", "boolean", true),
  first("percent-format", "percent", 0.5),
  first("currency-format", "currency", 1200),
  first("date-format", "date", "2024-02-29"),
  first("time-format", "time", "12:00:00"),
  first("formula-result", "formula", 3),
  documented(first("error-value", "failed", "#DIV/0!"), "formats/tabular/spreadsheets.md", "reads as null from `.xlsx`, `.xls`, `.xlsb` and `.ods`"),
  item("merged-cells", at(0, "merged", "across"), at(0, "covered", null)),
  first("zero-padding-format", "padded", "00123"),
  first("sixteen-digit-number", "long", "#9007199254740992"),
  first("hyperlink-text", "linked", "site"),
  item("hidden-row", at(1, "shared", "hidden row")),
  item("total-row-stays-last", at(2, "shared", "Total"), at(2, "percent", 0.5)),
];

const xlsx = { format: "xlsx", file: "marker.xlsx", spec: "https://ecma-international.org/publications-and-standards/standards/ecma-376/", build: xlsxBytes, items: spreadsheetItems };

function odsBytes() {
  const columns = ["shared", "inline", "rich", "boolean", "percent", "currency", "date", "time", "formula", "failed", "merged", "covered", "padded", "long", "linked", "spaces", "lines"];
  const text = (value) => `<table:table-cell office:value-type="string"><text:p>${value}</text:p></table:table-cell>`;
  const typed = (attributes, shown) => `<table:table-cell ${attributes}><text:p>${shown}</text:p></table:table-cell>`;
  const values = [
    text("shared text"),
    text("in line"),
    text('10<text:span text:style-name="Sup">3</text:span>'),
    typed('office:value-type="boolean" office:boolean-value="true"', "TRUE"),
    typed('office:value-type="percentage" office:value="0.5"', "50%"),
    typed('office:value-type="currency" office:currency="USD" office:value="1200"', "$1,200"),
    typed('office:value-type="date" office:date-value="2024-02-29"', "29/02/24"),
    typed('office:value-type="time" office:time-value="PT12H00M00S"', "12:00"),
    typed('table:formula="of:=1+2" office:value-type="float" office:value="3"', "3"),
    '<table:table-cell table:formula="of:=1/0" office:value-type="string" office:string-value="" calcext:value-type="error"><text:p>#DIV/0!</text:p></table:table-cell>',
    '<table:table-cell table:number-columns-spanned="2" office:value-type="string"><text:p>across</text:p></table:table-cell><table:covered-table-cell/>',
    typed('office:value-type="float" office:value="123"', "00123"),
    typed('office:value-type="float" office:value="9007199254740992"', "9007199254740992"),
    text('<text:a xlink:href="https://example.com">site</text:a>'),
    text('a<text:s text:c="3"/>b'),
    '<table:table-cell office:value-type="string"><text:p>one</text:p><text:p>two</text:p></table:table-cell>',
  ].join("");
  const content = `${XML_HEAD}<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2" office:version="1.3"><office:automatic-styles><style:style style:name="Sup" style:family="text"><style:text-properties style:text-position="super 58%"/></style:style></office:automatic-styles><office:body><office:spreadsheet><table:table table:name="Marker"><table:table-row>${columns.map(text).join("")}</table:table-row><table:table-row>${values}</table:table-row><table:table-row table:visibility="collapse">${text("hidden row")}</table:table-row><table:table-row>${text("Total")}<table:table-cell table:number-columns-repeated="3"/>${typed('office:value-type="percentage" office:value="0.5"', "50%")}</table:table-row></table:table></office:spreadsheet></office:body></office:document-content>`;
  return storedZip([
    ["mimetype", "application/vnd.oasis.opendocument.spreadsheet"],
    ["META-INF/manifest.xml", `${XML_HEAD}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>`],
    ["content.xml", content],
  ]);
}

const ods = {
  format: "ods",
  file: "marker.ods",
  spec: "https://docs.oasis-open.org/office/OpenDocument/v1.3/",
  build: odsBytes,
  items: [
    ...spreadsheetItems,
    first("repeated-space-element", "spaces", "a   b"),
    first("two-paragraphs", "lines", "one\ntwo"),
  ],
};

const dbase = {
  format: "dbf",
  file: "marker.dbf",
  spec: "https://www.dbase.com/Knowledgebase/INT/db7_file_fmt.htm",
  build: () =>
    dbf(
      [["NAME", "C", 8], ["AMOUNT", "N", 8, 2], ["BIG", "N", 18], ["DAY", "D", 8], ["FLAG", "L", 1], ["REAL", "F", 10, 3]],
      [
        [" ", "  caf\xe9", "    1.50", "  9007199254740993", "20240229", "T", "     2.500"],
        ["*", "gone", "0.00", "1", "20240101", "F", "0"],
        [" ", "blank", "", "", "", "?", ""],
      ],
    ),
  items: [
    first("character-with-leading-spaces", "NAME", "  café"),
    first("numeric-with-decimals", "AMOUNT", "1.50"),
    first("numeric-past-2-53", "BIG", LONG),
    first("date", "DAY", "2024-02-29"),
    first("logical", "FLAG", true),
    first("float", "REAL", 2.5),
    { ...item("deleted-record", at(1, "NAME", "gone")), note: "deletedRecordsSkipped" },
    item("blank-values", at(1, "DAY", null), at(1, "FLAG", null)),
  ],
};

const sqlite = {
  format: "sqlite",
  file: "marker.sqlite",
  spec: "https://www.sqlite.org/datatype3.html",
  build: (file) => {
    const db = new DatabaseSync(file);
    db.exec("CREATE TABLE marker (id INTEGER, ratio REAL, label TEXT, raw BLOB, day DATE, flag BOOLEAN, mixed, fixed DECIMAL(10,2), absent TEXT, doubled INTEGER GENERATED ALWAYS AS (id * 2) VIRTUAL)");
    db.exec("INSERT INTO marker VALUES (9007199254740993, 1.5, 'عربي', x'00ff', '2024-02-29', 1, 'text', 2.5, NULL)");
    db.exec("INSERT INTO marker VALUES (1, 2, '007', x'', '2024-03-01', 0, 5, 3, '')");
    db.close();
    return fs.readFileSync(file);
  },
  items: [
    first("integer-past-2-53", "id", LONG),
    first("real", "ratio", 1.5),
    first("text", "label", "عربي"),
    first("blob", "raw", "base64:AP8="),
    first("declared-date", "day", "2024-02-29"),
    documented(first("declared-boolean", "flag", true), "formats/tabular/sqlite.md", "`BOOLEAN`"),
    item("mixed-storage-classes", at(0, "mixed", "text"), at(1, "mixed", "5")),
    first("declared-decimal", "fixed", 2.5),
    item("null-and-empty-text", at(0, "absent", null), at(1, "absent", "")),
    item("text-with-zeros", at(1, "label", "007")),
    item("generated-column", at(1, "doubled", 2)),
  ],
};

const MOMENT = new Date("2024-02-29T12:00:00Z");

const binaryRow = () => ({ long: 9007199254740993n, ratio: 1.5, text: "عربي 🙂", raw: Buffer.from([0, 255]), flag: true, nothing: null, list: [1.5, "two"], nested: { a: "b" }, moment: MOMENT });

const binaryItems = [
  first("integer-past-2-53", "long", LONG),
  first("double", "ratio", 1.5),
  first("unicode-text", "text", "عربي 🙂"),
  first("binary", "raw", "base64:AP8="),
  first("boolean", "flag", true),
  first("null", "nothing", null),
  documented(first("mixed-array", "list", [1.5, "two"]), "formats/binary-json.md", "integer with float is float, and anything else becomes text"),
  first("nested-map", "nested", { a: "b" }),
  documented(first("timestamp", "moment", "2024-02-29T12:00:00Z"), "formats/binary-json.md", "timestamp, microseconds, no zone"),
];

const msgpackSheet = { format: "msgpack", file: "marker.msgpack", spec: "https://github.com/msgpack/msgpack/blob/master/spec.md", build: () => msgpack(binaryRow()), items: binaryItems };
const cborSheet = { format: "cbor", file: "marker.cbor", spec: "https://www.rfc-editor.org/rfc/rfc8949", build: () => cbor(binaryRow()), items: binaryItems };
const bsonSheet = {
  format: "bson",
  file: "marker.bson",
  spec: "https://bsonspec.org/spec.html",
  build: () => bson({ ...binaryRow(), key: { objectId: "0123456789abcdef01234567" } }),
  items: [...binaryItems, first("object-identifier", "key", "0123456789abcdef01234567")],
};

const avro = {
  format: "avro",
  file: "marker.avro",
  spec: "https://avro.apache.org/docs/1.11.1/specification/",
  build: () => {
    const field = (name, type) => ({ name, type });
    const schema = {
      type: "record",
      name: "Marker",
      fields: [
        field("long", "long"),
        field("text", "string"),
        field("raw", "bytes"),
        field("kind", { type: "enum", name: "Kind", symbols: ["A", "B"] }),
        field("list", { type: "array", items: "long" }),
        field("map", { type: "map", values: "long" }),
        field("choice", ["null", "string"]),
        field("day", { type: "int", logicalType: "date" }),
        field("moment", { type: "long", logicalType: "timestamp-micros" }),
        field("amount", { type: "bytes", logicalType: "decimal", precision: 10, scale: 2 }),
        field("fixed", { type: "fixed", name: "Two", size: 2 }),
        field("nested", { type: "record", name: "Inner", fields: [field("a", "string")] }),
      ],
    };
    const row = Buffer.concat([
      avroLong(9007199254740993n),
      avroBytes("عربي"),
      avroBytes(Buffer.from([0, 255])),
      avroLong(1),
      avroLong(2), avroLong(1), avroLong(2), avroLong(0),
      avroLong(1), avroBytes("k"), avroLong(3), avroLong(0),
      avroLong(0),
      avroLong(19782),
      avroLong(MOMENT.getTime() * 1000),
      avroBytes(Buffer.from([0x00, 0x96])),
      Buffer.from([0, 255]),
      avroBytes("b"),
    ]);
    return avroFile(schema, [row]);
  },
  items: [
    first("long-past-2-53", "long", LONG),
    first("string", "text", "عربي"),
    first("bytes", "raw", "base64:AP8="),
    first("enum", "kind", "B"),
    first("array", "list", [1, 2]),
    first("map", "map", { k: 3 }),
    first("null-branch-of-union", "choice", null),
    first("logical-date", "day", "2024-02-29"),
    documented(first("logical-timestamp", "moment", "2024-02-29T12:00:00Z"), "formats/tabular/avro.md", "instants become naive UTC"),
    first("logical-decimal", "amount", "1.50"),
    first("fixed", "fixed", "base64:AP8="),
    first("nested-record", "nested", { a: "b" }),
  ],
};

export const SHEETS = [
  delimitedSheet("csv", "marker.csv", ",", "https://www.rfc-editor.org/rfc/rfc4180"),
  delimitedSheet("tsv", "marker.tsv", "\t", "https://www.iana.org/assignments/media-types/text/tab-separated-values"),
  delimitedSheet("psv", "marker.psv", "|", "https://www.rfc-editor.org/rfc/rfc4180 with | as the delimiter"),
  delimitedSheet("txt", "marker.txt", ";", "https://www.rfc-editor.org/rfc/rfc4180 with ; as the delimiter"),
  fwf,
  json,
  jsonl,
  xml,
  vcard,
  icalendar,
  geojson,
  gpx,
  kml,
  kmz,
  xlsx,
  ods,
  dbase,
  sqlite,
  msgpackSheet,
  cborSheet,
  bsonSheet,
  avro,
];
