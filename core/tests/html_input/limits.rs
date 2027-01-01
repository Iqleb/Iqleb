use super::support::{diagnostic, document, refuse};
use iqleb_core::rich_content::{read_html_bytes, HtmlReadError};

fn limit(error: HtmlReadError) -> &'static str {
    match error {
        HtmlReadError::LimitExceeded { resource, .. } => resource,
        other => panic!("not a limit refusal: {other:?}"),
    }
}

#[test]
fn pathological_nesting_is_refused() {
    let page = format!("{}x{}", "<div>".repeat(400), "</div>".repeat(400));
    assert_eq!(limit(refuse(page)), "nesting depth");
}

#[test]
fn nesting_within_the_limit_converts() {
    let page = format!("{}x{}", "<div>".repeat(100), "</div>".repeat(100));
    assert_eq!(super::support::texts(&document(page)), ["x"]);
}

#[test]
fn node_count_is_bounded() {
    let page = "<span></span>".repeat(600_000);
    assert_eq!(limit(refuse(page)), "node count");
}

#[test]
fn a_table_past_the_node_limit_is_refused() {
    let row = format!("<tr>\n{}</tr>\n", "<td>1</td>\n".repeat(12));
    let page = format!("<table>\n{}</table>", row.repeat(14_000));
    assert_eq!(limit(refuse(page)), "node count");
}

#[test]
fn text_after_an_end_tag_past_the_node_limit_is_refused() {
    let page = format!("{}</p>x", "<br>".repeat(499_996));
    assert_eq!(limit(refuse(page)), "node count");
}

#[test]
fn elements_the_parser_adds_itself_are_bounded_too() {
    for shift in 0..5 {
        let page = format!(
            "{}{}",
            "<br>".repeat(499_990 + shift),
            "<table><td>x</table>".repeat(20)
        );
        assert_eq!(limit(refuse(page)), "node count", "{shift}");
    }
}

#[test]
fn every_kind_of_element_past_the_node_limit_is_refused() {
    let filler = "<br>".repeat(499_990);
    for tail in [
        "<template><tr><td>y</template>x",
        "<select><option>x</select>y",
        "<b><i>x<p>y</b>z",
        "<a>x<div><a>y",
        "<svg><desc><p>x</svg>y",
    ] {
        let page = format!("{filler}{}", tail.repeat(20));
        assert_eq!(limit(refuse(page)), "node count", "{tail}");
    }
}

#[test]
fn the_node_limit_itself_is_accepted() {
    let page = |breaks: usize| format!("<p>x{}</p>", "<br>".repeat(breaks));
    let lines = super::support::texts(&document(page(499_994)));
    assert!(lines[0].starts_with('x'));
    assert_eq!(limit(refuse(page(499_995))), "node count");
}

#[test]
fn total_text_is_bounded() {
    let page = format!("<p>{}</p>", "a".repeat(9 * 1024 * 1024));
    assert_eq!(limit(refuse(page)), "text bytes");
}

#[test]
fn spanning_cells_cannot_multiply_into_a_huge_table() {
    let page = format!(
        "<table><tr>{}</table>",
        "<td colspan=1000></td>".repeat(300)
    );
    assert_eq!(limit(refuse(page)), "table cells");
    let page = format!(
        "<table><tr><td colspan=1000 rowspan=1000></td>{}</table>",
        "<tr>".repeat(1000)
    );
    assert_eq!(limit(refuse(page)), "table cells");
}

#[test]
fn oversized_input_is_refused_before_parsing() {
    let page = vec![b'a'; iqleb_core::rich_content::MAX_HTML_INPUT_BYTES + 1];
    assert!(matches!(refuse(page), HtmlReadError::InputTooLarge { .. }));
}

#[test]
fn cancellation_stops_the_read() {
    let error = read_html_bytes(b"<p>x</p>", &|| true).expect_err("cancelled");
    assert_eq!(error, HtmlReadError::Cancelled);
    assert_eq!(error.kind(), "cancelled");
}

#[test]
fn oversized_attributes_are_dropped_and_reported() {
    let doc = document(format!(
        "<p><a href='https://example.com' title='{}'>link</a></p>",
        "t".repeat(70 * 1024)
    ));
    assert!(diagnostic(&doc, "oversized attributes").is_some());
}

#[test]
fn foster_parenting_into_a_wide_parent_stays_fast() {
    let page = format!(
        "{}<table>{}</table>",
        "<p>x".repeat(30_000),
        "<b>y".repeat(30_000)
    );
    let _ = read_html_bytes(page.as_bytes(), &|| false);
}

#[test]
fn the_deepest_allowed_nesting_reads_on_a_small_stack() {
    let page = format!("{}x{}", "<div>".repeat(250), "</div>".repeat(250));
    let handle = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || super::support::texts(&document(page)))
        .expect("spawn");
    assert_eq!(handle.join().expect("no stack overflow"), ["x"]);
}
