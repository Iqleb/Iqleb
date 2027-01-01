use super::super::shared_strings::SharedStrings;
use super::super::styles::Classification;
use super::{walk_sheet, RowBound};
use calamine::Data;

const CASES: &[&[u8]] = &[
    br#"<c r="A1" t="str" s="1"><v>x</v></c>"#,
    br#"<c s="1" t="b" r="B1"><v>1</v></c>"#,
    br#"<c><v>5</v></c><c><v>6</v></c>"#,
    br#"<c r='A1' t='str' s='1'><v>x</v></c>"#,
    br#"<c r="&#65;1" t="s&#116;r" s="&#49;"><v>x</v></c>"#,
    br#"<c r="A&#x31;" t="&#115;tr"><v>x</v></c>"#,
    br#"<c x:r="Z9" x:t="b" x:s="1" r="A1"><v>7</v></c>"#,
    br#"<c foo="1" r="A1" bar="2" s="1"><v>45000</v></c>"#,
    br#"<c r="A1" r="A1"><v>1</v></c>"#,
    br#"<c r="A1" t="str" t="b"><v>1</v></c>"#,
    br#"<c r="A1" s="0" s="1"><v>45000</v></c>"#,
    br#"<c r="A1" r="B1"/>"#,
    br#"<c r="A1" t=str><v>1</v></c>"#,
    br#"<c r="A1" t><v>1</v></c>"#,
    br#"<c r="A1" t="str"s="1"><v>1</v></c>"#,
    br#"<c r = "A1" t = "str" s = "1"><v>x</v></c>"#,
    br#"<c r="XFD1"><v>1</v></c>"#,
    br#"<c r="XFE1"><v>1</v></c>"#,
    br#"<c r="A2"><v>1</v></c>"#,
    br#"<c r="1A"><v>1</v></c>"#,
    br#"<c r=""><v>1</v></c>"#,
    br#"<c r="A"><v>1</v></c>"#,
    br#"<c r="a1"><v>1</v></c>"#,
    br#"<c r="A01"><v>1</v></c>"#,
    br#"<c r="A1" t="str"><v>1</v></c><c r="A1"><v>2</v></c>"#,
    br#"<c r="A&bogus;"><v>1</v></c>"#,
    br#"<c r="A1" t="&bogus;"><v>45000</v></c>"#,
    br#"<c r="A1" s="&bogus;"><v>45000</v></c>"#,
    b"<c r=\"A1\xFF\"><v>1</v></c>",
    b"<c r=\"A1\" t=\"\xFFtr\"><v>1</v></c>",
    b"<c r=\"A1\" s=\"\xFF\"><v>45000</v></c>",
    br#"<c r="A1" s="x"><v>45000</v></c>"#,
    br#"<c r="A1" s="-1"><v>45000</v></c>"#,
    br#"<c r="A1" s=" 1"><v>45000</v></c>"#,
    br#"<c r="A1" s="99"><v>45000</v></c>"#,
    br#"<c r="A1" s="4294967296"><v>45000</v></c>"#,
    br#"<c r="A1" s="1" t="n"><v>45000</v></c>"#,
    br#"<c r="A1" t="inlineStr"><is><t>hi</t></is></c>"#,
    br#"<c r="A1" t="e"><v>#N/A</v></c>"#,
    br#"<c r="A1" t="d"><v>2024-01-02</v></c>"#,
    br#"<c r="A1" t="S"><v>0</v></c>"#,
    br#"<c r="A1" t="s"><v>0</v></c>"#,
    br#"<c r="A1" t="s"><v>x</v></c>"#,
    br#"<c r="A1" t="zzz"><v>3</v></c>"#,
    br#"<c r="A1" t=""><v>3</v></c>"#,
    br#"<c r="B1" s="1"/><c r="A1"/>"#,
    br#"<c r="B1" t="&bogus;"/>"#,
    br#"<c r="B1" r="C1" t="b"/>"#,
    br#"<c t="str"><v>a</v></c><c r="C1" t="str"><v>c</v></c><c t="str"><v>d</v></c>"#,
    br#"<c r="A1" t="str"><f>"x"</f><v>x</v></c>"#,
    br#"<c r="A1" s="1"><f>A2</f></c>"#,
];

