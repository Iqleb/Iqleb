use super::support::*;
use iqleb_core::rich_content::{MarkupReadError, MarkupSyntax};

#[test]
fn a_ruled_heading_over_two_columns_leaves_no_rule_behind() {
    let document = rst(
        "=====  =====  =====\nboth          last\n------------  -----\none    two    c\n=====  =====  =====\n1      2      3\n===================\n",
    );
    assert_eq!(
        plain(&document),
        "both |  | last\none | two | c\n1      2      3 |  |"
    );
    assert_eq!(count_of(&document, "table"), 1);
}

#[test]
fn dashes_that_fit_no_column_are_data() {
    let document = rst("=====  =====\na      b\n=====  =====\n-      -\n=====  =====\n");
    assert_eq!(plain(&document), "a | b\n- | -");
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
}

#[test]
fn a_blank_line_does_not_end_a_simple_table() {
    let document =
        rst("===  ===\na    b\n===  ===\n1    2\n\n     3\n4    5\n===  ===\n\nAfter.\n");
    assert_eq!(plain(&document), "a | b\n1 | 2 / 3\n4 | 5\n\nAfter.");
}

#[test]
fn a_cell_over_two_rows_keeps_its_text_together() {
    let document = rst(
        "+-------+-------+\n| one   | two   |\n+-------+ rows  |\n| three | long  |\n+-------+-------+\n",
    );
    assert_eq!(plain(&document), "one | two rows long\nthree |");
    assert_eq!(count_of(&document, "table"), 1);
}

#[test]
fn a_column_that_starts_below_the_top_border_is_split() {
    let document =
        rst("+-----------+\n| wide      |\n+-----+-----+\n| a   | b   |\n+-----+-----+\n");
    assert_eq!(plain(&document), "wide | \na | b");
}

#[test]
fn a_list_in_a_cell_keeps_one_paragraph_per_item() {
    let document = rst("+---------+\n| * one   |\n|   more  |\n| * two   |\n+---------+\n");
    assert_eq!(plain(&document), "• one more / • two");
    assert_eq!(count_of(&document, "table"), 1);
}

#[test]
fn a_directive_in_a_cell_is_read() {
    let document = rst(
        "+----------------------+---+\n| .. image:: a.png     | b |\n|    :alt: Logo        |   |\n+----------------------+---+\n",
    );
    assert_eq!(plain(&document), "[image: Logo] | b");
    assert_eq!(count_of(&document, "image"), 1);
}

#[test]
fn a_table_in_a_cell_becomes_one_paragraph_per_row() {
    let document = rst(
        "+---------------+\n| Outer.        |\n|               |\n| +---+---+     |\n| | a | b |     |\n| +---+---+     |\n| | 1 | 2 |     |\n| +---+---+     |\n+---------------+\n",
    );
    assert_eq!(plain(&document), "Outer. / a; b / 1; 2");
}

#[test]
fn a_grid_with_a_broken_border_keeps_its_text() {
    let document = rst("+-----+-----+\n| a   | b   |\n+-----+--\n| 1   | 2   |\n+-----+-----+\n");
    let read = plain(&document);
    for text in ["a", "b", "1", "2"] {
        assert!(read.contains(text), "{read}");
    }
}

#[test]
fn a_numbered_list_in_a_cell_keeps_its_numbers() {
    let document = rst("+--------+\n| 1. one |\n| #. two |\n+--------+\n");
    assert_eq!(plain(&document), "1. one / 2. two");
    assert_eq!(count_of(&document, "table"), 1);
}

#[test]
fn a_literal_block_in_a_cell_is_code() {
    let document =
        rst("+--------+---+\n| Run::  | b |\n|        |   |\n|   *x*  |   |\n+--------+---+\n");
    assert_eq!(plain(&document), "Run: / *x* | b");
    assert_eq!(count_of(&document, "table"), 1);
}

#[test]
fn dots_at_the_start_of_a_cell_are_text() {
    let document = rst("+---------+--------+\n| ...etc  | ../up  |\n+---------+--------+\n");
    assert_eq!(plain(&document), "...etc | ../up");
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
}

#[test]
fn a_table_ends_before_the_text_and_the_table_after_it() {
    for (rule, row, cells) in [
        ("===  ===", "a    b", "a | b"),
        ("==========  ====", "a           b", "a | b"),
    ] {
        let table = format!("{rule}\n{row}\n{rule}\n");
        let document = rst(&format!("{table}text after\n\nShort.\n\n* item\n\n{table}"));
        assert_eq!(
            plain(&document),
            format!("{cells}\n\ntext after\n\nShort.\n\n• item\n\n{cells}")
        );
    }
}

