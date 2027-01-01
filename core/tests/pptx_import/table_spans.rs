use iqleb_core::rich_content::{CellSpan, ObjectContent, MAX_TABLE_SPANS};

use super::support::{deck_with_slide, objects, read_parts};

fn table_with(grid: usize, rows: &[Vec<&str>]) -> String {
    let columns = "<a:gridCol w=\"914400\"/>".repeat(grid);
    let rows: String = rows
        .iter()
        .map(|cells| {
            let cells: String = cells
                .iter()
                .map(|attributes| {
                    format!(
                        "<a:tc{attributes}><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"en-US\"/></a:p></a:txBody><a:tcPr/></a:tc>"
                    )
                })
                .collect();
            format!("<a:tr h=\"370840\">{cells}</a:tr>")
        })
        .collect();
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"10\" name=\"Table\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"2743200\" cy=\"1112520\"/></p:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr/><a:tblGrid>{columns}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"
    )
}

fn spans_of(grid: usize, rows: &[Vec<&str>]) -> Vec<CellSpan> {
    let deck = read_parts(&deck_with_slide("", &table_with(grid, rows)));
    let object = objects(&deck, 0).into_iter().next().expect("table");
    assert!(matches!(object.content, ObjectContent::Table(_)));
    object.detail.table.as_ref().expect("detail").spans.clone()
}

fn span(row: usize, column: usize, rows: usize, columns: usize) -> CellSpan {
    CellSpan {
        row,
        column,
        rows,
        columns,
    }
}

#[test]
fn a_block_span_is_read_from_the_origin_cell() {
    let spans = spans_of(
        3,
        &[
            vec![" gridSpan=\"2\" rowSpan=\"2\"", " hMerge=\"1\"", ""],
            vec![" vMerge=\"1\"", " hMerge=\"1\" vMerge=\"1\"", ""],
        ],
    );
    assert_eq!(spans, [span(0, 0, 2, 2)]);
}

#[test]
fn a_row_only_and_a_column_only_span_are_read() {
    let spans = spans_of(
        3,
        &[
            vec![" gridSpan=\"3\"", " hMerge=\"1\"", " hMerge=\"1\""],
            vec![" rowSpan=\"2\"", "", ""],
            vec![" vMerge=\"1\"", "", ""],
        ],
    );
    assert_eq!(spans, [span(0, 0, 1, 3), span(1, 0, 2, 1)]);
}

#[test]
fn spans_past_the_table_edge_are_clamped() {
    let spans = spans_of(2, &[vec![" gridSpan=\"9\"", ""], vec!["", ""]]);
    assert_eq!(spans, [span(0, 0, 1, 2)]);
}

#[test]
fn overlapping_spans_keep_the_first() {
    let spans = spans_of(
        2,
        &[
            vec![" gridSpan=\"2\" rowSpan=\"2\"", " hMerge=\"1\""],
            vec![" vMerge=\"1\"", " gridSpan=\"2\""],
        ],
    );
    assert_eq!(spans, [span(0, 0, 2, 2)]);
}

#[test]
fn a_merge_flag_without_an_origin_adds_no_span() {
    let spans = spans_of(2, &[vec!["", " hMerge=\"1\""]]);
    assert!(spans.is_empty());
}

fn many(count: usize) -> usize {
    let rows: Vec<Vec<&str>> = (0..count)
        .map(|_| vec![" gridSpan=\"2\"", " hMerge=\"1\""])
        .collect();
    spans_of(2, &rows).len()
}

#[test]
fn the_span_count_stops_at_the_limit() {
    assert_eq!(many(MAX_TABLE_SPANS), MAX_TABLE_SPANS);
    assert_eq!(many(MAX_TABLE_SPANS + 1), MAX_TABLE_SPANS);
    assert_eq!(many(8 * MAX_TABLE_SPANS), MAX_TABLE_SPANS);
}

#[test]
fn a_zero_or_negative_span_counts_as_one() {
    let spans = spans_of(
        2,
        &[vec![" gridSpan=\"0\" rowSpan=\"-3\"", ""], vec!["", ""]],
    );
    assert!(spans.is_empty());
}
