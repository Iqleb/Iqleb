use iqleb_core::subtitle::{parse_ass, write_srt};

fn srt_text(tags: &str) -> String {
    let script = format!(
        "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{{{tags}}}word\n"
    );
    let srt = write_srt(&parse_ass(&script).unwrap()).unwrap();
    srt.lines().nth(2).unwrap().to_owned()
}

#[test]
fn one_and_heavy_weights_are_bold() {
    for tags in [
        "\\b1",
        "\\b600",
        "\\b700",
        "\\b900",
        "\\b99999999999999999999",
    ] {
        assert_eq!(srt_text(tags), "<b>word</b>", "{tags}");
    }
}

#[test]
fn zero_and_normal_weights_are_not_bold() {
    for tags in ["\\b0", "\\b100", "\\b400", "\\b500"] {
        assert!(!srt_text(tags).contains("<b>word"), "{tags}");
    }
}
