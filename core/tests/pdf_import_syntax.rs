use std::fs;
use std::io::Write;
use std::path::PathBuf;

use flate2::write::ZlibEncoder;
use flate2::Compression;
use iqleb_core::rich_content::{read_pdf, DocumentPageContent, FidelityImpact, PageElementContent};
use tempfile::TempDir;

use super::pdf_import_support::{
    assert_text_positions, first_page_text, fixture, import_built, spaced_pdf, write_flate_pdf,
    write_pdf,
};

#[test]
fn declared_page_tree_order_overrides_indirect_object_number_order() {
    let report = read_pdf(&fixture("page-tree-order.pdf")).expect("page tree imports");
    assert_eq!(report.pages, 2);
    let first_page = match &report.document.pages[0].content {
        DocumentPageContent::Semantic(elements) => match &elements[0].content {
            PageElementContent::Paragraph(paragraph) => &paragraph.runs[0].text,
            other => panic!("expected text paragraph, found {other:?}"),
        },
        other => panic!("expected semantic page, found {other:?}"),
    };
    assert_eq!(first_page, "First");
}

#[test]
fn image_only_full_page_is_an_explicit_non_editable_fallback() {
    let path = fixture("image-only.pdf");
    let report = read_pdf(&path).expect("full-page image imports");
    assert!(matches!(
        &report.document.pages[0].content,
        DocumentPageContent::ImageFallback(_)
    ));
    assert_eq!(report.document.diagnostics.len(), 1);
    assert_eq!(
        report.document.diagnostics[0].fidelity_impact,
        FidelityImpact::NonEditableFallback
    );
}

#[test]
fn flate_content_is_decoded_with_chunked_budget_accounting() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = write_flate_pdf(
        &directory,
        "compressed.pdf",
        "BT /F1 12 Tf 1 0 0 1 72 720 Tm (Compressed text) Tj ET",
    );
    assert_text_positions(&path, &[("Compressed text", 914_400, 762_000)]);
}

#[test]
fn literal_string_octal_escapes_decode_one_two_and_three_digit_runs() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = write_flate_pdf(
        &directory,
        "octal-digit-runs.pdf",
        r"BT /F1 12 Tf 1 0 0 1 72 720 Tm (\7|\56|\101\040\102) Tj ET",
    );
    let report = read_pdf(&path).expect("octal-escape PDF imports");
    let elements = match &report.document.pages[0].content {
        DocumentPageContent::Semantic(elements) => elements,
        _ => panic!("octal-escape text remains semantic"),
    };
    assert_eq!(elements.len(), 1);
    let text = match &elements[0].content {
        PageElementContent::Paragraph(paragraph) => &paragraph.runs[0].text,
        other => panic!("expected paragraph, found {other:?}"),
    };
    assert_eq!(text, "|.|A B");
    assert!(report
        .document
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "control character U+0007"));
}

#[test]
fn literal_string_named_and_punctuation_escapes_still_decode() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = write_flate_pdf(
        &directory,
        "retained-escapes.pdf",
        r"BT /F1 12 Tf 1 0 0 1 72 720 Tm (\(Paren\) \\Slash \tTab) Tj ET",
    );
    assert_text_positions(&path, &[("(Paren) \\Slash \tTab", 914_400, 762_000)]);
}

#[test]
fn encrypted_active_and_malformed_pdfs_refuse_without_side_effects() {
    for (name, expected) in [
        ("encrypted.pdf", "encrypted"),
        ("active-content.pdf", "active-content"),
        ("external-resource.pdf", "external-resource"),
    ] {
        let path = fixture(name);
        let before = fs::read(&path).expect("source before refusal");
        let error = read_pdf(&path).expect_err("unsafe PDF must refuse");
        assert_eq!(error.kind(), expected, "{error}");
        assert_eq!(fs::read(&path).expect("source after refusal"), before);
    }
    let malformed = fixture("malformed.pdf");
    assert_eq!(
        read_pdf(&malformed)
            .expect_err("missing catalog must refuse")
            .kind(),
        "malformed"
    );
}

#[test]
fn resource_heavy_content_refuses_at_the_deterministic_token_limit() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = write_pdf(&directory, "resource-heavy.pdf", &"q ".repeat(200_001));
    assert_eq!(
        read_pdf(&path)
            .expect_err("too many content tokens must refuse")
            .kind(),
        "limit-exceeded"
    );
}

