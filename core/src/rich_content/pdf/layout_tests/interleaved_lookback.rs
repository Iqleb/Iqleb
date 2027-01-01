use super::super::test_support::*;

const HELLO: &str = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (Hello) Tj ET ";
const WORLD: &str = "BT /F1 12 Tf 1 0 0 1 103.336 700 Tm (world) Tj ET";

fn fillers(count: usize) -> String {
    (0..count)
        .map(|index| {
            format!(
                "BT /F1 12 Tf 1 0 0 1 72 {y} Tm (L) Tj ET ",
                y = 40 + 14 * index
            )
        })
        .collect()
}

fn page(content: &str) -> Vec<u8> {
    font_pdf(content, &[HELVETICA])
}

#[test]
fn the_nearest_line_that_fits_takes_the_piece() {
    let text = converts(&page(&format!(
        "{HELLO}BT 1 0 0 1 80 700 Tm (Hi) Tj ET BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET BT /F1 12 Tf 1 0 0 1 100 700 Tm (world) Tj ET"
    )));
    assert!(text.contains("\"Hi world\""), "{text}");
    assert!(text.contains("\"Hello\""), "{text}");
}

#[test]
fn a_line_sixteen_lines_back_is_joined_and_seventeen_back_still_refuses() {
    let joined = converts(&page(&format!("{HELLO}{}{WORLD}", fillers(15))));
    assert!(joined.contains("\"Hello world\""), "{joined}");
    assert!(refusal(&page(&format!("{HELLO}{}{WORLD}", fillers(16)))).contains("side by side"));
}

#[test]
fn a_join_among_many_lines_continues_the_right_line() {
    let text = converts(&page(&format!(
        "{}{HELLO}BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET {WORLD}",
        fillers(20)
    )));
    assert!(text.contains("\"Hello world\""), "{text}");
}

#[test]
fn a_piece_of_another_size_on_the_same_top_is_not_joined() {
    assert!(refusal(&page(&format!(
        "{HELLO}BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET BT 1 0 0 1 103.336 688 Tm (world) Tj ET"
    )))
    .contains("side by side"));
}

#[test]
fn a_piece_that_follows_a_letter_closely_after_other_text_joins_it() {
    let text = converts(&page(
        "BT /F1 12 Tf 1 0 0 1 72 700 Tm (H) Tj ET BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET BT /F1 12 Tf 1 0 0 1 81.02 700 Tm (2O) Tj ET",
    ));
    assert!(text.contains("\"H2O\""), "{text}");
}
