use crate::common::{run_in, stderr_of, write_file};
use std::path::Path;

const SELECTOR_REFUSAL: &str = "'data.csv' is CSV — a --sheet, --table or --page selector only applies to spreadsheet workbooks (.xlsx, .xlsm, .xltx, .xltm, .xlam, .xls, .xlsb, .ods), SQLite databases (.db, .sqlite, .sqlite3, as '--table all'), iCalendar files (.ics, .ical, .icalendar, as '--table all'), SAS transport files (.xpt, as '--table all'), XML files (.xml, as '--table all'), GPX and GeoPackage files (.gpx, .gpkg, as '--table all'), mailboxes (.mbox, as '--message all'), PDF tables (.pdf, as '--table all', written to CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow or ODS), image files (.png, .jpg, .jpeg, .jfif, .bmp, .tif, .tiff, .webp, .gif, .tga, .pbm, .pgm, .ppm, .pnm, .pam, .qoi, .ico, .icns, .svg, .psd, .psb, .dng, .cr2, .cr3, .nef, .nrw, .pef, .srw, as '--page all') and presentation files (.pptx, .ppsx, .potx, .pptm, .ppsm, .potm, .odp, .fodp, as '--page all', converted to PNG or JPG) and font collections (.ttc, .otc, as '--page all').";
const MARKER_ASCII: &str = "must be a single ASCII character (or '\\t' for tab), got";
const MAX_SIZE_SUFFIX: &str = "--max-size must be a whole number of bytes with an optional KB, MB, GB, KiB, MiB or GiB suffix (got";

fn outcome(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = run_in(dir, args);
    let stderr = stderr_of(&output);
    let first = stderr.lines().next().unwrap_or_default().to_string();
    (output.status.code(), first)
}

fn rejected_value(flag: &str, value: &str, detail: &str) -> String {
    format!("error: invalid value '{value}' for '{flag}': {detail}")
}

fn rejected_choice(flag: &str, value: &str) -> String {
    format!("error: invalid value '{value}' for '{flag}'")
}

fn quality(value: &str) -> String {
    rejected_value(
        "--quality <QUALITY>",
        value,
        &format!("--quality must be between 1 and 100 (got {value})."),
    )
}

fn row_group(value: &str) -> String {
    rejected_value(
        "--row-group-size <ROW_GROUP_SIZE>",
        value,
        &format!("--row-group-size must be between 1,024 and 10,000,000 (got {value})."),
    )
}

fn marker_case(flag: &str, placeholder: &str, value: &str) -> (Vec<String>, String) {
    (
        vec![flag.to_string(), value.to_string()],
        rejected_value(
            &format!("{flag} <{placeholder}>"),
            value,
            &format!("{flag} {MARKER_ASCII} '{value}'"),
        ),
    )
}