#[test]
fn optional_whitespace_spellings_import_like_the_spaced_baseline() {
    let directory = tempfile::tempdir().unwrap();
    let baseline = spaced_pdf(
        &directory,
        "BT /F1 12 Tf 72 720 Td (First) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q",
    );
    let expected = read_pdf(&directory.path().join("spaced.pdf"))
        .unwrap()
        .document;
    assert_eq!(expected.media.len(), 1);
    for replacements in [
        &[("/Type /Catalog", "/Type/Catalog")][..],
        &[("/Type /Catalog", "/Type\n/Catalog")],
        &[("/Type /Catalog", "/Type  /Catalog")],
        &[("/Type /Pages", "/Type/Pages")],
        &[("/Type /Page /Parent", "/Type/Page/Parent")],
        &[("obj\n<<", "obj <<")],
        &[("obj\n<<", "obj<<")],
        &[("1 0 obj", "1  0\tobj")],
        &[("endobj\n", "endobj ")],
        &[(">>\nstream", ">> stream")],
        &[(">>\nstream", ">>stream")],
        &[(">>\nendobj", ">>endobj")],
        &[(">>\nendobj", ">> % comment\nendobj")],
        &[("endstream\nendobj", "endstream endobj")],
        &[("\n", "\r\n")],
        &[("\n", "\r")],
        &[("/Subtype /Image", "/Subtype/Image")],
        &[("/Width 1 /Height 1 /", "/Width 1/Height 1/")],
        &[("/Filter /DCTDecode", "/Filter[/DCTDecode]")],
        &[("/Filter /DCTDecode", "/Filter [ /DCTDecode ]")],
        &[("<< ", "<<"), (" /", "/"), (" >>", ">>")],
        &[("trailer", "7 0 obj 42 endobj\ntrailer")],
        &[(
            "/Type /Page /Parent",
            "/Group << /Type /Group /S /Transparency >> /Type /Page /Parent",
        )],
    ] {
        let mut source = baseline.clone();
        for (from, to) in replacements {
            assert!(source.contains(from), "{from:?}");
            source = source.replace(from, to);
        }
        let path = directory.path().join("variant.pdf");
        fs::write(&path, source).unwrap();
        let report = read_pdf(&path).unwrap_or_else(|error| panic!("{replacements:?}: {error}"));
        assert_eq!(report.document, expected, "{replacements:?}");
    }
}

#[test]
fn compact_object_stream_members_join_the_object_table() {
    let directory = tempfile::tempdir().unwrap();
    let baseline = spaced_pdf(&directory, "BT /F1 12 Tf 72 720 Td (First) Tj ET");
    let catalog_start = baseline.find("1 0 obj").unwrap();
    let catalog = &baseline[catalog_start..baseline.find("2 0 obj").unwrap()];
    let object_stream = "6 0 obj\n<</Type/ObjStm/N 1/First 4/Length 32>>\nstream\n\
        1 0 <</Type/Catalog/Pages 2 0 R>>\nendstream\nendobj\ntrailer";
    for source in [
        baseline.replace("trailer", object_stream),
        baseline
            .replace(catalog, "")
            .replace("trailer", object_stream),
    ] {
        let path = directory.path().join("object-stream.pdf");
        fs::write(&path, source).unwrap();
        let report = read_pdf(&path).expect("object stream members convert");
        assert_eq!(report.pages, 1);
    }
}

#[test]
fn content_dictionaries_refuse_as_named_unsupported_features() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_pdf(
        &directory,
        "content.pdf",
        "/Span <</OC 5 0 R>> BDC BT /F1 12 Tf 72 720 Td (First) Tj ET EMC",
    );
    let error = read_pdf(&path).expect_err("unsupported content must refuse");
    assert_eq!(error.kind(), "unsupported-feature", "{error}");
    assert!(error.to_string().contains("marked-content"), "{error}");
}

#[test]
fn image_filter_chains_are_omitted_instead_of_stored_as_jpeg() {
    let directory = tempfile::tempdir().unwrap();
    let source = spaced_pdf(
        &directory,
        "BT /F1 12 Tf 72 720 Td (First) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q",
    );
    let path = directory.path().join("chain.pdf");
    fs::write(
        &path,
        source.replace("/Filter /DCTDecode", "/Filter [/FlateDecode /DCTDecode]"),
    )
    .unwrap();
    let document = read_pdf(&path).unwrap().document;
    assert!(document.media.is_empty());
    assert_eq!(document.diagnostics.len(), 1);
    assert!(document.diagnostics[0]
        .message
        .contains("FlateDecode + DCTDecode"));
}

fn two_page_pdf(directory: &TempDir, second: &str) -> PathBuf {
    let path = directory.path().join("two.pdf");
    let bytes = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length 40 >>\nstream\nBT /F1 12 Tf 72 720 Td (First) Tj ET \nendstream\nendobj\n\
5 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length 4 >>\nstream\nabcd\nendstream\nendobj\n\
6 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 7 0 R >>\nendobj\n\
7 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n\
trailer << /Root 1 0 R >>\n%%EOF\n",
        second.len(),
        second,
    );
    fs::write(&path, bytes).expect("write two-page fixture");
    path
}

#[test]
fn image_only_page_whose_image_cannot_be_kept_refuses() {
    let directory = tempfile::tempdir().unwrap();
    let source = spaced_pdf(&directory, "q 612 0 0 792 0 0 cm /Im1 Do Q");
    for replacement in [
        "/Filter /FlateDecode",
        "/Filter /CCITTFaxDecode",
        "/Filter /JPXDecode",
    ] {
        let path = directory.path().join("scan.pdf");
        fs::write(&path, source.replace("/Filter /DCTDecode", replacement)).unwrap();
        let error = read_pdf(&path).expect_err("a page that loses all its content must refuse");
        assert_eq!(error.kind(), "unsupported-content", "{error}");
        let message = error.to_string();
        assert!(
            message.contains("page 1") && message.contains("not a JPEG"),
            "{message}"
        );
    }
}

