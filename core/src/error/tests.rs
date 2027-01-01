use super::messages::{cross_family_reason, family_tag};
use super::*;
use crate::detail::{Ours, Position, ValueType};
use crate::format::Family;

#[test]
fn a_verify_message_ends_its_detail_with_one_full_stop() {
    for text in [
        "Column 'column_2' appears twice — fix the header row and try again.",
        "Column 'column_2' appears twice — fix the header row and try again",
    ] {
        let read = IqlebError::VerifyReadFailed {
            output: "o.csv".into(),
            detail: Detail::foreign(text),
        };
        assert_eq!(
            read.to_string(),
            "Verification failed for 'o.csv': re-reading the output failed: Column 'column_2' appears twice — fix the header row and try again. The output was left in place so you can inspect it."
        );
        let image = IqlebError::VerifyImageMismatch {
            output: "o.png".into(),
            level: "pixels".into(),
            detail: Detail::foreign(text),
        };
        assert_eq!(
            image.to_string(),
            "Verification failed for 'o.png' (pixels): Column 'column_2' appears twice — fix the header row and try again. Nothing was written to that path."
        );
    }
}

#[test]
fn the_excel_date_refusal_advises_only_formats_that_hold_the_value() {
    let message = |value: &str| {
        IqlebError::ExcelDateOutOfRange {
            path: "a.parquet".into(),
            column: "d".into(),
            value: value.into(),
        }
        .to_string()
    };
    let text = "Convert to CSV or JSONL instead.";
    let binary = "Convert to Arrow IPC instead.";
    for value in ["1899-12-31", "0001-01-01", "0001-01-01T00:00:00"] {
        assert_eq!(
            message(value),
            format!("Excel format supports dates from 1900-01-01 through 9999-12-31; column 'd' of 'a.parquet' contains {value}. {text}")
        );
    }
    assert_eq!(
        message("1899-12-31T23:59:59.999999"),
        format!("Excel format supports dates from 1900-01-01 through 9999-12-31, not a time of day alone; column 'd' of 'a.parquet' contains 1899-12-31T23:59:59.999999, a time of day. {text}")
    );
    for value in [
        "10000-01-01",
        "10183-09-21",
        "11476-08-15T05:20:00",
        "0000-12-31",
        "-0001-01-01",
        "-1000-05-05T00:00:00",
    ] {
        assert_eq!(
            message(value),
            format!("Excel format supports dates from 1900-01-01 through 9999-12-31; column 'd' of 'a.parquet' contains {value}. {binary}")
        );
    }
}

#[test]
fn the_per_axis_image_refusal_is_a_needs_memory_kind_without_the_memory_wording() {
    let wide = IqlebError::NeedsMemory {
        path: "strip.png".into(),
        detail: Detail::ours(Ours::ImageTooWide {
            size: "40,000".into(),
            limit: "32,768".into(),
        }),
    };
    assert_eq!(wide.kind(), "needs-memory");
    assert_eq!(
        wide.to_string(),
        "'strip.png' is 40,000 px wide; Iqleb reads images at most 32,768 px wide and tall"
    );
    let memory = IqlebError::NeedsMemory {
        path: "a.png".into(),
        detail: Detail::foreign("too big"),
    };
    assert_eq!(
        memory.to_string(),
        "'a.png' needs more memory to convert than is safe to use — too big"
    );
}

#[test]
fn a_format_twin_still_says_the_file_is_already_that_format() {
    let message = IqlebError::UnsupportedConversion {
        from: InputFormat::Csv,
        to: OutputFormat::Csv,
    }
    .to_string();
    assert_eq!(
        message,
        "Converting CSV to CSV isn't supported — the file is already in that format. Pick a \
         different target."
    );
}

#[test]
fn a_pdf_refused_within_its_family_is_not_called_already_that_format() {
    for to in [OutputFormat::Markdown, OutputFormat::PlainText] {
        let error = IqlebError::UnsupportedConversion {
            from: InputFormat::Pdf,
            to,
        };
        assert_eq!(
            error.to_string(),
            format!(
                "Converting PDF document to {to} isn't supported — Iqleb has no converter \
                 between these two formats. Pick a different target."
            )
        );
        assert!(error
            .fields()
            .contains(&("reason", "unsupported-pair".to_owned())));
    }
}

