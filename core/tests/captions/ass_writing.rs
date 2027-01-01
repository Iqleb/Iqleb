use iqleb_core::subtitle::{
    caption_notes, parse_ass, parse_srt, parse_vtt, write_ass, AssVariant, CaptionError,
};

use super::support::fixture_text;

#[test]
fn srt_writes_a_minimal_ass_with_one_default_style() {
    let captions = parse_srt(&fixture_text("basic.srt")).unwrap();
    let ass = write_ass(&captions, AssVariant::Ass).unwrap();
    assert!(ass.starts_with("[Script Info]\nScriptType: v4.00+\n"));
    assert_eq!(ass.matches("\nStyle: ").count(), 1);
    assert!(ass.contains("[V4+ Styles]"));
    assert!(ass.contains("Dialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,"));
    assert!(ass.contains("{\\i1}"));
}

#[test]
fn srt_writes_a_minimal_ssa_with_marked_events() {
    let captions = parse_srt(&fixture_text("basic.srt")).unwrap();
    let ssa = write_ass(&captions, AssVariant::Ssa).unwrap();
    assert!(ssa.contains("ScriptType: v4.00\n"));
    assert!(ssa.contains("[V4 Styles]"));
    assert!(ssa.contains("Dialogue: Marked=0,0:00:01.00,"));
}

#[test]
fn written_ass_and_ssa_read_back_to_the_same_cues() {
    let source = parse_srt(&fixture_text("arabic.srt")).unwrap();
    for variant in [AssVariant::Ass, AssVariant::Ssa] {
        let written = write_ass(&source, variant).unwrap();
        let back = parse_ass(&written).unwrap();
        assert_eq!(back.cues, source.cues, "{variant:?}");
    }
}

#[test]
fn line_breaks_braces_and_markup_are_escaped() {
    let captions =
        parse_vtt("WEBVTT\n\n00:01.000 --> 00:02.000\n<b>one</b> {two}\nthree\n").unwrap();
    let ass = write_ass(&captions, AssVariant::Ass).unwrap();
    assert!(ass.contains(",,{\\b1}one{\\b0} \\{two}\\Nthree\n"));
    assert_eq!(parse_ass(&ass).unwrap().cues, captions.cues);
}

#[test]
fn times_round_to_the_nearest_centisecond_and_the_report_says_so() {
    let captions =
        parse_srt("1\n00:00:01,004 --> 00:00:02,005\na\n\n2\n00:00:03,000 --> 00:00:04,010\nb\n")
            .unwrap();
    let ass = write_ass(&captions, AssVariant::Ass).unwrap();
    assert!(ass.contains("0:00:01.00,0:00:02.01,Default"));
    assert!(ass.contains("0:00:03.00,0:00:04.01,Default"));
    let notes = caption_notes(&captions, "ASS");
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].detail.key.as_deref(), Some("centisecond"));
    assert_eq!(notes[0].detail.count, Some(1));
    assert!(notes[0].detail.kind.is_loss());
    assert!(caption_notes(&captions, "WebVTT").is_empty());
}

#[test]
fn an_exact_centisecond_conversion_reports_no_rounding() {
    let captions = parse_ass(&fixture_text("legacy.ssa")).unwrap();
    assert!(caption_notes(&captions, "ASS")
        .iter()
        .all(|note| note.detail.key.as_deref() != Some("centisecond")));
}

#[test]
fn a_time_past_9_hours_is_refused_when_writing_ass() {
    let captions = parse_vtt("WEBVTT\n\n09:59:59.990 --> 10:00:00.000\nlate\n").unwrap();
    assert_eq!(
        write_ass(&captions, AssVariant::Ass).unwrap_err(),
        CaptionError::BeyondAssRange {
            cue: 1,
            at: "10:00:00.000".into()
        }
    );
}

#[test]
fn ass_comments_are_written_back_as_comment_events() {
    let captions = parse_ass(&fixture_text("aegisub.ass")).unwrap();
    let ass = write_ass(&captions, AssVariant::Ass).unwrap();
    assert!(
        ass.contains("Comment: 0,0:00:00.00,0:00:00.00,Default,,0,0,0,,Timed by the second pass\n")
    );
    assert_eq!(parse_ass(&ass).unwrap().comments, captions.comments);
}
