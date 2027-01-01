use iqleb_core::rich_content::ReasonParam;

use super::support::{all_text, diagnostic, document};

fn math(content: &str) -> String {
    all_text(&document(format!("<p><math>{content}</math></p>")))
}

#[test]
fn a_fraction_and_a_power_in_a_sentence_are_written_in_linear_form() {
    let doc = document(
        "<p>Take <math><mfrac><mn>1</mn><mn>2</mn></mfrac></math> tablet. \
         Count <math><msup><mn>10</mn><mn>3</mn></msup></math> cells</p>",
    );
    assert_eq!(all_text(&doc), "Take 1/2 tablet. Count 10^3 cells");
    let note = diagnostic(&doc, "equation").expect("the equations are reported");
    assert_eq!(
        note.reason.as_ref().unwrap().params.get("count"),
        Some(&ReasonParam::Number(2))
    );
}

#[test]
fn no_layout_element_joins_its_numbers() {
    for (content, expected) in [
        ("<msub><mi>x</mi><mn>1</mn></msub>", "x_1"),
        ("<msubsup><mi>x</mi><mn>1</mn><mn>2</mn></msubsup>", "x_1^2"),
        ("<munder><mi>lim</mi><mi>n</mi></munder>", "lim_n"),
        ("<mover><mi>x</mi><mo>¯</mo></mover>", "x^¯"),
        (
            "<munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><mi>i</mi>",
            "∑_(i=1)^n i",
        ),
        ("<msqrt><mn>2</mn><mi>x</mi></msqrt>", "√(2x)"),
        ("<mroot><mn>8</mn><mn>3</mn></mroot>", "8^(1/3)"),
        (
            "<mmultiscripts><mi>C</mi><mn>1</mn><none/><mprescripts/><mn>6</mn><mn>14</mn></mmultiscripts>",
            "_6^14 C_1",
        ),
        (
            "<mtable><mtr><mtd><mn>1</mn></mtd><mtd><mn>2</mn></mtd></mtr><mtr><mtd><mn>3</mn></mtd><mtd><mn>4</mn></mtd></mtr></mtable>",
            "1, 2; 3, 4",
        ),
        (
            "<mfenced open='[' close=')'><mn>1</mn><mn>2</mn></mfenced>",
            "[1, 2)",
        ),
        ("<mstack><mn>424</mn><mn>33</mn></mstack>", "424 33"),
        (
            "<mfrac linethickness='0'><mn>5</mn><mn>2</mn></mfrac>",
            "5 2",
        ),
        ("<msup><mi>f</mi><mo>′</mo></msup>", "f′"),
    ] {
        assert_eq!(math(content), expected, "{content}");
    }
}

#[test]
fn grouping_keeps_the_value_of_a_compound_part() {
    for (content, expected) in [
        (
            "<mfrac><mrow><mi>a</mi><mo>+</mo><mi>b</mi></mrow><mn>2</mn></mfrac>",
            "(a+b)/2",
        ),
        (
            "<msup><mfrac><mn>1</mn><mn>2</mn></mfrac><mn>3</mn></msup>",
            "(1/2)^3",
        ),
        (
            "<msup><mn>10</mn><mrow><mo>−</mo><mn>3</mn></mrow></msup>",
            "10^(−3)",
        ),
        ("<msup><mn>10</mn><mrow><mn>23</mn></mrow></msup>", "10^23"),
        (
            "<mfrac><mtext>total cost</mtext><mi>n</mi></mfrac>",
            "(total cost)/n",
        ),
        (
            "<mfrac><mtext>a+b</mtext><mn>1,000.5</mn></mfrac>",
            "(a+b)/1,000.5",
        ),
    ] {
        assert_eq!(math(content), expected, "{content}");
    }
}

#[test]
fn a_number_beside_an_equation_part_stays_apart_from_it() {
    assert_eq!(
        math("<mn>1</mn><mfrac><mn>1</mn><mn>2</mn></mfrac>"),
        "1 1/2"
    );
    assert_eq!(
        math("<mn>1</mn><mo>\u{2064}</mo><mfrac><mn>1</mn><mn>2</mn></mfrac>"),
        "1 1/2"
    );
    assert_eq!(
        math("<msup><mn>10</mn><mn>3</mn></msup><mn>5</mn>"),
        "10^3 5"
    );
    assert_eq!(
        all_text(&document(
            "<p>Take 1<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>5</p>"
        )),
        "Take 1 1/2 5"
    );
}

