use iqleb_core::subtitle::{caption_notes, parse_ttml, CaptionError, Construct};

use super::support::{count, fixture_text, text};

fn cues(source: &str) -> Vec<(u64, u64, String)> {
    parse_ttml(source)
        .unwrap()
        .cues
        .iter()
        .map(|cue| (cue.start, cue.end, text(&cue.spans)))
        .collect()
}

fn document(attributes: &str, body: &str) -> String {
    format!(
        "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttp=\"http://www.w3.org/ns/ttml#parameter\" {attributes}><body><div>{body}</div></body></tt>"
    )
}

#[test]
fn streaming_fixture_reads_clock_and_offset_times_exactly() {
    let found = cues(&fixture_text("streaming.ttml"));
    let times: Vec<(u64, u64)> = found.iter().map(|(start, end, _)| (*start, *end)).collect();
    assert_eq!(
        times,
        [
            (1000, 2500),
            (3000, 4500),
            (5000, 6000),
            (7000, 8000),
            (9000, 10000)
        ]
    );
}

#[test]
fn streaming_fixture_keeps_text_line_breaks_styles_and_scripts() {
    let found = cues(&fixture_text("streaming.ttml"));
    assert_eq!(found[0].2, "Hello, world.");
    assert_eq!(found[1].2, "Tom & Jerry\nsay 1 < 2");
    assert_eq!(
        found[2].2,
        "<i>italic</i> and <b>heavy</b> and <u>under</u>"
    );
    assert_eq!(found[3].2, "مرحبا بالعالم");
    assert_eq!(found[4].2, "שלום עולם");
}

#[test]
fn streaming_fixture_counts_what_it_drops() {
    let captions = parse_ttml(&fixture_text("streaming.ttml")).unwrap();
    assert_eq!(count(&captions, Construct::Metadata), 1);
    assert_eq!(count(&captions, Construct::Region), 2);
    assert_eq!(count(&captions, Construct::Styling), 2);
    assert_eq!(count(&captions, Construct::Italic), 1);
    let notes = caption_notes(&captions, "SRT");
    assert!(notes
        .iter()
        .any(|note| note.text.contains("TTML") || note.text.contains("metadata")));
}

#[test]
fn begin_times_are_relative_to_their_container() {
    let source = document(
        "",
        "</div><div begin=\"10s\"><p begin=\"1s\" end=\"2s\">a</p><p begin=\"2s\" dur=\"500ms\">b</p>",
    );
    assert_eq!(
        cues(&source),
        [
            (11000, 12000, "a".to_owned()),
            (12000, 12500, "b".to_owned())
        ]
    );
}

#[test]
fn frame_and_tick_forms_need_their_rates_declared() {
    let framed = document(
        "ttp:frameRate=\"25\"",
        "<p begin=\"00:00:01:12\" end=\"100f\">a</p>",
    );
    assert_eq!(cues(&framed), [(1480, 4000, "a".to_owned())]);
    let ticked = document(
        "ttp:tickRate=\"10000000\"",
        "<p begin=\"15000000t\" end=\"25000000t\">a</p>",
    );
    assert_eq!(cues(&ticked), [(1500, 2500, "a".to_owned())]);
    let multiplied = document(
        "ttp:frameRate=\"30\" ttp:frameRateMultiplier=\"1000 1001\"",
        "<p begin=\"30f\" end=\"00:00:02:00\">a</p>",
    );
    assert_eq!(cues(&multiplied), [(1001, 2000, "a".to_owned())]);
    for body in [
        "<p begin=\"00:00:01:12\" end=\"2s\">a</p>",
        "<p begin=\"10f\" end=\"2s\">a</p>",
        "<p begin=\"10t\" end=\"2s\">a</p>",
    ] {
        assert!(matches!(
            parse_ttml(&document("", body)).unwrap_err(),
            CaptionError::BadTtmlTime { .. }
        ));
    }
}

