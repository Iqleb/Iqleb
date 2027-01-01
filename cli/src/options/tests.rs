use super::*;
use iqleb_core::PngPreset;

#[test]
fn csv_options_threads_flags_into_the_struct() {
    let options =
        csv_options(None, None, None, None, true, true, None).expect("no markers to parse");
    assert_eq!(
        options,
        CsvOptions {
            encoding: None,
            delimiter: None,
            quote: None,
            escape: None,
            comment: None,
            has_header: false,
            all_strings: true,
            detect_delimiter: true,
            detect_encoding: true,
            ..Default::default()
        }
    );

    let options = csv_options(
        Some(";".to_string()),
        Some("'".to_string()),
        Some("\\".to_string()),
        Some("#".to_string()),
        false,
        false,
        Some(CliInputEncoding::Windows1252),
    )
    .expect("valid dialect");
    assert_eq!(
        options.encoding,
        Some(iqleb_core::InputEncoding::Windows1252)
    );
    assert_eq!(options.delimiter, Some(b';'));
    assert_eq!(options.quote, Some(b'\''));
    assert_eq!(options.escape, Some(b'\\'));
    assert_eq!(options.comment, Some(b'#'));
    assert!(options.has_header);
    assert!(!options.all_strings);
}

#[test]
fn csv_options_reject_long_and_non_ascii_markers_with_their_flag_names() {
    for marker in ["ab", "¬", "þ"] {
        for (index, flag) in ["--delimiter", "--quote", "--escape", "--comment"]
            .into_iter()
            .enumerate()
        {
            let given = |at: usize| (at == index).then(|| marker.to_owned());
            let error = csv_options(given(0), given(1), given(2), given(3), false, false, None)
                .expect_err("not a single one-byte marker");
            assert!(error.contains(&format!("{flag} must be a single ASCII character")));
            assert!(marker != "ab" || error.contains("'ab'"));
        }
    }
}

#[test]
fn output_delimiter_length_error_differs_from_the_forbidden_byte_error() {
    let length = delimited_output_options(Some(";;".to_string()), false, None).unwrap_err();
    assert!(length.contains("single ASCII character"), "{length}");

    let forbidden = delimited_output_options(Some("\"".to_string()), false, None).unwrap_err();
    assert!(forbidden.contains("control characters"), "{forbidden}");
    assert!(!forbidden.contains("single ASCII character"), "{forbidden}");
}

#[test]
fn image_options_threads_lossless_and_strip_metadata() {
    let options = image_options(50, true, false, None, None).expect("in range");
    assert_eq!(options.quality(), 50);
    assert!(options.lossless());
    assert!(!options.strip_metadata());
    assert_eq!(options.png_preset(), None);

    let options = image_options(50, false, true, Some("fast".to_string()), None).expect("in range");
    assert!(!options.lossless());
    assert!(options.strip_metadata());
    assert_eq!(options.png_preset(), Some(PngPreset::Fast));
}

#[test]
fn image_options_rejects_out_of_range_quality_with_the_cli_message() {
    let bad = MIN_IMAGE_QUALITY - 1;
    let error = image_options(bad, false, false, None, None).expect_err("below the minimum");
    assert!(error.contains(&format!(
        "between {MIN_IMAGE_QUALITY} and {MAX_IMAGE_QUALITY}"
    )));
    assert!(error.contains(&format!("got {bad}")));
}

#[test]
fn image_options_parses_max_size_units() {
    let bytes = |raw: &str| {
        image_options(90, false, false, None, Some(raw.to_string()))
            .map(|options| options.max_bytes())
    };
    assert_eq!(bytes("2000000"), Ok(Some(2_000_000)));
    assert_eq!(bytes("2MB"), Ok(Some(2_000_000)));
    assert_eq!(bytes("2 mib"), Ok(Some(2_097_152)));
    assert_eq!(bytes("500KB"), Ok(Some(500_000)));
    for bad in ["", "MB", "1.5MB", "-1", "2TB", "99999999999999999999GB"] {
        assert!(bytes(bad).unwrap_err().contains("--max-size"), "{bad}");
    }
    assert!(bytes("0").unwrap_err().contains("at least 1 byte"));
}

#[test]
fn image_options_rejects_invalid_png_preset_with_the_cli_message() {
    let error = image_options(90, false, false, Some("turbo".to_string()), None)
        .expect_err("invalid preset");
    assert!(error.contains("--png-preset must be one of: default, fast, best (got 'turbo')."));
}

#[test]
fn delimited_output_options_threads_flags() {
    let options = delimited_output_options(None, false, None).unwrap();
    assert_eq!(
        options,
        DelimitedOutputOptions {
            delimiter: None,
            header: true,
            line_ending: LineEnding::Lf,
        }
    );

    let options =
        delimited_output_options(Some(";".to_string()), true, Some(CliLineEnding::Crlf)).unwrap();
    assert_eq!(
        options,
        DelimitedOutputOptions {
            delimiter: Some(b';'),
            header: false,
            line_ending: LineEnding::Crlf,
        }
    );

    let err = delimited_output_options(Some("\"".to_string()), false, None).unwrap_err();
    assert!(err.contains("invalid"));
}
