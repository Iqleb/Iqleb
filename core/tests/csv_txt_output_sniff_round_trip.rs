use crate::common::options::options_for;
use iqleb_core::{
    convert, convert_to_writer, verify_output, ConvertOptions, CsvOptions, DelimitedOutputOptions,
    LineEnding, OutputFormat,
};
use std::path::Path;

fn quoted(cell: &str) -> String {
    format!("\"{}\"", cell.replace('"', "\"\""))
}

fn write_input(
    dir: &Path,
    name: &str,
    delimiter: &str,
    header: &[&str],
    row: &[&str],
    rows: usize,
) -> std::path::PathBuf {
    let line = |cells: &[&str]| {
        cells
            .iter()
            .map(|c| quoted(c))
            .collect::<Vec<_>>()
            .join(delimiter)
    };
    let mut text = format!("{}\n", line(header));
    for _ in 0..rows {
        text.push_str(&format!("{}\n", line(row)));
    }
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn convert_default(input: &Path, output: &Path, to: OutputFormat) {
    let options = options_for(to);
    convert(input, output, &options, |_| {}).unwrap();
}

fn assert_same_tsv(inputs: [(&Path, &ConvertOptions); 2], case: &str) {
    let [expected, actual] = inputs.map(|(input, options)| {
        let output = input.with_extension("read.tsv");
        convert(input, &output, options, |_| {}).unwrap();
        std::fs::read_to_string(output).unwrap()
    });
    let out = std::fs::read_to_string(inputs[1].0).unwrap();
    assert_eq!(actual, expected, "{case}: {out}");
}

fn assert_reads_back(
    header: &[&str],
    row: &[&str],
    delimiter: Option<u8>,
    line_ending: LineEnding,
) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "in.csv", ",", header, row, 12);
    let out = dir.path().join("out.txt");
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: DelimitedOutputOptions {
            delimiter,
            header: true,
            line_ending,
        },
        ..Default::default()
    };
    convert(&input, &out, &options, |_| {}).unwrap();
    let tsv = options_for(OutputFormat::Tsv);
    let case = format!("{header:?} {row:?} {delimiter:?}");
    assert_same_tsv([(&input, &tsv), (&out, &tsv)], &case);
}

#[test]
fn a_txt_with_other_candidates_in_headers_and_cells_reads_back_with_default_sniffing() {
    let tables: [(&[&str], &[&str]); 5] = [
        (&["a|b|c", "d|e|f"], &["1|2|3", "4|5|6"]),
        (&["a;b"], &["c;d"]),
        (&["a\tb\tc", "d\te\tf"], &["x\ty\tz", "p\tq\tr"]),
        (&["a|b;c,d", "e\tf|g;h"], &["say \"hi\"|x;y", "1,2|3;4\t5"]),
        (&["n", "s"], &["1", "pipe | and ; semi"]),
    ];
    for (header, row) in tables {
        for delimiter in [None, Some(b';'), Some(b'|'), Some(b'\t')] {
            for line_ending in [LineEnding::Lf, LineEnding::Crlf] {
                assert_reads_back(header, row, delimiter, line_ending);
            }
        }
    }
}

#[test]
fn a_txt_without_such_characters_is_written_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "in.csv", ",", &["a", "b c"], &["1", "x, y"], 2);
    let out = dir.path().join("out.txt");
    convert_default(&input, &out, OutputFormat::DelimitedText);
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "a,b c\n1,\"x, y\"\n1,\"x, y\"\n"
    );
}

#[test]
fn csv_tsv_and_psv_output_keeps_other_candidates_unquoted() {
    let dir = tempfile::tempdir().unwrap();
    let header = ["a|b", "c;d"];
    let row = ["1|2", "3;4"];
    let psv = write_input(dir.path(), "in.psv", "|", &header, &row, 1);
    let csv = write_input(dir.path(), "in.csv", ",", &header, &row, 1);
    for (input, to, name, expected) in [
        (&psv, OutputFormat::Csv, "o.csv", "a|b,c;d\n1|2,3;4\n"),
        (&psv, OutputFormat::Tsv, "o.tsv", "a|b\tc;d\n1|2\t3;4\n"),
        (
            &csv,
            OutputFormat::Psv,
            "o.psv",
            "\"a|b\"|c;d\n\"1|2\"|3;4\n",
        ),
    ] {
        let out = dir.path().join(name);
        convert_default(input, &out, to);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), expected);
    }
}

#[test]
fn verify_reads_a_txt_output_with_sniffing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(
        dir.path(),
        "in.csv",
        ",",
        &["a|b|c", "d|e|f"],
        &["1|2|3", "4|5|6"],
        3,
    );
    let out = dir.path().join("out.txt");
    std::fs::write(&out, "a|b|c,d|e|f\n1|2|3,4|5|6\n1|2|3,4|5|6\n1|2|3,4|5|6\n").unwrap();
    let verify = |delimiter| {
        let delimited = DelimitedOutputOptions {
            delimiter,
            ..Default::default()
        };
        verify_output(
            &input,
            &out,
            OutputFormat::DelimitedText,
            3,
            None,
            &CsvOptions::default(),
            &delimited,
        )
    };
    assert_eq!(verify(None).unwrap_err().kind(), "verify-mismatch");
    verify(Some(b',')).unwrap();
}

fn to_tsv(has_header: bool, delimited: DelimitedOutputOptions) -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Tsv,
        csv: CsvOptions {
            has_header,
            ..Default::default()
        },
        delimited,
        ..Default::default()
    }
}

#[test]
fn a_headerless_txt_with_candidates_in_cells_reads_back_with_default_sniffing() {
    let no_header = DelimitedOutputOptions {
        header: false,
        ..Default::default()
    };
    let rows: [[&str; 2]; 4] = [
        ["1|2|3", "4|5|6"],
        ["a;b;c", "d;e;f"],
        ["a\tb\tc", "d\te\tf"],
        ["say \"hi\"|x|y", "q;\"r\"\ts"],
    ];
    for row in rows {
        let dir = tempfile::tempdir().unwrap();
        let input = write_input(dir.path(), "in.csv", ",", &["x", "y"], &row, 12);
        let out = dir.path().join("out.txt");
        let write = ConvertOptions {
            to: OutputFormat::DelimitedText,
            delimited: no_header.clone(),
            ..Default::default()
        };
        convert(&input, &out, &write, |_| {}).unwrap();
        let expected = to_tsv(true, no_header.clone());
        let actual = to_tsv(false, no_header.clone());
        assert_same_tsv([(&input, &expected), (&out, &actual)], &format!("{row:?}"));
    }
}

#[test]
fn a_txt_streamed_to_a_writer_reads_back_with_default_sniffing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(
        dir.path(),
        "in.csv",
        ",",
        &["a|b|c", "d|e|f"],
        &["1|2|3", "4|5|6"],
        12,
    );
    let mut bytes = Vec::new();
    let options = options_for(OutputFormat::DelimitedText);
    convert_to_writer(&input, &options, &mut bytes, |_| {}).unwrap();
    let out = dir.path().join("out.txt");
    std::fs::write(&out, &bytes).unwrap();
    let tsv = options_for(OutputFormat::Tsv);
    assert_same_tsv([(&input, &tsv), (&out, &tsv)], "streamed");
}
