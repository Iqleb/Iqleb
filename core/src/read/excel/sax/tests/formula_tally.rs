use super::*;

fn summary_of(xml: &str) -> WalkSummary {
    let wrapped = format!("<worksheet><sheetData>{xml}</sheetData></worksheet>");
    walk_sheet(
        wrapped.as_bytes(),
        "xl/worksheets/sheet1.xml",
        &no_styles(),
        &SharedStrings::empty(),
        false,
        RowBound::UNBOUNDED,
        |_| Ok(()),
    )
    .unwrap()
}

#[test]
fn formula_cells_are_counted_per_column_with_unresolved_ones_apart() {
    let summary = summary_of(
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>A1</f><v></v></c></row>
           <row r="2"><c r="A2"><f>1+1</f><v>2</v></c><c r="B2"><f>A2</f><v>0</v></c><c r="C2"><f t="shared" si="0"/></c></row>
           <row r="3"><c r="B3"><f>A3</f></c><c r="C3" t="str"><f>"a"</f><v></v></c><c r="D3"><f>x</f><v/></c></row>"#,
    );
    let counts = |formulas, unresolved| FormulaCounts {
        formulas,
        unresolved,
    };
    assert_eq!(
        summary.formulas,
        [counts(1, 0), counts(3, 2), counts(2, 1), counts(1, 1)]
    );
}

#[test]
fn an_empty_string_formula_row_is_content_but_not_an_uncalculated_formula() {
    let xml = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2" s="1" t="str"><f>""</f><v></v></c></row>"#;
    assert!(summary_of(xml).formulas.is_empty());
    let rows = rows_of(xml);
    assert_eq!(rows.len(), 2);
    assert!(matches!(&rows[1][0], Data::String(s) if s.is_empty()));
}

#[test]
fn cells_without_formulas_leave_the_tally_empty() {
    let summary = summary_of(
        r#"<row r="1"><c r="A1" t="str"><v>x</v></c><c r="B1"><v></v></c><c r="C1" t="e"><v>#N/A</v></c></row>"#,
    );
    assert!(summary.formulas.is_empty());
}
