use super::*;

fn dialect(
    delimiter: Option<&str>,
    quote: Option<&str>,
    escape: Option<&str>,
    comment: Option<&str>,
    no_header: bool,
    all_strings: bool,
) -> DialectArgs {
    DialectArgs {
        encoding: None,
        delimiter: delimiter.map(str::to_owned),
        quote: quote.map(str::to_owned),
        escape: escape.map(str::to_owned),
        comment: comment.map(str::to_owned),
        fixed_widths: None,
        no_header,
        all_strings,
    }
}

#[test]
fn dialect_accepts_the_same_spellings_as_the_cli() {
    let opts = dialect(Some(";"), Some("'"), Some("\\"), Some("#"), false, false)
        .into_options()
        .unwrap();
    assert_eq!(opts.delimiter, Some(b';'));
    assert_eq!(opts.quote, Some(b'\''));
    assert_eq!(opts.escape, Some(b'\\'));
    assert_eq!(opts.comment, Some(b'#'));
    assert!(opts.has_header);
    assert!(!opts.all_strings);

    for (given, delimiter) in [
        (Some("\\t"), Some(b'\t')),
        (Some(" "), Some(b' ')),
        (None, None),
        (Some(""), None),
    ] {
        let opts = dialect(given, None, None, None, false, false)
            .into_options()
            .unwrap();
        assert_eq!(opts.delimiter, delimiter, "{given:?}");
    }

    let opts = dialect(None, None, None, None, true, true)
        .into_options()
        .unwrap();
    assert!(!opts.has_header, "no_header clears has_header");
    assert!(opts.all_strings);
}

#[test]
fn a_rejected_delimiter_names_what_was_given() {
    let err = dialect(Some("ab"), None, None, None, false, false)
        .into_options()
        .unwrap_err();
    assert_eq!(err.kind, "invalid-delimiter");
    assert_eq!(err.fields.get("given").map(String::as_str), Some("ab"));
    assert!(err.message.contains("'ab'"));

    let marker = dialect(None, Some("ab"), None, None, false, false)
        .into_options()
        .unwrap_err();
    assert_eq!(marker.kind, "invalid-dialect-marker");
    assert_eq!(
        marker.fields.get("option").map(String::as_str),
        Some("quote")
    );
}

fn image(
    quality: Option<u8>,
    lossless: bool,
    strip_metadata: bool,
    png_preset: Option<&str>,
) -> ImageArgs {
    ImageArgs {
        quality,
        lossless,
        strip_metadata,
        png_preset: png_preset.map(str::to_owned),
        svg_size: None,
    }
}

#[test]
fn svg_size_resolves_and_a_bad_size_is_refused() {
    let with = |raw: &str| ImageArgs {
        svg_size: Some(raw.to_owned()),
        ..image(None, false, false, None)
    };
    assert_eq!(
        with("2x").into_options().unwrap().svg_size(),
        Some(iqleb_core::SvgSize::Scale { milli: 2000 })
    );
    assert_eq!(
        with("800w").into_options().unwrap().svg_size(),
        Some(iqleb_core::SvgSize::Width(800))
    );
    assert_eq!(with("").into_options().unwrap().svg_size(), None);
    assert!(with("0x").into_options().is_err());
}

#[test]
fn a_picture_size_nobody_can_read_is_refused_by_its_own_kind() {
    let error = ImageArgs {
        svg_size: Some("huge".into()),
        ..image(None, false, false, None)
    }
    .into_options()
    .unwrap_err();

    assert_eq!(error.kind, "invalid-svg-size");
    assert_eq!(error.fields["given"], "huge");
}

#[test]
fn image_args_resolve_to_engine_options() {
    let opts = image(Some(42), true, true, Some("fast"))
        .into_options()
        .unwrap();
    assert_eq!(opts.quality(), 42);
    assert!(opts.lossless());
    assert!(opts.strip_metadata());
    assert_eq!(opts.png_preset(), Some(iqleb_core::PngPreset::Fast));

    let opts = image(Some(42), false, true, None).into_options().unwrap();
    assert_eq!(opts.quality(), 42);
    assert!(!opts.lossless());
    assert!(opts.strip_metadata());
    assert_eq!(opts.png_preset(), None);

    let opts = image(None, false, false, Some("")).into_options().unwrap();
    assert_eq!(opts.png_preset(), None);
}