#[test]
fn values_the_parser_rejects_by_itself_are_usage_errors() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let mut cases: Vec<(Vec<String>, String)> = vec![
        (vec!["--quality".into(), "0".into()], quality("0")),
        (vec!["--quality".into(), "101".into()], quality("101")),
        (
            vec!["--quality".into(), "abc".into()],
            rejected_value(
                "--quality <QUALITY>",
                "abc",
                "--quality must be a whole number from 1 to 100 (got 'abc').",
            ),
        ),
        (vec!["--row-group-size".into(), "10".into()], row_group("10")),
        (vec!["--row-group-size".into(), "0".into()], row_group("0")),
        (
            vec!["--row-group-size".into(), "99999999".into()],
            row_group("99999999"),
        ),
        (
            vec!["--row-group-size".into(), "abc".into()],
            rejected_value(
                "--row-group-size <ROW_GROUP_SIZE>",
                "abc",
                "--row-group-size must be a whole number from 1,024 to 10,000,000 (got 'abc').",
            ),
        ),
        (
            vec!["--jobs".into(), "0".into()],
            rejected_value(
                "--jobs <JOBS>",
                "0",
                "--jobs must be a whole number of at least 1 (got '0').",
            ),
        ),
        (
            vec!["--jobs".into(), "abc".into()],
            rejected_value(
                "--jobs <JOBS>",
                "abc",
                "--jobs must be a whole number of at least 1 (got 'abc').",
            ),
        ),
        (
            vec!["--codec".into(), "bogus".into()],
            rejected_value(
                "--codec <CODEC>",
                "bogus",
                "Compression codec 'bogus' isn't recognized. Choose snappy, zstd, zstd:<level>, gzip, lz4 or none.",
            ),
        ),
        (
            vec!["--codec".into(), "zstd:23".into()],
            rejected_value(
                "--codec <CODEC>",
                "zstd:23",
                "zstd compression level must be between 1 and 22 (got '23').",
            ),
        ),
        (
            vec!["--png-preset".into(), "bogus".into()],
            rejected_value(
                "--png-preset <PNG_PRESET>",
                "bogus",
                "--png-preset must be one of: default, fast, best (got 'bogus').",
            ),
        ),
        (
            vec!["--max-size".into(), "abc".into()],
            rejected_value(
                "--max-size <SIZE>",
                "abc",
                &format!("{MAX_SIZE_SUFFIX} 'abc')."),
            ),
        ),
        (
            vec!["--max-size".into(), "0".into()],
            rejected_value("--max-size <SIZE>", "0", "--max-size must be at least 1 byte."),
        ),
        (
            vec!["--from".into(), "bogus".into()],
            format!(
                "error: invalid value 'bogus' for '--from <FROM>': --from 'bogus' isn't a known input format. Use one of: {}, html-tables.",
                iqleb_core::INPUT_EXTENSIONS.join(", ")
            ),
        ),
        (
            vec!["--output-delimiter".into(), "ab".into()],
            rejected_value(
                "--output-delimiter <OUTPUT_DELIMITER>",
                "ab",
                "The output delimiter 'ab' (--output-delimiter on the command line) is invalid — it must be a single ASCII character (or '\\t' for tab).",
            ),
        ),
        (
            vec!["--output-delimiter".into(), "\"".into()],
            rejected_value(
                "--output-delimiter <OUTPUT_DELIMITER>",
                "\"",
                "The output delimiter '\"' (--output-delimiter on the command line) is invalid — delimiters cannot be quotes, newlines, carriage returns, or control characters.",
            ),
        ),
        (
            vec!["--input-encoding".into(), "bogus".into()],
            rejected_choice("--input-encoding <INPUT_ENCODING>", "bogus"),
        ),
        (
            vec!["--line-ending".into(), "bogus".into()],
            rejected_choice("--line-ending <LINE_ENDING>", "bogus"),
        ),
        (
            vec!["--output-compression".into(), "bogus".into()],
            rejected_choice("--output-compression <OUTPUT_COMPRESSION>", "bogus"),
        ),
        (
            vec!["--page-size".into(), "bogus".into()],
            rejected_choice("--page-size <PAGE_SIZE>", "bogus"),
        ),
        (
            vec!["--margin".into(), "99999".into()],
            rejected_value(
                "--margin <MM>",
                "99999",
                "--margin must be between 0 and 50 (got 99999).",
            ),
        ),
        (
            vec!["--to".into(), "bogus".into()],
            rejected_choice("--to <TO>", "bogus"),
        ),
    ];
    for (flag, placeholder) in [
        ("--delimiter", "DELIMITER"),
        ("--quote", "QUOTE"),
        ("--escape", "ESCAPE"),
        ("--comment", "COMMENT"),
    ] {
        for value in ["ab", "é"] {
            cases.push(marker_case(flag, placeholder, value));
        }
    }
    for (flags, expected) in cases {
        let mut args = vec!["convert", "data.csv", "-o", "out.parquet"];
        args.extend(flags.iter().map(String::as_str));
        let (code, first) = outcome(dir.path(), &args);
        assert_eq!(
            (code, first.as_str()),
            (Some(2), expected.as_str()),
            "{flags:?}"
        );
        assert!(!dir.path().join("out.parquet").exists(), "{flags:?}");
    }
}

#[test]
fn integers_outside_a_range_name_the_documented_range() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let margin = |value: &str| {
        rejected_value(
            "--margin <MM>",
            value,
            &format!("--margin must be between 0 and 50 (got {value})."),
        )
    };
    let jobs = |value: &str| {
        rejected_value(
            "--jobs <JOBS>",
            value,
            &format!("--jobs must be a whole number of at least 1 (got '{value}')."),
        )
    };
    let huge = "340282366920938463463374607431768211456";
    let tiny = "-340282366920938463463374607431768211457";
    let cases: Vec<(&str, &str, String)> = vec![
        ("--quality", "256", quality("256")),
        ("--quality", "300", quality("300")),
        ("--quality", "99999999999", quality("99999999999")),
        ("--quality", "-5", quality("-5")),
        ("--quality", "-1", quality("-1")),
        (
            "--quality",
            "0101",
            rejected_value(
                "--quality <QUALITY>",
                "0101",
                "--quality must be between 1 and 100 (got 101).",
            ),
        ),
        (
            "--quality",
            "18446744073709551616",
            quality("18446744073709551616"),
        ),
        ("--quality", huge, quality(huge)),
        ("--quality", tiny, quality(tiny)),
        ("--row-group-size", "1023", row_group("1023")),
        ("--row-group-size", "10000001", row_group("10000001")),
        ("--row-group-size", "-5", row_group("-5")),
        (
            "--row-group-size",
            "18446744073709551616",
            row_group("18446744073709551616"),
        ),
        (
            "--margin",
            "18446744073709551616",
            margin("18446744073709551616"),
        ),
        ("--margin", huge, margin(huge)),
        ("--margin", "51", margin("51")),
        ("--margin", "-5", margin("-5")),
        ("--jobs", "-5", jobs("-5")),
        ("--jobs", "-0", jobs("-0")),
        ("--jobs", "-", jobs("-")),
        ("--jobs", "-5x", jobs("-5x")),
    ];
    for (flag, value, expected) in cases {
        let option = format!("{flag}={value}");
        let mut args = vec!["convert", "data.csv", "-o", "out.parquet", option.as_str()];
        if flag == "--margin" {
            args.extend(["--to", "pdf"]);
        }
        let (code, first) = outcome(dir.path(), &args);
        assert_eq!(
            (code, first.as_str()),
            (Some(2), expected.as_str()),
            "{option}"
        );
        assert!(!dir.path().join("out.parquet").exists(), "{option}");
    }
}

