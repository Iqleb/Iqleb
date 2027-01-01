use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, HeadingLevel};

#[test]
fn document_title_header_lines_and_sections_become_blocks() {
    let document = adoc(
        "= Guide\nAda Lovelace <ada@example.com>; Grace Hopper\nv1.0, 2026-01-01\n:toc:\n\n== One\n\n=== Two\n",
    );
    assert_eq!(document.metadata.title.as_deref(), Some("Guide"));
    assert!(document.metadata.authors.is_empty());
    assert_eq!(
        plain(&document),
        "Guide\n\nAda Lovelace <ada@example.com>; Grace Hopper\n\nv1.0, 2026-01-01\n\nOne\n\nTwo"
    );
    let DocumentBlock::Paragraph(second) = &document.sections[0].blocks[4] else {
        panic!("paragraph expected");
    };
    assert_eq!(second.style.heading, Some(HeadingLevel::Level3));
    assert_eq!(count_of(&document, "attribute or definition"), 1);
}

#[test]
fn inline_markup_maps_to_runs() {
    let document =
        adoc("A *bold*, _italic_ and `code` word, **un**constrained and snake_case_word.\n");
    assert_eq!(
        markdown(&document),
        "A **bold**, *italic* and `code` word, **un**constrained and snake\\_case\\_word."
    );
}

#[test]
fn escaped_markup_stays_literal() {
    assert_eq!(plain(&adoc("Not \\*bold\\* here\n")), "Not *bold* here");
}

#[test]
fn paragraph_lines_join_and_plus_breaks_the_line() {
    assert_eq!(plain(&adoc("one\ntwo +\nthree\n")), "one two\nthree");
}

#[test]
fn lists_keep_levels_numbers_and_markers() {
    let document =
        adoc("* one\n** nested\n* two\n\n. first\n.. inner\n. second\n\n5. five\n6. six\n");
    assert_eq!(
        plain(&document),
        "• one\n\n  o nested\n\n• two\n\n1. first\n\n  a. inner\n\n2. second\n\n5. five\n\n6. six"
    );
}

#[test]
fn an_ordered_list_under_the_next_item_starts_again() {
    let document = adoc("* first\n.. one\n.. two\n* second\n.. three\n");
    assert_eq!(
        plain(&document),
        "• first\n\n  a. one\n\n  b. two\n\n• second\n\n  a. three"
    );
}

#[test]
fn an_ordered_list_goes_on_after_a_list_nested_in_its_item() {
    let bullets = adoc(". a\n* bullet\n. b\n");
    assert_eq!(plain(&bullets), "1. a\n\n• bullet\n\n2. b");
    let dashes = adoc("* first\n.. one\n- dash\n.. two\n");
    assert_eq!(plain(&dashes), "• first\n\n  a. one\n\n• dash\n\n  b. two");
}

#[test]
fn a_list_inside_an_attached_block_numbers_on_its_own() {
    let outer = adoc("* a\n.. one\n+\n====\n* inner\n====\n.. two\n");
    assert!(plain(&outer).ends_with("b. two"), "{}", plain(&outer));
    let inner = adoc(". a\n+\n====\n. x\n====\n. b\n");
    assert!(plain(&inner).contains("1. x\n\n2. b"), "{}", plain(&inner));
}

#[test]
fn explicit_numbers_belong_to_one_list() {
    let document = adoc("1. a\n.. x\n2. b\n.. y\n");
    assert!(
        plain(&document).ends_with("2. b\n\n  a. y"),
        "{}",
        plain(&document)
    );
}

#[test]
fn any_written_number_stays_in_the_numbered_list() {
    let document = adoc("1. a\n4294967296. b\n");
    assert_eq!(plain(&document), "1. a\n\n2. b");
}

#[test]
fn an_ordered_list_under_the_next_term_starts_again() {
    let document = adoc("a::\n. one\nb::\n. two\n");
    assert!(plain(&document).ends_with("1. two"), "{}", plain(&document));
}

#[test]
fn a_paragraph_between_lists_starts_the_numbers_again() {
    assert_eq!(plain(&adoc(". a\n\ntext\n\n. b\n")), "1. a\n\ntext\n\n1. b");
}

#[test]
fn a_deeper_term_keeps_the_list_of_the_outer_term_open() {
    let document = adoc("a::\n. one\nb:::\n. two\n");
    assert!(plain(&document).ends_with("2. two"), "{}", plain(&document));
}

#[test]
fn description_lists_are_flattened_with_a_note() {
    let document = adoc("term:: the definition\nsecond line\nother::\nmore\n");
    assert_eq!(
        plain(&document),
        "term\n\nthe definition second line\n\nother\n\nmore"
    );
    assert_eq!(count_of(&document, "definition list"), 2);
}

