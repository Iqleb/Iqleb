use iqleb_core::subtitle::{
    caption_notes, parse_microdvd, parse_srt, write_ass, write_microdvd, write_srt, write_vtt,
    AssVariant, CaptionError, Construct,
};

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

use super::support::{count, fixture_text, text};

fn to_microdvd(cues: &str, rate: f64, fail_on_loss: bool) -> Result<ConvertReport, IqlebError> {
    let folder = tempfile::tempdir().unwrap();
    let input = folder.path().join("in.srt");
    std::fs::write(&input, cues).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::MicroDvd,
        frame_rate: Some(rate),
        fail_on_loss,
        ..Default::default()
    };
    convert(&input, &folder.path().join("out.sub"), &options, |_| {})
}

fn cues(source: &str, rate: Option<f64>) -> Vec<(u64, u64, String)> {
    parse_microdvd(source, rate)
        .unwrap()
        .cues
        .iter()
        .map(|cue| (cue.start, cue.end, text(&cue.spans)))
        .collect()
}

#[test]
fn a_declared_first_entry_supplies_the_frame_rate() {
    let found = cues(&fixture_text("dvd.sub"), None);
    assert_eq!(
        found,
        [
            (1000, 2480, "Hello, world.".to_owned()),
            (3000, 4480, "<i>Tom & Jerry</i>\nsay 1 < 2".to_owned()),
            (5000, 6000, "<b>one</b>\n<b>two</b>".to_owned()),
            (7000, 8000, "שלום עולם".to_owned()),
        ]
    );
}

#[test]
fn the_option_supplies_the_rate_when_the_file_declares_none() {
    let found = cues(&fixture_text("no-rate.sub"), Some(25.0));
    assert_eq!(
        found,
        [
            (1000, 2480, "Hello, world.".to_owned()),
            (3000, 4480, "Second".to_owned())
        ]
    );
}

#[test]
fn a_file_without_a_declared_rate_refuses_naming_the_option() {
    let error = parse_microdvd(&fixture_text("no-rate.sub"), None).unwrap_err();
    assert_eq!(error, CaptionError::FrameRateRequired { writing: false });
    assert!(error.to_string().contains("--frame-rate"));
}

#[test]
fn writing_needs_a_rate_and_names_the_option() {
    let captions = parse_srt(&fixture_text("basic.srt")).unwrap();
    let error = write_microdvd(&captions, None).unwrap_err();
    assert_eq!(error, CaptionError::FrameRateRequired { writing: true });
    assert!(error.to_string().contains("--frame-rate"));
}

#[test]
fn written_files_declare_their_rate_and_read_back_to_the_same_times() {
    let captions = parse_microdvd(&fixture_text("dvd.sub"), None).unwrap();
    let written = write_microdvd(&captions, Some(25.0)).unwrap();
    assert!(written.starts_with("{1}{1}25\n{25}{62}Hello, world.\n"));
    assert!(written.contains("{y:i}Tom & Jerry|say 1 < 2\n"));
    let back = parse_microdvd(&written, None).unwrap();
    assert_eq!(back.cues, captions.cues);
}

#[test]
fn a_low_frame_rate_is_declared_so_that_the_same_times_are_read_back() {
    let captions = parse_srt("1\n01:00:00,000 --> 99:00:00,000\nhello\n").unwrap();
    for rate in [
        0.000_000_1,
        0.000_001_5,
        0.000_123_456_78,
        1.0 / 3.0,
        1.234_567_89,
    ] {
        let written = write_microdvd(&captions, Some(rate)).unwrap();
        let (_, entries) = written.split_once('\n').unwrap();
        assert_eq!(cues(&written, None), cues(entries, Some(rate)), "{written}");
    }
}

#[test]
fn usual_frame_rates_are_declared_with_at_most_six_decimals() {
    let captions = parse_srt(&fixture_text("basic.srt")).unwrap();
    for (rate, declared) in [
        (25.0, "25"),
        (23.976, "23.976"),
        (24_000.0 / 1001.0, "23.976024"),
        (30_000.0 / 1001.0, "29.97003"),
        (12.5, "12.5"),
    ] {
        let written = write_microdvd(&captions, Some(rate)).unwrap();
        let first = format!("{{1}}{{1}}{declared}\n");
        assert!(written.starts_with(&first), "{written}");
    }
}