#[test]
fn pairs_of_one_family_without_a_converter_are_listed() {
    let mut unsupported = Vec::new();
    for ext in crate::format::INPUT_EXTENSIONS {
        let from = InputFormat::from_extension(ext).unwrap();
        for to in OutputFormat::ALL {
            if from.family() == to.family()
                && !to.is_geodata()
                && !crate::format::allowed_outputs(from).contains(&to)
                && unsupported_conversion_reason(from, to).0 != "same-family"
            {
                unsupported.push((from, to));
            }
        }
    }
    assert_eq!(
        unsupported,
        [
            (InputFormat::Pdf, OutputFormat::Odt),
            (InputFormat::Docx, OutputFormat::Pdf),
            (InputFormat::Markdown, OutputFormat::Pdf),
            (InputFormat::Markdown, OutputFormat::Pdf),
            (InputFormat::Rtf, OutputFormat::Pdf),
            (InputFormat::Rtf, OutputFormat::Html),
            (InputFormat::Rtf, OutputFormat::Epub),
            (InputFormat::Rtf, OutputFormat::Odt),
            (InputFormat::Rtfd, OutputFormat::Pdf),
            (InputFormat::Rtfd, OutputFormat::Html),
            (InputFormat::Rtfd, OutputFormat::Epub),
            (InputFormat::Rtfd, OutputFormat::Odt),
            (InputFormat::TextClipping, OutputFormat::Pdf),
            (InputFormat::TextClipping, OutputFormat::Html),
            (InputFormat::TextClipping, OutputFormat::Epub),
            (InputFormat::TextClipping, OutputFormat::Odt),
            (InputFormat::Html, OutputFormat::Pdf),
            (InputFormat::Html, OutputFormat::Epub),
            (InputFormat::Html, OutputFormat::Odt),
            (InputFormat::Html, OutputFormat::Pdf),
            (InputFormat::Html, OutputFormat::Epub),
            (InputFormat::Html, OutputFormat::Odt),
            (InputFormat::Asciidoc, OutputFormat::Pdf),
            (InputFormat::Asciidoc, OutputFormat::Epub),
            (InputFormat::Asciidoc, OutputFormat::Odt),
            (InputFormat::Asciidoc, OutputFormat::Pdf),
            (InputFormat::Asciidoc, OutputFormat::Epub),
            (InputFormat::Asciidoc, OutputFormat::Odt),
            (InputFormat::Rst, OutputFormat::Pdf),
            (InputFormat::Rst, OutputFormat::Epub),
            (InputFormat::Rst, OutputFormat::Odt),
            (InputFormat::Epub, OutputFormat::Pdf),
            (InputFormat::Epub, OutputFormat::Odt),
            (InputFormat::Odt, OutputFormat::Pdf),
            (InputFormat::Odt, OutputFormat::Html),
            (InputFormat::Odt, OutputFormat::Epub),
            (InputFormat::Fb2, OutputFormat::Pdf),
            (InputFormat::Fb2, OutputFormat::Html),
            (InputFormat::Fb2, OutputFormat::Epub),
            (InputFormat::Fb2, OutputFormat::Odt),
            (InputFormat::Ipynb, OutputFormat::Docx),
            (InputFormat::Ipynb, OutputFormat::Pdf),
            (InputFormat::Ipynb, OutputFormat::Epub),
            (InputFormat::Ipynb, OutputFormat::Odt),
            (InputFormat::Eml, OutputFormat::Docx),
            (InputFormat::Eml, OutputFormat::Pdf),
            (InputFormat::Eml, OutputFormat::Epub),
            (InputFormat::Eml, OutputFormat::Odt),
            (InputFormat::Mbox, OutputFormat::Docx),
            (InputFormat::Mbox, OutputFormat::Pdf),
            (InputFormat::Mbox, OutputFormat::Epub),
            (InputFormat::Mbox, OutputFormat::Odt),
            (InputFormat::Svg, OutputFormat::Jpeg),
            (InputFormat::Svg, OutputFormat::Bmp),
            (InputFormat::Svg, OutputFormat::Tiff),
            (InputFormat::Svg, OutputFormat::Webp),
            (InputFormat::Svg, OutputFormat::Gif),
            (InputFormat::Svg, OutputFormat::Tga),
            (InputFormat::Svg, OutputFormat::Pnm),
            (InputFormat::Svg, OutputFormat::Qoi),
            (InputFormat::Svg, OutputFormat::Ico),
            (InputFormat::Svg, OutputFormat::Icns),
            (InputFormat::Mpegts, OutputFormat::Webm),
            (InputFormat::Mpegts, OutputFormat::Webm),
            (InputFormat::Mpegts, OutputFormat::Webm),
            (InputFormat::Mpegps, OutputFormat::Webm),
            (InputFormat::Mpegps, OutputFormat::Webm),
            (InputFormat::Mpegps, OutputFormat::Webm),
            (InputFormat::Ass, OutputFormat::Lrc),
            (InputFormat::Ssa, OutputFormat::Lrc),
            (InputFormat::Lrc, OutputFormat::Ass),
            (InputFormat::Lrc, OutputFormat::Ssa),
            (InputFormat::Lrc, OutputFormat::Ttml),
            (InputFormat::Lrc, OutputFormat::Sbv),
            (InputFormat::Lrc, OutputFormat::MicroDvd),
            (InputFormat::Ttml, OutputFormat::Lrc),
            (InputFormat::Ttml, OutputFormat::Lrc),
            (InputFormat::Sbv, OutputFormat::Lrc),
            (InputFormat::MicroDvd, OutputFormat::Lrc),
            (InputFormat::TarGz, OutputFormat::Gz),
            (InputFormat::TarGz, OutputFormat::Zst),
            (InputFormat::TarGz, OutputFormat::Xz),
            (InputFormat::TarGz, OutputFormat::Bz2),
            (InputFormat::TarGz, OutputFormat::Lz4),
            (InputFormat::TarZst, OutputFormat::Gz),
            (InputFormat::TarZst, OutputFormat::Zst),
            (InputFormat::TarZst, OutputFormat::Xz),
            (InputFormat::TarZst, OutputFormat::Bz2),
            (InputFormat::TarZst, OutputFormat::Lz4),
            (InputFormat::TarXz, OutputFormat::Gz),
            (InputFormat::TarXz, OutputFormat::Zst),
            (InputFormat::TarXz, OutputFormat::Xz),
            (InputFormat::TarXz, OutputFormat::Bz2),
            (InputFormat::TarXz, OutputFormat::Lz4),
            (InputFormat::TarBz2, OutputFormat::Gz),
            (InputFormat::TarBz2, OutputFormat::Zst),
            (InputFormat::TarBz2, OutputFormat::Xz),
            (InputFormat::TarBz2, OutputFormat::Bz2),
            (InputFormat::TarBz2, OutputFormat::Lz4),
            (InputFormat::Lz4, OutputFormat::TarGz),
            (InputFormat::Lz4, OutputFormat::TarZst),
            (InputFormat::Lz4, OutputFormat::TarXz),
            (InputFormat::Lz4, OutputFormat::TarBz2),
            (InputFormat::Lz4, OutputFormat::Gz),
            (InputFormat::Lz4, OutputFormat::Zst),
            (InputFormat::Lz4, OutputFormat::Xz),
            (InputFormat::Lz4, OutputFormat::Bz2),
            (InputFormat::Cab, OutputFormat::TarZst),
            (InputFormat::Cab, OutputFormat::TarXz),
            (InputFormat::Cab, OutputFormat::TarBz2),
            (InputFormat::Cab, OutputFormat::Gz),
            (InputFormat::Cab, OutputFormat::Zst),
            (InputFormat::Cab, OutputFormat::Xz),
            (InputFormat::Cab, OutputFormat::Bz2),
            (InputFormat::Cab, OutputFormat::Lz4),
            (InputFormat::Iso, OutputFormat::TarZst),
            (InputFormat::Iso, OutputFormat::TarXz),
            (InputFormat::Iso, OutputFormat::TarBz2),
            (InputFormat::Iso, OutputFormat::Gz),
            (InputFormat::Iso, OutputFormat::Zst),
            (InputFormat::Iso, OutputFormat::Xz),
            (InputFormat::Iso, OutputFormat::Bz2),
            (InputFormat::Iso, OutputFormat::Lz4),
            (InputFormat::Cbz, OutputFormat::Zip),
            (InputFormat::Cbz, OutputFormat::Tar),
            (InputFormat::Cbz, OutputFormat::TarGz),
            (InputFormat::Cbz, OutputFormat::TarZst),
            (InputFormat::Cbz, OutputFormat::TarXz),
            (InputFormat::Cbz, OutputFormat::TarBz2),
            (InputFormat::Cbz, OutputFormat::Gz),
            (InputFormat::Cbz, OutputFormat::Zst),
            (InputFormat::Cbz, OutputFormat::Xz),
            (InputFormat::Cbz, OutputFormat::Bz2),
            (InputFormat::Cbz, OutputFormat::Lz4),
            (InputFormat::Cbz, OutputFormat::SevenZ),
            (InputFormat::Cb7, OutputFormat::Zip),
            (InputFormat::Cb7, OutputFormat::Tar),
            (InputFormat::Cb7, OutputFormat::TarGz),
            (InputFormat::Cb7, OutputFormat::TarZst),
            (InputFormat::Cb7, OutputFormat::TarXz),
            (InputFormat::Cb7, OutputFormat::TarBz2),
            (InputFormat::Cb7, OutputFormat::Gz),
            (InputFormat::Cb7, OutputFormat::Zst),
            (InputFormat::Cb7, OutputFormat::Xz),
            (InputFormat::Cb7, OutputFormat::Bz2),
            (InputFormat::Cb7, OutputFormat::Lz4),
            (InputFormat::Cb7, OutputFormat::SevenZ),
            (InputFormat::Ttf, OutputFormat::Otf),
            (InputFormat::Otf, OutputFormat::Ttf),
        ]
    );
    assert_eq!(
        unsupported_conversion_reason(InputFormat::Txt, OutputFormat::PlainText).0,
        "cross-family"
    );
}

