use super::*;

fn refused(code: &'static str) -> DocxWriteError {
    DocxWriteError::Refused {
        code,
        stage: "capability-check",
        message: "detail".into(),
    }
}

fn named(error: IqlebError) -> String {
    match error {
        IqlebError::DocumentRefused { path, .. } => path,
        other => panic!("expected document refusal, found {other:?}"),
    }
}

#[test]
fn content_refusals_name_the_input() {
    let (input, output) = (Path::new("in.md"), Path::new("out.docx"));
    assert_eq!(
        named(map_docx_write_error(
            input,
            output,
            refused("unsupported-content")
        )),
        "in.md"
    );
    let pdf = PdfToDocxError::Docx(refused("unsupported-content"));
    assert_eq!(
        named(map_pdf_to_docx_error(Path::new("in.pdf"), output, pdf)),
        "in.pdf"
    );
}

#[test]
fn io_refusals_name_the_output() {
    let (input, output) = (Path::new("in.md"), Path::new("out.docx"));
    assert_eq!(
        named(map_docx_write_error(input, output, refused("io"))),
        "out.docx"
    );
    let pdf = PdfToDocxError::Docx(refused("io"));
    assert_eq!(
        named(map_pdf_to_docx_error(Path::new("in.pdf"), output, pdf)),
        "out.docx"
    );
}
