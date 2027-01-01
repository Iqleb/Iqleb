use iqleb_core::subtitle::{parse_microdvd, parse_ttml, CaptionError};

const MAX_FRAME_DIGITS: usize = 10;
const MAX_FRAME_RATE: f64 = 1000.0;
const MAX_DECIMAL_DIGITS: usize = 18;
const MAX_DEPTH: usize = 128;
const MAX_ATTRIBUTES: usize = 256;
const MAX_NAME_BYTES: usize = 256;

fn frame_entry(digits: usize) -> String {
    format!("{{{}}}{{{}}}A\n", "1".repeat(digits), "2".repeat(digits))
}

fn declared(rate: &str) -> String {
    format!("{{1}}{{1}}{rate}\n{{1}}{{25}}A\n")
}

fn tt(body: &str) -> String {
    format!("<tt xmlns=\"http://www.w3.org/ns/ttml\">{body}</tt>")
}

fn timed(begin: &str) -> String {
    tt(&format!(
        "<body><div><p begin=\"{begin}\" end=\"99999s\">A</p></div></body>"
    ))
}

fn xml_detail(source: &str) -> String {
    match parse_ttml(source).unwrap_err() {
        CaptionError::Xml { detail } => detail,
        other => panic!("expected an XML refusal, got {other:?}"),
    }
}

#[test]
fn microdvd_frame_numbers_stop_at_their_digit_limit() {
    assert_eq!(
        parse_microdvd(&frame_entry(MAX_FRAME_DIGITS), Some(25.0))
            .unwrap()
            .cues
            .len(),
        1
    );
    for digits in [MAX_FRAME_DIGITS + 1, 8 * MAX_FRAME_DIGITS] {
        assert_eq!(
            parse_microdvd(&frame_entry(digits), Some(25.0)).unwrap_err(),
            CaptionError::BadMicroDvd { line: 1 },
            "{digits}"
        );
    }
}

#[test]
fn microdvd_frame_rates_stop_at_their_limit_in_the_file_and_in_the_option() {
    for source in [declared("1000"), declared("1000.000")] {
        assert_eq!(parse_microdvd(&source, None).unwrap().cues.len(), 1);
    }
    assert_eq!(
        parse_microdvd("{1}{25}A\n", Some(MAX_FRAME_RATE))
            .unwrap()
            .cues
            .len(),
        1
    );
    let refused = CaptionError::FrameRateRequired { writing: false };
    for rate in ["1000.001", "1001", "8000"] {
        assert_eq!(
            parse_microdvd(&declared(rate), None).unwrap_err(),
            refused.clone(),
            "{rate}"
        );
    }
    for rate in [MAX_FRAME_RATE + 0.001, 8.0 * MAX_FRAME_RATE] {
        assert_eq!(
            parse_microdvd("{1}{25}A\n", Some(rate)).unwrap_err(),
            refused,
            "{rate}"
        );
    }
}

#[test]
fn ttml_time_digits_stop_at_their_limit() {
    let digits = |count: usize| format!("{}1s", "0".repeat(count - 1));
    assert_eq!(
        parse_ttml(&timed(&digits(MAX_DECIMAL_DIGITS)))
            .unwrap()
            .cues
            .len(),
        1
    );
    for count in [MAX_DECIMAL_DIGITS + 1, 8 * MAX_DECIMAL_DIGITS] {
        assert!(
            matches!(
                parse_ttml(&timed(&digits(count))).unwrap_err(),
                CaptionError::BadTtmlTime { .. }
            ),
            "{count}"
        );
    }
}

#[test]
fn ttml_nesting_stops_at_its_depth_limit() {
    let nested = |depth: usize| {
        format!(
            "<tt xmlns=\"http://www.w3.org/ns/ttml\">{}{}</tt>",
            "<div>".repeat(depth - 1),
            "</div>".repeat(depth - 1)
        )
    };
    assert!(parse_ttml(&nested(MAX_DEPTH)).is_ok());
    for depth in [MAX_DEPTH + 1, 8 * MAX_DEPTH] {
        assert!(
            xml_detail(&nested(depth)).contains("nested deeper"),
            "{depth}"
        );
    }
}

#[test]
fn ttml_attributes_stop_at_their_limit() {
    let with = |count: usize| {
        let attributes: String = (0..count).map(|at| format!(" a{at}=\"1\"")).collect();
        format!("<tt xmlns=\"http://www.w3.org/ns/ttml\"{attributes}/>")
    };
    assert!(parse_ttml(&with(MAX_ATTRIBUTES - 2)).is_ok());
    assert!(parse_ttml(&with(MAX_ATTRIBUTES - 1)).is_ok());
    for count in [MAX_ATTRIBUTES, 8 * MAX_ATTRIBUTES] {
        assert!(xml_detail(&with(count)).contains("attributes"), "{count}");
    }
}

#[test]
fn ttml_element_names_stop_at_their_byte_limit() {
    let named = |size: usize| tt(&format!("<{0}></{0}>", "a".repeat(size)));
    assert!(parse_ttml(&named(MAX_NAME_BYTES)).is_ok());
    for size in [MAX_NAME_BYTES + 1, 8 * MAX_NAME_BYTES] {
        assert!(xml_detail(&named(size)).contains("element name"), "{size}");
    }
}