#[test]
fn a_cross_family_refusal_speaks_only_of_the_two_formats() {
    assert!(crate::format::allowed_outputs(InputFormat::Xlsx).contains(&OutputFormat::Pdf));
    let reason = cross_family_reason("CSV", Family::Tabular, "BMP", Family::Image);
    assert!(
        reason.ends_with("Iqleb has no converter between these two formats."),
        "{reason}"
    );
    assert!(!reason.contains("within each kind"), "{reason}");
}

#[test]
fn a_cross_family_request_is_explained_as_a_mismatch_of_kinds() {
    let reason = cross_family_reason("PNG", Family::Image, "Parquet", Family::Tabular);
    assert_eq!(
        reason,
        "PNG is image data, and Parquet is tabular data. Iqleb has no converter between \
         these two formats."
    );

    assert!(!reason.contains("already in that format"));
    for listed in ["CSV", "JSONL", "Pick a different target"] {
        assert!(
            !reason.contains(listed),
            "the cross-family message should not recite formats, but mentions {listed}: \
             {reason}"
        );
    }
}

fn addon(code: AddonCode) -> IqlebError {
    IqlebError::Addon {
        code,
        path: "/tmp/a.heic".into(),
        addon: "Example".into(),
        reason: "it stopped".into(),
    }
}
fn one_of_each() -> Vec<IqlebError> {
    vec![
        IqlebError::Io {
            path: "/tmp/a.csv".into(),
            source: std::io::Error::other("boom"),
        },
        IqlebError::UnsupportedInputFormat(iqleb_formats::UnsupportedInputFormat {
            path: "/tmp/a.zzz".into(),
        }),
        IqlebError::UnsupportedCompressedInput(iqleb_formats::UnsupportedCompressedInput {
            path: "/tmp/a.parquet.gz".into(),
        }),
        IqlebError::MissingAddon(iqleb_formats::MissingAddon {
            path: "/tmp/a.heic".into(),
            format: iqleb_formats::addon_format("heic").unwrap(),
        }),
        addon(AddonCode::Disabled),
        addon(AddonCode::Changed),
        addon(AddonCode::Incompatible),
        addon(AddonCode::Crashed),
        addon(AddonCode::Timeout),
        addon(AddonCode::Protocol),
        addon(AddonCode::OutputRejected),
        addon(AddonCode::ProgramMissing),
        addon(AddonCode::SandboxUnavailable),
        addon(AddonCode::Refused("internal")),
        IqlebError::UnsupportedConversion {
            from: InputFormat::Csv,
            to: OutputFormat::Csv,
        },
        IqlebError::DuplicateColumn {
            name: "id".into(),
            format: None,
        },
        IqlebError::OutputIsInput {
            path: "/tmp/a.csv".into(),
        },
        IqlebError::UnsupportedCompressedOutput {
            path: "/tmp/a.parquet.gz".into(),
            to: OutputFormat::Parquet,
        },
        IqlebError::EmptyInput {
            path: "/tmp/a.csv".into(),
            detail: Detail::ours(Ours::NoHeaderRow),
        },
        IqlebError::InvalidData {
            path: "/tmp/a.json".into(),
            expected: Detail::name("JSON"),
            detail: Detail::foreign("trailing comma at line 3 column 1"),
        },
        IqlebError::SheetNotFound {
            name: "Q3".into(),
            available: "Sheet1".into(),
        },
        IqlebError::SheetIndexOutOfRange { index: 4, count: 2 },
        IqlebError::TableNotFound {
            name: "orders".into(),
            available: "users".into(),
        },
        IqlebError::TableIndexOutOfRange { index: 4, count: 2 },
        IqlebError::FrameIndexOutOfRange {
            path: "/tmp/anim.gif".into(),
            index: 4,
            count: 3,
        },
        IqlebError::InvalidPageSelector {
            given: "abc".into(),
        },
        IqlebError::NoLosslessMode {
            format: "JPEG".into(),
            detail: Detail::ours(Ours::LosslessJpegIsLossy),
        },
        IqlebError::ExcelRowLimit {
            rows: 2_000_000,
            at_least: true,
        },
        IqlebError::ExcelDateOutOfRange {
            path: "/tmp/a.parquet".into(),
            column: "born".into(),
            value: "1850-01-01".into(),
        },
        IqlebError::ExcelColumnLimit { columns: 16_385 },
        IqlebError::JsonFieldLimit { columns: 4_097 },
        IqlebError::JsonSchemaLimit { size: 1_100_000 },
        IqlebError::JsonRecordLimit {
            row: 3,
            size: 16_777_217,
        },
        IqlebError::ExcelCellLength {
            path: "/tmp/a.jsonl".into(),
            column: "notes".into(),
            position: 3,
            row: 4,
            line: None,
            length: 40_000,
        },
        IqlebError::DecompressionBomb {
            path: "/tmp/a.csv.gz".into(),
            expanded: "400 GB".into(),
            limit: "64 MiB".into(),
        },
        IqlebError::NeedsMemory {
            path: "/tmp/a.xlsx".into(),
            detail: Detail::ours(Ours::ImageHeaderTooBig {
                width: 60_000,
                height: 60_000,
                size: "13.4 GiB".into(),
                limit: "2.0 GiB".into(),
            }),
        },
        IqlebError::UnsupportedParquetColumn {
            column: "payload".into(),
            datatype: "Map".into(),
        },
        IqlebError::UnsupportedArrowColumn {
            column: "choice".into(),
            datatype: "Union".into(),
        },
        IqlebError::SchemaTooDeep {
            column: "payload".into(),
            limit: 32,
        },
        IqlebError::ValueOutOfRange {
            column: "n".into(),
            also: Vec::new(),
            rejected: Vec::new(),
            detail: Detail::ours(Ours::SqliteUnexpectedClass {
                class: crate::detail::ValueType::SqliteBlob,
            }),
        },
        IqlebError::TemporalOutOfRange {
            path: "/tmp/a.arrow".into(),
            column: "seen".into(),
            datatype: "Timestamp(Microsecond)",
            value: i64::MAX.to_string(),
        },
        IqlebError::MapKeyCollision {
            column: "metadata.labels".into(),
            key: "priority".into(),
            entry: 3,
        },
        IqlebError::DocumentRefused {
            path: "/tmp/a.pdf".into(),
            code: "limit-exceeded",
            stage: "pdf-input",
            message: "input exceeds the configured bound".into(),
        },
        IqlebError::Cancelled {
            path: "/tmp/a.parquet".into(),
            stage: "commit",
        },
        IqlebError::VerifyMismatch {
            output: "/tmp/a.parquet".into(),
            expected_rows: 10,
            actual_rows: 9,
            expected_columns: 3,
            actual_columns: 3,
        },
        IqlebError::ReadFailed {
            path: "/tmp/a.parquet".into(),
            detail: Detail::foreign("corrupt footer"),
        },
        IqlebError::WriteFailed {
            path: "/tmp/a.parquet".into(),
            detail: Detail::ours(Ours::OutputDirectoryReservationFailed {
                message: "disk full".into(),
            }),
        },
        IqlebError::VerifyReadFailed {
            output: "/tmp/a.json".into(),
            detail: Detail::foreign("bad line"),
        },
        IqlebError::VerifyImageMismatch {
            output: "/tmp/a.png".into(),
            level: "sample-exact".into(),
            detail: Detail::foreign("differs at pixel (1, 2)"),
        },
        IqlebError::InvalidRowGroupSize { given: 3 },
        IqlebError::InvalidZstdLevel { given: "99".into() },
        IqlebError::UnknownCodec {
            given: "brotli".into(),
        },
        IqlebError::UnsupportedStreamingOutput {
            to: OutputFormat::Parquet,
        },
        IqlebError::UnsupportedOutputDelimiter {
            to: OutputFormat::Csv,
        },
        IqlebError::InvalidOutputDelimiter {
            delimiter: "\"".into(),
            problem: OutputDelimiterProblem::Forbidden,
        },
        IqlebError::InvalidCsvDialect {
            problem: DialectProblem::SameMarker {
                marker: "delimiter",
                other: "quote",
                value: b',',
            },
        },
        IqlebError::InvalidLineEnding { given: "cr".into() },
        IqlebError::FidelityLoss {
            output: "/tmp/a.xlsx".into(),
            kinds: "integerPrecision".into(),
            advice: String::new(),
        },
        IqlebError::AudioRefused {
            refusal: "audio-channel-limit",
            message: "'/tmp/a.wav' has 33 channels, above the 32 Iqleb converts.".into(),
            params: vec![
                ("path", "/tmp/a.wav".into()),
                ("channels", "33".into()),
                ("limit", "32".into()),
            ],
        },
        IqlebError::ArchiveRefused {
            refusal: "archive-encrypted",
            message: "'/tmp/a.zip' has an encrypted entry ('a.txt').".into(),
            params: vec![("path", "/tmp/a.zip".into()), ("entry", "a.txt".into())],
        },
        IqlebError::VideoRefused {
            refusal: "video-codec-not-carried",
            message: "Cannot write '/tmp/a.webm': WebM cannot carry H.264 streams, and Iqleb copies packets without re-encoding them. Choose a container that carries H.264.".into(),
        },
        IqlebError::FontRefused {
            refusal: "font-collection",
            message: "The file is a font collection.".into(),
        },
        IqlebError::ModelRefused {
            refusal: "model-no-faces",
            message: "The model has no triangles.".into(),
        },
    ]
}

