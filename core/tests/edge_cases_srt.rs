use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

const SRT: Captions = Captions {
    name: "case.srt",
    to: OutputFormat::Vtt,
};
const CUE: &str = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";

#[derive(Clone, Copy)]
pub(super) struct Captions {
    pub(super) name: &'static str,
    pub(super) to: OutputFormat,
}

impl Captions {
    pub(super) fn refused_kind(self, bytes: &[u8]) -> (&'static str, String) {
        let (inspected, converted) = refused(self.name, bytes, self.to);
        assert_eq!(
            inspected.kind(),
            converted.kind(),
            "{}",
            bytes.escape_ascii()
        );
        (converted.kind(), converted.to_string())
    }

    pub(super) fn cues(self, bytes: &[u8]) -> u64 {
        let outcome = run(self.name, bytes, self.to);
        let report = outcome.converted.unwrap();
        let inspected = outcome.inspected.unwrap().subtitle.unwrap();
        assert_eq!(inspected.cues as u64, report.rows);
        assert_eq!(
            outcome.output.starts_with(b"WEBVTT"),
            self.to == OutputFormat::Vtt
        );
        report.rows
    }

    pub(super) fn every_cut_reads_at_most_one_cue(self, document: &str) {
        for length in 0..document.len() {
            let outcome = run(self.name, &document.as_bytes()[..length], self.to);
            match outcome.converted {
                Ok(report) => assert!(report.rows <= 1, "{length}"),
                Err(error) => assert!(
                    ["invalid-data", "empty-input"].contains(&error.kind()),
                    "{length}: {error}"
                ),
            }
        }
    }
}

fn utf16(text: &str, mark: [u8; 2], order: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let mut bytes = mark.to_vec();
    bytes.extend(text.encode_utf16().flat_map(order));
    bytes
}

#[test]
fn an_empty_file_is_refused() {
    assert_eq!(SRT.refused_kind(b"").0, "empty-input");
}

#[test]
fn every_single_byte_is_refused_or_holds_no_cue() {
    for byte in 0..=u8::MAX {
        let outcome = run(SRT.name, &[byte], OutputFormat::Vtt);
        match outcome.converted {
            Ok(report) => assert_eq!(report.rows, 0, "{byte:#04x}"),
            Err(error) => assert!(
                ["invalid-data", "empty-input"].contains(&error.kind()),
                "{byte:#04x}: {error}"
            ),
        }
    }
}

#[test]
fn every_truncation_of_a_cue_is_refused_or_reads_at_most_that_cue() {
    SRT.every_cut_reads_at_most_one_cue(CUE);
}

#[test]
fn a_file_cut_inside_the_end_time_is_refused() {
    let cut = &CUE[..CUE.find(" --> ").unwrap() + 10];
    let (kind, message) = SRT.refused_kind(cut.as_bytes());
    assert_eq!(kind, "invalid-data");
    assert!(message.contains("line 2"), "{message}");
}

#[test]
fn foreign_content_under_the_srt_extension_is_refused() {
    let hostile: [&[u8]; 6] = [
        b"PK\x03\x04\x14\x00\x00\x00",
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
        b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n",
        b"{\"cues\": []}",
        b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n",
        b"<?xml version=\"1.0\"?><tt/>",
    ];
    for bytes in hostile {
        assert_eq!(SRT.refused_kind(bytes).0, "invalid-data");
    }
}

#[test]
fn seeded_noise_is_refused() {
    let mut state = 0x9E37_79B9_u32;
    for round in 0..64 {
        let noise: Vec<u8> = (0..round * 7 + 16)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state >> 8) as u8
            })
            .collect();
        assert_eq!(SRT.refused_kind(&noise).0, "invalid-data");
    }
}

#[test]
fn byte_order_marked_utf8_and_utf16_read_the_cue() {
    let mut utf8 = vec![0xEF, 0xBB, 0xBF];
    utf8.extend_from_slice(CUE.as_bytes());
    assert_eq!(SRT.cues(&utf8), 1);
    assert_eq!(SRT.cues(&utf16(CUE, [0xFF, 0xFE], u16::to_le_bytes)), 1);
    assert_eq!(SRT.cues(&utf16(CUE, [0xFE, 0xFF], u16::to_be_bytes)), 1);
}