#[test]
fn a_fraction_of_a_frame_or_a_tick_counts_towards_the_time() {
    for (rates, begin, end, times) in [
        (
            "ttp:frameRate=\"30\" ttp:tickRate=\"10\"",
            "1.5f",
            "15.4t",
            (50, 1540),
        ),
        ("ttp:frameRate=\"25\"", "10.0f", "10.25f", (400, 410)),
        (
            "ttp:frameRate=\"30\" ttp:frameRateMultiplier=\"1000 1001\"",
            "29.5f",
            "30f",
            (984, 1001),
        ),
        ("ttp:tickRate=\"1\"", "0.4999t", "1.0005t", (500, 1001)),
    ] {
        let body = format!("<p begin=\"{begin}\" end=\"{end}\">a</p>");
        let read = cues(&document(rates, &body));
        assert_eq!(read, [(times.0, times.1, "a".to_owned())], "{begin} {end}");
    }
}

#[test]
fn paragraphs_without_timing_are_counted_and_skipped() {
    let source = document("", "<p>untimed</p><p begin=\"1s\" end=\"2s\">timed</p>");
    let captions = parse_ttml(&source).unwrap();
    assert_eq!(captions.cues.len(), 1);
    assert_eq!(count(&captions, Construct::UntimedBlock), 1);
}

#[test]
fn prefixed_roots_and_namespaced_elements_are_read() {
    let source = "<tt:tt xmlns:tt=\"http://www.w3.org/ns/ttml\"><tt:body><tt:div><tt:p begin=\"1s\" end=\"2s\">a<tt:br/>b</tt:p></tt:div></tt:body></tt:tt>";
    assert_eq!(cues(source), [(1000, 2000, "a\nb".to_owned())]);
}

#[test]
fn a_root_other_than_tt_is_refused() {
    assert_eq!(
        parse_ttml("<records><p begin=\"1s\"/></records>").unwrap_err(),
        CaptionError::NotTtml
    );
    assert_eq!(parse_ttml("").unwrap_err(), CaptionError::NotTtml);
}

const STYLING: &str = "xmlns:tts=\"http://www.w3.org/ns/ttml#styling\"";

#[test]
fn a_style_reset_ends_the_inherited_style() {
    for (name, on, off, tag) in [
        ("fontStyle", "italic", "normal", "i"),
        ("fontWeight", "bold", "normal", "b"),
        ("textDecoration", "underline", "none", "u"),
        ("textDecoration", "underline", "noUnderline", "u"),
    ] {
        let found = cues(&document(
            STYLING,
            &format!(
                "<p begin=\"0s\" end=\"1s\" tts:{name}=\"{on}\">a <span tts:{name}=\"{off}\">b</span> c</p>"
            ),
        ));
        assert_eq!(found[0].2, format!("<{tag}>a </{tag}>b<{tag}> c</{tag}>"));
    }
}

#[test]
fn a_reset_of_one_style_keeps_the_others_nested() {
    let found = cues(&document(
        STYLING,
        "<p begin=\"0s\" end=\"1s\" tts:fontStyle=\"italic\" tts:fontWeight=\"bold\">a<span tts:fontStyle=\"normal\">b</span></p>",
    ));
    assert_eq!(found[0].2, "<i><b>a</b></i><b>b</b>");
    let found = cues(&document(
        STYLING,
        "<p begin=\"0s\" end=\"1s\" tts:fontStyle=\"italic\"><span tts:fontStyle=\"normal\">b</span></p>",
    ));
    assert_eq!(found[0].2, "b");
}

#[test]
fn a_timed_span_keeps_its_text_and_is_counted() {
    let captions = parse_ttml(&document(
        "",
        "<p begin=\"0s\" end=\"4s\"><span begin=\"0s\" end=\"1s\">one</span> <span begin=\"2s\">two</span></p>",
    ))
    .unwrap();
    assert_eq!(text(&captions.cues[0].spans), "one two");
    assert_eq!(count(&captions, Construct::TimestampTag), 2);
}