#[test]
fn every_kind_has_one_sample_in_table_order() {
    let kinds: Vec<&str> = one_of_each().iter().map(IqlebError::kind).collect();
    assert_eq!(kinds, IqlebError::KINDS);
}

#[test]
fn every_kind_carries_the_fields_its_template_interpolates() {
    let expected: &[(&str, &[&str])] = &[
        ("io", &["path", "detail", "detailTag"]),
        ("unsupported-input", &["name"]),
        ("unsupported-compressed-input", &["path"]),
        ("missing-addon", &["path", "format"]),
        ("addon-disabled", &["path", "addon", "reason"]),
        ("addon-changed", &["path", "addon", "reason"]),
        ("addon-incompatible", &["path", "addon", "reason"]),
        ("addon-crashed", &["path", "addon", "reason"]),
        ("addon-timeout", &["path", "addon", "reason"]),
        ("addon-protocol", &["path", "addon", "reason"]),
        ("addon-output-rejected", &["path", "addon", "reason"]),
        ("program-missing", &["path", "addon", "reason"]),
        ("sandbox-unavailable", &["path", "addon", "reason"]),
        ("addon-refused", &["path", "addon", "reason", "code"]),
        (
            "unsupported-conversion",
            &["from", "to", "reason", "fromFamily", "toFamily"],
        ),
        ("duplicate-column", &["name"]),
        ("output-is-input", &["path"]),
        ("unsupported-compressed-output", &["path", "to"]),
        ("empty-input", &["path", "detail", "detailTag"]),
        (
            "invalid-data",
            &["path", "expected", "expectedTag", "detail", "detailTag"],
        ),
        ("sheet-not-found", &["name", "available"]),
        ("sheet-index-out-of-range", &["index", "count"]),
        ("table-not-found", &["name", "available"]),
        ("table-index-out-of-range", &["index", "count"]),
        (
            "frame-index-out-of-range",
            &["path", "index", "count", "unit"],
        ),
        ("invalid-page-selector", &["given"]),
        ("no-lossless-mode", &["format", "detail", "detailTag"]),
        ("excel-row-limit", &["rows", "atLeast"]),
        ("excel-date-out-of-range", &["path", "column", "value"]),
        ("excel-column-limit", &["columns"]),
        ("json-field-limit", &["columns"]),
        ("json-schema-limit", &["size", "limit"]),
        ("json-record-limit", &["row", "size", "limit"]),
        (
            "excel-cell-length",
            &["path", "column", "position", "row", "length"],
        ),
        ("decompression-bomb", &["path", "expanded", "limit"]),
        (
            "needs-memory",
            &[
                "path",
                "detail",
                "detailTag",
                "width",
                "height",
                "size",
                "sizeLimit",
            ],
        ),
        ("unsupported-parquet-column", &["column", "datatype"]),
        ("unsupported-arrow-column", &["column", "datatype"]),
        ("schema-too-deep", &["column", "limit"]),
        (
            "value-out-of-range",
            &["column", "detail", "detailTag", "class"],
        ),
        (
            "temporal-out-of-range",
            &["path", "column", "datatype", "value"],
        ),
        ("map-key-collision", &["column", "key", "entry"]),
        (
            "document-refused",
            &["path", "code", "stage", "detail", "detailTag"],
        ),
        ("cancelled", &["path", "stage"]),
        (
            "verify-mismatch",
            &[
                "output",
                "expectedRows",
                "actualRows",
                "expectedColumns",
                "actualColumns",
            ],
        ),
        ("read-failed", &["path", "detail", "detailTag"]),
        (
            "write-failed",
            &["path", "detail", "detailTag", "innerMessage"],
        ),
        ("verify-read-failed", &["output", "detail", "detailTag"]),
        (
            "verify-image-mismatch",
            &["output", "level", "detail", "detailTag"],
        ),
        ("invalid-row-group-size", &["given"]),
        ("invalid-zstd-level", &["given"]),
        ("unknown-codec", &["given"]),
        ("unsupported-streaming-output", &["to"]),
        ("unsupported-output-delimiter", &["to"]),
        ("invalid-output-delimiter", &["delimiter"]),
        ("invalid-csv-dialect", &["reason", "marker", "otherMarker"]),
        ("invalid-line-ending", &["given"]),
        ("fidelity-loss", &["output", "kinds"]),
        (
            "audio-refused",
            &["refusal", "message", "path", "channels", "limit"],
        ),
        ("archive-refused", &["refusal", "message", "path", "entry"]),
        ("video-refused", &["refusal", "message"]),
        ("font-refused", &["refusal", "message"]),
        ("model-refused", &["refusal", "message"]),
    ];

    let errors = one_of_each();
    assert_eq!(
        errors.len(),
        expected.len(),
        "one_of_each() and the expected table must stay in step"
    );
    for (error, (kind, names)) in errors.iter().zip(expected) {
        assert_eq!(&error.kind(), kind, "wrong sample order for {kind}");
        let got: Vec<&str> = error.fields().iter().map(|(name, _)| *name).collect();
        assert_eq!(&got.as_slice(), names, "fields for {kind}");
    }
}

