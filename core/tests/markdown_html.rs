use crate::common::rich::docx_part_of_markdown;

use iqleb_core::rich_content::{read_markdown, DocumentBlock, PreviewBlockKind};

use super::markdown_support::{all_paragraph_texts, blocks, paragraph_text};

#[test]
fn html_block_text_is_kept_without_tags() {
    for (source, expected) in [
        (
            "# T\n\n<sup>\nSuperscript block text.\n</sup>\n\nAfter.\n",
            vec!["T", "Superscript block text.", "After."],
        ),
        (
            "# T\n\n<p align=\"center\">Centered para text</p>\n\nAfter.\n",
            vec!["T", "Centered para text", "After."],
        ),
        (
            "# T\n\n<details>\n<summary>Sum text</summary>\n\nInner **markdown** text.\n\n</details>\n\nAfter.\n",
            vec!["T", "Sum text", "Inner markdown text.", "After."],
        ),
        (
            "# T\n\n<table><tr><td>Cell html text</td><td>Second &amp; last</td></tr></table>\n\nAfter.\n",
            vec!["T", "Cell html text", "Second & last", "After."],
        ),
    ] {
        assert_eq!(all_paragraph_texts(source), expected, "{source:?}");
    }
}

#[test]
fn html_block_script_and_style_bodies_are_raw_text() {
    for (source, expected) in [
        (
            "<div>\n<script>\nvar s = \"x\";\nif (a<b) {}\n</script>\nVisible after script.\n</div>\n",
            vec!["Visible after script."],
        ),
        (
            "<div>\n<style>\na<b{color:red}\n</style>\nVisible after style.\n</div>\n",
            vec!["Visible after style."],
        ),
        (
            "<div>\n<script>\nx<x; s = \"</div>\"; <!-- i<n\n</script>\nAfter x.\n</div>\n",
            vec!["After x."],
        ),
        (
            "<div>\n<SCRIPT>\na<b\n</SCRIPT >\nUpper.\n<style>\n<x\n</STYLE\n>\nSpaced.\n</div>\n",
            vec!["Upper.", "Spaced."],
        ),
        (
            "<div>\n<script type=\"text/javascript\">\nfor (i=0;i<n;i++) {}\n</script defer>\nAttr.\n</div>\n",
            vec!["Attr."],
        ),
        (
            "<div>\n<template><template>a</template>leak</template>\nSeen.\n</div>\n",
            vec!["Seen."],
        ),
    ] {
        assert_eq!(all_paragraph_texts(source), expected, "{source:?}");
    }
}

#[test]
fn unterminated_script_does_not_leak_into_next_markdown_block() {
    assert_eq!(
        all_paragraph_texts("<div>\n<script>\na<b\n\nNext paragraph.\n"),
        vec!["Next paragraph."]
    );
}

#[test]
fn html_block_hidden_content_is_dropped_and_entities_decode() {
    let source = "<div>\n<!-- hidden\ncomment -->\n<style>\np { color: red }\n</style>\n<script>\nalert(1)\n</script>\n<p>Fish&nbsp;&amp; chips &#8212; &#x41;</p>\n</div>\n";
    assert_eq!(
        all_paragraph_texts(source),
        vec!["Fish\u{a0}& chips \u{2014} A"]
    );
}

#[test]
fn html_block_named_references_match_markdown_paragraph() {
    let references = [
        "&eacute;",
        "&euro;",
        "&laquo;",
        "&raquo;",
        "&rarr;",
        "&AMP;",
        "&Alpha;",
        "&hearts;",
        "&NotEqualTilde;",
        "&hellip",
        "&amp b",
        "&unknown;",
        "&Eacute;",
        "&eacute",
        "&#0;",
        "&#xD800;",
        "&#x110000;",
        "&#150;",
        "&#x41;",
        "&#8212;",
    ];
    for reference in references {
        let html = all_paragraph_texts(&format!("<p>a {reference} b</p>\n"));
        let plain = all_paragraph_texts(&format!("a {reference} b\n"));
        assert_eq!(html, plain, "{reference}");
    }
}

#[test]
fn html_block_references_decode_outside_the_legacy_list() {
    assert_eq!(
        all_paragraph_texts("<p>caf&eacute; &euro;5 &laquo;x&raquo; &rarr; &AMP; &amp b</p>\n"),
        vec!["caf\u{e9} \u{20ac}5 \u{ab}x\u{bb} \u{2192} & &amp b"]
    );
}

