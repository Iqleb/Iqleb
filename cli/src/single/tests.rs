use super::*;
#[cfg(target_os = "linux")]
use crate::batch::tests::ticker_threads;
use iqleb_core::INPUT_EXTENSIONS;

#[test]
fn non_tabular_warning_names_the_path() {
    let warning = non_tabular_warning("data.txt");
    assert!(warning.starts_with("warning:"));
    assert!(warning.contains("'data.txt'"));
}

#[test]
fn conversion_target_defaults_docx_to_markdown() {
    let result =
        conversion_target(InputFormat::Docx, None, None).expect("DOCX defaults to Markdown");
    assert_eq!(result, OutputFormat::Markdown);
}

#[test]
fn conversion_target_defaults_rtf_to_docx() {
    let result = conversion_target(InputFormat::Rtf, None, None).expect("RTF defaults to DOCX");
    assert_eq!(result, OutputFormat::Docx);
}

#[test]
fn conversion_target_accepts_docx_markdown_when_requested_explicitly() {
    let result = conversion_target(InputFormat::Docx, Some(TargetFormat::Markdown), None)
        .expect("DOCX can explicitly target markdown");
    assert_eq!(result, OutputFormat::Markdown);
}

#[test]
fn conversion_target_accepts_docx_plain_text_when_requested_explicitly() {
    let result = conversion_target(InputFormat::Docx, Some(TargetFormat::PlainText), None)
        .expect("DOCX can explicitly target plain-text");
    assert_eq!(result, OutputFormat::PlainText);
}

#[test]
fn conversion_target_prefers_the_requested_format() {
    let result = conversion_target(InputFormat::Csv, Some(TargetFormat::Json), None)
        .expect("CSV can convert to JSON");
    assert_eq!(result, OutputFormat::Json);
}

#[test]
fn conversion_target_falls_back_to_the_format_default() {
    let result = conversion_target(InputFormat::Csv, None, None)
        .expect("CSV has a default conversion target");
    assert_eq!(result, default_output_format(InputFormat::Csv));
}

#[test]
fn conversion_target_infers_json_from_the_output_extension() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("out.json")))
        .expect("'.json' is a valid CSV output");
    assert_eq!(result, OutputFormat::Json);
}

#[test]
fn conversion_target_rejects_registered_formats_that_are_not_allowed_outputs() {
    for input_extension in INPUT_EXTENSIONS {
        let input = InputFormat::from_extension(input_extension).unwrap();
        let outputs = allowed_outputs(input);
        if outputs.is_empty() {
            continue;
        }
        for extension in INPUT_EXTENSIONS {
            let packed = match *extension {
                "tar" => "tar.gz",
                other => other,
            };
            for (name, named) in [
                (format!("output.{extension}"), *extension),
                (format!("output.{extension}.gz"), packed),
            ] {
                let target = outputs.iter().copied().find(|candidate| {
                    candidate.extension().eq_ignore_ascii_case(named)
                        || OutputFormat::from_extension(named) == Some(*candidate)
                });
                let result = conversion_target(input, None, Some(Path::new(&name)));
                let refused = outputs.contains(&OutputFormat::Xlsx)
                    && !name.ends_with(".gz")
                    && ["xlsm", "xltx", "xltm", "xlam"].contains(extension);
                match target {
                    _ if refused => {
                        let error = result.expect_err(&format!("{input_extension}: {name}"));
                        assert!(error.contains("output.xlsx"), "{error}");
                        assert!(!error.contains("--to parquet"), "{error}");
                    }
                    Some(target) => {
                        assert_eq!(result.unwrap(), target, "{input_extension}: {name}")
                    }
                    None if input.family() == Family::Video
                        && OutputFormat::from_extension(named)
                            .is_some_and(|target| target.family() == Family::Video) =>
                    {
                        assert_eq!(result.ok(), OutputFormat::from_extension(named));
                    }
                    None => {
                        let error = result.expect_err(&format!("{input_extension}: {name}"));
                        assert!(error.contains("--to"), "{error}");
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn conversion_target_normalizes_trailing_dots_and_spaces_before_inference() {
    for path in ["out.json.", "out.json ", "OUT.JSON..  "] {
        let result = conversion_target(InputFormat::Csv, None, Some(Path::new(path)))
            .expect("Windows removes trailing dots and spaces from filenames");
        assert_eq!(result, OutputFormat::Json, "{path}");
    }
    for path in [
        "out.xlsm.",
        "out.xlsm ",
        "out.xltx.",
        "out.XLTM ",
        "out.xlam.",
    ] {
        let error = conversion_target(InputFormat::Csv, None, Some(Path::new(path)))
            .expect_err("XLSX output to a Windows-normalized XLSM name is refused");
        assert!(error.contains("out.xlsx"), "{error}");
    }
}

#[test]
fn conversion_target_infers_self_recompression_for_parquet() {
    let result = conversion_target(InputFormat::Parquet, None, Some(Path::new("out.parquet")))
        .expect("Parquet can re-encode to Parquet");
    assert_eq!(result, OutputFormat::Parquet);
}

#[test]
fn conversion_target_infers_arrow_via_the_feather_alias() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("out.feather")))
        .expect("'.feather' is the Arrow alias");
    assert_eq!(result, OutputFormat::Arrow);
}

#[test]
fn conversion_target_infers_jsonl_via_the_ndjson_alias() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("out.ndjson")))
        .expect("'.ndjson' is the JSONL alias");
    assert_eq!(result, OutputFormat::Jsonl);
}