#[test]
fn a_detail_parameter_never_shadows_a_variant_field() {
    let mut errors = one_of_each();
    errors.extend([
        IqlebError::EmptyInput {
            path: "/tmp/a.xlsx".into(),
            detail: Detail::ours(Ours::SheetIsEmpty {
                sheet: "Sheet1".into(),
                errors_only: false,
            }),
        },
        IqlebError::InvalidData {
            path: "/tmp/a.json".into(),
            expected: Detail::ours(Ours::JsonArrayOfObjects),
            detail: Detail::ours(Ours::JsonValueWrongType {
                wanted: ValueType::Integer,
                found: "9e99".into(),
                at: Position::Record(3),
            }),
        },
        IqlebError::NeedsMemory {
            path: "/tmp/a.png".into(),
            detail: Detail::ours(Ours::ImageHeaderTooBig {
                width: 60_000,
                height: 60_000,
                size: "13.4 GiB".into(),
                limit: "2.0 GiB".into(),
            }),
        },
        IqlebError::ValueOutOfRange {
            column: "payload".into(),
            also: Vec::new(),
            rejected: Vec::new(),
            detail: Detail::ours(Ours::SqliteUnexpectedClass {
                class: ValueType::SqliteBlob,
            }),
        },
        IqlebError::WriteFailed {
            path: "/tmp/output".into(),
            detail: Detail::ours(Ours::OutputDirectoryReservationFailed {
                message: "permission denied".into(),
            }),
        },
    ]);

    for error in errors {
        let fields = error.fields();
        let bridge: std::collections::BTreeMap<&str, String> = fields
            .iter()
            .map(|(name, value)| (*name, value.clone()))
            .collect();
        assert_eq!(
            bridge.len(),
            fields.len(),
            "{} would lose a colliding field in AppError's bridge map",
            error.kind()
        );
        let serialized = serde_json::to_value(&bridge).expect("serialize bridge fields");
        assert_eq!(
            serialized
                .as_object()
                .expect("bridge fields serialize as an object")
                .len(),
            fields.len(),
            "{} would lose a field in bridge serialization",
            error.kind()
        );
    }
}