#[test]
fn html_block_quote_outside_a_value_start_does_not_swallow_text() {
    for (source, expected) in [
        (
            "<div>before <a title=don't>link</a> after</div>\n",
            vec!["before link after"],
        ),
        (
            "<div>before <a href=x\"y>link</a> after</div>\n",
            vec!["before link after"],
        ),
        ("<div>a <b \"x>bold</b> after</div>\n", vec!["a bold after"]),
        ("<div>a <b\"x>b</b> c</div>\n", vec!["a b c"]),
        ("<div>a <img alt=5\">b</div>\n", vec!["a b"]),
        (
            "<div>a <font size=2\" face=Arial>b</font> c</div>\n",
            vec!["a b c"],
        ),
        ("<div>a <b =\"x>b</b> c</div>\n", vec!["a b c"]),
        ("<div>a <b x=>b</b> c</div>\n", vec!["a b c"]),
        ("<div>a <b x=2'>b</b> c</div>\n", vec!["a b c"]),
        ("<div>a <b x=\"1\"y='>'>b</b> c</div>\n", vec!["a b c"]),
        ("<div>a <b x y z>b</b> c</div>\n", vec!["a b c"]),
        ("<div>a <b x=1 x=\"2>3\">b</b> c</div>\n", vec!["a b c"]),
        ("<div>a <br/>b <hr/ >c</div>\n", vec!["a b", "c"]),
        (
            "<div>a <script src=x\"y>var s;</script>b</div>\n",
            vec!["a", "b"],
        ),
    ] {
        assert_eq!(all_paragraph_texts(source), expected, "{source:?}");
    }
}

#[test]
fn html_block_quoted_value_may_contain_a_greater_than_sign() {
    for (source, expected) in [
        ("<div title=\"x>y\">text</div>\n", vec!["text"]),
        ("<div title='x>y'>text</div>\n", vec!["text"]),
        ("<p title = \"x>y\" hidden>b</p>\n", vec!["b"]),
        ("<div title=\"a\nb>c\">text</div>\n", vec!["text"]),
    ] {
        assert_eq!(all_paragraph_texts(source), expected, "{source:?}");
    }
}

#[test]
fn html_block_unterminated_quoted_value_stops_at_the_block_end() {
    assert_eq!(
        all_paragraph_texts("<div>a <b x=\"y>b</b> c</div>\n\nNext.\n"),
        vec!["a", "Next."]
    );
}

#[test]
fn html_block_unquoted_quote_runs_convert_in_linear_time() {
    let source = format!("<div>a <b x=a{}>b</b></div>\n", "\"".repeat(999_999));
    let started = std::time::Instant::now();
    let texts = all_paragraph_texts(&source);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(texts, vec!["a b"]);
}

#[test]
fn html_block_script_references_stay_dropped() {
    assert_eq!(
        all_paragraph_texts("<div>\n<script>\n&eacute;\n</script>\n&eacute;\n</div>\n"),
        vec!["\u{e9}"]
    );
}

#[test]
fn html_block_ampersand_run_converts_in_linear_time() {
    let source = format!("<p>{}</p>\n", "&".repeat(1_000_000));
    let started = std::time::Instant::now();
    let texts = all_paragraph_texts(&source);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(texts, vec!["&".repeat(1_000_000)]);
}

#[test]
fn html_block_references_at_the_length_limit_match_markdown_paragraph() {
    let mut references = vec!["&CounterClockwiseContourIntegral;".to_owned()];
    for length in 30..=36 {
        references.push(format!("&{};", "a".repeat(length)));
        references.push(format!("&#{};", "0".repeat(length)));
    }
    for reference in references {
        let html = all_paragraph_texts(&format!("<p>a {reference} b</p>\n"));
        let plain = all_paragraph_texts(&format!("a {reference} b\n"));
        assert_eq!(html, plain, "{reference}");
    }
}

#[test]
fn html_block_warning_states_that_text_is_kept() {
    let report = read_markdown("<div>kept</div>\n").expect("markdown reads");
    let diagnostic = report
        .document
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "raw HTML")
        .expect("raw HTML warning");
    assert!(diagnostic.message.contains("text is kept"));
    assert!(diagnostic.message.contains("table structure"));
}

