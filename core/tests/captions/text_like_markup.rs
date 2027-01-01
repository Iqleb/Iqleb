use iqleb_core::subtitle::{
    caption_notes, parse_lrc, parse_microdvd, parse_sbv, parse_srt, parse_vtt, write_lrc, Captions,
    Construct,
};

use super::support::{count, fixture_text};

fn from_vtt(texts: &[&str]) -> Captions {
    let cues: String = texts
        .iter()
        .enumerate()
        .map(|(at, text)| format!("00:0{at}.000 --> 00:0{at}.500\n{text}\n\n"))
        .collect();
    parse_vtt(&format!("WEBVTT\n\n{cues}")).unwrap()
}

fn noted(captions: &Captions, target: &str) -> Option<u64> {
    let notes = caption_notes(captions, target);
    let mut found = notes
        .into_iter()
        .filter(|note| note.detail.kind.code() == "captionTextAsMarkup");
    let note = found.next()?;
    assert!(note.detail.kind.is_loss());
    assert_eq!(note.detail.key.as_deref(), Some(target));
    assert_eq!(found.count(), 0);
    note.detail.count
}

#[test]
fn srt_output_counts_the_cues_whose_text_reads_back_as_markup() {
    let captions = from_vtt(&[
        "press &lt;b&gt; now",
        "&lt;/I&gt;",
        "&lt;font color=red&gt;x",
        "{\\an8}top",
        "a &lt; b &gt; c {y:i} &lt;br&gt;",
        "<i>plain</i>",
    ]);
    assert_eq!(noted(&captions, "SRT"), Some(4));
    for target in ["WebVTT", "ASS", "SSA", "TTML", "SBV", "LRC"] {
        assert_eq!(noted(&captions, target), None, "{target}");
    }
}

#[test]
fn microdvd_output_counts_the_cues_that_have_a_line_starting_with_a_brace_block() {
    let captions = from_vtt(&[
        "{y:i}slanted",
        "first\n  {note} second",
        "<i>{c:$0000ff}</i>",
        "not {y:i} first",
        "{open",
        "a|{y:b}b",
        "<b>&lt;b&gt;</b>",
    ]);
    let mut counts: Vec<_> = caption_notes(&captions, "MicroDVD")
        .into_iter()
        .filter(|note| note.detail.kind.code() == "captionTextAsMarkup")
        .map(|note| {
            assert!(note.detail.kind.is_loss());
            (note.detail.key.unwrap(), note.detail.count.unwrap())
        })
        .collect();
    counts.sort();
    assert_eq!(
        counts,
        [
            ("MicroDVD".to_owned(), 3),
            ("MicroDVD-line-break".to_owned(), 1)
        ]
    );
}

#[test]
fn markup_that_a_reader_found_is_no_text() {
    let srt = parse_srt("1\n00:00:01,000 --> 00:00:02,000\n<i>a</i> {\\an8}<b>b\n\n").unwrap();
    let sub = parse_microdvd("{1}{1}25\n{25}{50}{y:i}a|{c:$0000ff}b\n", None).unwrap();
    for target in ["SRT", "MicroDVD"] {
        assert_eq!(noted(&srt, target), None, "{target}");
        assert_eq!(noted(&sub, target), None, "{target}");
    }
}

#[test]
fn the_note_names_the_target_a_tag_of_its_own_and_the_cues() {
    let sentence = |captions: &Captions, target: &str| {
        caption_notes(captions, target)
            .into_iter()
            .find(|note| note.detail.kind.code() == "captionTextAsMarkup")
            .unwrap()
            .text
    };
    assert_eq!(
        sentence(&parse_sbv(&fixture_text("youtube.sbv")).unwrap(), "SRT"),
        "SRT cannot mark text such as <b> as plain text: 1 cue will lose such text when the file is read."
    );
    assert_eq!(
        sentence(&from_vtt(&["{a}", "{b}c"]), "MicroDVD"),
        "MicroDVD cannot mark text such as {y:b} as plain text: 2 cues will lose such text when the file is read."
    );
}

#[test]
fn lrc_output_counts_the_cues_whose_text_reads_back_as_a_word_timestamp() {
    let captions = from_vtt(&[
        "hi &lt;00:05.00&gt; you",
        "&lt;1:2&gt; twice &lt;3:4&gt;",
        "&lt;00:05\n.00&gt;",
        "first\nsecond &lt;00:01.5&gt;",
        "a &lt; b &gt; c &lt;12&gt; &lt;x&gt; &lt;00:75.00&gt;",
        "&lt;00:05.00",
        "[00:05.00]",
    ]);
    assert_eq!(noted(&captions, "LRC"), Some(3));
    for target in ["SRT", "MicroDVD", "WebVTT", "SBV"] {
        assert_eq!(noted(&captions, target), None, "{target}");
    }
    let sentence = caption_notes(&captions, "LRC")
        .into_iter()
        .find(|note| note.detail.kind.code() == "captionTextAsMarkup")
        .unwrap()
        .text;
    assert_eq!(
        sentence,
        "LRC cannot mark text such as <00:05.00> as plain text: 3 cues will lose such text when the file is read."
    );
    let back = parse_lrc(&write_lrc(&captions).unwrap()).unwrap();
    assert_eq!(count(&back, Construct::WordTimestamp), 4);
}

#[test]
fn sbv_counts_each_cue_that_would_split_at_a_timing_line_once() {
    let captions = from_vtt(&[
        "hello\n0:00:07.000,0:00:08.000\n0:00:09.000,0:00:10.000\nworld",
        "<b>0:00:11.000</b> , 0:00:12.000",
        "0:00:01.000,0:00:02.000 plus text",
        "0:00:01.000,0:00:02",
    ]);
    assert_eq!(noted(&captions, "SBV"), Some(2));
    assert_eq!(noted(&captions, "SRT"), None);
    let ordinary = from_vtt(&["hello\n0:00:07.000,0:00:08.000 UTC", "0:00:07.000"]);
    assert_eq!(noted(&ordinary, "SBV"), None);
}

#[test]
fn strict_sbv_refuses_timing_text_before_publication() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("cue.vtt");
    let output = dir.path().join("cue.sbv");
    std::fs::write(
        &input,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nhello\n0:00:07.000,0:00:08.000\nworld\n",
    )
    .unwrap();
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Sbv,
        fail_on_loss: true,
        ..Default::default()
    };
    let error = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("captionTextAsMarkup"), "{error}");
    assert!(!output.exists());
}
