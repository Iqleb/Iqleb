use iqleb_core::subtitle::{
    parse_lrc, parse_srt, parse_vtt, write_lrc, write_sbv, write_srt, write_vtt, Construct,
};

use super::support::count;

#[test]
fn italic_bold_and_underline_carry_both_ways_and_are_counted_as_carried() {
    let srt = "1\n00:00:01,000 --> 00:00:02,000\n<I>a</I> <b>b</b> <u>c</u>\n";
    let captions = parse_srt(srt).unwrap();
    assert!(captions
        .constructs()
        .iter()
        .all(|(construct, _)| construct.carried()));
    assert_eq!(count(&captions, Construct::Italic), 1);
    let vtt = write_vtt(&captions).unwrap();
    assert_eq!(
        vtt,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<i>a</i> <b>b</b> <u>c</u>\n"
    );
    assert_eq!(
        write_srt(&parse_vtt(&vtt).unwrap()).unwrap(),
        "1\n00:00:01,000 --> 00:00:02,000\n<i>a</i> <b>b</b> <u>c</u>\n"
    );
}

#[test]
fn ampersands_and_angle_brackets_are_escaped_in_webvtt_and_restored_in_srt() {
    let srt = "1\n00:00:01,000 --> 00:00:02,000\nR&D: 1 < 2 > 0 -->\n";
    let vtt = write_vtt(&parse_srt(srt).unwrap()).unwrap();
    assert_eq!(
        vtt,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nR&amp;D: 1 &lt; 2 &gt; 0 --&gt;\n"
    );
    assert_eq!(write_srt(&parse_vtt(&vtt).unwrap()).unwrap(), srt);
}

#[test]
fn lines_left_empty_by_a_dropped_tag_are_not_written() {
    let captions = parse_vtt("WEBVTT\n\n00:01.000 --> 00:02.000\n<v Roger></v>\nsecond\n").unwrap();
    assert_eq!(
        write_srt(&captions).unwrap(),
        "1\n00:00:01,000 --> 00:00:02,000\nsecond\n"
    );
}

#[test]
fn bidi_marks_and_right_to_left_text_pass_through_untouched() {
    let line = "\u{200F}שלום, 42!\u{200E} \u{202B}مرحبا\u{202C}";
    let srt = format!("1\n00:00:01,000 --> 00:00:02,000\n{line}\n");
    let vtt = write_vtt(&parse_srt(&srt).unwrap()).unwrap();
    assert!(vtt.contains(line));
    assert_eq!(write_srt(&parse_vtt(&vtt).unwrap()).unwrap(), srt);
}

#[test]
fn a_carriage_return_reference_is_a_line_break() {
    for text in ["a&#13;b", "a&#xD;b", "a&#13;&#10;b", "a&#13;\nb"] {
        let vtt = format!("WEBVTT\n\n00:01.000 --> 00:02.000\n{text}\n");
        let captions = parse_vtt(&vtt).unwrap();
        assert_eq!(
            write_srt(&captions).unwrap(),
            "1\n00:00:01,000 --> 00:00:02,000\na\nb\n",
            "{text}"
        );
        assert_eq!(
            write_sbv(&captions).unwrap(),
            "0:00:01.000,0:00:02.000\na\nb\n",
            "{text}"
        );
        let lrc = write_lrc(&captions).unwrap();
        assert_eq!(write_lrc(&parse_lrc(&lrc).unwrap()).unwrap(), lrc);
        assert_eq!(lrc, "[00:01.00]a b\n", "{text}");
    }
}

#[test]
fn a_carriage_return_reference_before_a_tag_is_a_line_break() {
    let vtt = "WEBVTT\n\n00:01.000 --> 00:02.000\n<i>a&#13;</i>b\n";
    assert_eq!(
        write_vtt(&parse_vtt(vtt).unwrap()).unwrap(),
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<i>a\n</i>b\n"
    );
}