#[test]
fn conversion_target_infers_tiff_via_the_tif_alias_for_images() {
    let result = conversion_target(InputFormat::Jpeg, None, Some(Path::new("out.tif")))
        .expect("'.tif' is the TIFF alias");
    assert_eq!(result, OutputFormat::Tiff);
}

#[test]
fn conversion_target_resolves_txt_to_delimited_text_for_tabular_inputs() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("out.txt")))
        .expect("'.txt' names delimited text for a tabular input");
    assert_eq!(result, OutputFormat::DelimitedText);
}

#[test]
fn conversion_target_resolves_txt_to_plain_text_for_document_inputs() {
    let result = conversion_target(InputFormat::Docx, None, Some(Path::new("out.txt")))
        .expect("'.txt' names plain text for a document input");
    assert_eq!(result, OutputFormat::PlainText);
}

#[test]
fn conversion_target_rejects_csv_output_extension_for_csv_input() {
    let error = conversion_target(InputFormat::Csv, None, Some(Path::new("output.csv")))
        .expect_err("CSV can't convert to CSV");
    assert!(error.contains("output.csv"), "{error}");
    assert!(error.contains("--to"), "{error}");
}

#[test]
fn conversion_target_rejects_json_self_conversion_extension() {
    let error = conversion_target(InputFormat::Json, None, Some(Path::new("output.json")))
        .expect_err("JSON can't convert to JSON");
    assert!(error.contains("output.json"), "{error}");
}

#[test]
fn conversion_target_rejects_a_cross_family_extension() {
    let error = conversion_target(InputFormat::Parquet, None, Some(Path::new("output.docx")))
        .expect_err("Parquet has no document output");
    assert!(error.contains("output.docx"), "{error}");
    assert!(error.contains("--to"), "{error}");
}

#[test]
fn conversion_target_falls_back_when_the_extension_is_unrecognized() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("output.bak")))
        .expect("an unrecognized extension keeps the family default");
    assert_eq!(result, default_output_format(InputFormat::Csv));
}

#[test]
fn conversion_target_falls_back_when_the_output_has_no_extension() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("output")))
        .expect("no extension keeps the family default");
    assert_eq!(result, default_output_format(InputFormat::Csv));
}

#[test]
fn conversion_target_explicit_to_overrides_a_conflicting_extension() {
    let result = conversion_target(
        InputFormat::Csv,
        Some(TargetFormat::Json),
        Some(Path::new("output.csv")),
    )
    .expect("an explicit --to always wins");
    assert_eq!(result, OutputFormat::Json);
}

#[test]
fn conversion_target_extension_matching_is_case_insensitive() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("OUT.JSON")))
        .expect("extension matching ignores case");
    assert_eq!(result, OutputFormat::Json);
}

#[test]
fn conversion_target_infers_the_format_inside_every_compression_suffix() {
    for name in [
        "out.json.gz",
        "out.json.zst",
        "out.json.zstd",
        "out.json.bz2",
        "out.json.xz",
        "out.json.lzma",
        "OUT.JSON.GZ",
    ] {
        let result = conversion_target(InputFormat::Parquet, None, Some(Path::new(name)))
            .expect("the wrapped '.json' is a Parquet output");
        assert_eq!(result, OutputFormat::Json, "{name}");
    }
}

