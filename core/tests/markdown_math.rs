use iqleb_core::rich_content::{read_markdown, DocumentBlock, Run};

use super::markdown_support::{all_paragraph_texts, blocks};

fn math_warning_count(source: &str) -> usize {
    read_markdown(source)
        .expect("markdown reads")
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "math")
        .count()
}

#[test]
fn inline_math_is_kept_verbatim_with_one_warning() {
    let source = "Set $\\{x \\mid x_i > 0\\}$ and $a*b*c$ and $\\\\$ done.\n";
    assert_eq!(
        all_paragraph_texts(source),
        ["Set $\\{x \\mid x_i > 0\\}$ and $a*b*c$ and $\\\\$ done."]
    );
    assert_eq!(math_warning_count(source), 1);
}

#[test]
fn display_math_is_kept_verbatim() {
    let source = "$$\n\\left\\{ \\frac{a}{b} \\right\\} \\\\\nA_1 \\& B_2\n$$\n";
    assert_eq!(
        all_paragraph_texts(source),
        ["$$\n\\left\\{ \\frac{a}{b} \\right\\} \\\\\nA_1 \\& B_2\n$$"]
    );
    assert_eq!(math_warning_count(source), 1);
}

#[test]
fn math_inside_containers_is_kept_verbatim() {
    for (source, expected) in [
        ("- item $a*b*c$ end\n", "item $a*b*c$ end"),
        ("# Head $\\{x\\}$\n", "Head $\\{x\\}$"),
        ("**bold $a_1^2$ bold**\n", "bold $a_1^2$ bold"),
        ("[link $\\alpha$](https://example.com)\n", "link $\\alpha$"),
        ("| h |\n|---|\n| $a*b*c$ |\n", "$a*b*c$"),
    ] {
        let report = read_markdown(source).expect("markdown reads");
        let text = format!("{:?}", report.document.sections);
        let escaped = format!("{expected:?}");
        assert!(
            text.contains(&escaped[1..escaped.len() - 1]),
            "{source:?}: {text}"
        );
        assert_eq!(math_warning_count(source), 1, "{source:?}");
    }
}

#[test]
fn dollar_signs_that_are_not_math_stay_ordinary_text() {
    for (source, expected) in [
        ("costs $5 and $10 total\n", "costs $5 and $10 total"),
        ("US$5 to US$10\n", "US$5 to US$10"),
        ("$ a $ and 5$\n", "$ a $ and 5$"),
        ("unbalanced $x here\n", "unbalanced $x here"),
        ("escaped \\$a*b*c\\$ here\n", "escaped $abc$ here"),
        ("code `$a*b*c$` here\n", "code $a*b*c$ here"),
    ] {
        assert_eq!(all_paragraph_texts(source), [expected], "{source:?}");
        assert_eq!(math_warning_count(source), 0, "{source:?}");
    }
}

#[test]
fn a_rejected_currency_pair_is_parsed_as_inline_markdown() {
    let source = "Plans: US$5 for *basic* or US$10 for *pro*.\n\nEscapes: US$5 \\*not emphasis\\* and &copy; or US$10.\n\nLink: From US$5, see [docs](http://example.com/d) or US$10.\n\nCode: R$5 `x` R$6.\n";
    assert_eq!(
        all_paragraph_texts(source),
        [
            "Plans: US$5 for basic or US$10 for pro.",
            "Escapes: US$5 *not emphasis* and \u{a9} or US$10.",
            "Link: From US$5, see docs or US$10.",
            "Code: R$5 x R$6.",
        ]
    );
    assert_eq!(math_warning_count(source), 0);
    let report = read_markdown(source).expect("markdown reads");
    let DocumentBlock::Paragraph(link) = &blocks(&report.document)[2] else {
        panic!("expected a paragraph");
    };
    assert!(link.runs.iter().any(|run| run
        .link
        .as_ref()
        .is_some_and(|link| link.target == "http://example.com/d")));
    let DocumentBlock::Paragraph(styled) = &blocks(&report.document)[0] else {
        panic!("expected a paragraph");
    };
    assert!(styled
        .runs
        .iter()
        .any(|run| run.text == "basic" && run.style.italic));
}

