use super::support::{blocks, diagnostic, document, paragraphs, tables, text, texts};
use iqleb_core::rich_content::{DocumentBlock, SimpleTable};

fn grid(table: &SimpleTable) -> Vec<Vec<String>> {
    table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    cell.paragraphs
                        .iter()
                        .map(text)
                        .collect::<Vec<_>>()
                        .join("/")
                })
                .collect()
        })
        .collect()
}

#[test]
fn captions_headers_and_rowspans_form_a_rectangular_grid() {
    let doc = document(
        "<table><caption>Cap</caption><tr><th>H1<th>H2<tr><td rowspan=2>a<td>b<tr><td>c</table>",
    );
    assert_eq!(texts(&doc), ["Cap"]);
    assert!(matches!(blocks(&doc)[0], DocumentBlock::Paragraph(_)));
    let table = tables(&doc)[0];
    assert_eq!(
        grid(table),
        [["H1", "H2"], ["a", "b"], ["", "c"]].map(|row| row.map(String::from).to_vec())
    );
    assert!(table.rows[0].cells[0].paragraphs[0].runs[0].style.bold);
    assert!(diagnostic(&doc, "merged table cells").is_some());
}

#[test]
fn colspans_and_ragged_rows_are_padded_with_empty_cells() {
    let doc = document("<table><tr><td colspan=2>x<tr><td>1<td>2<td>3</table>");
    assert_eq!(
        grid(tables(&doc)[0]),
        [["x", "", ""], ["1", "2", "3"]].map(|row| row.map(String::from).to_vec())
    );
}

#[test]
fn cells_hold_paragraphs_lists_and_nested_tables_as_text() {
    let doc = document(
        "<table><tr><td><p>one</p><p>two</p><td><ul><li>item</ul>\
         <td><table><tr><td>in1<td>in2</table>after</table>",
    );
    let grid = grid(tables(&doc)[0]);
    assert_eq!(grid[0][0], "one/two");
    assert_eq!(grid[0][1], "item");
    assert_eq!(grid[0][2], "in1 in2/after");
    assert!(diagnostic(&doc, "nested tables").is_some());
}

#[test]
fn an_empty_table_adds_no_block_and_images_in_cells_are_dropped() {
    let doc = document(
        "<table></table><table><tr><td><img src='data:image/png;base64,AAAA' alt='x'>y</table>",
    );
    assert_eq!(tables(&doc).len(), 1);
    assert!(doc.media.is_empty());
    assert!(paragraphs(&doc).is_empty());
}

#[test]
fn a_footer_written_before_the_body_follows_the_body_rows() {
    let doc = document(
        "<table><thead><tr><th>Item<th>Qty</thead><tfoot><tr><td>Total<td>3</tfoot>\
         <tbody><tr><td>a<td>1<tr><td>b<td>2</tbody></table>",
    );
    assert_eq!(
        grid(tables(&doc)[0]),
        [["Item", "Qty"], ["a", "1"], ["b", "2"], ["Total", "3"]]
            .map(|row| row.map(String::from).to_vec())
    );
}

#[test]
fn a_rowspan_ends_with_its_body_or_footer_in_either_order() {
    let body = "<tbody><tr><td rowspan=5>a<td>1<tr><td>2</tbody>";
    let footer = "<tfoot><tr><td rowspan=5>Total<td>3</tfoot>";
    for sections in [[footer, body], [body, footer]] {
        let doc = document(format!("<table>{}</table>", sections.concat()));
        assert_eq!(
            grid(tables(&doc)[0]),
            [["a", "1"], ["", "2"], ["Total", "3"]].map(|row| row.map(String::from).to_vec())
        );
    }
}