#[test]
fn omitted_image_on_a_later_image_only_page_refuses_the_whole_document() {
    let directory = tempfile::tempdir().unwrap();
    let path = two_page_pdf(&directory, "q 612 0 0 792 0 0 cm /Im1 Do Q");
    let error = read_pdf(&path).expect_err("the image-only page must refuse");
    assert_eq!(error.kind(), "unsupported-content", "{error}");
    assert!(error.to_string().contains("page 2"), "{error}");
}

fn flate_ending_in(last: u8) -> (Vec<u8>, String) {
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    (0..ALPHABET.len().pow(4))
        .find_map(|index| {
            let suffix: String = (0..4)
                .map(|digit| {
                    char::from(ALPHABET[index / ALPHABET.len().pow(digit) % ALPHABET.len()])
                })
                .collect();
            let text = format!("Hello {suffix}");
            let content = format!("BT /F1 12 Tf 72 700 Td ({text}) Tj ET");
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(content.as_bytes()).expect("compress");
            let compressed = encoder.finish().expect("finish");
            (compressed.last() == Some(&last)).then_some((compressed, text))
        })
        .expect("a content variant ends in the requested byte")
}

fn eol_pdf(data: &[u8], eol: &str, length: &str, length_objects: &[String]) -> Vec<u8> {
    let mut bytes = b"%PDF-1.4\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n"
        .to_vec();
    bytes.extend_from_slice(
        format!("4 0 obj\n<< /Length {length} /Filter /FlateDecode >>\nstream\n").as_bytes(),
    );
    bytes.extend_from_slice(data);
    bytes.extend_from_slice(format!("{eol}endstream\nendobj\n").as_bytes());
    bytes.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    for object in length_objects {
        bytes.extend_from_slice(object.as_bytes());
    }
    bytes.extend_from_slice(b"trailer\n<< /Size 7 /Root 1 0 R >>\n%%EOF\n");
    bytes
}

#[test]
fn indirect_length_keeps_data_bytes_that_look_like_a_line_end() {
    for last in [0x0D_u8, 0x0A] {
        let (data, text) = flate_ending_in(last);
        for eol in ["\n", "\r\n", "\r", ""] {
            let indirect = format!("6 0 obj\n{}\nendobj\n", data.len());
            let direct = data.len().to_string();
            for (length, objects) in [
                (direct.as_str(), vec![]),
                ("6 0 R", vec![indirect.clone()]),
                ("7 0 R", vec![format!("7 0 obj\n{}\nendobj\n", data.len())]),
            ] {
                let report = import_built(eol_pdf(&data, eol, length, &objects))
                    .unwrap_or_else(|error| panic!("last {last:#x} eol {eol:?} {length}: {error}"));
                assert_eq!(
                    first_page_text(&report),
                    text,
                    "last {last:#x} eol {eol:?} {length}"
                );
            }
        }
    }
}

#[test]
fn indirect_length_defined_before_the_stream_keeps_data_bytes() {
    let (data, text) = flate_ending_in(0x0D);
    let mut bytes = eol_pdf(&data, "\n", "6 0 R", &[]);
    let at = bytes
        .windows(7)
        .position(|window| window == b"4 0 obj")
        .expect("stream object");
    let length = format!("6 0 obj\n{}\nendobj\n", data.len());
    bytes.splice(at..at, length.bytes());
    let report = import_built(bytes).expect("imports");
    assert_eq!(first_page_text(&report), text);
}

#[test]
fn unusable_indirect_lengths_fall_back_to_endstream_framing() {
    let (data, text) = flate_ending_in(0x41);
    for (length, objects) in [
        ("6 0 R", vec!["6 0 obj\n6 0 R\nendobj\n".to_owned()]),
        ("6 0 R", vec!["6 0 obj\n-5\nendobj\n".to_owned()]),
        ("6 0 R", vec!["6 0 obj\n(text)\nendobj\n".to_owned()]),
        ("6 0 R", vec!["6 0 obj\n999999\nendobj\n".to_owned()]),
        ("6 0 R", vec!["6 0 obj\n3\nendobj\n".to_owned()]),
        ("6 0 R", vec![]),
        ("4 0 R", vec![]),
        ("-1", vec![]),
    ] {
        let report = import_built(eol_pdf(&data, "\n", length, &objects))
            .unwrap_or_else(|error| panic!("{length} {objects:?}: {error}"));
        assert_eq!(first_page_text(&report), text, "{length} {objects:?}");
    }
}

#[test]
fn many_streams_with_cyclic_indirect_lengths_import() {
    let (data, text) = flate_ending_in(0x41);
    let objects = (6..3000)
        .map(|number| {
            format!(
                "{number} 0 obj\n<< /Length {} 0 R >>\nstream\nx\nendstream\nendobj\n",
                number + 1
            )
        })
        .collect::<Vec<_>>();
    let report = import_built(eol_pdf(&data, "\n", "6 0 R", &objects)).expect("imports");
    assert_eq!(first_page_text(&report), text);
}
