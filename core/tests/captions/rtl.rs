use iqleb_core::subtitle::{parse_srt, parse_vtt, write_srt, write_vtt, Captions};

use super::support::{fixture_text, text};

const BIDI_CONTROLS: &str =
    "\u{200E}\u{200F}\u{202A}\u{202B}\u{202C}\u{202D}\u{202E}\u{2066}\u{2067}\u{2068}\u{2069}";

fn cue_texts(captions: &Captions) -> Vec<String> {
    captions.cues.iter().map(|cue| text(&cue.spans)).collect()
}

#[test]
fn the_mixed_fixture_converts_to_the_expected_webvtt_and_back_byte_for_byte() {
    let srt = fixture_text("rtl-mixed.srt");
    let vtt = fixture_text("rtl-mixed.vtt");
    let captions = parse_srt(&srt).unwrap();
    assert_eq!(write_vtt(&captions).unwrap(), vtt);
    assert_eq!(write_srt(&parse_vtt(&vtt).unwrap()).unwrap(), srt);
}

#[test]
fn every_bidi_control_survives_both_directions_in_order() {
    let srt = fixture_text("bidi-controls.srt");
    let captions = parse_srt(&srt).unwrap();
    let expected = format!("{BIDI_CONTROLS}x{BIDI_CONTROLS}");
    assert_eq!(cue_texts(&captions), [expected.clone(), expected.clone()]);
    let vtt = write_vtt(&captions).unwrap();
    assert!(vtt.contains(&expected));
    assert_eq!(cue_texts(&parse_vtt(&vtt).unwrap()), cue_texts(&captions));
    assert_eq!(write_srt(&parse_vtt(&vtt).unwrap()).unwrap(), srt);
}

#[test]
fn directional_entities_become_the_marks_and_keep_their_position() {
    let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n&rlm;مرحبا&lrm; 123&rlm;.\n";
    let captions = parse_vtt(vtt).unwrap();
    assert_eq!(cue_texts(&captions), ["\u{200F}مرحبا\u{200E} 123\u{200F}."]);
    let srt = write_srt(&captions).unwrap();
    assert!(srt.contains("\u{200F}مرحبا\u{200E} 123\u{200F}.\n"));
    assert_eq!(cue_texts(&parse_srt(&srt).unwrap()), cue_texts(&captions));
}

#[test]
fn cue_text_is_the_same_character_sequence_after_every_route() {
    let original = parse_srt(&fixture_text("rtl-mixed.srt")).unwrap();
    let through_vtt = parse_vtt(&write_vtt(&original).unwrap()).unwrap();
    let through_both = parse_srt(&write_srt(&through_vtt).unwrap()).unwrap();
    assert_eq!(cue_texts(&through_vtt), cue_texts(&original));
    assert_eq!(cue_texts(&through_both), cue_texts(&original));
    assert_eq!(through_both.cues, original.cues);
}

#[test]
fn punctuation_and_spaces_at_the_cue_edges_are_kept() {
    let edges = [
        ".سلام",
        "سلام.",
        "؟سلام؟",
        "،",
        "…שלום",
        " leading",
        "trailing ",
        "\u{200F}.",
        "(مرحبا)",
        "-",
    ];
    for edge in edges {
        let srt = format!("1\n00:00:01,000 --> 00:00:02,000\n{edge}\n");
        let captions = parse_srt(&srt).unwrap();
        assert_eq!(cue_texts(&captions), [edge], "{edge:?}");
        assert_eq!(
            write_srt(&parse_vtt(&write_vtt(&captions).unwrap()).unwrap()).unwrap(),
            srt,
            "{edge:?}"
        );
    }
}

#[test]
fn cjk_wide_punctuation_astral_characters_and_joiners_pass_through() {
    let samples = [
        "\u{4F60}\u{597D}\u{FF0C}\u{4E16}\u{754C}\u{3002}",
        "\u{FF1C}i\u{FF1E}\u{5168}\u{89D2}\u{FF1C}/i\u{FF1E}",
        "\u{20000}\u{1F600}\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        "e\u{301} \u{FF21}\u{FF22} \u{3000}",
    ];
    for sample in samples {
        let srt = format!("1\n00:00:01,000 --> 00:00:02,000\n{sample}\n");
        let vtt = write_vtt(&parse_srt(&srt).unwrap()).unwrap();
        assert!(vtt.contains(sample), "{sample:?}");
        assert_eq!(
            write_srt(&parse_vtt(&vtt).unwrap()).unwrap(),
            srt,
            "{sample:?}"
        );
    }
}
