use iqleb_core::subtitle::{parse_srt, parse_vtt, write_srt, write_vtt};

use super::support::fixture_text;

#[test]
fn srt_to_webvtt_to_srt_is_identical_on_the_conformant_fixture() {
    let srt = fixture_text("basic.srt");
    let vtt = write_vtt(&parse_srt(&srt).unwrap()).unwrap();
    assert_eq!(write_srt(&parse_vtt(&vtt).unwrap()).unwrap(), srt);
}

#[test]
fn webvtt_output_has_the_header_hours_and_dot_separator() {
    let vtt = write_vtt(&parse_srt(&fixture_text("basic.srt")).unwrap()).unwrap();
    assert!(vtt.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:02.500\n<i>Hello</i>, world.\n\n"));
    assert!(vtt.contains("\n01:02:03.004 --> 01:02:04.999\n- Two lines\n- of dialogue\n"));
}

#[test]
fn webvtt_to_srt_to_webvtt_keeps_every_carried_construct() {
    let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<b>a</b> &amp; b\n\n00:00:03.000 --> 00:00:04.000\nc\n";
    let srt = write_srt(&parse_vtt(vtt).unwrap()).unwrap();
    assert_eq!(
        srt,
        "1\n00:00:01,000 --> 00:00:02,000\n<b>a</b> & b\n\n2\n00:00:03,000 --> 00:00:04,000\nc\n"
    );
    assert_eq!(write_vtt(&parse_srt(&srt).unwrap()).unwrap(), vtt);
}

#[test]
fn srt_output_is_renumbered_sequentially() {
    let srt = "7\n00:00:01,000 --> 00:00:02,000\na\n\n42\n00:00:03,000 --> 00:00:04,000\nb\n";
    assert_eq!(
        write_srt(&parse_srt(srt).unwrap()).unwrap(),
        "1\n00:00:01,000 --> 00:00:02,000\na\n\n2\n00:00:03,000 --> 00:00:04,000\nb\n"
    );
}
