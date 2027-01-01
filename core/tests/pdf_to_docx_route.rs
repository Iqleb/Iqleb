use crate::common::options::options_for;
use std::fs;

use iqleb_core::rich_content::{
    pdf_to_docx, pdf_to_docx_with_progress, DiagnosticAction, PdfToDocxStage,
};
use iqleb_core::{
    allowed_outputs, convert, convert_pdf_to_docx_on_existing, inspect, ConversionCancellation,
    DocumentConversionFidelity, Family, InputFormat, IqlebError, OnExisting, OutputFormat,
};

use super::pdf_to_docx_support::{
    assert_source_unchanged, fixture, output, source_snapshot, write_text_pdf,
};

#[test]
fn generic_document_route_reports_structured_fidelity_and_inspects_pdf() {
    let directory = tempfile::tempdir().expect("output directory");
    let source = fixture("page-tree-order.pdf");
    let destination = output(&directory, "page-tree-order.docx");
    let options = options_for(OutputFormat::Docx);
    let mut progress = Vec::new();

    let report = convert(&source, &destination, &options, |snapshot| {
        progress.push(snapshot.fraction())
    })
    .expect("generic PDF-to-DOCX conversion");

    assert!(allowed_outputs(InputFormat::Pdf).contains(&OutputFormat::Docx));
    assert_eq!(report.rows, 0, "documents do not masquerade as Arrow rows");
    assert_eq!(
        report.output_bytes,
        fs::metadata(&destination).unwrap().len()
    );
    let document = report.document.expect("structured document report");
    assert_eq!(document.pages, Some(2));
    assert_eq!(document.fallback_pages, 0);
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::ReflowedEditable
    );
    assert!(document.diagnostics.iter().any(|diagnostic| {
        diagnostic.action == DiagnosticAction::Flattened
            && diagnostic.construct == "PDF fixed-page geometry"
    }));
    assert_eq!(progress.last(), Some(&Some(1.0)));

    let inspection = inspect(&source, None).expect("generic PDF inspection");
    assert_eq!(inspection.family, Family::Document);
    assert_eq!(inspection.format, InputFormat::Pdf);
    assert!(
        inspection.document.is_none(),
        "DOCX summary is format-specific"
    );
    let pdf = inspection.pdf.expect("PDF inspection payload");
    assert_eq!(pdf.pages, 2);
    assert!(pdf.text_preview.contains("First"));
}

#[test]
fn progress_names_bounded_stages_and_counts_reflowed_pages() {
    let directory = tempfile::tempdir().expect("output directory");
    let source = fixture("page-tree-order.pdf");
    let destination = output(&directory, "progress.docx");
    let mut snapshots = Vec::new();

    pdf_to_docx_with_progress(
        &source,
        &destination,
        &ConversionCancellation::new(),
        |snapshot| snapshots.push(snapshot),
    )
    .expect("progress conversion");

    assert_eq!(snapshots[0].stage, PdfToDocxStage::Reading);
    assert_eq!(snapshots[0].fraction(), None);
    assert_eq!(snapshots[1].stage, PdfToDocxStage::Reflowing);
    assert_eq!(snapshots[1].completed_pages, 0);
    assert_eq!(snapshots[1].total_pages, Some(2));
    assert_eq!(snapshots[2].completed_pages, 1);
    assert_eq!(snapshots[3].completed_pages, 2);
    assert_eq!(snapshots[3].fraction(), Some(2.0 / 3.0));
    assert_eq!(snapshots[4].stage, PdfToDocxStage::Writing);
    assert_eq!(snapshots[4].fraction(), Some(2.0 / 3.0));
    assert_eq!(snapshots[5].stage, PdfToDocxStage::Complete);
    assert_eq!(snapshots[5].fraction(), Some(1.0));
}

#[test]
fn product_route_keeps_cancellation_and_refusal_fields_structured() {
    let directory = tempfile::tempdir().expect("output directory");
    let source = fixture("page-tree-order.pdf");
    let destination = output(&directory, "cancelled.docx");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();

    let error = convert_pdf_to_docx_on_existing(
        &source,
        &destination,
        OnExisting::Replace,
        false,
        false,
        &cancellation,
        |_| {},
    )
    .expect_err("cancelled product route refuses");
    assert_eq!(error.kind(), "document-refused");
    assert!(matches!(
        error,
        IqlebError::DocumentRefused {
            code: "cancelled",
            stage: "document-control",
            ..
        }
    ));
    assert!(!destination.exists());

    let refused = convert(
        &fixture("encrypted.pdf"),
        &destination,
        &options_for(OutputFormat::Docx),
        |_| {},
    )
    .expect_err("encrypted PDF refuses through generic conversion");
    match refused {
        IqlebError::DocumentRefused {
            code, stage, path, ..
        } => {
            assert_eq!(code, "encrypted");
            assert_eq!(stage, "pdf-budget");
            assert!(path.ends_with("encrypted.pdf"));
        }
        other => panic!("expected structured document refusal, found {other:?}"),
    }
}

#[test]
fn cancellation_limits_external_content_and_output_aliases_leave_no_side_effects() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let source = fixture("page-tree-order.pdf");
    let before = source_snapshot(&source);
    let destination = output(&directory, "existing.docx");
    fs::write(&destination, b"previous complete output").expect("sentinel output");
    let destination_before = fs::read(&destination).expect("sentinel bytes");

    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let cancelled = pdf_to_docx(&source, &destination, &cancellation)
        .expect_err("cancelled conversion must refuse before output");
    assert_eq!(cancelled.kind(), "cancelled");
    assert_source_unchanged(&source, &before);
    assert_eq!(
        fs::read(&destination).expect("destination after cancellation"),
        destination_before
    );

    let external = fixture("external-resource.pdf");
    let external_before = source_snapshot(&external);
    let external_error = pdf_to_docx(&external, &destination, &ConversionCancellation::new())
        .expect_err("external GoToR PDF must refuse locally without a network request");
    assert_eq!(external_error.kind(), "external-resource");
    assert_source_unchanged(&external, &external_before);
    assert_eq!(
        fs::read(&destination).expect("destination after external refusal"),
        destination_before
    );

    let alias = pdf_to_docx(&source, &source, &ConversionCancellation::new())
        .expect_err("output path must not overwrite its PDF source");
    assert_eq!(alias.kind(), "invalid-output");
    assert_source_unchanged(&source, &before);

    let oversized = write_text_pdf(&directory, "too-many-tokens.pdf", "q ".repeat(200_001));
    let limited = pdf_to_docx(&oversized, &destination, &ConversionCancellation::new())
        .expect_err("PDF-1 token budget must stop the composed workflow");
    assert_eq!(limited.kind(), "limit-exceeded");
    assert_eq!(
        fs::read(&destination).expect("destination after limit refusal"),
        destination_before
    );
    assert!(
        fs::read_dir(directory.path())
            .expect("fixture directory after refusals")
            .all(|entry| !entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .contains(".iqleb-tmp")),
        "no failed conversion leaves an atomic-output temporary file"
    );
}