#[test]
fn list_continuation_attaches_the_next_block() {
    let document = adoc("* item\n+\nattached paragraph\n\nafter\n");
    assert_eq!(plain(&document), "• item\n\nattached paragraph\n\nafter");
}

#[test]
fn list_continuations_end_at_the_next_continuation_or_item() {
    let document = adoc("* four\n+\ncontinued para\n+\nsecond para\n* five\n");
    assert_eq!(
        plain(&document),
        "• four\n\ncontinued para\n\nsecond para\n\n• five"
    );
}

#[test]
fn numbering_goes_on_after_an_attached_block_with_a_title_or_attributes() {
    let document =
        adoc(". one\n+\n[source]\n----\ncode\n----\n. two\n+\n.Title\n----\nmore\n----\n. three\n+\n[[id]]\n----\nlast\n----\n. four\n");
    let text = plain(&document);
    for item in ["1. one", "2. two", "3. three", "4. four"] {
        assert!(text.contains(item), "{text}");
    }
}

#[test]
fn tables_keep_rows_and_cells() {
    let document = adoc("[cols=\"1,1\"]\n|===\n|A |B\n\n|1 |2\n|3 |4\n|===\n");
    assert_eq!(plain(&document), "A | B\n1 | 2\n3 | 4");
    let csv = adoc(",===\nx,y\n\"a,b\",c\n,===\n");
    assert_eq!(plain(&csv), "x | y\na,b | c");
}

#[test]
fn table_cell_specs_and_spans_are_simplified() {
    let document = adoc("|===\n2+|wide |tail\n|a |b |c\n|===\n");
    assert_eq!(plain(&document), "wide |  | tail\na | b | c");
    assert_eq!(count_of(&document, "table"), 1);
}

#[test]
fn table_cell_specs_at_the_start_of_a_line_do_not_join_the_cell_before() {
    let document = adoc("|===\n|one |two\n\na|5 |six\n2+|span\ns|bold |end\n|===\n");
    assert_eq!(plain(&document), "one | two\n5 | six\nspan | \nbold | end");
}

#[test]
fn table_cells_that_look_like_specs_keep_their_text() {
    let document = adoc("|===\n|1|2\n|Qty 5|x\n|12.5|50%\n|===\n");
    assert_eq!(plain(&document), "1 | 2\nQty 5 | x\n12.5 | 50%");
    let letters = adoc("|===\n|a|b\n|===\n");
    assert_eq!(plain(&letters), "a | b");
}

#[test]
fn table_cell_duplication_specs_repeat_the_cell() {
    let document = adoc("|===\n|a |b |c\n\n3*|x\n|one 2*|y\n|===\n");
    assert_eq!(plain(&document), "a | b | c\nx | x | x\none | y | y");
}

#[test]
fn table_cells_with_a_no_break_space_convert() {
    let document = adoc("|===\n|10\u{a0}km|1\u{a0}h\n|===\n");
    assert_eq!(plain(&document), "10\u{a0}km | 1\u{a0}h");
}

#[test]
fn listing_literal_and_fenced_blocks_are_code() {
    let document = adoc("[source,rust]\n----\nfn main() {}\n----\n\n....\nraw\n  text\n....\n\n```sh\nls\n```\n\n  indented line\n");
    assert_eq!(
        plain(&document),
        "fn main() {}\n\nraw\n  text\n\nls\n\nindented line"
    );
    assert_eq!(count_of(&document, "code block"), 4);
}

#[test]
fn admonitions_become_labelled_paragraphs() {
    let document =
        adoc("NOTE: careful\n\n[WARNING]\nstay away\n\n[TIP]\n====\nfirst\n\nsecond\n====\n");
    assert_eq!(
        plain(&document),
        "Note: careful\n\nWarning: stay away\n\nTip:\n\nfirst\n\nsecond"
    );
    assert_eq!(count_of(&document, "block quote"), 3);
}

#[test]
fn quotes_sidebars_and_examples_are_flattened_in_order() {
    let document = adoc("[quote, Ada, Notes]\n____\nquoted\n____\n\n****\nsidebar\n****\n\n.Title\n====\nexample\n====\n");
    assert_eq!(
        plain(&document),
        "quoted\n\n— Ada, Notes\n\nsidebar\n\nTitle\n\nexample"
    );
    assert_eq!(count_of(&document, "block quote"), 1);
    assert_eq!(count_of(&document, "sidebar or example"), 2);
}

