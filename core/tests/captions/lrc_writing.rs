use iqleb_core::subtitle::{
    caption_notes, parse_lrc, parse_srt, parse_vtt, write_lrc, write_srt, write_vtt, CaptionError,
    Captions, Construct, MAX_LRC_LINE_BYTES,
};

use iqleb_core::{convert, OutputFormat};

use crate::common::options::options_for;
use crate::common::write_file;

use super::support::{count, fixture_text, text};

fn keys(captions: &Captions, target: &str) -> Vec<(String, u64)> {
    caption_notes(captions, target)
        .into_iter()
        .map(|note| (note.detail.key.unwrap(), note.detail.count.unwrap()))
        .collect()
}

#[test]
fn one_line_per_cue_at_the_start_with_centisecond_times_and_joined_lines() {
    let srt = "1\n00:00:01,005 --> 00:00:02,000\n<i>Hello</i>\nworld\n\n2\n01:02:03,000 --> 01:02:04,000\nlate\n";
    let lrc = write_lrc(&parse_srt(srt).unwrap()).unwrap();
    assert_eq!(lrc, "[00:01.01]Hello world\n[62:03.00]late\n");
}

#[test]
fn end_times_styles_joined_lines_and_rounding_are_counted_in_the_report() {
    let captions = parse_srt(
        "1\n00:00:01,005 --> 00:00:02,000\n<b>a</b>\nb\n\n2\n00:00:03,000 --> 00:00:04,000\nc\n",
    )
    .unwrap();
    assert_eq!(
        keys(&captions, "LRC"),
        [
            ("bold".to_owned(), 1),
            ("end-time".to_owned(), 2),
            ("joined-lines".to_owned(), 1),
            ("centisecond".to_owned(), 1),
        ]
    );
}

#[test]
fn a_time_beyond_the_lrc_range_is_refused_before_anything_is_written() {
    let vtt = parse_vtt("WEBVTT\n\n16:40:00.000 --> 16:40:01.000\nx\n").unwrap();
    let error = write_lrc(&vtt).unwrap_err();
    assert!(
        matches!(error, CaptionError::BeyondLrcRange { cue: 1, .. }),
        "{error:?}"
    );
    let last = parse_vtt("WEBVTT\n\n16:39:59.995 --> 16:40:00.000\nx\n").unwrap();
    assert!(write_lrc(&last).is_err());
    let fits = parse_vtt("WEBVTT\n\n16:39:59.989 --> 16:40:00.000\nx\n").unwrap();
    assert_eq!(write_lrc(&fits).unwrap(), "[999:59.99]x\n");
}

#[test]
fn metadata_a_source_carries_is_written_as_id_tags() {
    let mut captions = parse_srt("1\n00:00:01,000 --> 00:00:02,000\nx\n").unwrap();
    captions.metadata.push(("ti".to_owned(), "Song".to_owned()));
    assert_eq!(write_lrc(&captions).unwrap(), "[ti:Song]\n[00:01.00]x\n");
}

#[test]
fn lrc_to_srt_and_webvtt_reports_the_end_time_rule_the_offset_and_what_was_left_out() {
    let captions = parse_lrc(&fixture_text("multi.lrc")).unwrap();
    assert_eq!(
        keys(&captions, "SRT"),
        [
            ("id-tag".to_owned(), 5),
            ("silence-marker".to_owned(), 1),
            ("derived-end".to_owned(), 6),
        ]
    );
    let notes = caption_notes(&captions, "WebVTT");
    assert!(notes.iter().any(|note| note.text
        == "LRC cues have a start only: each one ends where the next later cue starts, and the last one lasts 5 seconds."));
    let shifted = parse_lrc(&fixture_text("offset.lrc")).unwrap();
    let notes = caption_notes(&shifted, "SRT");
    assert!(notes
        .iter()
        .any(|note| note.text == "[offset:500] applied: every time moved earlier by 500 ms."));
    assert!(notes.iter().any(|note| note.text
        == "1 cue would start before 0:00 after the offset and start at 0:00 instead."));
}

#[test]
fn lrc_to_srt_and_back_keeps_text_and_starts_and_loses_only_the_documented_parts() {
    let original = parse_lrc(&fixture_text("multi.lrc")).unwrap();
    let srt = write_srt(&original).unwrap();
    assert!(srt.starts_with("1\n00:00:05,000 --> 00:00:10,500\nSleep, little one\n\n"));
    assert!(srt.contains("4\n00:00:25,000 --> 00:00:35,000\nStars are bright\n"));
    assert!(srt.ends_with("6\n00:00:40,000 --> 00:00:45,000\nGood night\n"));
    let back = write_lrc(&parse_srt(&srt).unwrap()).unwrap();
    assert_eq!(
        back,
        concat!(
            "[00:05.00]Sleep, little one\n[00:10.50]Moon is high\n[00:15.00]Hush now\n",
            "[00:25.00]Stars are bright\n[00:35.00]Hush now\n[00:40.00]Good night\n"
        )
    );
}

