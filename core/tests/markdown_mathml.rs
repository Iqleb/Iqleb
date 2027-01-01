use iqleb_core::rich_content::{read_markdown, DocumentBlock, Paragraph};

const HALF: &str = "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>";
const POWER: &str = "<math><msup><mn>10</mn><mn>3</mn></msup></math>";

fn text(paragraph: &Paragraph) -> String {
    paragraph.runs.iter().map(|run| run.text.as_str()).collect()
}

fn paragraphs(source: &str) -> Vec<String> {
    let document = read_markdown(source).expect("markdown reads").document;
    let mut texts = Vec::new();
    for block in &document.sections[0].blocks {
        match block {
            DocumentBlock::Paragraph(paragraph) => texts.push(text(paragraph)),
            DocumentBlock::Table(table) => {
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    texts.extend(cell.paragraphs.iter().map(text));
                }
            }
            _ => {}
        }
    }
    texts
}

fn assert_reads(source: &str, expected: &[&str]) {
    assert_eq!(paragraphs(source), expected, "{source}");
}

#[test]
fn a_fraction_or_power_in_a_sentence_is_read_as_linear_text() {
    assert_reads(&format!("Take {HALF} tablet.\n"), &["Take 1/2 tablet."]);
    assert_reads(&format!("About {POWER} cells.\n"), &["About 10^3 cells."]);
    assert_reads(
        "Take <MATH display='inline'><mfrac><mn>1</mn><mn>2</mn></mfrac></MATH> tablet.\n",
        &["Take 1/2 tablet."],
    );
}

#[test]
fn a_number_beside_a_fraction_stays_apart() {
    assert_reads(&format!("Take 1{HALF}.\n"), &["Take 1 1/2."]);
    assert_reads(&format!("Take {HALF}3.\n"), &["Take 1/2 3."]);
    assert_reads(&format!("Take {HALF}**3**.\n"), &["Take 1/2 3."]);
    assert_reads(&format!("<p>Take 1{HALF}3.</p>\n"), &["Take 1 1/2 3."]);
    assert_reads(&format!("({HALF}), {HALF}.\n"), &["(1/2), 1/2."]);
    assert_reads("Point <math><mi>A</mi></math>s.\n", &["Point As."]);
}

#[test]
fn a_fraction_is_read_in_every_place_that_holds_text() {
    assert_reads(&format!("# Half {HALF}\n"), &["Half 1/2"]);
    assert_reads(&format!("- {HALF} cup\n- {POWER}\n"), &["1/2 cup", "10^3"]);
    assert_reads(
        &format!("| a | b |\n|---|---|\n| {HALF} | {POWER} |\n"),
        &["a", "b", "1/2", "10^3"],
    );
    assert_reads(&format!("*{HALF}* cup\n"), &["1/2 cup"]);
}

#[test]
fn a_fraction_in_an_html_block_is_read_as_linear_text() {
    assert_reads(
        &format!("<p>Take {HALF} tablet.</p>\n"),
        &["Take 1/2 tablet."],
    );
    assert_reads(
        "<div>\n<math>\n  <mfrac>\n    <mn>1</mn>\n    <mn>2</mn>\n  </mfrac>\n</math>\n</div>\n",
        &["1/2"],
    );
    assert_reads(
        "<p>Take <mml:math><mml:mfrac><mml:mn>1</mml:mn><mml:mn>2</mml:mn></mml:mfrac></mml:math> now</p>\n",
        &["Take 1/2 now"],
    );
    assert_reads(
        "<p>a</p>\n<math>\n<mtext>x</mtext>\n<br>\n<mn>2</mn>\n</math>\n",
        &["a", "x 2"],
    );
}

#[test]
fn text_inside_math_keeps_its_characters() {
    assert_reads(
        "So <math><mi>a</mi><mo>&lt;</mo><mi>b</mi><mo>&amp;</mo><mfrac><mn>1</mn><mn>2</mn></mfrac></math>.\n",
        &["So a<b&1/2."],
    );
    assert_reads(
        "So <math><mfrac><mn>1</mn>\n<mn>2</mn></mfrac></math>.\n",
        &["So 1/2."],
    );
    assert_reads(
        "So <math><mtext>`a` $b$ [^c]</mtext></math>.\n\n[^c]: note\n",
        &["So a $b$ [^c].", "note"],
    );
}