#[test]
fn owned_write_details_keep_existing_cli_wording() {
    let reservation = IqlebError::write_ours(
        std::path::Path::new("/tmp/output"),
        Ours::OutputDirectoryReservationFailed {
            message: "permission denied".into(),
        },
    );
    assert_eq!(
        reservation.to_string(),
        "Failed while writing '/tmp/output': permission denied. Choose another output \
         directory, create it, or make it writable, then try again."
    );

    let workers = IqlebError::write_ours(
        std::path::Path::new("/tmp/output.parquet"),
        Ours::ParquetEncodeWorkersTerminated,
    );
    assert_eq!(
        workers.to_string(),
        "Failed while writing '/tmp/output.parquet': encode workers terminated unexpectedly"
    );
}

#[test]
fn a_document_refusal_tags_the_sentence_iqleb_wrote() {
    let error = IqlebError::DocumentRefused {
        path: "/tmp/notes.md".into(),
        code: "invalid-utf8",
        stage: "markdown-read",
        message: "Markdown input is not valid UTF-8".into(),
    };
    assert!(error
        .fields()
        .contains(&("detailTag", crate::detail::TAG_DOCUMENT_REFUSED.to_owned())));
    assert_eq!(
        error.to_string(),
        "'/tmp/notes.md' was refused during document processing (invalid-utf8 at \
         markdown-read): Markdown input is not valid UTF-8"
    );
}

