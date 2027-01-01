use iqleb_core::subtitle::{caption_notes, parse_lrc, parse_srt, Captions};

fn texts(captions: &Captions) -> Vec<String> {
    caption_notes(captions, "WebVTT")
        .into_iter()
        .map(|note| note.text)
        .collect()
}

#[test]
fn the_lrc_end_time_note_is_true_for_a_single_cue() {
    let captions = parse_lrc("[00:01.00]only\n").unwrap();
    assert_eq!(
        texts(&captions),
        ["LRC cues have a start only: each one ends where the next later cue starts, and the last one lasts 5 seconds."]
    );
}

#[test]
fn a_timing_note_reads_the_same_way_for_one_cue_and_for_two() {
    let cue = "1\n00:00:07,000 --> 00:00:06,000\nx\n";
    for (source, count) in [(cue.to_owned(), 1), (format!("{cue}\n{cue}"), 2)] {
        assert_eq!(
            texts(&parse_srt(&source).unwrap())[0],
            format!(
                "Cues that end before they start: {count}; their times are written as the input gives them."
            )
        );
    }
}
