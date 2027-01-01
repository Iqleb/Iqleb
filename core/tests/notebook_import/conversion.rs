use super::support::*;
use crate::common::options::options_for;
use iqleb_core::OutputFormat;
use tempfile::TempDir;

#[test]
fn the_data_analysis_notebook_converts_to_all_three_targets_in_cell_order() {
    for target in TARGETS {
        let text = text_of("data-analysis.ipynb", target);
        let positions: Vec<usize> = [
            "Sales analysis",
            "pd.read_csv",
            "region  revenue",
            "df.plot()",
            "df.hist()",
            "Attached image above.",
            "Raw cell, second paragraph.",
        ]
        .iter()
        .map(|needle| {
            text.find(needle)
                .unwrap_or_else(|| panic!("{target:?} lacks {needle}: {text}"))
        })
        .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{target:?}: {text}"
        );
    }
}

#[test]
fn the_data_analysis_notebook_embeds_three_images_in_html_only() {
    let html = text_of("data-analysis.ipynb", OutputFormat::Html);
    assert_eq!(html.matches("<img src=\"data:image/").count(), 3, "{html}");
    assert!(
        html.contains("<pre dir=\"ltr\"><code>import pandas as pd"),
        "{html}"
    );
    let markdown = text_of("data-analysis.ipynb", OutputFormat::Markdown);
    assert!(!markdown.contains("base64"), "{markdown}");
}

#[test]
fn the_tutorial_keeps_every_output_line_in_order() {
    let text = text_of("tutorial-long-outputs.ipynb", OutputFormat::PlainText);
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("line "))
        .collect();
    assert_eq!(lines.len(), 200);
    assert_eq!(lines[0], "line 0");
    assert_eq!(lines[199], "line 199");
    assert!(
        text.find("Errors").unwrap() > text.find("line 199").unwrap(),
        "{text}"
    );
}

#[test]
fn the_error_notebook_keeps_the_traceback_without_escapes() {
    for target in TARGETS {
        let text = text_of("errors-ansi.ipynb", target);
        assert!(!text.contains('\u{1b}'), "{text}");
        assert!(!text.contains("[0;31m"), "{text}");
        assert!(text.contains("ZeroDivisionError"), "{text}");
        assert!(text.contains("division by zero"), "{text}");
    }
}

#[test]
fn the_arabic_notebook_keeps_its_text_in_logical_order() {
    for target in TARGETS {
        let text = text_of("arabic.ipynb", target);
        for expected in [
            "تحليل المبيعات",
            "هذا دفتر ملاحظات يحتوي على نص عربي.",
            "مرحبا بالعالم",
            "ملاحظة خام",
        ] {
            assert!(
                text.contains(expected),
                "{target:?} lacks {expected}: {text}"
            );
        }
    }
    let html = text_of("arabic.ipynb", OutputFormat::Html);
    assert!(
        html.contains("<h1 dir=\"rtl\">تحليل المبيعات</h1>"),
        "{html}"
    );
}

#[test]
fn inspect_reports_the_document_family() {
    let dir = TempDir::new().expect("tempdir");
    let path = copy_fixture(dir.path(), "data-analysis.ipynb");
    let info = crate::common::inspect(&path);
    assert_eq!(info.family, iqleb_core::Family::Document);
    assert_eq!(info.format, iqleb_core::InputFormat::Ipynb);
}

#[test]
fn a_refusal_leaves_no_output() {
    let dir = TempDir::new().expect("tempdir");
    let path = write(dir.path(), "{\"nbformat\": 3}");
    let output = path.with_extension("html");
    let options = options_for(OutputFormat::Html);
    let error = iqleb_core::convert(&path, &output, &options, |_| {}).expect_err("refused");
    assert!(error.to_string().contains("nbformat 3"), "{error}");
    assert!(!output.exists());
}

#[test]
fn a_notebook_has_no_docx_pdf_or_notebook_output() {
    let dir = TempDir::new().expect("tempdir");
    let path = copy_fixture(dir.path(), "arabic.ipynb");
    for target in [OutputFormat::Docx, OutputFormat::Pdf, OutputFormat::Json] {
        let output = path.with_extension(target.extension());
        let options = options_for(target);
        assert!(
            iqleb_core::convert(&path, &output, &options, |_| {}).is_err(),
            "{target:?}"
        );
        assert!(!output.exists());
    }
}
