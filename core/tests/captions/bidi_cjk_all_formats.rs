use iqleb_core::subtitle::{
    parse_ass, parse_lrc, parse_microdvd, parse_sbv, parse_srt, parse_ttml, parse_vtt, write_ass,
    write_lrc, write_microdvd, write_sbv, write_srt, write_ttml, write_vtt, AssVariant, Captions,
};

use super::support::text;

const SAMPLES: [&str; 6] = [
    "\u{645}\u{631}\u{62D}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} 123",
    "\u{5E9}\u{5DC}\u{5D5}\u{5DD} \u{5E2}\u{5D5}\u{5DC}\u{5DD}, Hello",
    "\u{202B}abc\u{202C} \u{200F}\u{2067}\u{5D0}\u{2069}\u{200E} \u{61C}",
    "\u{4F60}\u{597D}\u{FF0C}\u{4E16}\u{754C}\u{3002}\u{3053}\u{3093}\u{306B}\u{3061}\u{306F}\u{D55C}\u{AE00}",
    "\u{20000}\u{1F600}\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
    "abc \u{5D0}\u{5D1}\u{5D2} \u{4E2D}\u{6587} \u{627}\u{628}\u{62C} xyz",
];

fn source() -> Captions {
    let blocks: String = SAMPLES
        .iter()
        .enumerate()
        .map(|(at, sample)| {
            format!(
                "{}\n00:00:{:02},000 --> 00:00:{:02},500\n{sample}\n\n",
                at + 1,
                at * 2 + 1,
                at * 2 + 2
            )
        })
        .collect();
    parse_srt(&blocks).unwrap()
}

fn texts(captions: &Captions) -> Vec<String> {
    captions.cues.iter().map(|cue| text(&cue.spans)).collect()
}

fn expected() -> Vec<String> {
    SAMPLES.iter().map(|sample| (*sample).to_owned()).collect()
}

#[test]
fn every_caption_format_writes_and_reads_back_the_same_characters_and_times() {
    let original = source();
    let times: Vec<(u64, u64)> = original.cues.iter().map(|c| (c.start, c.end)).collect();
    let routes: [(&str, Captions); 8] = [
        ("srt", parse_srt(&write_srt(&original).unwrap()).unwrap()),
        ("vtt", parse_vtt(&write_vtt(&original).unwrap()).unwrap()),
        (
            "ass",
            parse_ass(&write_ass(&original, AssVariant::Ass).unwrap()).unwrap(),
        ),
        (
            "ssa",
            parse_ass(&write_ass(&original, AssVariant::Ssa).unwrap()).unwrap(),
        ),
        ("sbv", parse_sbv(&write_sbv(&original).unwrap()).unwrap()),
        ("ttml", parse_ttml(&write_ttml(&original).unwrap()).unwrap()),
        (
            "sub",
            parse_microdvd(&write_microdvd(&original, Some(25.0)).unwrap(), None).unwrap(),
        ),
        ("lrc", parse_lrc(&write_lrc(&original).unwrap()).unwrap()),
    ];
    for (name, read) in routes {
        assert_eq!(texts(&read), expected(), "{name}");
        if name != "lrc" {
            let found: Vec<(u64, u64)> = read.cues.iter().map(|c| (c.start, c.end)).collect();
            let tolerance = match name {
                "ass" | "ssa" => 10,
                "sub" => 20,
                _ => 0,
            };
            for (found, wanted) in found.iter().zip(&times) {
                assert!(found.0.abs_diff(wanted.0) <= tolerance, "{name}");
                assert!(found.1.abs_diff(wanted.1) <= tolerance, "{name}");
            }
        }
    }
}

#[test]
fn chains_through_several_formats_keep_the_characters_in_order() {
    let original = source();
    let through_ttml = parse_ttml(&write_ttml(&original).unwrap()).unwrap();
    let through_ass = parse_ass(&write_ass(&through_ttml, AssVariant::Ass).unwrap()).unwrap();
    let through_sbv = parse_sbv(&write_sbv(&through_ass).unwrap()).unwrap();
    let through_vtt = parse_vtt(&write_vtt(&through_sbv).unwrap()).unwrap();
    let through_srt = parse_srt(&write_srt(&through_vtt).unwrap()).unwrap();
    assert_eq!(texts(&through_srt), expected());
}
