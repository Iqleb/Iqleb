use super::*;

#[test]
fn a_compressed_input_drops_its_wrapper_and_inner_extension() {
    for wrapper in COMPRESSION_EXTENSIONS {
        let input = PathBuf::from(format!("/data/report.csv.{wrapper}"));
        assert_eq!(
            default_output_path(&input, OutputFormat::Parquet),
            PathBuf::from("/data/report.parquet"),
            "{wrapper}"
        );
        assert_eq!(
            default_output_path(&input, OutputFormat::Jsonl),
            PathBuf::from("/data/report.jsonl"),
            "{wrapper}"
        );
        assert_eq!(
            default_output_path(&input, OutputFormat::Csv),
            PathBuf::from("/data/report.csv"),
            "{wrapper}"
        );
    }
}

#[test]
fn a_compressed_input_keeps_the_dots_inside_its_stem() {
    assert_eq!(
        default_output_path(
            Path::new("archive/final.report.JSONL.ZST"),
            OutputFormat::Csv
        ),
        PathBuf::from("archive/final.report.csv")
    );
}

#[test]
fn an_input_named_two_dots_and_an_extension_is_written_beside_itself() {
    for (input, output) in [
        ("dir/..csv", "dir/..parquet"),
        ("dir/..tsv", "dir/..parquet"),
        ("dir/..json", "dir/..parquet"),
        ("dir/..csv.gz", "dir/..parquet"),
        ("..csv", "..parquet"),
        ("dir/...csv", "dir/...parquet"),
    ] {
        let planned = default_output_path(Path::new(input), OutputFormat::Parquet);
        assert_eq!(planned, PathBuf::from(output), "{input}");
        assert_eq!(
            planned.parent(),
            Path::new(input).parent(),
            "{input} must stay in its own folder"
        );
    }
}

#[test]
fn an_uncompressed_input_keeps_its_documented_naming() {
    for (input, to, output) in [
        ("dir/a.b.markdown", OutputFormat::Docx, "dir/a.b.docx"),
        ("dir/a.b.MARKDOWN", OutputFormat::Docx, "dir/a.b.docx"),
        ("dir/a.b.PDF", OutputFormat::Docx, "dir/a.b.docx"),
        ("dir/a.b.RTF", OutputFormat::Docx, "dir/a.b.docx"),
        ("dir/a.b.DOCX", OutputFormat::Markdown, "dir/a.b.md"),
        ("dir/a.b.csv", OutputFormat::Tsv, "dir/a.b.tsv"),
        ("dir/a.b.csv", OutputFormat::Psv, "dir/a.b.psv"),
        ("mystery.unknownext", OutputFormat::Csv, "mystery.csv"),
    ] {
        let planned = default_output_path(Path::new(input), to);
        assert_eq!(planned, PathBuf::from(output), "{input}");
    }
    assert_eq!(
        sheet_output_path(Path::new("book.xlsx"), "Sheet1", OutputFormat::Csv),
        PathBuf::from("book-Sheet1.csv")
    );
}

#[test]
fn document_inputs_default_to_their_documented_targets() {
    for (input, expected) in [
        (InputFormat::Pdf, OutputFormat::Docx),
        (InputFormat::Markdown, OutputFormat::Docx),
        (InputFormat::Html, OutputFormat::Docx),
        (InputFormat::PlainText, OutputFormat::Docx),
        (InputFormat::Asciidoc, OutputFormat::Docx),
        (InputFormat::Rst, OutputFormat::Docx),
        (InputFormat::Epub, OutputFormat::Docx),
        (InputFormat::Fb2, OutputFormat::Docx),
        (InputFormat::Odt, OutputFormat::Docx),
        (InputFormat::Rtf, OutputFormat::Docx),
        (InputFormat::Docx, OutputFormat::Markdown),
        (InputFormat::Eml, OutputFormat::Markdown),
        (InputFormat::Mbox, OutputFormat::Markdown),
        (InputFormat::Ipynb, OutputFormat::Markdown),
    ] {
        let target = default_output_format(input);
        assert_eq!(target, expected, "{input:?}");
        assert!(
            allowed_outputs(input).contains(&target),
            "{input:?} default {target:?} is not an allowed output"
        );
    }
}
