use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, HeadingLevel};

fn heading_levels(text: &str) -> Vec<Option<HeadingLevel>> {
    rst(text).sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph.style.heading),
            _ => None,
        })
        .collect()
}

#[test]
fn adornment_styles_are_levelled_by_first_appearance() {
    let levels = heading_levels(
        "=====\nTitle\n=====\n\nBody\n\nPart\n====\n\nSection\n-------\n\nAgain\n====\n\nOther\n=====\n",
    );
    assert_eq!(
        levels,
        [
            Some(HeadingLevel::Level1),
            None,
            Some(HeadingLevel::Level2),
            Some(HeadingLevel::Level3),
            Some(HeadingLevel::Level2),
            Some(HeadingLevel::Level2),
        ]
    );
}

#[test]
fn the_first_title_names_the_document() {
    let document = rst("Guide\n=====\n\ntext\n");
    assert_eq!(document.metadata.title.as_deref(), Some("Guide"));
    assert_eq!(plain(&document), "Guide\n\ntext");
}

#[test]
fn more_than_six_title_styles_are_clamped_with_a_note() {
    let text: String = ['=', '-', '~', '^', '"', '\'', '`']
        .iter()
        .map(|mark| format!("title {mark}\n{}\n\n", mark.to_string().repeat(10)))
        .collect();
    let document = rst(&text);
    assert_eq!(count_of(&document, "section level"), 1);
    assert_eq!(block_count(&document), 7);
}

#[test]
fn inline_markup_maps_to_runs() {
    let document = rst("A *em*, **strong**, ``lit`` and `title ref` with 2*3*4 and snake_case.\n");
    assert_eq!(
        markdown(&document),
        "A *em*, **strong**, `lit` and *title ref* with 2\\*3\\*4 and snake\\_case."
    );
}

#[test]
fn backslash_escapes_keep_markup_literal() {
    assert_eq!(plain(&rst("Not \\*em\\* here\n")), "Not *em* here");
}

#[test]
fn hyperlinks_resolve_through_targets_and_embedded_uris() {
    let document = rst("See `Python <https://python.org>`_, Docs_ and `the docs`_ or Missing_.\n\n.. _Docs: https://docs.python.org\n.. _the docs: https://docs.python.org/3/\n");
    assert_eq!(
        markdown(&document),
        "See [Python](<https://python.org>), [Docs](<https://docs.python.org>) and [the docs](<https://docs.python.org/3/>) or Missing\\_."
    );
}

#[test]
fn local_and_unsafe_targets_keep_only_their_text() {
    let document = rst("See `local <guide.html>`_ and `bad <javascript:alert(1)>`_.\n");
    assert_eq!(plain(&document), "See local and bad.");
    assert_eq!(count_of(&document, "unsafe hyperlink target"), 2);
}

#[test]
fn roles_keep_their_text_and_math_keeps_its_source() {
    let document =
        rst("Call :func:`print`, :ref:`label <target>` and :math:`a^2` or `x`:emphasis:.\n");
    assert_eq!(plain(&document), "Call print, label and a^2 or x.");
    assert_eq!(count_of(&document, "math"), 1);
}

#[test]
fn bullet_and_enumerated_lists_keep_levels_and_numbers() {
    let document =
        rst("- one\n- two\n\n  - nested\n\n3. three\n4. four\n\nbetween\n\n#. auto\n#. next\n");
    assert_eq!(
        plain(&document),
        "• one\n\n• two\n\n  o nested\n\n3. three\n\n4. four\n\nbetween\n\n1. auto\n\n2. next"
    );
}

#[test]
fn list_items_hold_further_paragraphs() {
    let document = rst("* first\n\n  continued\n\n* second\n");
    assert_eq!(plain(&document), "• first\n\ncontinued\n\n• second");
}

#[test]
fn definition_field_and_line_blocks_are_flattened() {
    let document = rst("term : classifier\n    The definition.\n\n:Author: Ada\n:Date: today\n\n| line one\n| line two\n");
    assert_eq!(
        plain(&document),
        "term\n\nThe definition.\n\nAuthor: Ada\n\nDate: today\n\nline one\nline two"
    );
    assert_eq!(count_of(&document, "definition list"), 1);
    assert_eq!(count_of(&document, "field list"), 2);
}

#[test]
fn literal_blocks_follow_a_double_colon() {
    let document = rst("Example::\n\n    code line\n      indented\n\nAlone:\n\n::\n\n    more\n\n>>> print(1)\n1\n");
    assert_eq!(
        plain(&document),
        "Example:\n\ncode line\n  indented\n\nAlone:\n\nmore\n\n>>> print(1)\n1"
    );
}

#[test]
fn indented_text_is_a_block_quote() {
    let document = rst("Para\n\n    quoted text\n");
    assert_eq!(plain(&document), "Para\n\nquoted text");
    assert_eq!(count_of(&document, "block quote"), 1);
}

#[test]
fn grid_and_simple_tables_keep_rows_and_cells() {
    let grid = rst("+-----+-----+\n| a   | b   |\n+=====+=====+\n| 1   | 2   |\n+-----+-----+\n");
    assert_eq!(plain(&grid), "a | b\n1 | 2");
    let simple = rst("=====  =====\nA      B\n=====  =====\n1      2\n3      4\n=====  =====\n");
    assert_eq!(plain(&simple), "A | B\n1 | 2\n3 | 4");
}

