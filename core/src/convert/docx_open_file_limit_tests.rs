use super::*;
use crate::rich_content::PdfToDocxError;

const OUT_OF_DESCRIPTORS: i32 = if cfg!(windows) { 4 } else { 24 };

fn message() -> String {
    std::io::Error::from_raw_os_error(OUT_OF_DESCRIPTORS).to_string()
}

fn field<'a>(fields: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

fn refused(stage: &'static str, message: &str) -> DocxWriteError {
    DocxWriteError::Refused {
        code: "io",
        stage,
        message: message.into(),
    }
}

fn assert_output_limit(error: &IqlebError) {
    assert_eq!(error.kind(), "write-failed");
    let fields = error.fields();
    assert_eq!(field(&fields, "path"), Some("t.docx"));
    assert_eq!(field(&fields, "detailTag"), Some("output-open-file-limit"));
    assert!(error.to_string().contains("`ulimit -n`"));
}

#[test]
fn a_docx_write_out_of_descriptors_gets_the_output_advice() {
    let source = std::io::Error::from_raw_os_error(OUT_OF_DESCRIPTORS);
    let error = map_docx_write_error(
        Path::new("t.md"),
        Path::new("t.docx"),
        DocxWriteError::Io {
            path: "t.docx".into(),
            source,
        },
    );
    assert_output_limit(&error);
}

#[test]
fn a_docx_refusal_from_io_out_of_descriptors_gets_the_output_advice() {
    for (stage, message) in [
        ("reopen", message()),
        ("package-write", format!("i/o error: {}", message())),
        ("atomic-output", message()),
    ] {
        let error = map_docx_write_error(
            Path::new("t.md"),
            Path::new("t.docx"),
            refused(stage, &message),
        );
        assert_output_limit(&error);
        let pdf = map_pdf_to_docx_error(
            Path::new("t.pdf"),
            Path::new("t.docx"),
            PdfToDocxError::Docx(refused(stage, &message)),
        );
        assert_output_limit(&pdf);
    }
}

#[test]
fn other_docx_io_refusals_stay_document_refusals() {
    let error = map_docx_write_error(
        Path::new("t.md"),
        Path::new("t.docx"),
        refused("reopen", "permission denied"),
    );
    assert_eq!(error.kind(), "document-refused");
}

#[test]
fn a_docx_import_staging_out_of_descriptors_gets_the_input_advice() {
    let error = map_docx_read_error(DocxReadError::Refused {
        path: "t.docx".into(),
        code: "io",
        stage: "document-staging",
        message: format!("could not open source read-only: {}", message()),
    });
    assert_eq!(error.kind(), "read-failed");
    assert_eq!(
        field(&error.fields(), "detailTag"),
        Some("input-open-file-limit")
    );
}