#[test]
fn inspect_rejects_the_same_values_as_usage_errors() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    for (flag, placeholder) in [
        ("--delimiter", "DELIMITER"),
        ("--quote", "QUOTE"),
        ("--escape", "ESCAPE"),
        ("--comment", "COMMENT"),
    ] {
        let (flags, expected) = marker_case(flag, placeholder, "ab");
        let mut args = vec!["inspect", "data.csv"];
        args.extend(flags.iter().map(String::as_str));
        let (code, first) = outcome(dir.path(), &args);
        assert_eq!(
            (code, first.as_str()),
            (Some(2), expected.as_str()),
            "{flag}"
        );
    }
}

#[test]
fn values_that_depend_on_the_input_or_target_are_conversion_refusals() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let cases: [(&[&str], &str); 12] = [
        (
            &["--to", "csv", "--row-group-size", "5000"],
            "--row-group-size only applies to Parquet output, not CSV.",
        ),
        (
            &["--to", "csv", "--codec", "zstd:3"],
            "--codec only applies to Parquet output, not CSV.",
        ),
        (
            &["--to", "csv", "--output-delimiter", ";"],
            "The output delimiter (--output-delimiter on the command line) cannot be configured for CSV; use 'delimited-text' for custom delimiters.",
        ),
        (
            &["--to", "csv", "--page-size", "a4"],
            "--page-size and --margin only apply to PDF output; pass --to pdf, or -o with a .pdf name.",
        ),
        (
            &["--to", "parquet", "--output-compression", "gzip"],
            "--output-compression gzip only applies to tabular text outputs (CSV, TSV, PSV, delimited text, JSON, JSONL), not PARQUET.",
        ),
        (
            &["--to", "parquet", "--sheet", "nope"],
            SELECTOR_REFUSAL,
        ),
        (
            &["--to", "parquet", "--sheet", "1"],
            SELECTOR_REFUSAL,
        ),
        (
            &["--to", "parquet", "--page", "nope"],
            SELECTOR_REFUSAL,
        ),
        (
            &["--to", "parquet", "--from", "csv"],
            "--from only applies when reading from stdin ('-').",
        ),
        (
            &["--to", "BMP"],
            "Converting CSV to BMP isn't supported — CSV is tabular data, and BMP is image data. Iqleb has no converter between these two formats.",
        ),
        (
            &["--to", "json", "--delimiter", ",", "--quote", ","],
            "The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',').",
        ),
        (
            &["--to", "json", "--delimiter", "\u{1}"],
            "The delimiter character (--delimiter on the command line) cannot be a newline, carriage return, or control character.",
        ),
    ];
    for (flags, expected) in cases {
        let mut args = vec!["convert", "data.csv", "-o", "out.bin"];
        args.extend(flags);
        let (code, first) = outcome(dir.path(), &args);
        assert_eq!((code, first.as_str()), (Some(1), expected), "{flags:?}");
    }
}

#[test]
fn valid_values_are_still_accepted() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    for flags in [
        &["--jobs", "1"][..],
        &["--row-group-size", "1024"],
        &["--row-group-size", "10000000"],
        &["--codec", "zstd:22"],
    ] {
        let mut args = vec![
            "convert",
            "data.csv",
            "--to",
            "parquet",
            "-o",
            "out.parquet",
            "--overwrite",
        ];
        args.extend(flags);
        let (code, first) = outcome(dir.path(), &args);
        assert_eq!((code, first.as_str()), (Some(0), ""), "{flags:?}");
    }
}

#[test]
fn an_empty_png_preset_is_still_accepted() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbImage::new(4, 4)
        .save(dir.path().join("photo.png"))
        .unwrap();
    let (code, first) = outcome(
        dir.path(),
        &[
            "convert",
            "photo.png",
            "--to",
            "png",
            "--png-preset",
            "",
            "-o",
            "out.png",
        ],
    );
    assert_eq!((code, first.as_str()), (Some(0), ""));
}