#[test]
fn a_document_refusal_tags_each_code_by_who_wrote_its_text() {
    let tag = |code: &'static str| {
        IqlebError::DocumentRefused {
            path: "/tmp/notes.docx".into(),
            code,
            stage: "docx-read",
            message: "text".into(),
        }
        .fields()
        .into_iter()
        .find(|(name, _)| *name == "detailTag")
        .map(|(_, value)| value)
    };
    assert_eq!(tag("encrypted").as_deref(), Some("document-encrypted"));
    assert_eq!(tag("io").as_deref(), Some("foreign"));
    for code in [
        "active-content",
        "cancelled",
        "external-resource",
        "fidelity-loss",
        "invalid",
        "invalid-document",
        "invalid-input",
        "invalid-model",
        "invalid-output",
        "invalid-utf8",
        "limit-exceeded",
        "malformed",
        "missing-backend",
        "no-such-slide",
        "no-table-detected",
        "output",
        "parser-panic",
        "picture",
        "resolution",
        "sandbox-unavailable",
        "selector-out-of-range",
        "timed-out",
        "unsafe-path",
        "unsupported-content",
        "unsupported-encoding",
        "unsupported-feature",
        "validation",
        "verification-failed",
    ] {
        assert_eq!(tag(code).as_deref(), Some("document-refused"), "{code}");
    }
}

