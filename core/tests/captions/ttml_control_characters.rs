use iqleb_core::subtitle::{parse_srt, parse_ttml, write_ttml, Span};
use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, NoteKind, OutputFormat};

fn converted(
    text: &str,
    to: OutputFormat,
    fail_on_loss: bool,
) -> Result<(ConvertReport, String), IqlebError> {
    let folder = tempfile::tempdir().unwrap();
    let input = folder.path().join("in.srt");
    let output = folder.path().join(format!("out.{}", to.extension()));
    std::fs::write(&input, text).unwrap();
    let options = ConvertOptions {
        to,
        fail_on_loss,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {})?;
    Ok((report, std::fs::read_to_string(&output).unwrap()))
}

const CUES: &str = "1\n00:00:01,000 --> 00:00:02,000\na\u{1}b <i>c\u{1b}\u{fffe}</i>\n\n2\n00:00:03,000 --> 00:00:04,000\nd\u{c}\te\n";

#[test]
fn characters_that_xml_cannot_hold_are_counted_in_a_note() {
    let (report, written) = converted(CUES, OutputFormat::Ttml, false).unwrap();
    assert!(written.contains(">ab <span tts:fontStyle=\"italic\">c</span></p>"));
    assert!(written.contains(">d\te</p>"));
    let [detail] = &report.note_details[..] else {
        panic!("{:?}", report.notes);
    };
    assert_eq!(detail.kind, NoteKind::CaptionConstructsDropped);
    assert_eq!(detail.key.as_deref(), Some("control-character"));
    assert_eq!(detail.count, Some(4));
    assert!(
        report.notes[0].contains("control characters: 4"),
        "{:?}",
        report.notes
    );
}

#[test]
fn fail_on_loss_refuses_ttml_that_would_lose_a_character() {
    assert!(converted(CUES, OutputFormat::Ttml, true).is_err());
}

#[test]
fn characters_that_xml_can_hold_are_written_without_a_note() {
    let text = "1\n00:00:01,000 --> 00:00:02,000\na\u{85}b\u{7f}c\td\n";
    let (report, written) = converted(text, OutputFormat::Ttml, true).unwrap();
    assert!(written.contains(">a\u{85}b\u{7f}c\td</p>"));
    assert_eq!(parse_ttml(&written).unwrap().cues.len(), 1);
    assert!(report.note_details.is_empty(), "{:?}", report.notes);
}

#[test]
fn a_carriage_return_is_written_as_a_reference() {
    let mut captions = parse_srt("1\n00:00:01,000 --> 00:00:02,000\na\n").unwrap();
    captions.cues[0].spans = vec![Span::Text("a\rb".to_owned())];
    assert!(write_ttml(&captions).unwrap().contains(">a&#13;b</p>"));
}

#[test]
fn other_caption_formats_keep_the_characters() {
    let (report, written) = converted(CUES, OutputFormat::Vtt, true).unwrap();
    assert!(written.contains("a\u{1}b <i>c\u{1b}\u{fffe}</i>"));
    assert!(report.note_details.is_empty(), "{:?}", report.notes);
}
