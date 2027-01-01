use super::support::{document, links, plain, rect_text, EXAMPLE};

const PIECES: usize = 600;

fn content(first: &str) -> String {
    format!(
        "BT /F1 0.5 Tf 72 700 Td [({first}) {}] TJ ET\n",
        "(x ) ".repeat(PIECES - 1)
    )
}

fn over_pieces() -> String {
    format!(
        "<< /Type /Annot /Subtype /Link /Rect {} /A << /S /URI /URI ({EXAMPLE}) >> >>",
        rect_text([73.0, 699.0, 75.0, 701.0])
    )
}

#[test]
fn a_line_with_a_dropped_character_carries_no_link() {
    let document = document(&plain(&content("\\001x "), &[over_pieces()]));

    assert!(links(&document).is_empty());
}

#[test]
fn the_same_line_without_the_dropped_character_is_linked() {
    let document = document(&plain(&content("x "), &[over_pieces()]));

    assert!(!links(&document).is_empty());
}
