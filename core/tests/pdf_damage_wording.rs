use crate::common::cut_file::assert_cut_is_seen;
use crate::common::parallel;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

const LIBRARY_TEXT: [&str; 7] = [
    "Csv error",
    "Unknown frame descriptor",
    "premature eof",
    "Dictionary mismatch",
    "control character",
    "expected value",
    "missing dictionary value",
];

fn small_pdf() -> Vec<u8> {
    let content = "BT /F1 12 Tf 1 0 0 1 72 720 Tm (Quarterly totals) Tj ET";
    format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R /Title (Totals) /Author (Iqleb) >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n\
5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n\
trailer << /Root 1 0 R /Size 6 >>\n%%EOF\n",
        content.len(),
        content
    )
    .into_bytes()
}

fn field<'a>(fields: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

fn refusals(dir: &Path, bytes: &[u8]) -> Vec<IqlebError> {
    let path = dir.join("damaged.pdf");
    std::fs::write(&path, bytes).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Docx,
        ..Default::default()
    };
    let converted = convert(&path, &dir.join("out.docx"), &options, |_| {});
    let inspected = inspect(&path, None);
    converted.err().into_iter().chain(inspected.err()).collect()
}

fn assert_iqleb_sentence(error: &IqlebError, what: &str) {
    let text = error.to_string();
    for library in LIBRARY_TEXT {
        assert!(!text.contains(library), "{what}: {text}");
    }
    assert_ne!(
        field(&error.fields(), "detailTag"),
        Some("foreign"),
        "{what}: {text}"
    );
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_pdf_never_get_library_text_or_a_foreign_tag() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let valid = small_pdf();
    let seeded: Vec<u8> = valid.iter().map(|_| (next() & 0xFF) as u8).collect();
    let swept = parallel::in_processes(
        "pdf_damage_wording::seeded_byte_flips_and_cuts_of_a_small_pdf_never_get_library_text_or_a_foreign_tag",
        0..valid.len() * 2,
        |steps| {
            let dir = tempfile::tempdir().unwrap();
            let mut swept = 0;
            for step in steps {
                swept += 1;
                if let Some(length) = step.checked_sub(valid.len()) {
                    let errors = refusals(dir.path(), &valid[..length]);
                    assert_cut_is_seen("pdf", &valid, length, !errors.is_empty());
                    for error in errors {
                        assert_iqleb_sentence(&error, &format!("cut at {length}"));
                    }
                    continue;
                }
                for value in [0xFF, b'<', b'>', b'[', b']', b'(', b'/', seeded[step]] {
                    let mut bytes = valid.clone();
                    bytes[step] = value;
                    for error in refusals(dir.path(), &bytes) {
                        assert_iqleb_sentence(&error, &format!("byte {step} set to {value}"));
                    }
                }
            }
            swept
        },
    );
    assert!(swept.is_none_or(|swept| swept == valid.len() * 2));
}
