use iqleb_core::subtitle::{parse_ass, CaptionError};

fn events(format: &str, body: &str) -> String {
    format!("[Events]\nFormat: {format}\n{body}\n")
}

#[test]
fn a_file_without_an_events_section_is_refused() {
    assert_eq!(
        parse_ass("[Script Info]\nTitle: x\n").unwrap_err(),
        CaptionError::NotAss
    );
    assert_eq!(parse_ass("").unwrap_err(), CaptionError::NotAss);
}

#[test]
fn malformed_format_lines_are_refused_with_their_line() {
    for (format, problem) in [
        ("Start, End", "it lacks Start, End or Text"),
        ("Start, End, Text, Style", "Text is not the last field"),
        ("Start, Start, End, Text", "it lists a field twice"),
        ("Start, , End, Text", "it has an empty field name"),
    ] {
        assert_eq!(
            parse_ass(&events(format, "")).unwrap_err(),
            CaptionError::BadFormat { line: 2, problem },
            "{format}"
        );
    }
}

#[test]
fn an_event_before_its_format_or_with_too_few_fields_is_refused() {
    assert_eq!(
        parse_ass("[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,x\n").unwrap_err(),
        CaptionError::EventBeforeFormat { line: 2 }
    );
    assert_eq!(
        parse_ass(&events(
            "Start, End, Text",
            "Dialogue: 0:00:01.00,0:00:02.00"
        ))
        .unwrap_err(),
        CaptionError::ShortEvent {
            line: 3,
            expected: 3
        }
    );
}

#[test]
fn a_bad_time_is_refused_with_its_line() {
    let error = parse_ass(&events(
        "Start, End, Text",
        "Dialogue: 0:00:61.00,0:00:62.00,x",
    ))
    .unwrap_err();
    assert!(matches!(error, CaptionError::BadTiming { line: 3, .. }));
}

#[test]
fn an_unclosed_brace_is_text() {
    let captions = parse_ass(&events(
        "Start, End, Text",
        "Dialogue: 0:00:01.00,0:00:02.00,a { b",
    ))
    .unwrap();
    assert_eq!(captions.cues[0].spans.len(), 1);
}