#[test]
fn no_field_is_empty_except_a_deliberately_optional_detail() {
    for error in one_of_each() {
        for (name, value) in error.fields() {
            if name == "detail" {
                continue;
            }
            assert!(
                !value.is_empty(),
                "{}: field '{name}' is empty",
                error.kind()
            );
        }
    }
}

#[test]
fn adding_fields_did_not_change_what_the_cli_prints() {
    assert_eq!(
        IqlebError::SheetNotFound {
            name: "Q3".into(),
            available: "Sheet1".into(),
        }
        .to_string(),
        "Sheet 'Q3' not found. This workbook contains: Sheet1.",
    );
    assert_eq!(
        IqlebError::ExcelRowLimit {
            rows: 2_000_000,
            at_least: true,
        }
        .to_string(),
        "Excel sheets hold up to 1,048,576 rows including the header row, so at most \
         1,048,575 data rows; this file has at least 2,000,000 data rows. \
         Continue on further .xlsx sheets (--split-rows on the command line), or convert to CSV or JSONL instead.",
    );
    assert_eq!(
        IqlebError::UnknownCodec {
            given: "brotli".into(),
        }
        .to_string(),
        "Compression codec 'brotli' isn't recognized. Choose snappy, zstd, zstd:<level>, \
         gzip, lz4 or none.",
    );
}

#[test]
fn the_conversion_reason_tag_matches_the_english_branch() {
    let same = IqlebError::UnsupportedConversion {
        from: InputFormat::Csv,
        to: OutputFormat::Csv,
    };
    let fields = same.fields();
    let reason = |f: &[(&'static str, String)]| {
        f.iter()
            .find(|(n, _)| *n == "reason")
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    assert_eq!(reason(&fields), "same-family");
    assert!(same.to_string().contains("already in that format"));

    for name in ["fromFamily", "toFamily"] {
        assert_eq!(
            fields.iter().find(|(n, _)| *n == name).unwrap().1,
            "tabular",
        );
    }
}

#[test]
fn family_tags_are_stable_and_distinct_from_their_english_labels() {
    assert_eq!(family_tag(Family::Tabular), "tabular");
    assert_eq!(family_tag(Family::Image), "image");
    assert_eq!(family_tag(Family::Document), "document");
    assert_eq!(family_tag(Family::Presentation), "presentation");
    assert_ne!(family_tag(Family::Tabular), Family::Tabular.label());
}

#[test]
fn a_lossless_refusal_is_framed_as_a_flag_not_a_file() {
    let error = IqlebError::NoLosslessMode {
        format: "JPEG".into(),
        detail: Detail::ours(Ours::LosslessJpegIsLossy),
    };
    assert_eq!(
        error.to_string(),
        "Lossless output (--lossless on the command line) isn't available for JPEG: its compression is lossy by design — choose \
         PNG, BMP, TIFF or WebP for lossless output."
    );
    assert!(
        !error.to_string().contains("isn't valid"),
        "{error}: the output path is not what is wrong"
    );
    assert_eq!(error.kind(), "no-lossless-mode");
}

#[test]
fn an_audio_format_twin_names_the_options_that_re_encode_it() {
    let message = |format: InputFormat, to: OutputFormat| {
        IqlebError::UnsupportedConversion { from: format, to }.to_string()
    };
    for (from, to) in [
        (InputFormat::Wav, OutputFormat::Wav),
        (InputFormat::Aiff, OutputFormat::Aiff),
        (InputFormat::M4a, OutputFormat::M4a),
    ] {
        assert!(
            message(from, to).ends_with(
                "already in that format. Pick a different target, or set the sample rate or \
                 channels to re-encode it (--sample-rate or --channels on the command line)."
            ),
            "{}",
            message(from, to)
        );
    }
    assert!(message(InputFormat::Flac, OutputFormat::Flac).ends_with(
        "already in that format. Pick a different target, or set the sample rate, channels \
         or FLAC level to re-encode it (--sample-rate, --channels or --flac-level on the \
         command line)."
    ));
}