#[test]
fn conversion_target_resolves_aliases_inside_a_compression_suffix() {
    let result = conversion_target(InputFormat::Csv, None, Some(Path::new("out.ndjson.zst")))
        .expect("'.ndjson' is the JSONL alias");
    assert_eq!(result, OutputFormat::Jsonl);
}

#[test]
fn conversion_target_rejects_a_cross_family_extension_inside_a_compression_suffix() {
    let error = conversion_target(
        InputFormat::Parquet,
        None,
        Some(Path::new("output.docx.gz")),
    )
    .expect_err("Parquet has no document output");
    assert!(error.contains("output.docx.gz"), "{error}");
    assert!(error.contains("--to"), "{error}");
}

#[test]
fn conversion_target_rejects_a_self_conversion_extension_inside_a_compression_suffix() {
    let error = conversion_target(InputFormat::Csv, None, Some(Path::new("output.csv.gz")))
        .expect_err("CSV can't convert to CSV");
    assert!(error.contains("output.csv.gz"), "{error}");
    assert!(error.contains("--to"), "{error}");
}

#[test]
fn conversion_target_falls_back_when_a_compression_suffix_wraps_no_format() {
    for name in ["output.gz", "output.bak.gz", "output.gz.gz"] {
        let result = conversion_target(InputFormat::Parquet, None, Some(Path::new(name)))
            .expect("no wrapped format keeps the family default");
        assert_eq!(
            result,
            default_output_format(InputFormat::Parquet),
            "{name}"
        );
    }
}

#[test]
fn conversion_target_refuses_a_requested_target_the_matrix_does_not_allow() {
    for (input, requested) in [
        (InputFormat::Csv, TargetFormat::Csv),
        (InputFormat::Json, TargetFormat::Json),
    ] {
        let error = conversion_target(input, Some(requested), None)
            .expect_err("a format twin is not an allowed output");
        assert!(error.contains("isn't supported"), "{error}");
        assert!(!error.contains("-o"), "{error}");
    }
}

