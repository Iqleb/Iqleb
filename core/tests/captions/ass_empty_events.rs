use iqleb_core::subtitle::{parse_ass, parse_srt, write_ass, write_srt, AssVariant, Construct};

const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\na\n\n2\n00:00:03,000 --> 00:00:04,000\n\n3\n00:00:05,000 --> 00:00:06,000\nb\n";

fn events(texts: &[&str]) -> String {
    let mut file = String::from("[Events]\nFormat: Start, End, Text\n");
    for text in texts {
        file += &format!("Dialogue: 0:00:01.00,0:00:02.00,{text}\n");
    }
    file
}

#[test]
fn an_empty_cue_survives_a_round_trip_through_ass_and_ssa() {
    let captions = parse_srt(SRT).unwrap();
    assert_eq!(captions.cues.len(), 3);
    let srt = write_srt(&captions).unwrap();
    for variant in [AssVariant::Ass, AssVariant::Ssa] {
        let file = write_ass(&captions, variant).unwrap();
        let back = parse_ass(&file).unwrap();
        assert_eq!(write_srt(&back).unwrap(), srt, "{variant:?}");
        assert!(!back
            .constructs()
            .iter()
            .any(|(construct, _)| *construct == Construct::TextlessEvent));
    }
}

#[test]
fn a_cue_with_only_empty_style_spans_survives_too() {
    for text in ["<i></i>", "<b> </b>"] {
        let source = format!("1\n00:00:01,000 --> 00:00:02,000\n{text}\n");
        let captions = parse_srt(&source).unwrap();
        for variant in [AssVariant::Ass, AssVariant::Ssa] {
            let back = parse_ass(&write_ass(&captions, variant).unwrap()).unwrap();
            assert_eq!(back.cues.len(), 1, "{text} {variant:?}");
        }
    }
}

#[test]
fn an_event_with_only_blanks_is_a_cue_too() {
    assert_eq!(parse_ass(&events(&["", "  "])).unwrap().cues.len(), 2);
}

#[test]
fn an_event_with_only_a_drawing_or_overrides_is_still_counted_and_left_out() {
    let captions = parse_ass(&events(&["{\\p1}m 0 0 l 1 1{\\p0}", "{\\an8}", "a"])).unwrap();
    assert_eq!(captions.cues.len(), 1);
    assert!(captions
        .constructs()
        .contains(&(Construct::TextlessEvent, 2)));
}