fn first_table_cell_texts(source: &str) -> Vec<String> {
    let report = read_markdown(source).expect("markdown reads");
    blocks(&report.document)
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Table(table) => Some(
                table.rows[1].cells[1]
                    .paragraphs
                    .iter()
                    .map(paragraph_text)
                    .collect(),
            ),
            _ => None,
        })
        .expect("table block")
}

#[test]
fn inline_block_tags_keep_word_boundaries() {
    for (source, expected) in [
        (
            "Items: <ul><li>alpha</li><li>beta</li></ul>done\n",
            "Items: alpha beta done",
        ),
        (
            "Text <div>one</div><div>two</div> end\n",
            "Text one two end",
        ),
        ("line<br>break<hr>rule\n", "line\nbreak rule"),
        (
            "Rows <table><tr><td>c1</td><td>c2</td></tr></table>end\n",
            "Rows c1 c2 end",
        ),
        ("A <dl><dt>t</dt><dd>d</dd></dl>C\n", "A t d C"),
        ("x<p>y</p>z\n", "x y z"),
        ("x<H2>y</H2>z\n", "x y z"),
    ] {
        let texts = all_paragraph_texts(source);
        assert!(
            texts.contains(&expected.to_owned()),
            "{source:?} -> {texts:?}"
        );
    }
}

#[test]
fn inline_block_tags_in_a_table_cell_keep_word_boundaries() {
    assert_eq!(
        first_table_cell_texts(
            "| Option | Values |\n|---|---|\n| mode | <ul><li>fast</li><li>slow</li></ul> |\n"
        ),
        vec!["fast slow"]
    );
}

#[test]
fn inline_phrasing_tags_code_spans_and_blocks_stay_unchanged() {
    for (source, expected) in [
        ("un<b>believ</b>able\n", "unbelievable"),
        ("<b>a</b><i>b</i>\n", "ab"),
        ("x<span>y</span><sub>z</sub><kbd>k</kbd>\n", "xyzk"),
        ("x`<div>`y\n", "x<div>y"),
        ("x<!-- c -->y\n", "xy"),
    ] {
        assert_eq!(all_paragraph_texts(source), vec![expected], "{source:?}");
    }
    assert_eq!(all_paragraph_texts("```\na<div>b\n```\n"), vec!["a<div>b"]);
}

#[test]
fn inline_block_tags_scale_linearly() {
    let tags = "a<div>b</div>".repeat(20_000);
    let nested = format!("{}x{}", "<div>".repeat(20_000), "</div>".repeat(20_000));
    for source in [tags, nested] {
        let started = std::time::Instant::now();
        read_markdown(&format!("{source}\n")).expect("markdown reads");
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }
    let started = std::time::Instant::now();
    let _ = read_markdown(&format!("{}\n", "<".repeat(1_000_000)));
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

fn issue_1716_blocks(source: &str) -> Vec<(String, bool)> {
    let report = read_markdown(source).expect("markdown reads");
    blocks(&report.document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some((
                paragraph_text(paragraph),
                !paragraph.runs.is_empty()
                    && paragraph
                        .runs
                        .iter()
                        .all(|run| run.style.name.as_deref() == Some("code")),
            )),
            _ => None,
        })
        .collect()
}

fn issue_1716_expect(cases: &[(&str, &[(&str, bool)])]) {
    for (source, expected) in cases {
        let expected = expected
            .iter()
            .map(|(text, code)| ((*text).to_owned(), *code))
            .collect::<Vec<_>>();
        assert_eq!(issue_1716_blocks(source), expected, "{source:?}");
    }
}

fn issue_1716_plain_text(source: &str) -> String {
    let document = read_markdown(source).expect("markdown reads").document;
    iqleb_core::rich_content::write_plain_text(&document)
        .expect("plain text writes")
        .text
}

fn issue_1716_docx_xml(markdown: &str) -> String {
    docx_part_of_markdown(markdown, "word/document.xml")
}

const ISSUE_1716_PRE: &str = "Layout:\n\n<pre>\n+------+------+\n|  A   |  B   |\n+------+------+\n    indented\n</pre>\n\nAfter.\n";
const ISSUE_1716_FENCE: &str = "Layout:\n\n```\n+------+------+\n|  A   |  B   |\n+------+------+\n    indented\n```\n\nAfter.\n";