#[test]
fn links_follow_the_inert_link_policy() {
    let document = adoc("See https://example.com[the site], link:docs/guide.html[local], mailto:a@b.co[mail] and https://example.org/page.\n");
    assert_eq!(
        markdown(&document),
        "See [the site](<https://example.com>), local, [mail](<mailto:a@b.co>) and [https://example.org/page](<https://example.org/page>)."
    );
    assert_eq!(count_of(&document, "unsafe hyperlink target"), 1);
}

#[test]
fn images_are_counted_and_never_fetched() {
    let document = adoc("image::https://example.com/p.png[A picture,300]\n\nInline image:logo.png[Logo] here\n\nimage::bare.png[]\n");
    assert_eq!(
        plain(&document),
        "[image: A picture]\n\nInline [image: Logo] here\n\n[image]"
    );
    assert_eq!(count_of(&document, "image"), 3);
}

#[test]
fn cross_references_and_ui_macros_keep_their_text() {
    let document = adoc("See <<intro,the intro>> and xref:other.adoc[Other], press kbd:[Ctrl+C], footnote:[a note].\n");
    assert_eq!(
        plain(&document),
        "See the intro and Other, press Ctrl+C, [a note]."
    );
}

#[test]
fn comments_and_anchors_are_dropped_silently() {
    let document =
        adoc("// line comment\n[[anchor]]\n////\nblock\ncomment\n////\ntext [[inline]]here\n");
    assert_eq!(plain(&document), "text here");
    assert!(document.diagnostics.is_empty());
}

#[test]
fn page_breaks_are_kept_and_thematic_breaks_noted() {
    let document = adoc("before\n\n<<<\n\nafter\n\n'''\n");
    assert_eq!(block_count(&document), 2);
    assert!(document.sections[0]
        .blocks
        .iter()
        .any(|block| matches!(block, DocumentBlock::PageBreak)));
    assert_eq!(count_of(&document, "thematic break"), 1);
}

#[test]
fn math_diagrams_and_callouts_keep_their_source() {
    let document = adoc("[stem]\n++++\nx^2 + y^2\n++++\n\n[source,mermaid]\n----\ngraph TD; A-->B;\n----\n\n[source,ruby]\n----\nputs 1 <1>\n----\n\n<1> prints one\n\nInline stem:[a+b].\n");
    assert_eq!(
        plain(&document),
        "x^2 + y^2\n\ngraph TD; A-->B;\n\nputs 1 <1>\n\n<1> prints one\n\nInline a+b."
    );
    assert_eq!(count_of(&document, "math"), 2);
    assert_eq!(count_of(&document, "diagram"), 1);
    assert_eq!(count_of(&document, "callout"), 2);
}

#[test]
fn attribute_references_are_kept_literally() {
    let document = adoc(":name: value\n\nHello {name} and {env-home}.\n");
    assert_eq!(plain(&document), "Hello {name} and {env-home}.");
    assert_eq!(count_of(&document, "attribute reference"), 2);
    assert_eq!(count_of(&document, "attribute or definition"), 1);
}

#[test]
fn block_titles_become_bold_paragraphs() {
    let document = adoc(".Caption\n|===\n|a |b\n|===\n");
    assert_eq!(plain(&document), "Caption\n\na | b");
}

#[test]
fn empty_and_blank_input_is_an_empty_document() {
    assert_eq!(block_count(&adoc("")), 0);
    assert_eq!(block_count(&adoc("\n\n   \n")), 0);
}

#[test]
fn plus_signs_brackets_and_shifts_in_prose_stay_as_written() {
    for text in [
        "Call +49 30 1234 or +49 40 5678 today.",
        "Sum 1+1 and 2+2 here.",
        "Use m[[0, 1]] here.",
        "[[1, 2], [3, 4]]",
        "Then 1 << 2 and 8 >> 1 done.",
    ] {
        assert_eq!(plain(&adoc(text)), text);
    }
}

#[test]
fn passthroughs_anchors_and_cross_references_are_still_read() {
    assert_eq!(
        plain(&adoc(
            "A +*raw*+ b [[id, label]]c <<id,the text>> <<other>>."
        )),
        "A *raw* b c the text other."
    );
}

#[test]
fn a_link_label_keeps_its_commas() {
    assert_eq!(
        plain(&adoc(
            "https://x.org/a[Hello, world] link:https://x.org/b[One, two] \
             https://x.org/c[\"Three, four\",role=x] https://x.org/d[Five,window=_blank] \
             mailto:a@x.org[Six,Subject]"
        )),
        "Hello, world One, two Three, four Five Six"
    );
}

#[test]
fn a_plus_sign_inside_a_word_starts_no_passthrough() {
    assert_eq!(
        plain(&adoc("Add 1+2+ and a+b+ here.\n")),
        "Add 1+2+ and a+b+ here."
    );
}
