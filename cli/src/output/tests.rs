use super::*;
use iqleb_core::DocumentConversionFidelity;
use std::path::Path;

#[test]
fn group_digits_places_commas_at_thousands() {
    let cases = [
        (0, "0"),
        (9, "9"),
        (99, "99"),
        (100, "100"),
        (999, "999"),
        (1000, "1,000"),
        (999_999, "999,999"),
        (1_000_000, "1,000,000"),
    ];
    for (n, expected) in cases {
        assert_eq!(group_digits(n), expected, "for {n}");
    }
}

#[test]
fn human_bytes_switches_binary_units_at_1024_boundaries() {
    let cases = [
        (0, "0 B"),
        (1023, "1023 B"),
        (1024, "1.0 KiB"),
        (1024 * 1024 - 1, "1024.0 KiB"),
        (1024 * 1024, "1.0 MiB"),
        (2_633_339, "2.5 MiB"),
        (1024u64.pow(3), "1.0 GiB"),
        (1024u64.pow(4), "1.0 TiB"),
    ];
    for (bytes, expected) in cases {
        assert_eq!(human_bytes(bytes), expected, "for {bytes}");
    }
}

fn tabular_report(rows: u64) -> ConvertReport {
    ConvertReport {
        sheets: Vec::new(),
        rows,
        input_bytes: 0,
        output_bytes: 0,
        notes: Vec::new(),
        note_details: Vec::new(),
        verification: None,
        image: None,
        document: None,
    }
}

fn document_report(pages: Option<usize>, fidelity: DocumentConversionFidelity) -> ConvertReport {
    ConvertReport {
        document: Some(DocumentConversionReport {
            pages,
            fallback_pages: 0,
            fidelity,
            diagnostics: Vec::new(),
        }),
        ..tabular_report(0)
    }
}

#[test]
fn conversion_measure_names_rows_pages_and_the_document_source_format() {
    use DocumentConversionFidelity::{
        MarkdownSemanticEditable, PlainTextFlattened, ReflowedEditable,
    };
    for (report, format, expected) in [
        (tabular_report(0), InputFormat::Csv, "0 rows"),
        (tabular_report(1), InputFormat::Csv, "1 row"),
        (
            document_report(Some(1), ReflowedEditable),
            InputFormat::Pdf,
            "1 page; reflowed/editable",
        ),
        (
            document_report(Some(2), ReflowedEditable),
            InputFormat::Pdf,
            "2 pages; reflowed/editable",
        ),
    ] {
        assert_eq!(
            conversion_measure(&report, format).as_deref(),
            Some(expected)
        );
    }
    for (format, name, editable) in [
        (InputFormat::Markdown, "Markdown", true),
        (InputFormat::Docx, "DOCX", true),
        (InputFormat::Fb2, "FictionBook", true),
        (InputFormat::PlainText, "plain-text", true),
        (InputFormat::Pdf, "PDF", false),
    ] {
        assert_eq!(
            conversion_measure(&document_report(None, PlainTextFlattened), format),
            Some(format!("{name} content; flattened plain text"))
        );
        if editable {
            assert_eq!(
                conversion_measure(&document_report(None, MarkdownSemanticEditable), format),
                Some(format!("{name} content; semantic/editable"))
            );
        }
    }
}

#[test]
fn conversion_summary_omits_rows_for_images_and_singularizes_one_row() {
    for (rows, format, expected) in [
        (0, InputFormat::Png, ""),
        (0, InputFormat::Gif, ""),
        (1, InputFormat::Csv, " (1 row)"),
        (2, InputFormat::Csv, " (2 rows)"),
    ] {
        assert_eq!(conversion_suffix(&tabular_report(rows), format), expected);
    }
}

#[test]
fn job_result_variants_omit_none_fields_from_json() {
    let input = Path::new("in.csv");
    let output = Path::new("out.parquet");

    let converted = serde_json::to_value(JobResult::converted(
        input,
        output,
        InputFormat::Csv,
        iqleb_core::OutputFormat::Parquet,
        tabular_report(5),
    ))
    .expect("serializes");
    assert_eq!(converted["status"], "converted");
    assert_eq!(converted["rows"], 5);
    assert!(!converted.as_object().unwrap().contains_key("error"));
    assert!(!converted.as_object().unwrap().contains_key("document"));

    let skipped = serde_json::to_value(JobResult::skipped(input, output)).expect("serializes");
    assert_eq!(skipped["status"], "skipped");
    assert!(!skipped.as_object().unwrap().contains_key("rows"));
    assert!(!skipped.as_object().unwrap().contains_key("error"));
    assert!(!skipped.as_object().unwrap().contains_key("reason"));

    let blank = serde_json::to_value(JobResult::skipped_with_reason(input, "blank".into()))
        .expect("serializes");
    assert_eq!(blank["status"], "skipped");
    assert_eq!(blank["reason"], "blank");
    assert!(!blank.as_object().unwrap().contains_key("output"));

    let failed = serde_json::to_value(JobResult::failed(input, Some(output), "boom".into()))
        .expect("serializes");
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["error"], "boom");
    assert!(!failed.as_object().unwrap().contains_key("errorKind"));
    assert!(!failed.as_object().unwrap().contains_key("rows"));

    let core_error = iqleb_core::IqlebError::DuplicateColumn {
        name: "id".to_string(),
        format: None,
    };
    let failed_core =
        serde_json::to_value(JobResult::failed_core(input, Some(output), &core_error))
            .expect("serializes");
    assert_eq!(failed_core["status"], "failed");
    assert_eq!(failed_core["errorKind"], "duplicate-column");
    assert!(failed_core["error"].as_str().unwrap().contains("id"));

    let doc_converted = serde_json::to_value(JobResult::converted(
        input,
        output,
        InputFormat::Docx,
        iqleb_core::OutputFormat::Markdown,
        document_report(Some(3), DocumentConversionFidelity::ReflowedEditable),
    ))
    .expect("serializes");
    assert!(!doc_converted.as_object().unwrap().contains_key("rows"));
    assert_eq!(doc_converted["document"]["pages"], 3);
}

#[test]
fn image_results_omit_rows_from_json() {
    let converted = serde_json::to_value(JobResult::converted(
        Path::new("in.png"),
        Path::new("out.bmp"),
        InputFormat::Png,
        iqleb_core::OutputFormat::Bmp,
        tabular_report(0),
    ))
    .expect("serializes");
    assert!(!converted.as_object().unwrap().contains_key("rows"));
}

#[test]
fn json_aware_returns_the_result_unchanged_in_every_branch() {
    let input = Path::new("in.csv");
    assert_eq!(json_aware(Ok::<_, String>(42), false, input, None), Ok(42));
    assert_eq!(json_aware(Ok::<_, String>(42), true, input, None), Ok(42));
    assert_eq!(
        json_aware(Err::<i32, String>("boom".into()), false, input, None),
        Err("boom".to_string())
    );
    assert_eq!(
        json_aware(Err::<i32, String>("boom".into()), true, input, None),
        Err("boom".to_string())
    );
}
