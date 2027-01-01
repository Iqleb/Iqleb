use iqleb_core::subtitle::{
    parse_ass, CaptionError, MAX_CUES, MAX_FORMAT_FIELDS, MAX_OVERRIDE_BLOCK_BYTES, MAX_SECTIONS,
    MAX_STYLES,
};

const DIALOGUE: &str = "Dialogue: 0:00:01.00,0:00:02.00,A\n";

fn events(format: &str, body: &str) -> String {
    format!("[Events]\nFormat: {format}\n{body}")
}

fn sections(count: usize) -> String {
    "[A]\n".repeat(count - 1) + "[Events]\n"
}

fn styles(count: usize) -> String {
    "[V4+ Styles]\n".to_owned() + &"Style: a\n".repeat(count) + "[Events]\n"
}

fn format_with(fields: usize) -> String {
    let middle = (0..fields - 3).map(|at| format!("F{at}, "));
    "Start, End, ".to_owned() + &middle.collect::<String>() + "Text"
}

fn dialogue_with(fields: usize) -> String {
    format!(
        "Dialogue: 0:00:01.00,0:00:02.00,{}A\n",
        "x,".repeat(fields - 3)
    )
}

fn with_override(size: usize) -> String {
    events(
        "Start, End, Text",
        &format!(
            "Dialogue: 0:00:01.00,0:00:02.00,{{{}}}a\n",
            "x".repeat(size)
        ),
    )
}

#[test]
fn sections_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    assert!(parse_ass(&sections(MAX_SECTIONS)).is_ok());
    for count in [MAX_SECTIONS + 1, 8 * MAX_SECTIONS] {
        assert_eq!(
            parse_ass(&sections(count)).unwrap_err(),
            CaptionError::TooManySections {
                limit: MAX_SECTIONS
            },
            "{count}"
        );
    }
}

#[test]
fn styles_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    assert!(parse_ass(&styles(MAX_STYLES)).is_ok());
    for count in [MAX_STYLES + 1, 8 * MAX_STYLES] {
        assert_eq!(
            parse_ass(&styles(count)).unwrap_err(),
            CaptionError::TooManyStyles { limit: MAX_STYLES },
            "{count}"
        );
    }
}

#[test]
fn format_fields_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    let at_limit = events(
        &format_with(MAX_FORMAT_FIELDS),
        &dialogue_with(MAX_FORMAT_FIELDS),
    );
    assert_eq!(parse_ass(&at_limit).unwrap().cues.len(), 1);
    for count in [MAX_FORMAT_FIELDS + 1, 8 * MAX_FORMAT_FIELDS] {
        assert_eq!(
            parse_ass(&events(&format_with(count), "")).unwrap_err(),
            CaptionError::BadFormat {
                line: 2,
                problem: "it lists too many fields"
            },
            "{count}"
        );
    }
}

#[test]
fn override_blocks_at_the_limit_are_read_and_beyond_it_refused_at_n_plus_one_and_eight_n() {
    assert_eq!(
        parse_ass(&with_override(MAX_OVERRIDE_BLOCK_BYTES))
            .unwrap()
            .cues
            .len(),
        1
    );
    for size in [MAX_OVERRIDE_BLOCK_BYTES + 1, 8 * MAX_OVERRIDE_BLOCK_BYTES] {
        assert_eq!(
            parse_ass(&with_override(size)).unwrap_err(),
            CaptionError::OverrideTooLong {
                line: 3,
                limit: MAX_OVERRIDE_BLOCK_BYTES
            },
            "{size}"
        );
    }
}

#[test]
fn events_at_the_limit_are_read_and_beyond_it_refused_before_reading_further() {
    let format = "Start, End, Text";
    assert_eq!(
        parse_ass(&events(format, &DIALOGUE.repeat(MAX_CUES)))
            .unwrap()
            .cues
            .len(),
        MAX_CUES
    );
    let mut over = DIALOGUE.repeat(MAX_CUES + 1);
    over.push_str("Dialogue: not a time,x,A\n");
    over.push_str(&DIALOGUE.repeat(7 * MAX_CUES));
    assert_eq!(
        parse_ass(&events(format, &over)).unwrap_err(),
        CaptionError::TooManyCues { limit: MAX_CUES }
    );
}