#[test]
fn only_the_visible_part_of_an_annotated_equation_is_read() {
    assert_reads(
        "So <math><semantics><mfrac><mn>1</mn><mn>2</mn></mfrac><annotation encoding=\"application/x-tex\">\\frac{1}{2}</annotation></semantics></math>.\n",
        &["So 1/2."],
    );
}

#[test]
fn unclosed_math_ends_with_its_paragraph() {
    assert_reads(
        "Take <math><mfrac><mn>1</mn><mn>2</mn></mfrac>\n\nNext 3\n",
        &["Take 1/2", "Next 3"],
    );
    assert_reads(
        "<p>Take <math><mfrac><mn>1</mn><mn>2</mn></mfrac>\n\nNext 3\n",
        &["Take 1/2", "Next 3"],
    );
    assert_reads(
        "An empty<math/> element *here*.\n",
        &["An empty element here."],
    );
    assert_reads("<p>An empty <math/> element</p>\n", &["An empty element"]);
}

#[test]
fn math_with_other_html_inside_loses_no_text() {
    assert_reads(
        "So <math><mn>1</mn><p>two</p><mn>3</mn></math> four.\n",
        &["So 1 two 3 four."],
    );
}

#[test]
fn math_in_code_or_a_hidden_element_is_not_read() {
    assert_reads(
        "See `<math><mn>1</mn></math>`.\n",
        &["See <math><mn>1</mn></math>."],
    );
    assert_reads(&format!("a <template>{HALF}</template> b\n"), &["a b"]);
    assert_reads(
        &format!("<div><template>{HALF}</template>\n<p>b</p></div>\n"),
        &["b"],
    );
}

#[test]
fn math_nested_too_deep_never_joins_its_numbers() {
    let open = "<mrow>".repeat(400);
    let inner = format!("<math>{open}{FRACTION}<mo>&lt;</mo></math>");
    assert_reads(&format!("<p>Take {inner} now</p>\n"), &["Take 1 2 < now"]);
    assert_reads(&format!("Take {inner} now\n"), &["Take 1 2 < now"]);
}

const FRACTION: &str = "<mfrac><mn>1</mn><mn>2</mn></mfrac>";

#[test]
fn a_closing_tag_in_a_comment_or_attribute_does_not_end_math() {
    for (inner, expected) in [
        (format!("{FRACTION}<!-- </math> -->"), "Take 1/2 now"),
        (format!("{FRACTION}<?x </math> ?>"), "Take 1/2 now"),
        (
            format!("<mi title=\"</math>\">x</mi><mo>=</mo>{FRACTION}"),
            "Take x=1/2 now",
        ),
        (
            format!("<mtext><math></math></mtext>{FRACTION}"),
            "Take 1/2 now",
        ),
        (
            format!("<script></math></script>{FRACTION}"),
            "Take 1/2 now",
        ),
    ] {
        assert_reads(&format!("Take <math>{inner}</math> now\n"), &[expected]);
        assert_reads(
            &format!("<p>Take <math>{inner}</math> now</p>\n"),
            &[expected],
        );
    }
    assert_reads(&format!("Take <!--> {HALF}\n"), &["Take  1/2"]);
    assert_reads(&format!("<p>Take <!--> {HALF}</p>\n"), &["Take 1/2"]);
    assert_reads(
        &format!("Take <math>{FRACTION}<!-- </math> --> now\n"),
        &["Take 1/2 now"],
    );
}

#[test]
fn an_empty_equation_keeps_the_numbers_beside_it_apart() {
    for between in ["<math></math>", "<math><mn></mn></math><b></b>"] {
        assert_reads(&format!("Take {HALF}{between}3\n"), &["Take 1/2 3"]);
        assert_reads(&format!("<p>Take {HALF}{between}3</p>\n"), &["Take 1/2 3"]);
    }
}

#[test]
fn a_fraction_outside_a_math_element_is_read_as_linear_text() {
    assert_reads(&format!("Take {FRACTION} now\n"), &["Take 1/2 now"]);
    assert_reads(&format!("<math>\n\n{FRACTION}\n</math>\n"), &["1/2 "]);
    assert_reads(
        &format!("<math>\n{FRACTION}\n\n{FRACTION}\n</math>\n"),
        &["1/2", "1/2 "],
    );
    assert_reads(
        "<p>So <mfrac linethickness=\"0\"><mn>5</mn><mn>2</mn></mfrac> and <mml:msup><mml:mn>10</mml:mn><mml:mn>3</mml:mn></mml:msup></p>\n",
        &["So 5 2 and 10^3"],
    );
}

#[test]
fn a_br_tag_with_attributes_is_read_as_before() {
    assert_reads("a <br class=x> b\n", &["a  b"]);
}

