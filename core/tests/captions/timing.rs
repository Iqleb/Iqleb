use iqleb_core::subtitle::{
    caption_notes, parse_srt, parse_vtt, write_srt, CaptionError, TimingIssue, MAX_SRT_MILLISECONDS,
};

#[test]
fn zero_negative_out_of_order_and_overlapping_cues_are_kept_and_reported() {
    let captions = parse_srt(concat!(
        "1\n00:00:05,000 --> 00:00:05,000\nzero\n\n",
        "2\n00:00:07,000 --> 00:00:06,000\nnegative\n\n",
        "3\n00:00:01,000 --> 00:00:09,000\nearlier\n\n",
        "4\n00:00:08,000 --> 00:00:10,000\noverlap\n",
    ))
    .unwrap();
    assert_eq!(
        captions.timing_issues(),
        [
            (TimingIssue::ZeroDuration, 1),
            (TimingIssue::NegativeDuration, 1),
            (TimingIssue::OutOfOrder, 1),
            (TimingIssue::Overlapping, 1),
        ]
    );
    let written = write_srt(&captions).unwrap();
    assert!(written.contains("00:00:07,000 --> 00:00:06,000"));
    assert!(written.contains("3\n00:00:01,000 --> 00:00:09,000\nearlier"));
    let notes = caption_notes(&captions, "WebVTT");
    assert_eq!(notes.len(), 4);
    assert!(notes.iter().all(|note| !note.detail.kind.is_loss()));
    assert_eq!(notes[1].detail.key.as_deref(), Some("negative-duration"));
    assert_eq!(
        notes[1].text,
        "Cues that end before they start: 1; their times are written as the input gives them."
    );
}

#[test]
fn a_webvtt_time_past_99_hours_is_refused_when_writing_srt() {
    let captions = parse_vtt("WEBVTT\n\n99:59:59.999 --> 100:00:00.000\nlate\n").unwrap();
    assert_eq!(
        write_srt(&captions).unwrap_err(),
        CaptionError::BeyondSrtRange {
            cue: 1,
            at: "100:00:00.000".into()
        }
    );
    assert_eq!(MAX_SRT_MILLISECONDS, 359_999_999);
}

#[test]
fn every_dropped_construct_is_reported_with_its_count_as_a_loss() {
    let captions =
        parse_vtt("WEBVTT\n\na\n00:01.000 --> 00:02.000 line:0\n<v A>x</v> <v B>y</v>\n").unwrap();
    let notes = caption_notes(&captions, "SRT");
    let keyed: Vec<(Option<&str>, Option<u64>, bool)> = notes
        .iter()
        .map(|note| {
            (
                note.detail.key.as_deref(),
                note.detail.count,
                note.detail.kind.is_loss(),
            )
        })
        .collect();
    assert_eq!(
        keyed,
        [
            (Some("cue-id"), Some(1), true),
            (Some("cue-settings"), Some(1), true),
            (Some("voice-span"), Some(2), true),
        ]
    );
    assert_eq!(
        notes[2].text,
        "SRT has no counterpart for voice spans (<v>): 2 left out; the cue text is kept."
    );
}
