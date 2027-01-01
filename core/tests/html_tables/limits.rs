use iqleb_core::OutputFormat;

use super::support::{convert_table, refusal, staged};

#[test]
fn a_column_span_beyond_the_column_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut html = String::from("<table>");
    for _ in 0..3 {
        html.push_str(
            "<tr><td colspan=1000>a</td><td colspan=1000>b</td><td colspan=1000>c</td></tr>",
        );
    }
    html.push_str("</table>");
    let input = staged(dir.path(), "wide", html.as_bytes());
    let message = refusal(&input, None);
    assert!(message.contains("table columns"), "{message}");
}

#[test]
fn row_spans_cannot_multiply_cells_past_the_cell_limit() {
    let dir = tempfile::tempdir().unwrap();
    let mut html = String::from("<table><tr>");
    for _ in 0..2000 {
        html.push_str("<td rowspan=65534>x</td>");
    }
    html.push_str("</tr>");
    for _ in 0..3000 {
        html.push_str("<tr></tr>");
    }
    html.push_str("</table>");
    let input = staged(dir.path(), "tall", html.as_bytes());
    let message = refusal(&input, None);
    assert!(message.contains("expanded table cells"), "{message}");
}

#[test]
fn deeply_nested_tables_are_refused_by_the_depth_limit() {
    let dir = tempfile::tempdir().unwrap();
    let depth = 300;
    let html = "<table><tr><td>".repeat(depth) + "x" + &"</td></tr></table>".repeat(depth);
    let input = staged(dir.path(), "deep", html.as_bytes());
    let message = refusal(&input, None);
    assert!(message.contains("nesting depth"), "{message}");
}

#[test]
fn a_table_of_the_column_limit_itself_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let html = "<table><tr><td colspan=1000>a</td><td colspan=1000>b</td><td colspan=48>c</td></tr></table>";
    let input = staged(dir.path(), "limit", html.as_bytes());
    assert!(convert_table(&input, OutputFormat::Csv, None).is_ok());
}