#[test]
fn plain_tokens_read_as_one_expression_with_no_note() {
    let doc = document(
        "<p><math>\n <mrow>\n <mn>2</mn>\n <mi>x</mi> <mo>=</mo> <mn>4</mn>\n </mrow>\n</math></p>",
    );
    assert_eq!(all_text(&doc), "2x=4");
    assert!(diagnostic(&doc, "equation").is_none());
    assert_eq!(math("<mi>x</mi><mtext>if</mtext><mi>y</mi>"), "x if y");
}

#[test]
fn an_annotation_and_a_phantom_are_not_read_as_text() {
    assert_eq!(
        math(
            "<semantics><msup><mi>x</mi><mn>2</mn></msup>\
             <annotation encoding='application/x-tex'>x^{2}</annotation></semantics>"
        ),
        "x^2"
    );
    assert_eq!(
        math("<mn>1</mn><mphantom><mn>0</mn></mphantom><mn>2</mn>"),
        "1 2"
    );
}

#[test]
fn html_inside_an_equation_label_keeps_its_text_and_loses_its_script() {
    let doc = document(
        "<p><math><mfrac><mtext>a <b>b</b><script>x()</script></mtext><mn>2</mn></mfrac></math></p>",
    );
    assert_eq!(all_text(&doc), "(a b)/2");
    assert!(diagnostic(&doc, "scripts").is_some());
}

#[test]
fn an_equation_with_nothing_to_flatten_does_not_join_its_neighbours() {
    let half = "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>";
    for after in [
        "3",
        "<math></math>3",
        "<math><mn>3</mn></math>",
        "<math></math><math><mn>3</mn></math>",
    ] {
        assert_eq!(
            all_text(&document(format!("<p>{half}{after}</p>"))),
            "1/2 3",
            "{after}"
        );
    }
}

#[test]
fn a_layout_inside_a_token_is_written_in_linear_form() {
    let power = "<math><msup><mn>10</mn><mn>3</mn></msup></math>";
    assert_eq!(math(&format!("<mi>{power}</mi>")), "10^3");
    assert_eq!(math(&format!("<mtext>2 {power}5</mtext>")), "2 10^3 5");
    assert_eq!(math("<mtext>1<br>2</mtext>"), "1 2");
    let doc = document("<p><math><mtext>10<sup>3</sup> <a href='x'>l</a></mtext></math></p>");
    assert_eq!(all_text(&doc), "10 3 l");
    assert!(diagnostic(&doc, "text formatting").is_some());
    assert!(diagnostic(&doc, "unsafe hyperlink target").is_some());
}

#[test]
fn malformed_or_sparse_layouts_keep_their_text_and_places() {
    for (content, expected) in [
        (
            "<mmultiscripts><mprescripts/><mn>1</mn><mn>2</mn></mmultiscripts>",
            "_1^2",
        ),
        ("<mfrac>1 <mn>2</mn></mfrac>", "1/2"),
        ("<mfrac><mn>1</mn><mn>2</mn><mn>3</mn></mfrac>", "1 2 3"),
        ("<mfoo>12</mfoo>", "12"),
        (
            "<mtable><mtr><mtd><mn>1</mn></mtd><mtd></mtd><mtd><mn>3</mn></mtd></mtr></mtable>",
            "1, , 3",
        ),
        (
            "<mn>1</mn><mfrac><mn>.5</mn><mn>2</mn></mfrac>",
            "1 .5/2",
        ),
        (
            "<msup><mfenced open='' close=''><mrow><mi>a</mi><mo>+</mo><mi>b</mi></mrow></mfenced><mn>2</mn></msup>",
            "(a+b)^2",
        ),
    ] {
        assert_eq!(math(content), expected, "{content}");
    }
}

#[test]
fn a_prefixed_equation_is_read_like_an_unprefixed_one() {
    let doc = document(
        "<p>Take <mml:math><mml:mfrac><mml:mn>1</mml:mn><mml:mn>2</mml:mn></mml:mfrac></mml:math> tablet</p>",
    );
    assert_eq!(all_text(&doc), "Take 1/2 tablet");
    assert!(diagnostic(&doc, "equation").is_some());
}