fn render(body: &[u8]) -> String {
    let mut xml = b"<worksheet><sheetData><row r=\"1\">".to_vec();
    xml.extend_from_slice(body);
    xml.extend_from_slice(b"</row></sheetData></worksheet>");
    let styles = vec![Classification::Other, Classification::DateTime];
    let mut rows = Vec::new();
    let result = walk_sheet(
        &xml[..],
        "xl/worksheets/sheet1.xml",
        &styles,
        &SharedStrings::empty(),
        false,
        RowBound::UNBOUNDED,
        |cells| {
            rows.push(cells.to_vec());
            Ok(())
        },
    );
    match result {
        Ok(_) => rows
            .iter()
            .map(|row| {
                let filled: Vec<_> = row
                    .iter()
                    .enumerate()
                    .filter(|(_, cell)| !matches!(cell, Data::Empty))
                    .collect();
                format!("width {} {filled:?}", row.len())
            })
            .collect::<Vec<_>>()
            .join("; "),
        Err(error) => format!("error: {error}"),
    }
}

#[test]
fn cell_attributes_resolve_as_the_snapshot_records() {
    let actual: String = CASES
        .iter()
        .map(|case| format!("{}\n  {}\n", case.escape_ascii(), render(case)))
        .collect();
    assert_eq!(actual, EXPECTED);
}

const EXPECTED: &str = r##"<c r=\"A1\" t=\"str\" s=\"1\"><v>x</v></c>
  width 1 [(0, String("x"))]
<c s=\"1\" t=\"b\" r=\"B1\"><v>1</v></c>
  width 2 [(1, Bool(true))]
<c><v>5</v></c><c><v>6</v></c>
  width 2 [(0, Float(5.0)), (1, Float(6.0))]
<c r=\'A1\' t=\'str\' s=\'1\'><v>x</v></c>
  width 1 [(0, String("x"))]
<c r=\"&#65;1\" t=\"s&#116;r\" s=\"&#49;\"><v>x</v></c>
  width 1 [(0, String("x"))]
<c r=\"A&#x31;\" t=\"&#115;tr\"><v>x</v></c>
  width 1 [(0, String("x"))]
<c x:r=\"Z9\" x:t=\"b\" x:s=\"1\" r=\"A1\"><v>7</v></c>
  width 1 [(0, Float(7.0))]
<c foo=\"1\" r=\"A1\" bar=\"2\" s=\"1\"><v>45000</v></c>
  width 1 [(0, DateTime(ExcelDateTime { value: 45000.0, datetime_type: DateTime, is_1904: false }))]
<c r=\"A1\" r=\"A1\"><v>1</v></c>
  error: Failed while reading '': could not parse coordinate attributes in sheet XML
<c r=\"A1\" t=\"str\" t=\"b\"><v>1</v></c>
  error: Failed while reading '': could not parse coordinate attributes in sheet XML
<c r=\"A1\" s=\"0\" s=\"1\"><v>45000</v></c>
  error: Failed while reading '': could not parse coordinate attributes in sheet XML
<c r=\"A1\" r=\"B1\"/>
  error: Failed while reading '': could not parse coordinate attributes in sheet XML
<c r=\"A1\" t=str><v>1</v></c>
  error: Failed while reading '': could not parse coordinate attributes in sheet XML
<c r=\"A1\" t><v>1</v></c>
  error: Failed while reading '': could not parse coordinate attributes in sheet XML
<c r=\"A1\" t=\"str\"s=\"1\"><v>1</v></c>
  width 1 [(0, String("1"))]
<c r = \"A1\" t = \"str\" s = \"1\"><v>x</v></c>
  width 1 [(0, String("x"))]
<c r=\"XFD1\"><v>1</v></c>
  width 16384 [(16383, Float(1.0))]
<c r=\"XFE1\"><v>1</v></c>
  error: Failed while reading '': could not parse cell coordinate in sheet XML
<c r=\"A2\"><v>1</v></c>
  error: Failed while reading '': could not parse cell coordinate in sheet XML
<c r=\"1A\"><v>1</v></c>
  error: Failed while reading '': could not parse cell coordinate in sheet XML
<c r=\"\"><v>1</v></c>
  error: Failed while reading '': could not parse cell coordinate in sheet XML
<c r=\"A\"><v>1</v></c>
  error: Failed while reading '': could not parse cell coordinate in sheet XML
<c r=\"a1\"><v>1</v></c>
  width 1 [(0, Float(1.0))]
<c r=\"A01\"><v>1</v></c>
  width 1 [(0, Float(1.0))]
<c r=\"A1\" t=\"str\"><v>1</v></c><c r=\"A1\"><v>2</v></c>
  error: Failed while reading '': could not parse duplicate cell coordinate in sheet XML
