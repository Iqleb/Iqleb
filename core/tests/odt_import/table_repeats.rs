use super::support::*;
use iqleb_core::rich_content::Document;

fn repeated_row(rows: &str) -> Document {
    read_body(&format!(
        "<table:table><table:table-row table:number-rows-repeated=\"{rows}\"><table:table-cell><text:p>r</text:p></table:table-cell></table:table-row></table:table>"
    ))
}

fn repeated_cell(columns: &str) -> Document {
    read_body(&format!(
        "<table:table><table:table-row><table:table-cell table:number-columns-repeated=\"{columns}\"><text:p>r</text:p></table:table-cell></table:table-row></table:table>"
    ))
}

#[test]
fn a_row_repeat_of_exactly_the_limit_is_kept_without_a_report() {
    let document = repeated_row("256");
    assert_eq!(tables(&document)[0].rows.len(), 256);
    assert!(diagnostic_constructs(&document).is_empty());
}

#[test]
fn a_row_repeat_one_above_the_limit_is_reported() {
    let document = repeated_row("257");
    assert_eq!(tables(&document)[0].rows.len(), 256);
    assert_eq!(diagnostic_constructs(&document), ["repeated table cells"]);
}

#[test]
fn a_cell_repeat_of_exactly_the_limit_is_kept_without_a_report() {
    let document = repeated_cell("256");
    assert_eq!(tables(&document)[0].rows[0].cells.len(), 256);
    assert!(diagnostic_constructs(&document).is_empty());
}

#[test]
fn a_cell_repeat_one_above_the_limit_is_reported() {
    let document = repeated_cell("257");
    assert_eq!(tables(&document)[0].rows[0].cells.len(), 256);
    assert_eq!(diagnostic_constructs(&document), ["repeated table cells"]);
}

#[test]
fn a_repeat_count_padded_with_whitespace_is_honoured() {
    let document = repeated_cell(" 3 ");
    assert_eq!(tables(&document)[0].rows[0].cells.len(), 3);
}

fn full_rows(elements: usize) -> String {
    let row = "<table:table-row table:number-rows-repeated=\"256\"><table:table-cell table:number-columns-repeated=\"256\"><text:p>r</text:p></table:table-cell></table:table-row>";
    format!("<table:table>{}</table:table>", row.repeat(elements))
}

#[test]
fn a_table_charges_two_nodes_per_cell_against_the_model_limit() {
    let document = read_body(&full_rows(3));
    assert_eq!(tables(&document)[0].rows.len(), 768);
}

#[test]
fn a_table_above_the_model_node_limit_is_refused() {
    let package = Package::body("", &full_rows(4));
    assert_eq!(refusal(&package).0, "limit-exceeded");
}

#[test]
fn a_table_above_the_byte_limit_is_refused() {
    let text = "r".repeat(8 << 10);
    let package = Package::body(
        "",
        &format!("<table:table><table:table-row table:number-rows-repeated=\"256\"><table:table-cell table:number-columns-repeated=\"256\"><text:p>{text}</text:p></table:table-cell></table:table-row></table:table>"),
    );
    assert_eq!(refusal(&package).0, "limit-exceeded");
}

#[test]
fn repeated_cells_and_rows_keep_their_order_and_text() {
    let document = read_body(
        "<table:table><table:table-row table:number-rows-repeated=\"2\"><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell table:number-columns-repeated=\"2\"><text:p>b</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:p>c</text:p></table:table-cell></table:table-row></table:table>",
    );
    assert_eq!(
        cell_texts(tables(&document)[0]),
        [["a", "b", "b"], ["a", "b", "b"], ["c", "", ""]]
    );
}