#[test]
fn a_rejected_currency_pair_is_parsed_inside_containers() {
    for source in [
        "# US$5 *b* US$10\n",
        "- US$5 *b* US$10\n",
        "> US$5 *b* US$10\n",
        "| h |\n|---|\n| US$5 *b* US$10 |\n",
        "[US$5 *b* US$10](https://example.com)\n",
        "![US$5 *b* US$10](missing.png)\n",
        "US$5 a\nUS$6 *b* US$10\n",
    ] {
        let text = format!(
            "{:?}",
            read_markdown(source)
                .expect("markdown reads")
                .document
                .sections
        );
        assert!(!text.contains("*b*"), "{source:?}: {text}");
        assert_eq!(math_warning_count(source), 0, "{source:?}");
    }
}

#[test]
fn real_math_and_plain_currency_are_unchanged_next_to_a_rejected_pair() {
    let source = "US$5 *a* US$10 then $x$ and $a*b$ and costs $5 and $10 and \\$ here.\n";
    assert_eq!(math_warning_count(source), 1);
    assert_eq!(
        all_paragraph_texts(source),
        ["US$5 a US$10 then $x$ and $a*b$ and costs $5 and $10 and $ here."]
    );
}

#[test]
fn a_rejected_pair_over_the_event_limit_stays_text() {
    let inner = "*a* ".repeat(70_000);
    let source = format!("US$5 {inner}US$10\n");
    assert_eq!(all_paragraph_texts(&source), [format!("US$5 {inner}US$10")]);
}

#[test]
fn a_rejected_pair_under_the_event_limit_is_still_parsed() {
    let inner = "*a* ".repeat(1_000);
    let source = format!("US$5 {inner}US$10\n");
    assert_eq!(
        all_paragraph_texts(&source),
        [format!("US$5 {}US$10", "a ".repeat(1_000))]
    );
}

#[test]
fn a_rejected_pair_over_the_byte_limit_stays_text() {
    let filler = "a".repeat(1024 * 1024);
    let source = format!("US$5 *b* {filler} US$10\n");
    assert_eq!(
        all_paragraph_texts(&source),
        [format!("US$5 *b* {filler} US$10")]
    );
}

#[test]
fn a_rejected_pair_past_the_depth_limit_stays_text() {
    let source = format!("{}US$5 *a* US$10\n", "> ".repeat(31));
    let text = format!(
        "{:?}",
        read_markdown(&source).expect("falls back to text").document
    );
    assert!(text.contains("US$5 *a* US$10"), "{text}");
}

fn all_runs(source: &str) -> Vec<Run> {
    let report = read_markdown(source).expect("markdown reads");
    let mut runs = Vec::new();
    for block in blocks(&report.document) {
        match block {
            DocumentBlock::Paragraph(paragraph) => runs.extend(paragraph.runs.clone()),
            DocumentBlock::Table(table) => {
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    for paragraph in &cell.paragraphs {
                        runs.extend(paragraph.runs.clone());
                    }
                }
            }
            _ => {}
        }
    }
    runs
}

#[test]
fn issue_2779_delimiters_next_to_a_rejected_dollar_pair_keep_commonmark_flanking() {
    for (source, styled, text, bold, italic) in [
        (
            "Was $5, now **$10** only.\n",
            "$10",
            "Was $5, now $10 only.",
            true,
            false,
        ),
        (
            "Was $5, now *$10* only.\n",
            "$10",
            "Was $5, now $10 only.",
            false,
            true,
        ),
        (
            "Was $5, now ***$10*** only.\n",
            "$10",
            "Was $5, now $10 only.",
            true,
            true,
        ),
        ("**5$** and $6\n", "5$", "5$ and $6", true, false),
        ("*5$* and $6\n", "5$", "5$ and $6", false, true),
        (
            "- Was $5, now **$10** only.\n",
            "$10",
            "Was $5, now $10 only.",
            true,
            false,
        ),
        (
            "> Was $5, now **$10** only.\n",
            "$10",
            "Was $5, now $10 only.",
            true,
            false,
        ),
        (
            "# Was $5, now **$10** only.\n",
            "$10",
            "Was $5, now $10 only.",
            true,
            false,
        ),
        (
            "| h |\n|---|\n| Was $5, now **$10** only. |\n",
            "$10",
            "Was $5, now $10 only.",
            true,
            false,
        ),
    ] {
        let runs = all_runs(source);
        let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
        assert!(joined.ends_with(text), "{source:?}: {joined:?}");
        assert!(
            runs.iter().any(|run| run.text == styled
                && run.style.bold == bold
                && run.style.italic == italic),
            "{source:?}: {runs:?}"
        );
        assert_eq!(math_warning_count(source), 0, "{source:?}");
    }
}

