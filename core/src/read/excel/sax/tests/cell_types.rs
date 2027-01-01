use super::*;

#[test]
fn plain_numeric_and_inline_string_cells() {
    let rows = rows_of(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>7</v></c></row>"#,
    );
    assert_eq!(rows.len(), 2);
    assert!(matches!(&rows[0][0], Data::String(s) if s == "id"));
    assert!(matches!(rows[1][0], Data::Float(f) if f == 7.0));
}

#[test]
fn boolean_and_error_cells() {
    let rows = rows_of(
        r#"<row><c t="b"><v>1</v></c><c t="b"><v>0</v></c><c t="e"><v>#DIV/0!</v></c></row>"#,
    );
    assert!(matches!(rows[0][0], Data::Bool(true)));
    assert!(matches!(rows[0][1], Data::Bool(false)));
    assert!(matches!(rows[0][2], Data::Error(_)));
}

#[test]
fn iso_date_cells_decode_to_datetime_iso_or_empty() {
    let rows = rows_of(
        r#"<row><c r="A1" t="d"><v>2024-03-15</v></c><c r="B1" t="d"><v>2024-03-15T10:30:00</v></c><c r="C1" t="d"><v>   </v></c><c r="D1" t="d"><v></v></c></row>"#,
    );
    assert!(matches!(&rows[0][0], Data::DateTimeIso(s) if s == "2024-03-15"));
    assert!(matches!(&rows[0][1], Data::DateTimeIso(s) if s == "2024-03-15T10:30:00"));
    assert!(is_empty(&rows[0][2]));
    assert!(is_empty(&rows[0][3]));
}

#[test]
fn formula_cached_values_numeric_and_string() {
    let rows = rows_of(
        r#"<row><c r="A1"><f>SUM(B1:B2)</f><v>15</v></c><c r="B1" t="str"><f>"x"&amp;"y"</f><v>xy</v></c></row>"#,
    );
    assert!(matches!(rows[0][0], Data::Float(f) if f == 15.0));
    assert!(matches!(&rows[0][1], Data::String(s) if s == "xy"));
}

#[test]
fn a_date_styled_numeric_cell_becomes_datetime() {
    let styles = vec![Classification::Other, Classification::DateTime];
    let rows = walk(
        r#"<row><c r="A1" s="1"><v>45000</v></c></row>"#,
        &styles,
        &SharedStrings::empty(),
    );
    match &rows[0][0] {
        Data::DateTime(edt) => assert!(edt.is_datetime()),
        other => panic!("expected DateTime, got {other:?}"),
    }
}

#[test]
fn a_timedelta_styled_numeric_cell_is_not_a_point_in_time() {
    let styles = vec![Classification::TimeDelta];
    let rows = walk(
        r#"<row><c r="A1" s="0"><v>0.5</v></c></row>"#,
        &styles,
        &SharedStrings::empty(),
    );
    match &rows[0][0] {
        Data::DateTime(edt) => assert!(!edt.is_datetime()),
        other => panic!("expected a duration DateTime, got {other:?}"),
    }
}