#[test]
fn times_between_frames_are_written_as_the_nearest_frame() {
    let captions = parse_srt(&fixture_text("basic.srt")).unwrap();
    let written = write_microdvd(&captions, Some(25.0)).unwrap();
    assert!(written.starts_with("{1}{1}25\n{25}{63}{y:i}Hello, world.\n"));
}

#[test]
fn fractional_rates_convert_frames_to_milliseconds() {
    let found = cues("{240}{480}a\n", Some(23.976));
    assert_eq!(found, [(10010, 20020, "a".to_owned())]);
}

#[test]
fn colour_font_and_position_tags_are_counted_and_dropped() {
    let captions =
        parse_microdvd("{25}{50}{c:$0000ff}{f:Arial}{s:20}{P:1}text\n", Some(25.0)).unwrap();
    assert_eq!(text(&captions.cues[0].spans), "text");
    assert_eq!(count(&captions, Construct::Colour), 1);
    assert_eq!(count(&captions, Construct::FontOverride), 2);
    assert_eq!(count(&captions, Construct::PositionTag), 1);
    assert!(!caption_notes(&captions, "SRT").is_empty());
}

#[test]
fn a_pipe_in_text_is_not_written_as_a_line_break() {
    let captions = parse_microdvd("{25}{50}a¦b\n", Some(25.0)).unwrap();
    let written = write_microdvd(&captions, Some(25.0)).unwrap();
    assert_eq!(parse_microdvd(&written, None).unwrap().cues.len(), 1);
}

#[test]
fn a_line_that_is_not_an_entry_names_its_line() {
    assert_eq!(
        parse_microdvd("{25}{50}ok\nplain\n", Some(25.0)).unwrap_err(),
        CaptionError::BadMicroDvd { line: 2 }
    );
}

#[test]
fn a_time_saturated_by_a_tiny_frame_rate_is_refused_by_every_timed_writer() {
    for captions in [
        parse_microdvd("{1}{1}0.0000001\n{9999999999}{9999999999}Hello\n", None),
        parse_microdvd("{9999999999}{9999999999}Hello\n", Some(0.0000001)),
    ] {
        let captions = captions.unwrap();
        for variant in [AssVariant::Ass, AssVariant::Ssa] {
            assert!(matches!(
                write_ass(&captions, variant),
                Err(CaptionError::BeyondAssRange { cue: 1, .. })
            ));
        }
        assert!(matches!(
            write_srt(&captions),
            Err(CaptionError::BeyondSrtRange { cue: 1, .. })
        ));
        assert!(matches!(
            write_vtt(&captions),
            Err(CaptionError::BeyondVttRange { cue: 1, .. })
        ));
    }
}

#[test]
fn styled_lines_keep_their_written_form() {
    let found = cues("{1}{2}{y:u}a|{Y:b,i}{Y:i,b}{y:b}{y:u}{y:u}b\n", Some(25.0));
    assert_eq!(
        found,
        [(
            40,
            80,
            "<b><i><u>a</u></i></b>\n<b><i><u>b</u></i></b>".to_owned()
        )]
    );
}

#[test]
fn a_time_that_moves_to_a_frame_is_reported() {
    for (cues, rate, moved) in [
        ("1\n00:00:02,500 --> 00:00:03,510\nx\n", 1.0, 1),
        (
            "1\n00:00:01,000 --> 00:00:02,010\na\n\n2\n00:00:03,001 --> 00:00:04,000\nb\n\n3\n00:00:05,000 --> 00:00:06,000\nc\n",
            25.0,
            2,
        ),
    ] {
        let report = to_microdvd(cues, rate, false).unwrap();
        let [detail] = &report.note_details[..] else {
            panic!("{:?}", report.notes);
        };
        assert_eq!(detail.kind.code(), "captionTimesRounded");
        assert_eq!(detail.key.as_deref(), Some("frame"));
        assert_eq!(detail.count, Some(moved));
        let error = to_microdvd(cues, rate, true).unwrap_err().to_string();
        assert!(error.contains("captionTimesRounded"), "{error}");
    }
}

#[test]
fn a_time_that_a_frame_holds_exactly_is_not_reported() {
    for (cues, rate) in [
        ("1\n00:00:01,001 --> 00:00:02,002\nx\n", 23.976),
        ("1\n90:00:00,000 --> 90:00:00,100\nx\n", 29.999_999_6),
    ] {
        let report = to_microdvd(cues, rate, true).unwrap();
        assert!(report.note_details.is_empty(), "{:?}", report.notes);
    }
}