<c r=\"A&bogus;\"><v>1</v></c>
  error: Failed while reading '': could not parse coordinate attribute in sheet XML
<c r=\"A1\" t=\"&bogus;\"><v>45000</v></c>
  width 1 [(0, Float(45000.0))]
<c r=\"A1\" s=\"&bogus;\"><v>45000</v></c>
  width 1 [(0, Float(45000.0))]
<c r=\"A1\xff\"><v>1</v></c>
  error: Failed while reading '': the Excel reader could not decode this file; it is probably damaged
<c r=\"A1\" t=\"\xfftr\"><v>1</v></c>
  error: Failed while reading '': the Excel reader could not decode this file; it is probably damaged
<c r=\"A1\" s=\"\xff\"><v>45000</v></c>
  error: Failed while reading '': the Excel reader could not decode this file; it is probably damaged
<c r=\"A1\" s=\"x\"><v>45000</v></c>
  width 1 [(0, Float(45000.0))]
<c r=\"A1\" s=\"-1\"><v>45000</v></c>
  width 1 [(0, Float(45000.0))]
<c r=\"A1\" s=\" 1\"><v>45000</v></c>
  width 1 [(0, Float(45000.0))]
<c r=\"A1\" s=\"99\"><v>45000</v></c>
  width 1 [(0, Float(45000.0))]
<c r=\"A1\" s=\"4294967296\"><v>45000</v></c>
  width 1 [(0, Float(45000.0))]
<c r=\"A1\" s=\"1\" t=\"n\"><v>45000</v></c>
  width 1 [(0, DateTime(ExcelDateTime { value: 45000.0, datetime_type: DateTime, is_1904: false }))]
<c r=\"A1\" t=\"inlineStr\"><is><t>hi</t></is></c>
  width 1 [(0, String("hi"))]
<c r=\"A1\" t=\"e\"><v>#N/A</v></c>
  
<c r=\"A1\" t=\"d\"><v>2024-01-02</v></c>
  width 1 [(0, DateTimeIso("2024-01-02"))]
<c r=\"A1\" t=\"S\"><v>0</v></c>
  width 1 [(0, Float(0.0))]
<c r=\"A1\" t=\"s\"><v>0</v></c>
  error: Failed while reading '': shared string index 0 is out of range (table has 0 entries) (sheet '', cell A1)
<c r=\"A1\" t=\"s\"><v>x</v></c>
  error: Failed while reading '': could not parse shared string index "x" in sheet XML (sheet '', cell A1)
<c r=\"A1\" t=\"zzz\"><v>3</v></c>
  width 1 [(0, Float(3.0))]
<c r=\"A1\" t=\"\"><v>3</v></c>
  width 1 [(0, Float(3.0))]
<c r=\"B1\" s=\"1\"/><c r=\"A1\"/>
  
<c r=\"B1\" t=\"&bogus;\"/>
  
<c r=\"B1\" r=\"C1\" t=\"b\"/>
  error: Failed while reading '': could not parse coordinate attributes in sheet XML
<c t=\"str\"><v>a</v></c><c r=\"C1\" t=\"str\"><v>c</v></c><c t=\"str\"><v>d</v></c>
  width 4 [(0, String("a")), (2, String("c")), (3, String("d"))]
<c r=\"A1\" t=\"str\"><f>\"x\"</f><v>x</v></c>
  width 1 [(0, String("x"))]
<c r=\"A1\" s=\"1\"><f>A2</f></c>
  
"##;

#[test]
fn implied_columns_stop_at_xfd() {
    let at_limit = render("<c><v>1</v></c>".repeat(16384).as_bytes());
    assert!(at_limit.starts_with("width 16384"), "{at_limit}");
    let past_limit = render("<c><v>1</v></c>".repeat(16385).as_bytes());
    assert!(past_limit.contains("past column XFD"), "{past_limit}");
}

#[test]
fn a_self_closing_cell_places_the_next_implied_cell_after_its_own_column() {
    assert_eq!(
        render(br#"<c r="C1"/><c><v>5</v></c>"#),
        "width 4 [(3, Float(5.0))]"
    );
    assert_eq!(
        render(br#"<c r="B1"/><c><v>5</v></c>"#),
        "width 3 [(2, Float(5.0))]"
    );
}

#[test]
fn a_cell_in_an_earlier_row_than_its_own_is_refused() {
    let result = render(br#"<c r="B1"><v>1</v></c></row><row r="2"><c r="A1"><v>2</v></c>"#);
    assert!(result.contains("cell coordinate"), "{result}");
}
