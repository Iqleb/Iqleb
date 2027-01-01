use crate::rtf_support::fixture;

use iqleb_core::rich_content::{read_rtf_bytes, RtfReadError, MAX_RTF_INPUT_BYTES};

fn refusal(bytes: &[u8]) -> RtfReadError {
    read_rtf_bytes(bytes).expect_err("the input is refused")
}

#[test]
fn deeply_nested_groups_are_refused_at_the_depth_limit() {
    let error = refusal(&fixture("nested_groups"));
    assert!(matches!(
        error,
        RtfReadError::LimitExceeded {
            resource: "group depth",
            limit: 100
        }
    ));
    assert_eq!(error.kind(), "limit-exceeded");
}

#[test]
fn nesting_at_the_limit_is_read() {
    let mut bytes = b"{\\rtf1 ".to_vec();
    bytes.extend(std::iter::repeat_n(b'{', 99));
    bytes.extend(b"inside");
    bytes.extend(std::iter::repeat_n(b'}', 99));
    bytes.extend(b"}");
    read_rtf_bytes(&bytes).expect("depth 100 reads");
}

#[test]
fn huge_control_words_are_refused() {
    assert!(matches!(
        refusal(&fixture("control_word_overflow")),
        RtfReadError::LimitExceeded {
            resource: "control word length",
            limit: 32
        }
    ));
}

#[test]
fn long_control_word_parameters_are_refused() {
    assert!(matches!(
        refusal(b"{\\rtf1 \\fs12345678901 text}"),
        RtfReadError::LimitExceeded {
            resource: "control word parameter length",
            ..
        }
    ));
}

#[test]
fn truncated_files_are_refused_as_malformed() {
    let error = refusal(&fixture("truncated"));
    assert_eq!(error, RtfReadError::Truncated);
    assert_eq!(error.kind(), "malformed");
}

#[test]
fn a_bin_payload_past_the_end_of_the_file_is_refused() {
    assert_eq!(refusal(&fixture("bin_overrun")), RtfReadError::Truncated);
}

#[test]
fn a_bin_payload_outside_a_picture_is_skipped_by_length() {
    let document = read_rtf_bytes(b"{\\rtf1 a{\\*\\foo\\bin4 }}}}b}}")
        .expect("braces inside the payload do not close groups")
        .document;
    let text: String = match &document.sections[0].blocks[0] {
        iqleb_core::rich_content::DocumentBlock::Paragraph(paragraph) => {
            paragraph.runs.iter().map(|run| run.text.as_str()).collect()
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(text, "a");
}

#[test]
fn files_without_an_rtf_header_are_refused() {
    assert_eq!(refusal(b"plain text"), RtfReadError::NotRtf);
    assert_eq!(refusal(b"{\\pard text}"), RtfReadError::NotRtf);
    assert_eq!(refusal(b"{"), RtfReadError::NotRtf);
}

#[test]
fn unreadable_code_pages_are_refused_only_when_a_byte_needs_them() {
    let error = refusal(&fixture("unreadable_code_page"));
    assert_eq!(error, RtfReadError::UnreadableCodePage { page: 932 });
    assert_eq!(error.kind(), "unsupported-feature");
    read_rtf_bytes(b"{\\rtf1\\ansi\\ansicpg932 ascii only \\u26085?\\'3f\\par}")
        .expect("a skipped fallback never needs the code page");
}

#[test]
fn oversize_text_and_input_are_refused() {
    let mut bytes = b"{\\rtf1 ".to_vec();
    bytes.extend(std::iter::repeat_n(b'a', 8 * 1024 * 1024 + 1));
    bytes.push(b'}');
    assert!(matches!(
        refusal(&bytes),
        RtfReadError::LimitExceeded {
            resource: "text bytes",
            ..
        }
    ));
    let oversize = vec![b' '; MAX_RTF_INPUT_BYTES + 1];
    assert!(matches!(
        refusal(&oversize),
        RtfReadError::InputTooLarge { .. }
    ));
}

#[test]
fn every_corpus_seed_reads_or_refuses_without_panicking() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/rtf_import");
    let mut seen = 0;
    for entry in std::fs::read_dir(directory).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let _ = read_rtf_bytes(&bytes);
        seen += 1;
    }
    assert!(seen >= 16);
}
