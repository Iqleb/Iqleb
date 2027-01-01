use super::support::{document, links, plain, rect_text, EXAMPLE};

const LINE_PIECES: usize = 512;
const PAGE_PIECES: usize = 32_768;

fn pieces(y: u32, count: usize) -> String {
    format!(
        "BT /F1 0.5 Tf 72 {y} Td [{}] TJ ET\n",
        "(x ) ".repeat(count)
    )
}

fn over_piece(y: u32, index: usize, target: &str) -> String {
    let left = 72.0 + 0.6 * index as f64;
    let rect = [left, f64::from(y) - 1.0, left + 0.35, f64::from(y) + 1.0];
    format!(
        "<< /Type /Annot /Subtype /Link /Rect {} /A << /S /URI /URI ({target}) >> >>",
        rect_text(rect)
    )
}

#[test]
fn the_last_extent_of_a_line_is_matched_and_the_next_is_not() {
    let annots = [
        over_piece(700, 0, EXAMPLE),
        over_piece(700, LINE_PIECES - 1, "https://example.com/last"),
        over_piece(700, LINE_PIECES, "https://example.com/past"),
    ];

    let document = document(&plain(&pieces(700, LINE_PIECES + 8), &annots));

    assert_eq!(
        links(&document),
        [
            ("x".to_owned(), EXAMPLE.to_owned()),
            ("x".to_owned(), "https://example.com/last".to_owned()),
        ]
    );
}

#[test]
fn the_last_extent_of_a_page_is_matched_and_the_next_is_not() {
    let rows = PAGE_PIECES / LINE_PIECES;
    let mut content = String::new();
    for row in 0..=rows {
        content.push_str(&pieces(780 - 2 * row as u32, LINE_PIECES));
    }
    let annots = [
        over_piece(780, 0, EXAMPLE),
        over_piece(
            780 - 2 * (rows as u32 - 1),
            LINE_PIECES - 1,
            "https://example.com/last",
        ),
        over_piece(780 - 2 * rows as u32, 0, "https://example.com/past"),
    ];

    let document = document(&plain(&content, &annots));

    assert_eq!(
        links(&document),
        [
            ("x".to_owned(), EXAMPLE.to_owned()),
            ("x".to_owned(), "https://example.com/last".to_owned()),
        ]
    );
}
