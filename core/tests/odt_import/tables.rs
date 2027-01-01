use super::support::*;

fn grid(rows: &[&[&str]]) -> String {
    let mut table = String::from(
        "<table:table table:name=\"T\"><table:table-column table:number-columns-repeated=\"2\"/>",
    );
    for row in rows {
        table.push_str("<table:table-row>");
        for cell in *row {
            table.push_str(&format!(
                "<table:table-cell office:value-type=\"string\"><text:p>{cell}</text:p></table:table-cell>"
            ));
        }
        table.push_str("</table:table-row>");
    }
    table.push_str("</table:table>");
    table
}

#[test]
fn a_simple_table_keeps_rows_cells_and_text() {
    let document = read_body(&grid(&[&["Name", "Qty"], &["Ünï", "١٢٣"], &["", "x"]]));
    let tables = tables(&document);
    assert_eq!(
        cell_texts(tables[0]),
        [vec!["Name", "Qty"], vec!["Ünï", "١٢٣"], vec!["", "x"]]
    );
    assert!(document.diagnostics.is_empty());
}

#[test]
fn merged_cells_are_written_as_separate_cells_and_reported() {
    let document = read_body(
        "<table:table><table:table-row><table:table-cell table:number-columns-spanned=\"2\"><text:p>wide</text:p></table:table-cell><table:covered-table-cell/></table:table-row><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>",
    );
    assert_eq!(
        cell_texts(tables(&document)[0]),
        [vec!["wide", ""], vec!["a", "b"]]
    );
    assert_eq!(diagnostic_constructs(&document), ["table cell span"]);
}

#[test]
fn repeats_above_the_limit_are_dropped_and_reported() {
    let document = read_body(
        "<table:table><table:table-row table:number-rows-repeated=\"100000\"><table:table-cell><text:p>r</text:p></table:table-cell></table:table-row></table:table>",
    );
    assert_eq!(tables(&document)[0].rows.len(), 256);
    assert_eq!(diagnostic_constructs(&document), ["repeated table cells"]);
}

#[test]
fn ragged_rows_are_padded_to_the_widest_row() {
    let document = read_body(&grid(&[&["a"], &["b", "c"]]));
    assert_eq!(
        cell_texts(tables(&document)[0]),
        [vec!["a", ""], vec!["b", "c"]]
    );
}

#[test]
fn a_nested_table_is_flattened_into_its_cell_and_reported() {
    let document = read_body(
        "<table:table><table:table-row><table:table-cell><text:p>outer</text:p><table:table><table:table-row><table:table-cell><text:p>inner</text:p></table:table-cell></table:table-row></table:table></table:table-cell></table:table-row></table:table>",
    );
    assert_eq!(cell_texts(tables(&document)[0]), [vec!["outer|inner"]]);
    assert_eq!(diagnostic_constructs(&document), ["nested table"]);
}

#[test]
fn text_around_a_table_keeps_its_order() {
    let document = read_body(&format!(
        "<text:p>before</text:p>{}<text:p>after</text:p>",
        grid(&[&["x", "y"]])
    ));
    assert_eq!(blocks(&document).len(), 3);
    assert_eq!(paragraph_texts(&document), ["before", "after"]);
}

#[test]
fn an_empty_table_is_dropped() {
    let document = read_body("<table:table/>");
    assert!(blocks(&document).is_empty());
}
