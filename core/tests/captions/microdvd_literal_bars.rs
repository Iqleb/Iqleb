use iqleb_core::subtitle::{caption_notes, parse_vtt, write_microdvd};
use iqleb_core::{convert, ConvertOptions, OutputFormat};

#[test]
fn microdvd_counts_each_cue_with_literal_bars_once() {
    let captions = parse_vtt(concat!(
        "WEBVTT\n\n00:01.000 --> 00:02.000\nA | B | C\n\n",
        "00:02.000 --> 00:03.000\n{y:b}left|right\n\n",
        "00:03.000 --> 00:04.000\nline one\nline ¦ two\n"
    ))
    .unwrap();
    assert_eq!(
        write_microdvd(&captions, Some(25.0)).unwrap(),
        "{1}{1}25\n{25}{50}A ¦ B ¦ C\n{50}{75}{y:b}left¦right\n{75}{100}line one|line ¦ two\n"
    );
    let notes = caption_notes(&captions, "MicroDVD");
    let bars = notes
        .iter()
        .find(|note| note.detail.key.as_deref() == Some("MicroDVD-line-break"))
        .unwrap();
    assert_eq!(bars.detail.kind.code(), "captionTextAsMarkup");
    assert!(bars.detail.kind.is_loss());
    assert_eq!(bars.detail.count, Some(2));
    assert!(
        notes
            .iter()
            .any(|note| note.detail.key.as_deref() == Some("MicroDVD")
                && note.detail.count == Some(1))
    );
    assert!(caption_notes(&captions, "WebVTT").is_empty());
    let ordinary = parse_vtt("WEBVTT\n\n00:01.000 --> 00:02.000\nA ¦ B\nC\n").unwrap();
    assert!(caption_notes(&ordinary, "MicroDVD").is_empty());
}

#[test]
fn strict_microdvd_names_the_replacement_and_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bars.vtt");
    let output = dir.path().join("bars.sub");
    let options = ConvertOptions {
        to: OutputFormat::MicroDvd,
        frame_rate: Some(25.0),
        fail_on_loss: true,
        ..Default::default()
    };
    for text in ["A | B", "{y:b}A | B"] {
        std::fs::write(
            &input,
            format!("WEBVTT\n\n00:01.000 --> 00:02.000\n{text}\n"),
        )
        .unwrap();
        let error = convert(&input, &output, &options, |_| {})
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("captionTextAsMarkup") && error.contains('|') && error.contains('¦'),
            "{error}"
        );
        assert!(!output.exists());
    }
}