#[test]
fn conversion_target_refuses_an_unsupported_target_even_with_an_output_path() {
    for (input, requested, output) in [
        (InputFormat::Markdown, TargetFormat::Xlsx, "out.xlsx"),
        (InputFormat::Csv, TargetFormat::Docx, "out.docx"),
    ] {
        let error = conversion_target(input, Some(requested), Some(Path::new(output)))
            .expect_err("the matrix applies when -o is given");
        assert!(error.contains("isn't supported"), "{error}");
    }
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
struct CountingTerm(std::sync::Arc<std::sync::atomic::AtomicUsize>);

#[cfg(target_os = "linux")]
impl CountingTerm {
    fn count(&self) -> std::io::Result<()> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(target_os = "linux")]
impl indicatif::TermLike for CountingTerm {
    fn width(&self) -> u16 {
        80
    }
    fn move_cursor_up(&self, _: usize) -> std::io::Result<()> {
        Ok(())
    }
    fn move_cursor_down(&self, _: usize) -> std::io::Result<()> {
        Ok(())
    }
    fn move_cursor_right(&self, _: usize) -> std::io::Result<()> {
        Ok(())
    }
    fn move_cursor_left(&self, _: usize) -> std::io::Result<()> {
        Ok(())
    }
    fn write_line(&self, _: &str) -> std::io::Result<()> {
        self.count()
    }
    fn write_str(&self, _: &str) -> std::io::Result<()> {
        self.count()
    }
    fn clear_line(&self) -> std::io::Result<()> {
        Ok(())
    }
    fn flush(&self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_steady_ticker_ticks_about_ten_times_a_second_and_stops_with_its_bar_and_the_spinner_runs_one(
) {
    let draws = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let bar = indicatif::ProgressBar::with_draw_target(
        None,
        indicatif::ProgressDrawTarget::term_like_with_hz(
            Box::new(CountingTerm(draws.clone())),
            255,
        ),
    );
    steady_tick(&bar, "iqleb-test");
    std::thread::sleep(std::time::Duration::from_millis(550));
    let ticks = draws.load(std::sync::atomic::Ordering::SeqCst);
    assert!((7..=30).contains(&ticks), "{ticks} draws in 550 ms");
    drop(bar);
    std::thread::sleep(std::time::Duration::from_millis(250));
    let stopped = draws.load(std::sync::atomic::Ordering::SeqCst);
    std::thread::sleep(std::time::Duration::from_millis(350));
    assert_eq!(draws.load(std::sync::atomic::Ordering::SeqCst), stopped);

    let bar = spinner();
    for _ in 0..200 {
        if ticker_threads("iqleb-spin") > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ticker_threads("iqleb-spin") >= 1);
    drop(bar);
}

#[test]
fn rtf_progress_names_rtf_instead_of_pdf() {
    assert_eq!(
        document_progress_message(InputFormat::Rtf, None),
        "converting RTF…"
    );
    assert_eq!(
        document_progress_message(InputFormat::Rtf, Some(0.5)),
        "converting RTF…"
    );
}

#[test]
fn document_progress_names_each_document_format() {
    for (format, expected) in [
        (InputFormat::Markdown, "converting Markdown…"),
        (InputFormat::PlainText, "converting plain text…"),
        (InputFormat::Html, "converting HTML…"),
        (InputFormat::Asciidoc, "converting markup…"),
        (InputFormat::Rst, "converting markup…"),
        (InputFormat::Epub, "converting EPUB…"),
        (InputFormat::Odt, "converting ODT…"),
        (InputFormat::Fb2, "converting FictionBook…"),
        (InputFormat::Ipynb, "converting notebook…"),
        (InputFormat::Eml, "converting mail…"),
        (InputFormat::Mbox, "converting mail…"),
        (InputFormat::Rtf, "converting RTF…"),
    ] {
        assert_eq!(
            document_progress_message(format, Some(0.25)),
            expected,
            "{format:?}"
        );
    }
    assert_eq!(
        document_progress_message(InputFormat::Pdf, None),
        "reading PDF…"
    );
    assert_eq!(
        document_progress_message(InputFormat::Pdf, Some(0.5)),
        "reflowing document · 50%"
    );
}

#[test]
fn report_progress_sets_the_spinner_message_of_each_route() {
    let half = Progress {
        rows: 1500,
        bytes_read: Some(50),
        total_bytes: 100,
        total_rows: None,
    };
    let unknown = Progress {
        rows: 1500,
        bytes_read: None,
        total_bytes: 0,
        total_rows: None,
    };
    let started = std::time::Instant::now();
    let message = |format: InputFormat, to: OutputFormat, progress: Progress| {
        let bar = ProgressBar::hidden();
        report_progress(&bar, format, to, started, progress);
        bar.message()
    };
    assert_eq!(
        message(InputFormat::Rtf, OutputFormat::Docx, half),
        "converting RTF…"
    );
    assert_eq!(
        message(InputFormat::Pdf, OutputFormat::Docx, half),
        "reflowing document · 50%"
    );
    assert_eq!(
        message(InputFormat::Mp4, OutputFormat::Mkv, unknown),
        "copying streams…"
    );
    assert_eq!(
        message(InputFormat::Png, OutputFormat::Pdf, half),
        "writing PDF · 50%"
    );
    assert_eq!(
        message(InputFormat::Png, OutputFormat::Pdf, unknown),
        "writing PDF…"
    );
    assert_eq!(
        message(InputFormat::Csv, OutputFormat::Parquet, half),
        "1,500 rows converted · 50%"
    );
    assert_eq!(
        message(InputFormat::Csv, OutputFormat::Parquet, unknown),
        "1,500 rows converted"
    );
}

fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(relative)
}

fn spinner_message_after_converting(input: &Path, format: InputFormat, to: OutputFormat) -> String {
    let dir = tempfile::tempdir().unwrap();
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    let bar = ProgressBar::hidden();
    convert_with_progress(
        input,
        &dir.path().join(format!("out.{}", to.extension())),
        &options,
        IfExists::Refuse,
        &bar,
        format,
        std::time::Instant::now(),
    )
    .unwrap();
    bar.message()
}

#[test]
fn converting_sets_the_spinner_message_of_each_route() {
    let dir = tempfile::tempdir().unwrap();
    let markdown = dir.path().join("notes.md");
    std::fs::write(&markdown, "# Title\n\nBody\n").unwrap();
    let plain_text = dir.path().join("notes.txt");
    std::fs::write(&plain_text, "Title\n\nBody\n").unwrap();
    let csv = dir.path().join("data.csv");
    std::fs::write(&csv, "a,b\n1,2\n3,4\n").unwrap();
    let cases = [
        (
            markdown,
            InputFormat::Markdown,
            OutputFormat::Html,
            "converting Markdown…",
        ),
        (
            plain_text,
            InputFormat::PlainText,
            OutputFormat::Docx,
            "converting plain text…",
        ),
        (
            fixture("core/tests/fixtures/html/arabic-rtl.html"),
            InputFormat::Html,
            OutputFormat::Docx,
            "converting HTML…",
        ),
        (
            fixture("core/tests/fixtures/markup/book-chapter.adoc"),
            InputFormat::Asciidoc,
            OutputFormat::Docx,
            "converting markup…",
        ),
        (
            fixture("core/tests/fixtures/markup/python-project-docs.rst"),
            InputFormat::Rst,
            OutputFormat::Docx,
            "converting markup…",
        ),
        (
            fixture("cli/tests/fixtures/book.epub"),
            InputFormat::Epub,
            OutputFormat::Docx,
            "converting EPUB…",
        ),
        (
            fixture("core/tests/fixtures/odt/libreoffice-word.odt"),
            InputFormat::Odt,
            OutputFormat::Docx,
            "converting ODT…",
        ),
        (
            fixture("core/tests/fixtures/fb2/gutenberg-alice.fb2"),
            InputFormat::Fb2,
            OutputFormat::Docx,
            "converting FictionBook…",
        ),
        (
            fixture("core/fuzz/corpus/rtf_import/arabic.rtf"),
            InputFormat::Rtf,
            OutputFormat::Docx,
            "converting RTF…",
        ),
        (
            fixture("core/tests/fixtures/notebook/arabic.ipynb"),
            InputFormat::Ipynb,
            OutputFormat::Markdown,
            "converting notebook…",
        ),
        (
            fixture("core/tests/fixtures/mail/arabic-utf8.eml"),
            InputFormat::Eml,
            OutputFormat::Markdown,
            "converting mail…",
        ),
        (
            fixture("core/tests/fixtures/mail/mboxrd.mbox"),
            InputFormat::Mbox,
            OutputFormat::Markdown,
            "converting mail…",
        ),
        (
            fixture("core/tests/fixtures/pdf-outline/body-only.pdf"),
            InputFormat::Pdf,
            OutputFormat::Docx,
            "reflowing document · 100%",
        ),
        (
            fixture("core/tests/fixtures/video/mkv-vp9-opus-chapters.mkv"),
            InputFormat::Mkv,
            OutputFormat::Webm,
            "copying streams · ",
        ),
        (
            csv.clone(),
            InputFormat::Csv,
            OutputFormat::Pdf,
            "writing PDF · 100%",
        ),
        (
            csv,
            InputFormat::Csv,
            OutputFormat::Json,
            "2 rows converted · 100%",
        ),
    ];
    let mismatches: Vec<_> = cases
        .iter()
        .map(|(input, format, to, expected)| {
            (
                spinner_message_after_converting(input, *format, *to),
                *expected,
            )
        })
        .filter(|(message, expected)| !message.starts_with(expected))
        .collect();
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

#[test]
fn a_video_destination_with_an_unknown_extension_is_refused_with_a_target() {
    for (input, name, target) in [
        (InputFormat::Mp4, "film.xyz", "mkv"),
        (InputFormat::Mkv, "film.divx", "mp4"),
        (InputFormat::Webm, "film.mkv.bak", "mkv"),
        (InputFormat::ThreeGp, "film.DVD", "mp4"),
        (InputFormat::ThreeG2, "film.xyz", "mp4"),
        (InputFormat::Mpegts, "Film 1.5", "mp4"),
        (InputFormat::Mp4, "song.mp3", "wav"),
    ] {
        let error = conversion_target(input, None, Some(Path::new(name)))
            .expect_err("no container goes under an unknown extension");
        assert!(error.contains(name), "{error}");
        assert!(
            error.contains(&format!("--to {target} (for example, -o output.{target})")),
            "{error}"
        );
    }
}

#[test]
fn a_video_destination_without_an_extension_or_with_to_keeps_its_target() {
    for name in ["film", "film.", ".film"] {
        assert_eq!(
            conversion_target(InputFormat::Mp4, None, Some(Path::new(name))),
            Ok(default_output_format(InputFormat::Mp4)),
            "{name}"
        );
    }
    assert_eq!(
        conversion_target(
            InputFormat::Mp4,
            Some(TargetFormat::Mkv),
            Some(Path::new("film.xyz"))
        ),
        Ok(OutputFormat::Mkv)
    );
}