#[test]
fn issue_1716_pre_matches_a_fenced_block_in_plain_text() {
    let text = issue_1716_plain_text(ISSUE_1716_PRE);
    assert_eq!(text, issue_1716_plain_text(ISSUE_1716_FENCE));
    assert!(text.contains("+------+------+\n|  A   |  B   |\n+------+------+\n    indented\n"));
    assert!(text.ends_with("After.\n"), "{text:?}");
}

#[test]
fn issue_1716_pre_matches_a_fenced_block_in_docx() {
    let xml = issue_1716_docx_xml(ISSUE_1716_PRE);
    assert_eq!(xml, issue_1716_docx_xml(ISSUE_1716_FENCE));
    assert!(xml.contains("<w:t>+------+------+</w:t><w:br/><w:t>|  A   |  B   |</w:t><w:br/>"));
}

#[test]
fn issue_1716_pre_is_one_code_paragraph_between_its_neighbours() {
    issue_1716_expect(&[(
        ISSUE_1716_PRE,
        &[
            ("Layout:", false),
            (
                "+------+------+\n|  A   |  B   |\n+------+------+\n    indented",
                true,
            ),
            ("After.", false),
        ],
    )]);
}

#[test]
fn issue_1716_start_tag_attributes_and_case_do_not_matter() {
    issue_1716_expect(&[
        (
            "<pre class=\"x\">\na  b\n  c\n</pre>\n",
            &[("a  b\n  c", true)],
        ),
        ("<PRE>\na  b\n  c\n</PRE>\n", &[("a  b\n  c", true)]),
        ("<Pre>\na  b\n  c\n</pRE>\n", &[("a  b\n  c", true)]),
    ]);
}

#[test]
fn issue_1716_only_one_newline_right_after_the_start_tag_is_dropped() {
    issue_1716_expect(&[
        ("<pre>a\n\nb\n</pre>\n", &[("a\n\nb", true)]),
        ("<pre>\na\n</pre>\n", &[("a", true)]),
        ("<pre>\n\na\n</pre>\n", &[("\na", true)]),
        ("<pre>\na\n\n</pre>\n", &[("a\n", true)]),
        ("<pre><code>\na\n</code></pre>\n", &[("\na", true)]),
        ("<pre>\r\na  b\r\n  c\r\n</pre>\r\n", &[("a  b\n  c", true)]),
    ]);
}

#[test]
fn issue_1716_spaces_tabs_and_trailing_spaces_are_kept() {
    issue_1716_expect(&[
        (
            "<pre>\n\ta\t b  \nc   \n</pre>\n",
            &[("\ta\t b  \nc   ", true)],
        ),
        (
            "<pre><code>a  b\n  c\n</code></pre>\n",
            &[("a  b\n  c", true)],
        ),
    ]);
}

#[test]
fn issue_1716_entities_decode_and_tags_inside_are_ignored() {
    issue_1716_expect(&[
        (
            "<pre>\n&lt;t&gt; &amp; &nbsp;x &#10;y\n</pre>\n",
            &[("<t> & \u{a0}x \ny", true)],
        ),
        (
            "<pre>\na <b>bold</b>  <a href=\"u\">l</a>\nx<br>y\n</pre>\n",
            &[("a bold  l\nx\ny", true)],
        ),
        ("<pre>\na<div>b</div>c<p>d\n</pre>\n", &[("abcd", true)]),
        ("<pre>\na\n<br>\nb\n</pre>\n", &[("a\n\n\nb", true)]),
        ("<pre>\na<style>x</style>  b\n</pre>\n", &[("a  b", true)]),
        ("<pre>\na<!-- c -->  b\n</pre>\n", &[("a  b", true)]),
    ]);
}

#[test]
fn issue_1716_text_outside_pre_is_still_collapsed() {
    issue_1716_expect(&[
        (
            "<pre>\na  b\n</pre>  text   after   here<div>  x    y  </div>\n",
            &[("a  b", true), ("text after here", false), ("x y", false)],
        ),
        (
            "<div>  one   two\n<pre>\n  keep   this\n</pre>\n three   four  </div>\n",
            &[
                ("one two", false),
                ("  keep   this", true),
                ("three four", false),
            ],
        ),
        (
            "<pre>\na  b\n</pre>\n<pre>\n  c\n</pre>\n",
            &[("a  b", true), ("  c", true)],
        ),
    ]);
}

