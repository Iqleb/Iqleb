use super::*;

#[test]
fn implied_columns_place_cells_sequentially() {
    let rows = rows_of(
        r#"<row><c t="inlineStr"><is><t>a</t></is></c><c t="inlineStr"><is><t>b</t></is></c><c t="inlineStr"><is><t>c</t></is></c></row>"#,
    );
    assert_eq!(rows[0].len(), 3);
    for (i, expect) in ["a", "b", "c"].iter().enumerate() {
        assert!(matches!(&rows[0][i], Data::String(s) if s == expect));
    }
}

#[test]
fn explicit_column_leaves_a_gap_of_empties() {
    let rows = rows_of(r#"<row><c r="A1"><v>1</v></c><c r="D1"><v>4</v></c></row>"#);
    assert_eq!(rows[0].len(), 4);
    assert!(matches!(rows[0][0], Data::Float(f) if f == 1.0));
    assert!(is_empty(&rows[0][1]));
    assert!(is_empty(&rows[0][2]));
    assert!(matches!(rows[0][3], Data::Float(f) if f == 4.0));
}

#[test]
fn leading_blank_rows_are_trimmed_not_emitted() {
    let rows = rows_of(
        r#"<row r="1"/>
           <row r="2"><c r="A2"/></row>
           <row r="3"><c r="A3" t="inlineStr"><is><t>header</t></is></c></row>
           <row r="4"><c r="A4"><v>1</v></c></row>"#,
    );
    assert_eq!(rows.len(), 2);
    assert!(matches!(&rows[0][0], Data::String(s) if s == "header"));
    assert!(matches!(rows[1][0], Data::Float(f) if f == 1.0));
}

#[test]
fn a_mid_sheet_gap_is_filled_with_all_null_rows() {
    let rows = rows_of(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>1</v></c></row>
           <row r="5"><c r="A5"><v>5</v></c></row>"#,
    );
    assert_eq!(rows.len(), 5);
    assert!(matches!(&rows[0][0], Data::String(s) if s == "id"));
    assert!(matches!(rows[1][0], Data::Float(f) if f == 1.0));
    assert!(rows[2].is_empty());
    assert!(rows[3].is_empty());
    assert!(matches!(rows[4][0], Data::Float(f) if f == 5.0));
}

#[test]
fn a_row_number_past_excels_grid_is_dropped_whole() {
    let rows = rows_of(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>1</v></c></row>
           <row r="2000000"/>"#,
    );
    assert_eq!(rows.len(), 2);
}

#[test]
fn a_self_closing_row_is_an_all_null_row_once_started() {
    let rows = rows_of(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"/>
           <row r="3"><c r="A3"><v>3</v></c></row>"#,
    );
    assert_eq!(rows.len(), 3);
    assert!(rows[1].is_empty());
}