#[test]
fn tables_with_wide_characters_keep_every_cell() {
    let simple = rst("====  ====\n名前  abcd\n====  ====\n中文  efgh\n====  ====\n");
    assert_eq!(plain(&simple), "名前 | abcd\n中文 | efgh");
    let grid =
        rst("+------+-----+\n| 名前 | abc |\n+======+=====+\n| 中文 | def |\n+------+-----+\n");
    assert_eq!(plain(&grid), "名前 | abc\n中文 | def");
    assert!(grid.diagnostics.is_empty(), "{:?}", grid.diagnostics);
    let last_of_its_range = rst("====  ====\n👀    abcd\n🐾🐾  efgh\n====  ====\n");
    assert_eq!(plain(&last_of_its_range), "👀 | abcd\n🐾🐾 | efgh");
}

#[test]
fn a_grid_table_padded_by_character_count_keeps_every_cell() {
    let grid = rst("+-----+-----+\n| 名前  | abc |\n+-----+-----+\n");
    assert_eq!(plain(&grid), "名前 | abc");
    assert!(grid.diagnostics.is_empty(), "{:?}", grid.diagnostics);
}

#[test]
fn text_between_simple_table_columns_is_kept() {
    let simple = rst("===  ====\na    b\n===  ====\nabcd e\n===  ====\n");
    assert_eq!(plain(&simple), "a | b\nabcd | e");
}

#[test]
fn spanned_grid_cells_are_simplified() {
    let document =
        rst("+-----+-----+\n| a   | b   |\n+-----+-----+\n| wide      |\n+-----+-----+\n");
    assert_eq!(count_of(&document, "table"), 1);
    assert!(plain(&document).contains("wide"));
}

#[test]
fn admonitions_and_content_directives_become_labelled_text() {
    let document = rst(".. note:: Take care\n   second line\n\n   another paragraph\n\n.. warning::\n\n   Danger\n\n.. admonition:: Custom\n\n   body\n");
    assert_eq!(
        plain(&document),
        "Note:\n\nTake care second line\n\nanother paragraph\n\nWarning:\n\nDanger\n\nCustom\n\nbody"
    );
}

#[test]
fn code_directives_keep_their_content() {
    let document = rst(".. code-block:: python\n   :linenos:\n\n   print(1)\n   print(2)\n\n.. math::\n\n   a^2 + b^2\n");
    assert_eq!(plain(&document), "print(1)\nprint(2)\n\na^2 + b^2");
    assert_eq!(count_of(&document, "math"), 1);
    assert_eq!(count_of(&document, "code block"), 1);
}

#[test]
fn images_are_counted_and_never_fetched() {
    let document = rst(".. image:: https://example.com/p.png\n   :alt: Logo\n\n.. figure:: fig.png\n\n   The caption.\n\n.. |pic| image:: pic.png\n");
    assert_eq!(plain(&document), "[image: Logo]\n\n[image]\n\nThe caption.");
    assert_eq!(count_of(&document, "image"), 3);
}

#[test]
fn csv_tables_with_inline_rows_become_tables() {
    let document =
        rst(".. csv-table:: Title\n   :header: \"a\", \"b\"\n\n   1, 2\n   \"x, y\", 4\n");
    assert_eq!(plain(&document), "Title\n\na | b\n1 | 2\nx, y | 4");
}

#[test]
fn comments_targets_and_footnotes() {
    let document =
        rst(".. a comment\n\n..\n   another\n   comment\n\n.. [1] The note text.\n\nText.\n");
    assert_eq!(plain(&document), "[1] The note text.\n\nText.");
    assert!(document.diagnostics.is_empty());
}

#[test]
fn transitions_are_omitted_with_a_note() {
    let document = rst("before\n\n----------\n\nafter\n");
    assert_eq!(plain(&document), "before\n\nafter");
    assert_eq!(count_of(&document, "thematic break"), 1);
}

#[test]
fn empty_and_blank_input_is_an_empty_document() {
    assert_eq!(block_count(&rst("")), 0);
    assert_eq!(block_count(&rst("\n   \n\n")), 0);
}

#[test]
fn tabs_expand_to_eight_columns() {
    let document = rst("Para\n\n\tquoted\n");
    assert_eq!(plain(&document), "Para\n\nquoted");
}

#[test]
fn superscript_and_subscript_roles_are_plain_text_with_a_counted_warning() {
    let document = rst(
        "Area 10\\ :sup:`3` m, H\\ :sub:`2`\\ O, x\\ `4`:superscript: and y\\ :Subscript:`5`.\n",
    );
    assert_eq!(plain(&document), "Area 103 m, H2O, x4 and y5.");
    assert_eq!(count_of(&document, "script formatting"), 4);
    assert_eq!(plain(&rst("x\\ :sup:`a <b>`\n")), "xa <b>");
}

#[test]
fn other_roles_raise_no_script_formatting_warning() {
    let document = rst("A :strong:`b`, :emphasis:`c`, :file:`d` and `e`.\n");
    assert!(diagnostic(&document, "script formatting").is_none());
}