#[test]
fn issue_1716_empty_and_unclosed_pre() {
    issue_1716_expect(&[
        ("<pre></pre>\n\nx\n", &[("x", false)]),
        ("<pre>\n</pre>\n\nx\n", &[("x", false)]),
        (
            "Before.\n\n<pre>\na  b\n  c\n\nnot markdown   *x*\n",
            &[
                ("Before.", false),
                ("a  b\n  c\n\nnot markdown   *x*", true),
            ],
        ),
    ]);
}

#[test]
fn issue_1716_pre_inside_containers_and_inline_pre() {
    issue_1716_expect(&[
        (
            "- item\n\n  <pre>\n  a  b\n    c\n  </pre>\n",
            &[("item", false), ("a  b\n  c", true)],
        ),
        ("> <pre>\n> a  b\n>   c\n> </pre>\n", &[("a  b\n  c", true)]),
        (
            "text <pre>a   b\n  c</pre> end\n",
            &[("text a   b c end", false)],
        ),
        ("| a | b |\n|---|---|\n| <pre>x  y</pre> | z |\n", &[]),
    ]);
}

#[test]
fn issue_1716_textarea_listing_xmp_stay_collapsed() {
    issue_1716_expect(&[
        ("<textarea>\na   b\n  c\n</textarea>\n", &[("a b c", false)]),
        ("<listing>\na   b\n  c\n</listing>\n", &[("a b c", false)]),
        ("<xmp>\na   b\n  c\n</xmp>\n", &[("a b c", false)]),
    ]);
}

#[test]
fn issue_1716_hundred_thousand_pre_lines_convert() {
    let mut source = String::from("<pre>\n");
    for line in 0..100_000 {
        source.push_str(&format!("  line {line}\n"));
    }
    source.push_str("</pre>\n");
    let blocks = issue_1716_blocks(&source);
    assert_eq!(blocks.len(), 1);
    assert!(blocks[0].1);
    assert_eq!(blocks[0].0.lines().count(), 100_000);
    assert!(blocks[0].0.starts_with("  line 0\n  line 1\n"));
    assert!(blocks[0].0.ends_with("  line 99999"));
}

#[test]
fn issue_1716_pre_gets_the_code_preview_role_in_every_container() {
    for source in [
        ISSUE_1716_PRE,
        "- item\n\n  <pre>\n  a  b\n  </pre>\n",
        "> <pre>\n> a  b\n> </pre>\n",
    ] {
        let roles = read_markdown(source).expect("markdown reads").preview_roles;
        let code = roles
            .iter()
            .filter(|role| **role == (PreviewBlockKind::Code, None))
            .count();
        assert_eq!(code, 1, "{source:?} {roles:?}");
    }
}

#[test]
fn issue_1716_unclosed_pre_does_not_leak_into_the_next_html_block() {
    issue_1716_expect(&[(
        "<div>\n<pre>\nx\n</div>\n\nmiddle\n\n<div>\nhello   world\n  b\n</div>\n",
        &[("x\n", true), ("middle", false), ("hello world b", false)],
    )]);
}

#[test]
fn issue_1716_whitespace_only_pre_adds_no_paragraph() {
    for source in [
        "<pre>   \n  \n</pre>\n\nx\n",
        "<pre>\n\n</pre>\n\nx\n",
        "<pre>\n \n\t\n</pre>\n\nx\n",
    ] {
        assert_eq!(
            issue_1716_blocks(source),
            [("x".to_owned(), false)],
            "{source:?}"
        );
        assert_eq!(
            issue_1716_docx_xml(source),
            issue_1716_docx_xml("x\n"),
            "{source:?}"
        );
    }
}

#[test]
fn issue_1716_crlf_and_lone_cr_pre_match_lf_pre_in_docx() {
    for lf in [
        "<pre>\nl1\n  l2\n</pre>\n\nAfter.\n",
        "<div>\n<pre>\nx\n</div>\n\nmiddle\n",
        "<pre>\nx\ny\n",
    ] {
        for ending in ["\r\n", "\r"] {
            assert_eq!(
                issue_1716_docx_xml(&lf.replace('\n', ending)),
                issue_1716_docx_xml(lf),
                "{lf:?} {ending:?}"
            );
        }
    }
}
