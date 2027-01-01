use super::*;

const TRAILING_HEAD: &str = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>1</v></c></row>"#;

fn walk_after_head(tail: &str) -> Vec<Vec<Data>> {
    rows_of(&format!("{TRAILING_HEAD}{tail}"))
}

#[test]
fn trailing_style_only_rows_are_not_emitted() {
    let rows = walk_after_head(
        r#"<row r="3"><c r="A3" s="1"/></row>
           <row r="4"><c r="A4" s="1" t="n"></c></row>
           <row r="5" ht="30" customHeight="1"/>
           <row r="9"><c r="A9" s="1"/></row>"#,
    );
    assert_eq!(rows.len(), 2);
}

#[test]
fn style_only_rows_before_content_stay_null_rows() {
    let rows = walk_after_head(
        r#"<row r="3"><c r="A3" s="1"/></row>
           <row r="4"/>
           <row r="5"><c r="A5"><v>5</v></c></row>
           <row r="6"><c r="A6" s="1"/></row>"#,
    );
    assert_eq!(rows.len(), 5);
    assert!(matches!(rows[4][0], Data::Float(f) if f == 5.0));
}

#[test]
fn trailing_rows_with_typed_or_formula_content_are_kept() {
    let rows = walk_after_head(
        r#"<row r="3"><c r="A3" t="e"><v>#N/A</v></c></row>
           <row r="4"><c r="A4" t="b"><v>1</v></c></row>
           <row r="5"><c r="A5"><f>A2</f></c></row>
           <row r="6"><c r="A6" t="inlineStr"><is><t></t></is></c></row>"#,
    );
    assert_eq!(rows.len(), 6);
}

#[test]
fn a_style_only_cell_beside_a_value_keeps_its_row() {
    let rows = walk_after_head(r#"<row r="3"><c r="A3" s="1"/><c r="B3"><v>2</v></c></row>"#);
    assert_eq!(rows.len(), 3);
}

#[test]
fn only_a_header_row_is_one_emitted_row() {
    let rows = rows_of(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>"#);
    assert_eq!(rows.len(), 1);
}