#[test]
fn a_ruled_row_after_a_blank_line_stays_in_the_table() {
    let document = rst(
        "===  ===  ===\nA    B    R\n===  ===  ===\nno   no   no\n\none two   x\n--------  ---\nyes  yes  yes\n===  ===  ===\n",
    );
    assert_eq!(
        plain(&document),
        "A | B | R\nno | no | no\none two |  | x\nyes | yes | yes"
    );
}

#[test]
fn a_table_with_too_many_cells_is_refused() {
    let border = "= ".repeat(4_000);
    let text = format!("{border}\nx\n{}y\n{border}\n", "\n".repeat(1_000));
    let error = refused(&text, MarkupSyntax::Rst);
    assert!(
        matches!(
            error,
            MarkupReadError::LimitExceeded {
                resource: "table cells",
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn text_that_runs_over_the_right_border_keeps_every_character() {
    for row in ["| c   | too long |", "| c   | too long"] {
        let document = rst(&format!(
            "+-----+-----+\n| a   | b   |\n+-----+-----+\n{row}\n+-----+-----+\n"
        ));
        assert_eq!(plain(&document), "a | b\nc | too long");
    }
}

#[test]
fn a_heading_as_wide_as_the_table_before_it_stays_a_heading() {
    let document = rst("===  ===\na    b\n===  ===\ntext after\n\nHeading!\n========\n\nMore.\n");
    assert_eq!(plain(&document), "a | b\n\ntext after\n\nHeading!\n\nMore.");
}

#[test]
fn text_beside_a_grid_is_kept() {
    let document =
        rst("+-----+-----+\n| a   | b   |\n+-----+-----+\n| c   | d   | extra\n+-----+-----+\n");
    assert_eq!(plain(&document), "a | b\nc | d extra");
}

#[test]
fn a_box_drawn_inside_a_cell_over_two_rows_is_its_text() {
    let document = rst(
        "+---+--------+\n| A | c      |\n+---+--+     |\n| B |x |     |\n|   +--+     |\n+---+--------+\n",
    );
    let read = plain(&document);
    let rows: Vec<&str> = read.lines().collect();
    assert_eq!(rows.len(), 2, "{read}");
    assert!(rows[0].starts_with("A | c"), "{read}");
    assert!(rows[0].contains('x'), "{read}");
    assert!(rows[1].starts_with("B |"), "{read}");
}

#[test]
fn a_quoted_csv_table_field_over_several_lines_stays_one_cell() {
    let expected = markdown(&rst(".. csv-table::\n\n   a,one two,c\n   d,e,f\n"));
    for table in [
        ".. csv-table::\n\n   a,\"one\n   two\",c\n   d,e,f\n",
        ".. csv-table::\n\n   a,\"one\n\n   two\",c\n\n   d,e,f\n",
        ".. csv-table::\n\n   a,\"\n   one two\",c\n   d,e,f\n",
        ".. csv-table::\n\n   a,\"one\n   two\"  ,c\n   d,e,f\n",
        ".. csv-table::\n   :quote: '\n\n   a,'one\n   two',c\n   d,e,f\n",
        ".. csv-table::\n   :delim: space\n\n   a \"one\n   two\" c\n   d e f\n",
    ] {
        assert_eq!(markdown(&rst(table)), expected, "{table}");
    }
}

#[test]
fn several_quoted_csv_table_fields_can_run_over_lines_in_one_row() {
    let split = rst(".. csv-table::\n\n   \"a \"\"q\"\"\n   b\"\"\",\"c\n   d\",e\n   f,g,h\n");
    let joined = rst(".. csv-table::\n\n   \"a \"\"q\"\" b\"\"\",c d,e\n   f,g,h\n");
    assert_eq!(markdown(&split), markdown(&joined));
}

#[test]
fn a_csv_table_quote_that_never_closes_ends_with_its_line() {
    let expected = markdown(&rst(
        ".. csv-table::\n\n   a,\"open,c\"\n   d,e,f\n   g,h,i\n",
    ));
    for rows in ["d,\"e\",f\n   g,h,i", "d,e,f\n   g,h,i"] {
        let table = format!(".. csv-table::\n\n   a,\"open,c\n   {rows}\n");
        assert_eq!(markdown(&rst(&table)), expected, "{table}");
    }
}

#[test]
fn some_csv_table_rows_never_take_in_a_later_line() {
    for (table, same) in [
        (
            ".. csv-table::\n   :quote: ,\n\n   a,,b\n   c,\n   d,e\n",
            ".. csv-table::\n\n   a,b\n   c,\n   d,e\n",
        ),
        (
            ".. csv-table::\n   :quote: space\n\n   a, b\n   c ,d\n   e,f\n",
            ".. csv-table::\n\n   a,b\n   c,d\n   e,f\n",
        ),
    ] {
        assert_eq!(markdown(&rst(table)), markdown(&rst(same)), "{table}");
    }
}