#[test]
fn the_default_image_args_are_the_engines_defaults() {
    assert_eq!(
        ImageArgs::default().into_options().unwrap(),
        ImageOptions::default()
    );
    let partial: ImageArgs = serde_json::from_str("{}").unwrap();
    assert_eq!(partial.into_options().unwrap(), ImageOptions::default());
}

#[test]
fn an_out_of_range_quality_is_rejected_with_the_value_named() {
    for bad in [0u8, 101, 255] {
        let err = image(Some(bad), false, false, None)
            .into_options()
            .unwrap_err();
        assert_eq!(err.kind, "invalid-image-quality");
        assert_eq!(
            err.fields.get("given").map(String::as_str),
            Some(bad.to_string().as_str())
        );
        assert!(err.message.contains("between 1 and 100"), "{}", err.message);
    }
    for good in [1u8, 100] {
        assert_eq!(
            image(Some(good), false, false, None)
                .into_options()
                .unwrap()
                .quality(),
            good
        );
    }
}

#[test]
fn an_invalid_png_preset_is_rejected_with_the_value_named() {
    let err = image(None, false, false, Some("turbo"))
        .into_options()
        .unwrap_err();
    assert_eq!(err.kind, "invalid-png-preset");
    assert_eq!(err.fields.get("given").map(String::as_str), Some("turbo"));
    assert!(
        err.message.contains("default, fast, best"),
        "{}",
        err.message
    );
}

#[test]
fn image_args_deserialize_from_what_the_webview_sends() {
    let full: ImageArgs = serde_json::from_str(
        r#"{"quality":30,"lossless":true,"stripMetadata":true,"pngPreset":"best"}"#,
    )
    .unwrap();
    let opts = full.into_options().unwrap();
    assert_eq!(opts.quality(), 30);
    assert!(opts.lossless());
    assert!(opts.strip_metadata());
    assert_eq!(opts.png_preset(), Some(iqleb_core::PngPreset::Best));
}

#[test]
fn dialect_deserializes_from_what_the_webview_sends() {
    let full: DialectArgs =
        serde_json::from_str(
            "{\"delimiter\":\";\",\"quote\":\"'\",\"escape\":\"\\\\\",\"comment\":\"#\",\"noHeader\":true,\"allStrings\":true}",
        )
        .unwrap();
    let opts = full.into_options().unwrap();
    assert_eq!(opts.delimiter, Some(b';'));
    assert_eq!(opts.quote, Some(b'\''));
    assert_eq!(opts.escape, Some(b'\\'));
    assert_eq!(opts.comment, Some(b'#'));
    assert!(!opts.has_header);
    assert!(opts.all_strings);

    let empty: DialectArgs = serde_json::from_str("{}").unwrap();
    assert_eq!(
        empty.into_options().unwrap(),
        CsvOptions {
            detect_delimiter: true,
            detect_encoding: true,
            ..CsvOptions::default()
        }
    );
}

#[test]
fn a_non_ascii_marker_is_rejected_as_not_a_single_ascii_character() {
    for (args, kind, option) in [
        (
            dialect(Some("¬"), None, None, None, false, false),
            "invalid-delimiter",
            "delimiter",
        ),
        (
            dialect(None, Some("þ"), None, None, false, false),
            "invalid-dialect-marker",
            "quote",
        ),
        (
            dialect(None, None, Some("¬"), None, false, false),
            "invalid-dialect-marker",
            "escape",
        ),
        (
            dialect(None, None, None, Some("þ"), false, false),
            "invalid-dialect-marker",
            "comment",
        ),
    ] {
        let err = args.into_options().unwrap_err();
        assert_eq!(err.kind, kind);
        assert!(
            err.message
                .contains(&format!("The {option} must be a single ASCII character")),
            "{}",
            err.message
        );
    }
}

#[test]
fn parse_sheet_tags_webview_names_as_names() {
    assert_eq!(
        parse_sheet(Some("all".to_string())),
        Some(SheetSelector::Name("all".to_string()))
    );
    assert_eq!(
        parse_sheet(Some("123".to_string())),
        Some(SheetSelector::Name("123".to_string()))
    );
    assert_eq!(
        parse_sheet(Some("Sheet1".to_string())),
        Some(SheetSelector::Name("Sheet1".to_string()))
    );
    assert_eq!(parse_sheet(None), None);
}

