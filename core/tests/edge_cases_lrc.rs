use iqleb_core::OutputFormat;

use crate::edge_cases_srt::Captions;

const LRC: Captions = Captions {
    name: "case.lrc",
    to: OutputFormat::Srt,
};
const DOCUMENT: &str = "[ti:Song]\n[00:01.00]Hello\n";

#[test]
fn an_empty_file_is_refused() {
    assert_eq!(LRC.refused_kind(b"").0, "empty-input");
}

#[test]
fn every_truncation_is_refused_or_reads_at_most_one_cue() {
    LRC.every_cut_reads_at_most_one_cue(DOCUMENT);
}

#[test]
fn untimed_content_holds_no_cue() {
    for text in [
        "x",
        "[",
        "[]",
        "[00:01.00",
        "\n\r\n\r",
        "  \t ",
        "plain words\n",
        "[ti:Song]\n",
    ] {
        assert_eq!(LRC.cues(text.as_bytes()), 0, "{text:?}");
    }
}

#[test]
fn damaged_timestamps_are_refused() {
    for time in [
        "00:60.00",
        "00:01.0000",
        "0000:01.00",
        "00:-1.00",
        "4294967295:00.00",
        "9223372036854775807:00.00",
        "1:NaN",
        "1",
        "00:01.00x",
    ] {
        let text = format!("[{time}]Hello\n");
        assert_eq!(
            LRC.refused_kind(text.as_bytes()).0,
            "invalid-data",
            "{time}"
        );
    }
}

#[test]
fn damaged_and_extreme_offsets_are_refused() {
    for offset in [
        "",
        "NaN",
        "inf",
        "1.5",
        "4294967295",
        "9223372036854775807",
        "-9223372036854775808",
        "99999999999999999999",
    ] {
        let text = format!("[offset:{offset}]\n{DOCUMENT}");
        assert_eq!(
            LRC.refused_kind(text.as_bytes()).0,
            "invalid-data",
            "{offset}"
        );
    }
}

#[test]
fn repeated_offsets_and_id_tags_are_kept_to_one_cue() {
    let text = format!("[offset:+59999999]\n[offset:-5]\n[ti:a]\n[ti:b]\n{DOCUMENT}");
    assert_eq!(LRC.cues(text.as_bytes()), 1);
}

#[test]
fn an_overlong_line_is_refused_with_its_number() {
    let text = format!("{DOCUMENT}{}\n", "a".repeat(1 << 16));
    let (kind, message) = LRC.refused_kind(text.as_bytes());
    assert_eq!(kind, "invalid-data");
    assert!(message.contains("line 3"), "{message}");
}

#[test]
fn byte_order_marks_and_every_line_ending_read_one_cue() {
    for ending in ["\n", "\r\n", "\r"] {
        assert_eq!(
            LRC.cues(DOCUMENT.replace('\n', ending).as_bytes()),
            1,
            "{ending:?}"
        );
    }
    let mut utf8 = vec![0xEF, 0xBB, 0xBF];
    utf8.extend_from_slice(DOCUMENT.as_bytes());
    assert_eq!(LRC.cues(&utf8), 1);
    let mut big = vec![0xFE, 0xFF];
    big.extend(DOCUMENT.encode_utf16().flat_map(u16::to_be_bytes));
    assert_eq!(LRC.cues(&big), 1);
    big.pop();
    assert_eq!(LRC.refused_kind(&big).0, "invalid-data");
}

#[test]
fn invalid_utf8_and_binary_content_are_refused() {
    let hostile: [&[u8]; 3] = [
        b"[00:01.00]\xff\xfd\n",
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
        b"PK\x03\x04\x14\x00\x08\x00\xb5\x9c",
    ];
    for bytes in hostile {
        assert_eq!(LRC.refused_kind(bytes).0, "invalid-data");
    }
}

#[test]
fn embedded_nul_and_unclosed_word_timestamps_are_text() {
    assert_eq!(LRC.cues(b"[00:01.00]a\0b\n"), 1);
    assert_eq!(LRC.cues("[00:01.00]<00:01<é<\n".as_bytes()), 1);
}
