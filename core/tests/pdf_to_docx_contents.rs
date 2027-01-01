use crate::common::options::options_for;
use std::fs;

use iqleb_core::rich_content::pdf_to_docx;
use iqleb_core::{convert, ConversionCancellation, IqlebError, OutputFormat};

use super::pdf_to_docx_support::{
    assert_source_unchanged, output, source_snapshot, write_text_pdf,
};

#[test]
fn invalid_contents_members_refuse_before_creating_or_replacing_destinations() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "invalid.pdf",
        "BT /F1 12 Tf 72 720 Td (First) Tj ET",
    );
    let template = fs::read_to_string(&source).unwrap();
    let destination = output(&directory, "existing.docx");
    let missing = output(&directory, "missing.docx");
    let extra = "6 0 obj\n<< /Length 3 /Filter /FlateDecode >>\nstream\nbad\nendstream\nendobj\n";
    for contents in [
        "99 0 R",
        "3 0 R",
        "4 1 R",
        "6 0 R",
        "null",
        "true",
        "42",
        "(text)",
        "<< /Length 0 >>",
        "[4 0 R 99 0 R]",
        "[4 0 R 3 0 R]",
        "[4 0 R 6 0 R]",
        "[4 0 R null]",
        "[4 0 R [4 0 R]]",
        "[4 0 R 4 0 RX]",
        "[4 0 R 4 -1 R]",
        "[4 0 R",
        "4 0 RX",
        "false /Unrelated 4 0 R",
        "4 0 R /Contents 99 0 R",
    ] {
        let bytes = template
            .replace("/Contents 4 0 R", &format!("/Contents {contents}"))
            .replace("trailer", &format!("{extra}trailer"));
        fs::write(&source, &bytes).unwrap();
        fs::write(&destination, b"existing document sentinel").unwrap();
        let before = source_snapshot(&source);
        for target in [&destination, &missing] {
            let error =
                convert(&source, target, &options_for(OutputFormat::Docx), |_| {}).unwrap_err();
            assert!(
                matches!(
                    error,
                    IqlebError::DocumentRefused {
                        code: "unsupported-content",
                        stage: "pdf-contents",
                        ..
                    } | IqlebError::DocumentRefused {
                        code: "malformed",
                        stage: "pdf-dictionary",
                        ..
                    }
                ),
                "{contents}: {error}"
            );
        }
        assert_source_unchanged(&source, &before);
        assert_eq!(
            fs::read(&destination).unwrap(),
            b"existing document sentinel",
            "{contents}"
        );
        assert!(!missing.exists(), "{contents}");
        let mut entries = fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        entries.sort();
        assert_eq!(
            entries,
            ["existing.docx", "invalid.pdf"],
            "no staging residue: {contents}"
        );
    }
}

#[test]
fn invalid_contents_stream_encoding_preserves_destination() {
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;

    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "invalid-stream.pdf",
        "BT /F1 12 Tf 72 720 Td (First) Tj ET",
    );
    let template = fs::read_to_string(&source)
        .unwrap()
        .replace("/Contents 4 0 R", "/Contents [4 0 R 6 0 R]");
    let destination = output(&directory, "existing.docx");
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(b"BT /F1 12 Tf 72 700 Td (Second) Tj ET")
        .unwrap();
    let compressed = encoder.finish().unwrap();
    for (filter, data) in [
        ("/FlateDecode", &[0x78][..]),
        ("/FlateDecode", &compressed[..compressed.len() - 6]),
        ("/Unknown", b"text".as_slice()),
        ("[/FlateDecode /Unknown]", compressed.as_slice()),
    ] {
        let mut bytes = template.as_bytes()[..template.find("trailer").unwrap()].to_vec();
        bytes.extend_from_slice(
            format!(
                "6 0 obj\n<< /Length {} /Filter {filter} >>\nstream\n",
                data.len()
            )
            .as_bytes(),
        );
        bytes.extend_from_slice(data);
        bytes.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
        fs::write(&source, bytes).unwrap();
        fs::write(&destination, b"sentinel").unwrap();
        let error = pdf_to_docx(&source, &destination, &ConversionCancellation::new()).unwrap_err();
        assert_eq!(error.kind(), "unsupported-content", "{filter}: {error}");
        assert_eq!(fs::read(&destination).unwrap(), b"sentinel");
    }
}

#[test]
fn invalid_contents_stream_framing_has_a_typed_content_refusal() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "broken-stream.pdf",
        "BT /F1 12 Tf 72 720 Td (First) Tj ET",
    );
    let template = fs::read_to_string(&source)
        .unwrap()
        .replace("/Contents 4 0 R", "/Contents [4 0 R 6 0 R]");
    let destination = output(&directory, "existing.docx");
    for ending in ["", "broken\n", "endstream\njunk\n"] {
        let extra = format!("6 0 obj\n<< /Length 0 >>\nstream\n{ending}endobj\n");
        for anchor in ["trailer", "4 0 obj"] {
            fs::write(
                &source,
                template.replace(anchor, &format!("{extra}{anchor}")),
            )
            .unwrap();
            fs::write(&destination, b"sentinel").unwrap();
            let error =
                pdf_to_docx(&source, &destination, &ConversionCancellation::new()).unwrap_err();
            assert_eq!(error.kind(), "unsupported-content", "{error}");
            assert!(error.to_string().contains("endstream"), "{anchor}: {error}");
            assert_eq!(fs::read(&destination).unwrap(), b"sentinel");
        }
    }
}

#[test]
fn contents_array_token_limit_applies_to_the_whole_page() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(&directory, "tokens.pdf", "q Q ".repeat(50_001));
    let destination = output(&directory, "existing.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new()).unwrap();
    let before = fs::read(&destination).unwrap();
    let scalar = fs::read_to_string(&source).unwrap();
    fs::write(
        &source,
        scalar.replace("/Contents 4 0 R", "/Contents [4 0 R 4 0 R]"),
    )
    .unwrap();
    let error = pdf_to_docx(&source, &destination, &ConversionCancellation::new()).unwrap_err();
    assert_eq!(error.kind(), "limit-exceeded");
    assert_eq!(fs::read(&destination).unwrap(), before);
}