#[test]
fn plain_text_uses_its_explicit_document_output_token() {
    assert_eq!(
        parse_output_format("plain-text").unwrap(),
        OutputFormat::PlainText
    );
    assert!(parse_output_format("txt").is_err());
}

#[test]
fn tsv_uses_its_output_extension_as_the_webview_token() {
    assert_eq!(parse_output_format("tsv").unwrap(), OutputFormat::Tsv);
}

#[test]
fn delimited_text_uses_its_explicit_tabular_output_token() {
    assert_eq!(
        parse_output_format("delimited-text").unwrap(),
        OutputFormat::DelimitedText
    );
}

#[test]
fn delimited_output_args_resolve_to_engine_options() {
    let args = DelimitedOutputArgs {
        delimiter: Some(";".to_string()),
        header: Some(false),
        line_ending: Some("crlf".to_string()),
    };
    let opts = args.into_options().unwrap();
    assert_eq!(opts.delimiter, Some(b';'));
    assert!(!opts.header);
    assert_eq!(opts.line_ending, iqleb_core::LineEnding::Crlf);

    let tab_args = DelimitedOutputArgs {
        delimiter: Some("\\t".to_string()),
        header: Some(true),
        line_ending: Some("lf".to_string()),
    };
    let tab_opts = tab_args.into_options().unwrap();
    assert_eq!(tab_opts.delimiter, Some(b'\t'));
    assert!(tab_opts.header);
    assert_eq!(tab_opts.line_ending, iqleb_core::LineEnding::Lf);
}

#[test]
fn default_delimited_output_args_resolve_to_engine_defaults() {
    let empty: DelimitedOutputArgs = serde_json::from_str("{}").unwrap();
    let opts = empty.into_options().unwrap();
    assert_eq!(opts, iqleb_core::DelimitedOutputOptions::default());
}

#[test]
fn delimited_output_args_reject_invalid_delimiter() {
    let bad_multi = DelimitedOutputArgs {
        delimiter: Some(";;".to_string()),
        header: None,
        line_ending: None,
    };
    let err = bad_multi.into_options().unwrap_err();
    assert_eq!(err.kind, "invalid-output-delimiter");
    assert!(
        err.message.contains("single ASCII character"),
        "{}",
        err.message
    );

    let bad_quote = DelimitedOutputArgs {
        delimiter: Some("\"".to_string()),
        header: None,
        line_ending: None,
    };
    let err = bad_quote.into_options().unwrap_err();
    assert_eq!(err.kind, "invalid-output-delimiter");
    assert!(
        err.message.contains("control characters"),
        "{}",
        err.message
    );
    assert!(
        !err.message.contains("single ASCII character"),
        "{}",
        err.message
    );
}

#[test]
fn delimited_output_args_reject_invalid_line_ending() {
    let bad = DelimitedOutputArgs {
        delimiter: None,
        header: None,
        line_ending: Some("invalid".to_string()),
    };
    let err = bad.into_options().unwrap_err();
    assert_eq!(err.kind, "invalid-line-ending");
}

#[test]
fn dialect_carries_a_declared_input_encoding() {
    let encoded = |encoding: &str| DialectArgs {
        encoding: Some(encoding.to_owned()),
        ..DialectArgs::default()
    };
    assert_eq!(
        encoded("windows-1252").into_options().unwrap().encoding,
        Some(InputEncoding::Windows1252)
    );
    assert_eq!(
        encoded("utf-16le").into_options().unwrap().encoding,
        Some(InputEncoding::Utf16Le)
    );
    assert_eq!(encoded("").into_options().unwrap().encoding, None);
    assert!(encoded("latin-1").into_options().is_err());
}

#[test]
fn the_text_encoding_list_offers_every_encoding_the_engine_reads() {
    let state = include_str!("../../../../src/state.ts");
    let list = state
        .split_once("export const INPUT_ENCODINGS = [")
        .and_then(|(_, rest)| rest.split_once("];"))
        .expect("the list")
        .0;
    let tags: Vec<&str> = InputEncoding::TOKENS
        .into_iter()
        .chain(iqleb_core::CodePage::ALL.map(iqleb_core::CodePage::tag))
        .collect();
    for tag in &tags {
        let label = InputEncoding::parse(tag).expect("encoding");
        let row = format!("{{ value: \"{tag}\", label: \"{label}\" }}");
        assert!(list.contains(&row), "{row}");
    }
    assert_eq!(list.matches("value:").count(), tags.len());
}
