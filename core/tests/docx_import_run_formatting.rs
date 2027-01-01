use super::docx_import_support::{
    body_document, character, diagnostic_constructs, document_parts, fixture,
    list_parts_with_styles, paragraph_texts,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::write_markdown;
use iqleb_core::rich_content::DiagnosticAction;
use iqleb_core::rich_content::DiagnosticCode;
use iqleb_core::rich_content::FidelityImpact;
use std::fs::{self};
use std::path::Path;

#[test]
fn empty_self_closing_properties_and_text_elements_import_without_diagnostics() {
    for body in [
        "<w:p><w:pPr/><w:r><w:t>Text</w:t></w:r></w:p>",
        "<w:p><w:r><w:rPr/><w:t>Text</w:t></w:r></w:p>",
        "<w:p><w:r><w:t/></w:r><w:r><w:t>Text</w:t></w:r></w:p>",
    ] {
        let (_temp, path) = fixture(&document_parts(&body_document(body)));
        let report = read_docx(&path).expect("DOCX imports");
        assert_eq!(paragraph_texts(&report.document), ["Text"], "{body}");
        assert_eq!(
            diagnostic_constructs(&report.document),
            Vec::<String>::new(),
            "{body}"
        );
    }
}

fn run_with_properties(properties: &str, text: &str) -> String {
    format!(r#"<w:r><w:rPr>{properties}</w:rPr><w:t>{text}</w:t></w:r>"#)
}

fn constructs_for_runs(runs: &[(&str, &str)]) -> Vec<String> {
    let body = format!(
        "<w:p>{}</w:p>",
        runs.iter()
            .map(|(properties, text)| run_with_properties(properties, text))
            .collect::<String>()
    );
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("DOCX imports");
    report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagnosticCode::UnsupportedContent)
        .map(|diagnostic| diagnostic.construct.clone())
        .collect()
}

#[test]
fn superscript_and_subscript_runs_report_script_formatting() {
    for value in ["superscript", "subscript"] {
        let properties = format!(r#"<w:vertAlign w:val="{value}"/>"#);
        assert_eq!(
            constructs_for_runs(&[("", "10"), (&properties, "3")]),
            ["script formatting"]
        );
    }
}

#[test]
fn strike_and_double_strike_runs_report_nothing() {
    for properties in ["<w:strike/>", "<w:dstrike/>", r#"<w:strike w:val="1"/>"#] {
        assert!(constructs_for_runs(&[(properties, "$50"), ("", " $40")]).is_empty());
    }
}

#[test]
fn disabled_strike_and_baseline_alignment_report_nothing() {
    for properties in [
        r#"<w:strike w:val="0"/>"#,
        r#"<w:dstrike w:val="false"/>"#,
        r#"<w:strike w:val="off"/>"#,
        r#"<w:vertAlign w:val="baseline"/>"#,
    ] {
        assert!(constructs_for_runs(&[(properties, "text")]).is_empty());
    }
}

#[test]
fn repeated_script_runs_report_the_construct_once_and_strike_runs_report_nothing() {
    let constructs = constructs_for_runs(&[
        (r#"<w:vertAlign w:val="superscript"/>"#, "1"),
        (r#"<w:vertAlign w:val="subscript"/>"#, "2"),
        ("<w:strike/>", "3"),
        ("<w:dstrike/>", "4"),
    ]);
    assert_eq!(constructs, ["script formatting"]);
}

#[test]
fn script_diagnostics_reach_markdown_and_plain_text_conversions() {
    let body = format!(
        "<w:p>{}{}{}</w:p>",
        run_with_properties("", "Growth is 10"),
        run_with_properties(r#"<w:vertAlign w:val="superscript"/>"#, "3"),
        run_with_properties("<w:strike/>", " $50"),
    );
    let (temp, path) = fixture(&document_parts(&body_document(&body)));
    let markdown =
        to_markdown(&path, &temp.path().join("out.md")).expect("DOCX Markdown conversion");
    let text =
        to_plain_text(&path, &temp.path().join("out.txt")).expect("DOCX plain-text conversion");
    for report in [markdown, text] {
        let document = report.document.expect("document report");
        assert!(
            document.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == DiagnosticCode::UnsupportedContent
                    && diagnostic.construct == "script formatting"
                    && diagnostic.action == DiagnosticAction::Normalized
                    && diagnostic.fidelity_impact == FidelityImpact::Minor
            }),
            "missing script formatting: {:?}",
            document.diagnostics
        );
        assert!(
            document
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.construct != "strikethrough"),
            "{:?}",
            document.diagnostics
        );
    }
}

const EMPHASIS_STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{DEFAULTS}
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/><w:bCs/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Emphasis"><w:name w:val="Emphasis"/><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="character" w:styleId="MyStrong"><w:name w:val="My"/><w:basedOn w:val="Strong"/></w:style>
<w:style w:type="character" w:styleId="Plain"><w:name w:val="Plain"/><w:basedOn w:val="Strong"/><w:rPr><w:b w:val="0"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Red"><w:name w:val="Red"/><w:basedOn w:val="Strong"/><w:rPr><w:color w:val="FF0000"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="LoopA"><w:name w:val="LoopA"/><w:basedOn w:val="LoopB"/></w:style>
<w:style w:type="character" w:styleId="LoopB"><w:name w:val="LoopB"/><w:basedOn w:val="LoopA"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="BoldP"><w:name w:val="BoldP"/><w:basedOn w:val="Normal"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="BoldKid"><w:name w:val="BoldKid"/><w:basedOn w:val="BoldP"/></w:style>
<w:style w:type="paragraph" w:styleId="NotBold"><w:name w:val="NotBold"/><w:basedOn w:val="BoldP"/><w:rPr><w:b w:val="0"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="MarkBold"><w:name w:val="MarkBold"/><w:pPr><w:rPr><w:b/></w:rPr></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="table" w:styleId="BoldTable"><w:name w:val="BoldTable"/><w:rPr><w:b/></w:rPr><w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr></w:tblStylePr></w:style>
</w:styles>"#;

const DEFAULT_BOLD: &str =
    "<w:docDefaults><w:rPrDefault><w:rPr><w:b/></w:rPr></w:rPrDefault></w:docDefaults>";

fn emphasis_run(text: &str, properties: &str) -> String {
    format!(r#"<w:r><w:rPr>{properties}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn emphasis_paragraph(style: &str, runs: &[String]) -> String {
    let properties = if style.is_empty() {
        String::new()
    } else {
        format!(r#"<w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#)
    };
    format!("<w:p>{properties}{}</w:p>", runs.concat())
}

fn emphasis_markdown(defaults: &str, body: &str) -> String {
    let styles = EMPHASIS_STYLES.replace("{DEFAULTS}", defaults);
    let (temp, path) = fixture(&list_parts_with_styles(body, styles));
    let output = temp.path().join("emphasis.md");
    to_markdown(&path, &output).expect("Markdown conversion");
    fs::read_to_string(&output).expect("Markdown output")
}

fn single_run_markdown(defaults: &str, paragraph_style: &str, properties: &str) -> String {
    emphasis_markdown(
        defaults,
        &emphasis_paragraph(paragraph_style, &[emphasis_run("x", properties)]),
    )
    .trim_end()
    .to_owned()
}

#[test]
fn character_and_paragraph_styles_supply_bold_and_italic() {
    let body = format!(
        "{}{}",
        emphasis_paragraph(
            "",
            &[
                emphasis_run("strong ", &character("Strong")),
                emphasis_run("emph ", &character("Emphasis")),
                emphasis_run("derived ", &character("MyStrong")),
                emphasis_run("direct", "<w:b/>"),
            ]
        ),
        r#"<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr><w:r><w:t>quote paragraph</w:t></w:r></w:p>"#
    );
    assert_eq!(
        emphasis_markdown("", &body),
        "**strong** *emph* **derived direct**\n\n*quote paragraph*\n"
    );
}

#[test]
fn direct_off_values_override_style_emphasis() {
    for off in ["0", "false", "off"] {
        assert_eq!(
            single_run_markdown(
                "",
                "",
                &format!(r#"{}<w:b w:val="{off}"/>"#, character("Strong"))
            ),
            "x"
        );
        assert_eq!(
            single_run_markdown("", "Quote", &format!(r#"<w:i w:val="{off}"/>"#)),
            "x"
        );
    }
    assert_eq!(
        single_run_markdown(DEFAULT_BOLD, "", r#"<w:b w:val="0"/>"#),
        "x"
    );
}

#[test]
fn based_on_chains_are_followed_and_cycles_terminate() {
    assert_eq!(single_run_markdown("", "BoldKid", ""), "**x**");
    assert_eq!(single_run_markdown("", "", &character("MyStrong")), "**x**");
    assert_eq!(single_run_markdown("", "", &character("Plain")), "x");
    assert_eq!(single_run_markdown("", "NotBold", ""), "x");
    assert_eq!(single_run_markdown("", "", &character("LoopA")), "**x**");
}

#[test]
fn document_defaults_supply_bold() {
    assert_eq!(single_run_markdown(DEFAULT_BOLD, "", ""), "**x**");
    assert_eq!(single_run_markdown(DEFAULT_BOLD, "BoldP", ""), "**x**");
    assert_eq!(single_run_markdown(DEFAULT_BOLD, "NotBold", ""), "x");
}

#[test]
fn emphasis_toggles_across_paragraph_and_character_styles() {
    assert_eq!(single_run_markdown("", "BoldP", &character("Strong")), "x");
    assert_eq!(
        single_run_markdown("", "Quote", &character("Emphasis")),
        "x"
    );
    assert_eq!(
        single_run_markdown("", "NotBold", &character("Strong")),
        "**x**"
    );
    assert_eq!(single_run_markdown("", "BoldP", &character("Plain")), "x");
    assert_eq!(
        single_run_markdown(DEFAULT_BOLD, "", &character("Strong")),
        "x"
    );
    assert_eq!(
        single_run_markdown(DEFAULT_BOLD, "BoldP", &character("Strong")),
        "x"
    );
    assert_eq!(
        single_run_markdown("", "BoldP", &format!("{}<w:b/>", character("Strong"))),
        "**x**"
    );
}

#[test]
fn paragraph_mark_and_table_style_properties_are_not_run_emphasis() {
    assert_eq!(single_run_markdown("", "MarkBold", ""), "x");
}

#[test]
fn a_resolved_emphasis_style_has_no_run_named_style_note_but_other_properties_keep_it() {
    let notes = |style: &str| {
        let styles = EMPHASIS_STYLES.replace("{DEFAULTS}", "");
        let body = emphasis_paragraph("", &[emphasis_run("x", &character(style))]);
        let (_temp, path) = fixture(&list_parts_with_styles(&body, styles));
        let document = read_docx(&path).expect("DOCX imports").document;
        write_markdown(&document)
            .expect("Markdown writes")
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.construct == "run named style")
            .count()
    };
    assert_eq!(notes("Strong"), 0);
    assert_eq!(notes("MyStrong"), 0);
    assert_eq!(notes("Red"), 1);
}

#[test]
fn a_libreoffice_export_keeps_strong_and_emphasis() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/docx/lo-strong-emphasis.docx");
    let temp = tempfile::tempdir().expect("output directory");
    let output = temp.path().join("lo.md");
    to_markdown(&path, &output).expect("Markdown conversion");
    assert_eq!(
        fs::read_to_string(&output).expect("Markdown output"),
        "Plain **bold** and *it* **b2** *i2*\n"
    );
}

#[test]
fn emphasis_resolution_stays_linear_in_runs_and_style_chain_length() {
    const RUNS: usize = 100_000;
    const CHAIN: usize = 5_000;
    let runs = emphasis_run("x", &character("MyStrong")).repeat(RUNS);
    let started = std::time::Instant::now();
    let markdown = emphasis_markdown("", &format!("<w:p>{runs}</w:p>"));
    assert!(markdown.starts_with("**xxxx"), "{}", &markdown[..20]);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );

    let mut styles = String::from(
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="character" w:styleId="S0"><w:name w:val="S0"/><w:rPr><w:b/></w:rPr></w:style>"#,
    );
    for index in 1..=CHAIN {
        styles.push_str(&format!(
            r#"<w:style w:type="character" w:styleId="S{index}"><w:name w:val="S{index}"/><w:basedOn w:val="S{}"/></w:style>"#,
            index - 1
        ));
    }
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{styles}</w:styles>"#
    );
    let body: String = (0..CHAIN)
        .step_by(50)
        .map(|index| {
            emphasis_paragraph(
                "",
                &[emphasis_run(
                    "x",
                    &character(&format!("S{}", CHAIN - index)),
                )],
            )
        })
        .collect();
    let (temp, path) = fixture(&list_parts_with_styles(&body, styles));
    let output = temp.path().join("chain.md");
    let started = std::time::Instant::now();
    to_markdown(&path, &output).expect("Markdown conversion");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(fs::read_to_string(&output)
        .expect("Markdown output")
        .starts_with("**x**"));
}

#[test]
fn a_heading_style_look_is_not_emphasis_but_a_character_style_in_it_is() {
    assert_eq!(single_run_markdown(DEFAULT_BOLD, "Heading1", ""), "# x");
    assert_eq!(
        single_run_markdown("", "Heading1", &character("Strong")),
        "# **x**"
    );
}