#[test]
fn damaged_utf16_is_refused() {
    let mut odd = utf16(CUE, [0xFF, 0xFE], u16::to_le_bytes);
    odd.push(b'x');
    assert_eq!(SRT.refused_kind(&odd).0, "invalid-data");
    let mut unpaired = utf16(CUE, [0xFF, 0xFE], u16::to_le_bytes);
    unpaired.extend_from_slice(&[0x00, 0xD8, b'a', 0x00]);
    assert_eq!(SRT.refused_kind(&unpaired).0, "invalid-data");
}

#[test]
fn invalid_utf8_sequences_are_refused() {
    let sequences: [&[u8]; 5] = [
        b"\x80",
        b"\xc0\xaf",
        b"\xed\xa0\x80",
        b"\xf4\x90\x80\x80",
        b"\xe2\x82",
    ];
    for sequence in sequences {
        let mut bytes = CUE.as_bytes().to_vec();
        bytes.extend_from_slice(sequence);
        assert_eq!(SRT.refused_kind(&bytes).0, "invalid-data");
    }
}

#[test]
fn blank_and_whitespace_only_files_are_refused_or_hold_no_cue() {
    for text in ["\n", "\r\n\r\n", "\r\r\r", "   \t  ", " \n\t\n \r\n"] {
        let outcome = run(SRT.name, text.as_bytes(), OutputFormat::Vtt);
        match outcome.converted {
            Ok(report) => assert_eq!(report.rows, 0, "{text:?}"),
            Err(error) => assert_eq!(error.kind(), "empty-input", "{text:?}: {error}"),
        }
    }
}

#[test]
fn every_line_ending_reads_one_cue() {
    for ending in ["\n", "\r\n", "\r"] {
        assert_eq!(
            SRT.cues(CUE.replace('\n', ending).as_bytes()),
            1,
            "{ending:?}"
        );
    }
}

#[test]
fn an_embedded_nul_in_a_timing_line_is_refused() {
    let text = CUE.replace("00:00:02,000", "00:00:02,000\0");
    assert_eq!(SRT.refused_kind(text.as_bytes()).0, "invalid-data");
}

#[test]
fn a_very_long_text_line_is_read_and_a_very_long_timing_line_is_quoted_briefly() {
    let long = "a".repeat(1 << 16);
    assert_eq!(SRT.cues(format!("{CUE}{long}\n").as_bytes()), 1);
    let timing = format!("1\n00:00:01,000 --> {long}\nHello\n");
    let (kind, message) = SRT.refused_kind(timing.as_bytes());
    assert_eq!(kind, "invalid-data");
    assert!(message.len() < 1024, "{}", message.len());
}

#[test]
fn numeric_extremes_in_cue_numbers_and_times_never_overflow() {
    let huge = "9".repeat(64);
    assert_eq!(SRT.cues(format!("{huge}\n{}", &CUE[2..]).as_bytes()), 1);
    for number in [u32::MAX.to_string(), i64::MAX.to_string(), huge] {
        let text = format!("1\n{number}:00:00,000 --> {number}:00:01,000\nHello\n");
        assert_eq!(SRT.refused_kind(text.as_bytes()).0, "invalid-data");
    }
    for time in ["-1:00:00,000", "00:-1:00,000", "NaN:00:00,000", "inf"] {
        let text = format!("1\n{time} --> 00:00:01,000\nHello\n");
        assert_eq!(SRT.refused_kind(text.as_bytes()).0, "invalid-data");
    }
}

#[test]
fn repeated_cue_numbers_and_deeply_nested_tags_are_kept() {
    assert_eq!(SRT.cues(format!("{CUE}\n{CUE}").as_bytes()), 2);
    let nested = format!("{CUE}{}x{}\n", "<i>".repeat(4096), "</i>".repeat(4096));
    assert_eq!(SRT.cues(nested.as_bytes()), 1);
}
