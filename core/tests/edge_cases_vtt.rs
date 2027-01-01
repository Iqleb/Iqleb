use iqleb_core::OutputFormat;

use crate::edge_cases_srt::Captions;

const VTT: Captions = Captions {
    name: "case.vtt",
    to: OutputFormat::Srt,
};
const DOCUMENT: &str = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n";

#[test]
fn an_empty_file_is_refused() {
    assert_eq!(VTT.refused_kind(b"").0, "empty-input");
}

#[test]
fn every_truncation_is_refused_or_reads_at_most_one_cue() {
    VTT.every_cut_reads_at_most_one_cue(DOCUMENT);
}

#[test]
fn a_missing_or_damaged_signature_is_refused() {
    let hostile: [&[u8]; 8] = [
        b"W",
        b"WEBVT",
        b"WEBVTTX\n\n",
        b"webvtt\n\n",
        b"\nWEBVTT\n",
        b" WEBVTT\n",
        b"1\n00:00:01,000 --> 00:00:02,000\nHello\n",
        b"PK\x03\x04\x14\x00\x00\x00",
    ];
    for bytes in hostile {
        assert_eq!(VTT.refused_kind(bytes).0, "invalid-data");
    }
}

#[test]
fn a_header_with_no_cue_holds_no_cue() {
    for text in [
        "WEBVTT",
        "WEBVTT\n",
        "WEBVTT\r\n\r\n\r\n",
        "WEBVTT\n\n   \n\t\n",
    ] {
        assert_eq!(VTT.cues(text.as_bytes()), 0, "{text:?}");
    }
}

#[test]
fn byte_order_marks_and_every_line_ending_read_one_cue() {
    for ending in ["\n", "\r\n", "\r"] {
        assert_eq!(
            VTT.cues(DOCUMENT.replace('\n', ending).as_bytes()),
            1,
            "{ending:?}"
        );
    }
    let mut utf8 = vec![0xEF, 0xBB, 0xBF];
    utf8.extend_from_slice(DOCUMENT.as_bytes());
    assert_eq!(VTT.cues(&utf8), 1);
    let mut little = vec![0xFF, 0xFE];
    little.extend(DOCUMENT.encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(VTT.cues(&little), 1);
    little.pop();
    assert_eq!(VTT.refused_kind(&little).0, "invalid-data");
}

#[test]
fn invalid_utf8_is_refused() {
    let mut bytes = DOCUMENT.as_bytes().to_vec();
    bytes.extend_from_slice(b"\xff\xfe\xfd");
    assert_eq!(VTT.refused_kind(&bytes).0, "invalid-data");
}

#[test]
fn a_nul_in_the_signature_or_timing_line_is_refused() {
    assert_eq!(VTT.refused_kind(b"WEBVTT\0\n\n").0, "invalid-data");
    let text = DOCUMENT.replace("00:00:02.000", "00:00:02.000\0");
    assert_eq!(VTT.refused_kind(text.as_bytes()).0, "invalid-data");
}

#[test]
fn out_of_range_and_non_numeric_times_are_refused() {
    for time in [
        "4294967295:00:00.000",
        "9223372036854775807:00:00.000",
        "-00:00:01.000",
        "NaN",
        "inf",
        "00:00:99999999999999999999.000",
    ] {
        let text = format!("WEBVTT\n\n{time} --> 00:00:02.000\nHello\n");
        assert_eq!(
            VTT.refused_kind(text.as_bytes()).0,
            "invalid-data",
            "{time}"
        );
    }
}

#[test]
fn very_long_lines_and_deeply_nested_tags_are_bounded() {
    let long = "a".repeat(1 << 16);
    assert_eq!(VTT.cues(format!("{DOCUMENT}{long}\n").as_bytes()), 1);
    let nested = format!("{DOCUMENT}{}x{}\n", "<b>".repeat(4096), "</b>".repeat(4096));
    assert_eq!(VTT.cues(nested.as_bytes()), 1);
    let entities = format!("{DOCUMENT}&#{0};&#x{0};&{long}\n", "9".repeat(32));
    assert_eq!(VTT.cues(entities.as_bytes()), 1);
    let timing = format!("WEBVTT\n\n00:00:01.000 --> {long}\nHello\n");
    let (kind, message) = VTT.refused_kind(timing.as_bytes());
    assert_eq!(kind, "invalid-data");
    assert!(message.len() < 1024, "{}", message.len());
}

#[test]
fn unclosed_markup_and_header_only_blocks_are_read_without_a_panic() {
    for tail in ["<", "</", "<v", "&", "&#", "&#x;", "<00:", "<é"] {
        assert_eq!(
            VTT.cues(format!("{DOCUMENT}{tail}\n").as_bytes()),
            1,
            "{tail}"
        );
    }
    for block in ["NOTE", "STYLE", "REGION", "identifier only"] {
        assert_eq!(VTT.cues(format!("WEBVTT\n\n{block}\n").as_bytes()), 0);
    }
}