#[test]
fn lrc_to_webvtt_and_back_keeps_arabic_text_and_bidi_marks() {
    let original = parse_lrc(&fixture_text("arabic.lrc")).unwrap();
    let vtt = write_vtt(&original).unwrap();
    assert!(vtt.contains("\n00:00:04.500 --> 00:00:08.000\n\u{200F}أهلا وسهلا\u{200F}\n"));
    assert_eq!(
        write_lrc(&parse_vtt(&vtt).unwrap()).unwrap(),
        concat!(
            "[00:01.00]مرحبا بالعالم\n[00:04.50]\u{200F}أهلا وسهلا\u{200F}\n",
            "[00:08.00]شكرا لكم\n"
        )
    );
}

#[test]
fn a_source_without_lrc_constructs_reports_no_lrc_notes() {
    let captions = parse_lrc("[00:01.00]a\n").unwrap();
    assert_eq!(count(&captions, Construct::IdTag), 0);
    assert_eq!(keys(&captions, "SRT"), [("derived-end".to_owned(), 1)]);
}

#[test]
fn text_that_starts_with_a_bracket_and_a_digit_reads_back_with_its_time() {
    let texts = [
        "[2 voices] Hello",
        "[00:09.00]",
        "[1]",
        "[3 without an end",
        "[Music]",
        "[ti:Song]",
        "2 [1]",
    ];
    let srt: String = texts
        .iter()
        .enumerate()
        .map(|(at, text)| format!("{at}\n00:00:0{at},000 --> 00:00:0{at},500\n{text}\n\n"))
        .collect();
    let written = write_lrc(&parse_srt(&srt).unwrap()).unwrap();
    assert_eq!(
        written,
        concat!(
            "[00:00.00] [2 voices] Hello\n[00:01.00] [00:09.00]\n[00:02.00] [1]\n",
            "[00:03.00] [3 without an end\n[00:04.00][Music]\n[00:05.00][ti:Song]\n",
            "[00:06.00]2 [1]\n"
        )
    );
    let back = parse_lrc(&written).unwrap();
    let found: Vec<(u64, String)> = back
        .cues
        .iter()
        .map(|cue| (cue.start, text(&cue.spans)))
        .collect();
    let expected: Vec<(u64, String)> = (0..).step_by(1000).zip(texts.map(str::to_owned)).collect();
    assert_eq!(found, expected);
    assert_eq!(write_lrc(&back).unwrap(), written);
}

#[test]
fn a_cue_that_makes_a_line_longer_than_the_reader_takes_is_refused_naming_the_cue() {
    let source = |cue: &str| {
        format!("1\n00:00:01,000 --> 00:00:02,000\nx\n\n2\n00:00:03,000 --> 00:00:04,000\n{cue}\n")
    };
    let room = MAX_LRC_LINE_BYTES - "[00:03.00]".len();
    let half = room / 2;
    for (fits, long) in [
        ("a".repeat(room), "a".repeat(room + 1)),
        ("é".repeat(half), "é".repeat(half + 1)),
        (
            format!("{}\n{}", "a".repeat(half - 1), "b".repeat(half)),
            format!("{}\n{}", "a".repeat(half), "b".repeat(half)),
        ),
        (
            format!("[1{}", "a".repeat(room - 3)),
            format!("[1{}", "a".repeat(room - 2)),
        ),
    ] {
        let written = write_lrc(&parse_srt(&source(&fits)).unwrap()).unwrap();
        assert_eq!(written.lines().last().unwrap().len(), MAX_LRC_LINE_BYTES);
        assert_eq!(parse_lrc(&written).unwrap().cues.len(), 2);
        let refused = write_lrc(&parse_srt(&source(&long)).unwrap());
        assert_eq!(
            refused.unwrap_err().to_string(),
            "cue 2 makes an LRC line longer than 4096 bytes, the longest LRC line Iqleb reads"
        );
    }
}

#[test]
fn a_conversion_refused_for_a_long_cue_leaves_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let cue = "a".repeat(MAX_LRC_LINE_BYTES);
    let source = format!("1\n00:00:01,000 --> 00:00:02,000\n{cue}\n");
    let input = write_file(dir.path(), "long.srt", &source);
    let output = input.with_extension("lrc");
    let options = options_for(OutputFormat::Lrc);
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("cue 1 makes an LRC line"));
    assert!(!output.exists());
}
