use crate::caption_routes::{convert, fixture};
use crate::common;

use common::{run_with_stdin, stderr_of};

#[test]
fn a_streaming_ttml_file_converts_to_srt_with_exact_times() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("episode.srt");
    let output = convert(&[], &fixture("streaming.ttml"), &srt);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let written = std::fs::read_to_string(&srt).unwrap();
    assert!(written.contains("1\n00:00:01,000 --> 00:00:02,500\nHello, world.\n"));
    assert!(written.contains("2\n00:00:03,000 --> 00:00:04,500\nTom & Jerry\nsay 1 < 2\n"));
    assert!(written.contains("<i>italic</i> and <b>heavy</b> and <u>under</u>"));
    assert!(written.contains("مرحبا بالعالم"));
    assert!(written.contains("שלום עולם"));
}

#[test]
fn an_xml_file_with_a_tt_root_in_the_ttml_namespace_is_ttml() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("episode.xml");
    std::fs::copy(fixture("streaming.ttml"), &input).unwrap();
    let vtt = dir.path().join("episode.vtt");
    let output = convert(&["--to", "vtt"], &input, &vtt);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let written = std::fs::read_to_string(&vtt).unwrap();
    assert!(written.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nHello, world.\n"));
}

#[test]
fn any_other_xml_file_is_still_xml_records() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("rows.xml");
    std::fs::write(
        &input,
        "<rows><row><id>1</id><name>a</name></row><row><id>2</id><name>b</name></row></rows>",
    )
    .unwrap();
    let csv = dir.path().join("rows.csv");
    let output = convert(&["--to", "csv"], &input, &csv);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(&csv).unwrap(),
        "id,name\n1,a\n2,b\n"
    );
    let refused = convert(&["--to", "srt"], &input, &dir.path().join("rows.srt"));
    assert!(!refused.status.success());
}

#[test]
fn a_tt_root_without_the_ttml_namespace_in_xml_is_not_ttml() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("plain.xml");
    std::fs::write(&input, "<tt><p begin=\"1s\" end=\"2s\">a</p></tt>").unwrap();
    let output = convert(&["--to", "srt"], &input, &dir.path().join("plain.srt"));
    assert!(!output.status.success());
}

#[test]
fn a_ttml_file_with_a_doctype_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bomb.ttml");
    std::fs::write(
        &input,
        "<!DOCTYPE tt [<!ENTITY a \"aaaa\">]><tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\" end=\"2s\">&a;</p></div></body></tt>",
    )
    .unwrap();
    let srt = dir.path().join("bomb.srt");
    let output = convert(&[], &input, &srt);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("DOCTYPE"),
        "{}",
        stderr_of(&output)
    );
    assert!(!srt.exists());
}

#[test]
fn youtube_sbv_converts_to_srt() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("video.srt");
    let output = convert(&[], &fixture("youtube.sbv"), &srt);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let written = std::fs::read_to_string(&srt).unwrap();
    assert!(written.contains("1\n00:00:01,000 --> 00:00:02,500\nHello, world.\n"));
    assert!(written.contains("4\n00:01:00,250 --> 00:01:01,000\nשלום עולם\n"));
}

#[test]
fn microdvd_without_a_declared_rate_names_the_frame_rate_option() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("movie.srt");
    let output = convert(&[], &fixture("no-rate.sub"), &srt);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("--frame-rate"),
        "{}",
        stderr_of(&output)
    );
    assert!(!srt.exists());
    let with_rate = convert(&["--frame-rate", "25"], &fixture("no-rate.sub"), &srt);
    assert!(with_rate.status.success(), "{}", stderr_of(&with_rate));
    assert!(std::fs::read_to_string(&srt)
        .unwrap()
        .contains("00:00:01,000 --> 00:00:02,480\nHello, world."));
}

#[test]
fn microdvd_with_a_declared_rate_needs_no_option() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("movie.srt");
    let output = convert(&[], &fixture("dvd.sub"), &srt);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(std::fs::read_to_string(&srt).unwrap().contains("שלום עולם"));
}

#[test]
fn writing_microdvd_needs_the_frame_rate_option() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("movie.sub");
    let refused = convert(&["--to", "microdvd"], &fixture("youtube.sbv"), &sub);
    assert!(!refused.status.success());
    assert!(
        stderr_of(&refused).contains("--frame-rate"),
        "{}",
        stderr_of(&refused)
    );
    assert!(!sub.exists());
    let output = convert(
        &["--to", "microdvd", "--frame-rate", "24000/1001"],
        &fixture("youtube.sbv"),
        &sub,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(std::fs::read_to_string(&sub)
        .unwrap()
        .starts_with("{1}{1}23.976024\n{24}{60}Hello, world.\n"));
}

#[test]
fn a_frame_rate_outside_the_range_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let output = convert(
        &["--frame-rate", "0"],
        &fixture("dvd.sub"),
        &dir.path().join("x.srt"),
    );
    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("--frame-rate"));
}

#[test]
fn every_new_format_exports_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["streaming.ttml", "youtube.sbv", "dvd.sub"] {
        let txt = dir.path().join(format!("{name}.txt"));
        let output = convert(&["--to", "plain-text"], &fixture(name), &txt);
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert!(std::fs::read_to_string(&txt)
            .unwrap()
            .starts_with("Hello, world.\n"));
    }
}

#[test]
fn ttml_on_standard_input_named_as_xml_converts_to_captions() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("episode.srt");
    let ttml = std::fs::read(fixture("streaming.ttml")).unwrap();
    let output = run_with_stdin(
        &["convert", "-", "--from", "xml", "-o", srt.to_str().unwrap()],
        &ttml,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let written = std::fs::read_to_string(&srt).unwrap();
    assert!(written.contains("1\n00:00:01,000 --> 00:00:02,500\nHello, world.\n"));
}

#[test]
fn records_on_standard_input_named_as_xml_convert_as_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("rows.csv");
    let output = run_with_stdin(
        &["convert", "-", "--from", "xml", "-o", csv.to_str().unwrap()],
        "<rows><row><id>1</id></row><row><id>2</id></row></rows>",
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(std::fs::read_to_string(&csv).unwrap(), "id\n1\n2\n");
}