#[test]
fn children_of_a_sequential_container_follow_one_another() {
    let found = cues(&document(
        "",
        "<div timeContainer=\"seq\"><p dur=\"1s\">one</p><p begin=\"1s\" dur=\"1s\">two</p><div dur=\"5s\"><p dur=\"2s\">three</p></div><div dur=\"1s\"/><p dur=\"1s\">four</p></div><p begin=\"0s\" end=\"1s\">five</p>",
    ));
    let times: Vec<(u64, u64)> = found.iter().map(|(start, end, _)| (*start, *end)).collect();
    assert_eq!(
        times,
        [
            (0, 1000),
            (2000, 3000),
            (3000, 5000),
            (9000, 10000),
            (0, 1000)
        ]
    );
}

#[test]
fn sequential_times_beyond_the_range_saturate_instead_of_wrapping() {
    let found = cues(&document(
        "",
        "<div timeContainer=\"seq\"><p dur=\"18000000000000000s\">a</p><p dur=\"18000000000000000s\">b</p></div>",
    ));
    let times: Vec<(u64, u64)> = found.iter().map(|(start, end, _)| (*start, *end)).collect();
    assert_eq!(
        times,
        [
            (0, 18_000_000_000_000_000_000),
            (18_000_000_000_000_000_000, u64::MAX)
        ]
    );
}

#[test]
fn a_frame_count_that_carries_the_time_past_the_largest_one_is_refused() {
    let at = |begin: &str| {
        parse_ttml(&document(
            "ttp:frameRate=\"1\"",
            &format!("<p begin=\"{begin}\" end=\"{begin}\">a</p>"),
        ))
    };
    let largest = 18_446_744_073_709_551_520;
    let cue = at("00:00:04:18446744073709549").unwrap().cues.remove(0);
    assert_eq!((cue.start, cue.end), (largest, largest));
    for begin in ["01:00:00:18446744073709549", "00:00:05:18446744073709549"] {
        let error = at(begin).unwrap_err();
        assert!(
            matches!(&error, CaptionError::BadTtmlTime { text } if text == begin),
            "{error}"
        );
    }
}

#[test]
fn only_xml_white_space_is_collapsed() {
    let body = "<p begin=\"1s\" end=\"2s\">\n \u{3000}\u{3000}東京\u{3000} 大阪\u{2003}\u{2003}a\t\r\n b\u{202f}!\u{3000}\n</p>";
    assert_eq!(
        cues(&document("", body)),
        [(
            1000,
            2000,
            "\u{3000}\u{3000}東京\u{3000} 大阪\u{2003}\u{2003}a b\u{202f}!\u{3000}".to_owned()
        )]
    );
}

#[test]
fn xml_space_is_inherited_and_a_nearer_default_collapses_again() {
    for (root, body, want) in [
        (
            "xml:space=\"preserve\"",
            "<p begin=\"1s\" end=\"2s\"> a  b <br/> c </p>",
            " a  b \n c ",
        ),
        (
            "",
            "<div xml:space=\"preserve\"><p begin=\"1s\" end=\"2s\"><span>a  </span></p></div>",
            "a  ",
        ),
        (
            "xml:space=\"preserve\"",
            "<p begin=\"1s\" end=\"2s\" xml:space=\"default\"> a  b </p>",
            "a b",
        ),
        (
            "",
            "<p begin=\"1s\" end=\"2s\">x  <span xml:space=\"preserve\">  y</span>  z </p>",
            "x   y z",
        ),
        (
            "xml:space=\"preserve\"",
            "<p begin=\"1s\" end=\"2s\">\n    Hello\n</p>",
            "Hello",
        ),
        (
            "xml:space=\"preserve\"",
            "<p begin=\"1s\" end=\"2s\">\n  Line  one\n  <br/>\n  <span>Line two</span>\n</p>",
            "Line one\nLine two",
        ),
    ] {
        let found = cues(&document(root, body));
        assert_eq!(found[0].2, want, "{root} {body}");
    }
}