#[test]
fn an_equation_without_layout_reads_as_it_did() {
    assert_reads("x<math> <mn>2</mn> </math>y\n", &["x 2 y"]);
    assert_reads("<p>1<math>\n<mn>2</mn>\n</math>3</p>\n", &["1 2 3"]);
    assert_reads("Version<math> 2 </math>is out\n", &["Version 2 is out"]);
    assert_reads(
        "3 <math><mi>a</mi> and then words\n",
        &["3 a and then words"],
    );
}

#[test]
fn an_equation_without_layout_keeps_its_formatting() {
    let document = read_markdown("Take <math><menclose>**1**</menclose></math> now\n")
        .expect("markdown reads")
        .document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("a paragraph is read");
    };
    assert_eq!(text(paragraph), "Take 1 now");
    assert!(paragraph
        .runs
        .iter()
        .any(|run| run.style.bold && run.text == "1"));
}

#[test]
fn deeply_nested_equations_without_layout_are_read_in_one_pass() {
    let nested = format!("{}1{}", "<math>".repeat(3000), "</math>".repeat(3000));
    assert_reads(&format!("Take {nested} now\n"), &["Take 1 now"]);
}

#[test]
fn a_tag_named_in_a_sentence_changes_nothing_after_it() {
    let document = read_markdown("Use <math> and <msub> for **bold** [spec](http://x.org) text\n")
        .expect("markdown reads")
        .document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("a paragraph is read");
    };
    assert_eq!(text(paragraph), "Use  and  for bold spec text");
    assert!(paragraph.runs.iter().any(|run| run.style.bold));
    assert!(paragraph.runs.iter().any(|run| run.link.is_some()));
    assert_reads(
        &format!(
            "<div>\n<p>Tags: <mtable> <mtr></p>\n<p>Second {HALF}</p>\n<p>Third</p>\n</div>\n"
        ),
        &["Tags:", "Second 1/2", "Third"],
    );
    assert_reads(
        &format!("Use <msub> and *{HALF}*, not <mtable>\n"),
        &["Use  and 1/2, not "],
    );
    assert_reads("<msqrt>\n\n<mn>2</mn></msqrt>3\n", &["23"]);
}

#[test]
fn emphasis_that_crosses_an_equation_ends_where_it_did() {
    let document = read_markdown(&format!("*a <math>{FRACTION}* </math> b\n"))
        .expect("markdown reads")
        .document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("a paragraph is read");
    };
    assert_eq!(text(paragraph), "a 1/2 b");
    assert!(!paragraph.runs.last().expect("a run").style.italic);
}

#[test]
fn a_page_break_inside_an_unclosed_tag_keeps_its_place() {
    let document =
        read_markdown("<div>\n<mtable><p>one</p>\n<!-- iqleb:page-break -->\ntwo\n</div>\n")
            .expect("markdown reads")
            .document;
    assert!(matches!(
        document.sections[0].blocks.as_slice(),
        [
            DocumentBlock::Paragraph(_),
            DocumentBlock::PageBreak,
            DocumentBlock::Paragraph(_)
        ]
    ));
}

#[test]
fn a_heading_that_ends_in_an_unclosed_tag_is_trimmed_as_before() {
    assert_reads("# 1 <math>2 #\n", &["1 2"]);
    assert_reads("## Take 1 <mfrac>2 ##\n", &["Take 1 2"]);
    assert_reads(&format!("# Half {HALF} #\n"), &["Half 1/2"]);
}

#[test]
fn a_complete_equation_after_an_unclosed_tag_is_still_read() {
    for (source, expected) in [
        (
            format!("The <mfrac> tag: {FRACTION} tablet"),
            "The  tag: 1/2 tablet",
        ),
        (
            format!("The <math> and <mfrac> tags: {HALF} tablet"),
            "The  and  tags: 1/2 tablet",
        ),
        (format!("a <math><b>x</b>{FRACTION}</math> b"), "a x 1/2 b"),
        (
            format!("a <math><b>x</b><msup> {HALF}</math> b {HALF}"),
            "a x 1/2 b 1/2",
        ),
        (
            "a <math><a title=\"x>y\">1</a> 2</math> b".to_owned(),
            "a 1 2 b",
        ),
    ] {
        assert_reads(&format!("{source}\n"), &[expected]);
    }
    assert_reads(
        &format!("<p>Uses <msup>. Area {POWER}</p>\n"),
        &["Uses . Area 10^3"],
    );
}
