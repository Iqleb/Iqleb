use super::*;

#[test]
fn an_empty_sheet_emits_no_rows() {
    let rows = rows_of("");
    assert!(rows.is_empty());
}

#[test]
fn valid_empty_minimal_sheet_xml_still_succeeds() {
    assert_eq!(
        walk_raw("<worksheet><sheetData/></worksheet>").unwrap(),
        Vec::<Vec<Data>>::new()
    );
    assert_eq!(
        walk_raw("<worksheet><sheetData></sheetData></worksheet>").unwrap(),
        Vec::<Vec<Data>>::new()
    );
}

#[test]
fn a_namespace_prefixed_sheet_reads_like_an_unprefixed_one() {
    let rows = walk_raw(
        r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData><x:row r="1"><x:c r="A1" t="inlineStr"><x:is><x:t>id</x:t></x:is></x:c><x:c r="B1" t="str"><x:v>name</x:v></x:c></x:row><x:row r="2"><x:c r="A2"><x:v>7</x:v></x:c><x:c r="B2" t="inlineStr"><x:is><x:r><x:t>Ami</x:t></x:r><x:r><x:t>na</x:t></x:r></x:is></x:c></x:row><x:row r="3"/><x:row r="4"><x:c r="A4"><x:v>9</x:v></x:c><x:c r="B4"/></x:row></x:sheetData></x:worksheet>"#,
    )
    .unwrap();
    assert_eq!(
        rows,
        vec![
            vec![Data::String("id".into()), Data::String("name".into())],
            vec![Data::Float(7.0), Data::String("Amina".into())],
            vec![],
            vec![Data::Float(9.0), Data::Empty],
        ]
    );
    assert_eq!(
        walk_raw(
            r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData/></x:worksheet>"#
        )
        .unwrap(),
        Vec::<Vec<Data>>::new()
    );
}

#[test]
fn eof_inside_open_row_is_read_failed() {
    assert_read_failed(walk_raw(
        r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c>"#,
    ));
}

#[test]
fn eof_inside_open_cell_or_value_is_read_failed() {
    assert_read_failed(walk_raw(
        r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v>"#,
    ));
    assert_read_failed(walk_raw(
        r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1"#,
    ));
}

#[test]
fn eof_before_sheet_structure_closes_is_read_failed() {
    assert_read_failed(walk_raw(""));
    assert_read_failed(walk_raw("<notAWorksheet/>"));
    assert_read_failed(walk_raw("<worksheet/>"));
    assert_read_failed(walk_raw(r#"<worksheet><dimension ref="A1"/></worksheet>"#));
    assert_read_failed(walk_raw("<worksheet><sheetData>"));
    assert_read_failed(walk_raw("<worksheet><sheetData></sheetData>"));
}
