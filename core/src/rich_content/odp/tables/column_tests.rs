use super::{columns, MAX_TABLE_COLUMNS};
use crate::document_security::WorkControl;
use crate::rich_content::odp::styles::Styles;
use crate::rich_content::odp::tree::{parse_tree, TreeBudget};

fn widths(body: &str) -> Vec<Option<i64>> {
    let xml = format!(
        "<table:table xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\">{body}</table:table>"
    );
    let table = parse_tree(
        "content.xml",
        xml.as_bytes(),
        &mut TreeBudget::default(),
        &WorkControl::default(),
    )
    .expect("parse");
    let mut output = Vec::new();
    columns(&table, &mut output, &Styles::default());
    output
}

#[test]
fn the_widths_held_do_not_grow_with_the_file() {
    let column = "<table:table-column table:number-columns-repeated=\"256\"/>";
    for count in [100, 800] {
        let held = widths(&column.repeat(count));
        assert_eq!(held.len(), MAX_TABLE_COLUMNS);
        assert!(held.capacity() <= 2 * MAX_TABLE_COLUMNS);
    }
}

#[test]
fn grouped_columns_count_together() {
    let part = "<table:table-column table:number-columns-repeated=\"100\"/>";
    let grouped = format!("<table:table-columns>{part}</table:table-columns>");
    assert_eq!(widths(&format!("{part}{grouped}")).len(), 200);
    assert_eq!(
        widths(&format!("{part}{grouped}{grouped}{part}")).len(),
        MAX_TABLE_COLUMNS
    );
}