#[test]
fn issue_2779_link_and_strikethrough_next_to_a_rejected_dollar_pair_are_read() {
    let runs = all_runs("Was $5, now [$10](http://x.com) only.\n");
    let joined: String = runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(joined, "Was $5, now $10 only.");
    assert!(runs.iter().any(|run| run.text == "$10"
        && run
            .link
            .as_ref()
            .is_some_and(|link| link.target == "http://x.com")));
    let mixed = "Was $5, now **$10** and $x$ ok\n";
    assert_eq!(all_paragraph_texts(mixed), ["Was $5, now $10 and $x$ ok"]);
    assert_eq!(math_warning_count(mixed), 1);
    let source = "Was $5, now ~~$10~~ only.\n";
    let report = read_markdown(source).expect("markdown reads");
    assert_eq!(all_paragraph_texts(source), ["Was $5, now $10 only."]);
    assert!(report
        .document
        .diagnostics
        .iter()
        .all(|diagnostic| diagnostic.construct != "strikethrough"));
    assert_eq!(math_warning_count(source), 0);
}

#[test]
fn issue_2779_code_span_and_autolink_next_to_a_rejected_dollar_pair_keep_their_text() {
    for (source, text) in [
        ("costs $5, run `echo $1` ok\n", "costs $5, run echo $1 ok"),
        (
            "costs $5, run ``a $1 ` b`` ok\n",
            "costs $5, run a $1 ` b ok",
        ),
        ("costs $5, run ` $1 ` ok\n", "costs $5, run $1 ok"),
        (
            "costs $5, see <http://x.com/a$1> ok\n",
            "costs $5, see http://x.com/a$1 ok",
        ),
        ("a $5` b$1` c$\n", "a $5 b$1 c$"),
        ("a $5` b\nc$1` d$\n", "a $5 b c$1 d$"),
        ("a $5` b$1 ` c$\n", "a $5b$1 c$"),
        ("a $5`  b$1  ` c$\n", "a $5 b$1  c$"),
    ] {
        assert_eq!(all_paragraph_texts(source), [text], "{source:?}");
        assert_eq!(math_warning_count(source), 0, "{source:?}");
    }
    let runs = all_runs("costs $5, see <http://x.com/a$1> ok\n");
    assert!(runs.iter().any(|run| run
        .link
        .as_ref()
        .is_some_and(|link| link.target == "http://x.com/a$1")));
}

#[test]
fn a_rejected_pair_that_is_not_one_paragraph_is_kept_as_written() {
    assert_eq!(all_paragraph_texts("> a $5\n> b$1 c\n"), ["a $5\n> b$1 c"]);
    assert_eq!(math_warning_count("> a $5\n> b$1 c\n"), 0);
}

#[test]
fn a_rejected_pair_kept_as_text_by_a_limit_reports_no_math_warning() {
    let heavy = "*a* ".repeat(70_000);
    let filler = "a".repeat(1024 * 1024);
    for source in [
        format!("US$5 {heavy}US$10\n"),
        format!("US$5 *b* {filler} US$10\n"),
        format!("{}US$5 *a* US$10\n", "> ".repeat(31)),
    ] {
        assert_eq!(math_warning_count(&source), 0);
    }
}

#[test]
fn a_rejected_dollar_pair_keeps_its_inner_dollars_and_later_math_as_before() {
    for (source, text, math) in [
        ("$5 $x and $y$7 then z$\n", "$5 $x and $y$7 then z$", 0),
        (
            "US$5 *a* US$10 then $x$ and $a*b$\n",
            "US$5 a US$10 then $x$ and $a*b$",
            1,
        ),
        ("a $5 \\$ b$7 c\n", "a $5 $ b$7 c", 0),
    ] {
        assert_eq!(all_paragraph_texts(source), [text], "{source:?}");
        assert_eq!(math_warning_count(source), math, "{source:?}");
    }
}
