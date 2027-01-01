use super::test_support::*;

fn cell(size: i32, x: i32, y: i32, text: &str) -> String {
    format!("BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET ")
}

#[test]
fn a_header_row_above_a_table_does_not_make_the_page_crowded() {
    let mut content = cell(6, 36, 770, "H1") + &cell(6, 120, 770, "H2");
    for row in 0..3 {
        for column in 0..3 {
            content += &cell(
                6,
                36 + 22 * column,
                740 - 7 * row,
                &format!("c{row}{column}"),
            );
        }
    }
    let text = converts(&font_pdf(&content, &[HELVETICA_WIN_ANSI]));
    assert!(text.contains("Table("), "{text}");
    assert!(text.contains("text: \"H2\""), "{text}");
    assert!(text.contains("text: \"c22\""), "{text}");
}

#[test]
fn a_row_item_of_several_words_is_split_across_the_columns_of_its_table() {
    let mut content = String::new();
    for row in 0..2 {
        for (x, letter) in [(36, "a"), (66, "b"), (98, "c")] {
            content += &cell(12, x, 740 - 16 * row, letter);
        }
    }
    content += &cell(12, 36, 708, "aaaa bbbb cccc\\001");
    let text = converts(&font_pdf(&content, &[HELVETICA_WIN_ANSI]));
    for word in ["aaaa", "bbbb", "cccc"] {
        assert!(text.contains(&format!("text: \"{word}\"")), "{text}");
    }
    assert!(!text.contains("aaaa bbbb"), "{text}");
}
