use super::*;

#[test]
fn delimiter_parses_one_character_or_the_tab_escape() {
    assert_eq!(parse_delimiter(";"), Some(b';'));
    assert_eq!(parse_delimiter(","), Some(b','));
    assert_eq!(parse_delimiter("|"), Some(b'|'));
    assert_eq!(parse_delimiter("\\t"), Some(b'\t'));
    assert_eq!(parse_delimiter("\t"), Some(b'\t'));
}

#[test]
fn delimiter_rejects_anything_that_is_not_a_single_byte() {
    for bad in ["", ";;", "tab", "\\n", "é"] {
        assert_eq!(parse_delimiter(bad), None, "{bad:?}");
    }
}

#[test]
fn a_dialect_conflict_reports_marker_tokens_and_keeps_its_cli_message() {
    let control = CsvOptions {
        comment: Some(b'\n'),
        ..Default::default()
    }
    .validate_dialect(b',')
    .unwrap_err();
    assert_eq!(control.kind(), "invalid-csv-dialect");
    assert_eq!(
        control.fields(),
        [
            ("reason", "control-character".to_owned()),
            ("marker", "comment".to_owned()),
        ]
    );
    assert_eq!(
        control.to_string(),
        "The comment character (--comment on the command line) cannot be a newline, carriage return, or control character."
    );

    let same = CsvOptions {
        quote: Some(b','),
        ..Default::default()
    }
    .validate_dialect(b',')
    .unwrap_err();
    assert_eq!(same.kind(), "invalid-csv-dialect");
    assert_eq!(
        same.fields(),
        [
            ("reason", "same-marker".to_owned()),
            ("marker", "delimiter".to_owned()),
            ("otherMarker", "quote".to_owned()),
        ]
    );
    assert_eq!(
        same.to_string(),
        "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',')."
    );
}

#[test]
fn only_default_record_boundaries_are_parallel_safe() {
    assert!(CsvOptions::default().has_default_record_boundaries());
    assert!(CsvOptions {
        quote: Some(b'"'),
        ..Default::default()
    }
    .has_default_record_boundaries());
    assert!(!CsvOptions {
        quote: Some(b'\''),
        ..Default::default()
    }
    .has_default_record_boundaries());
    assert!(!CsvOptions {
        escape: Some(b'\\'),
        ..Default::default()
    }
    .has_default_record_boundaries());
    assert!(!CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    }
    .has_default_record_boundaries());
}

#[test]
fn line_ending_parses_and_displays() {
    assert_eq!("lf".parse::<LineEnding>().unwrap(), LineEnding::Lf);
    assert_eq!("crlf".parse::<LineEnding>().unwrap(), LineEnding::Crlf);
    assert_eq!("LF".parse::<LineEnding>().unwrap(), LineEnding::Lf);
    assert_eq!("CRLF".parse::<LineEnding>().unwrap(), LineEnding::Crlf);
    assert!(matches!(
        "cr".parse::<LineEnding>(),
        Err(IqlebError::InvalidLineEnding { .. })
    ));
    assert_eq!(LineEnding::Lf.to_string(), "lf");
    assert_eq!(LineEnding::Crlf.to_string(), "crlf");
}

#[test]
fn output_delimiter_validation() {
    assert!(validate_output_delimiter(b',').is_ok());
    assert!(validate_output_delimiter(b'\t').is_ok());
    assert!(validate_output_delimiter(b'|').is_ok());
    assert!(validate_output_delimiter(b';').is_ok());

    for bad in [b'"', b'\r', b'\n', 0, 0x1f, 0x7f] {
        assert!(matches!(
            validate_output_delimiter(bad),
            Err(IqlebError::InvalidOutputDelimiter { .. })
        ));
    }

    assert_eq!(parse_output_delimiter(";").unwrap(), b';');
    assert_eq!(parse_output_delimiter("\\t").unwrap(), b'\t');
    assert!(matches!(
        parse_output_delimiter("\""),
        Err(IqlebError::InvalidOutputDelimiter { .. })
    ));
    assert!(matches!(
        parse_output_delimiter("multi"),
        Err(IqlebError::InvalidOutputDelimiter { .. })
    ));
}

#[test]
fn output_delimiter_length_and_forbidden_byte_have_distinct_messages() {
    let length = parse_output_delimiter(";;").unwrap_err().to_string();
    assert!(length.contains("single ASCII character"), "{length}");
    assert!(!length.contains("control characters"), "{length}");

    let non_ascii = parse_output_delimiter("¬").unwrap_err().to_string();
    assert!(non_ascii.contains("single ASCII character"), "{non_ascii}");

    let forbidden = parse_output_delimiter("\"").unwrap_err().to_string();
    assert!(forbidden.contains("control characters"), "{forbidden}");
    assert!(!forbidden.contains("single ASCII character"), "{forbidden}");
}
