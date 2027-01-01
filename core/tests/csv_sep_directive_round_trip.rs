use iqleb_core::{
    convert, verify_output, ConvertOptions, CsvOptions, DelimitedOutputOptions, LineEnding,
    OutputFormat,
};
use std::path::Path;

fn sqlite_with(dir: &Path, columns: &str, rows: &str) -> std::path::PathBuf {
    let input = dir.join("source.sqlite");
    let connection = rusqlite::Connection::open(&input).unwrap();
    connection
        .execute_batch(&format!(
            "CREATE TABLE t ({columns}); INSERT INTO t VALUES {rows};"
        ))
        .unwrap();
    input
}

#[test]
fn a_sep_cell_and_an_empty_cell_survive_a_round_trip_through_the_reader() {
    for &delimiter in b",\t|;#" {
        for ending in [LineEnding::Lf, LineEnding::Crlf] {
            for header in [true, false] {
                let dir = tempfile::tempdir().unwrap();
                let input = if header {
                    sqlite_with(
                        dir.path(),
                        "\"sep=\" TEXT, \"\" TEXT",
                        "('1', '2'), ('x', 'y')",
                    )
                } else {
                    sqlite_with(dir.path(), "a TEXT, b TEXT", "('sep=', NULL), ('x', 'y')")
                };
                let output = dir.path().join("out.txt");
                let options = ConvertOptions {
                    to: OutputFormat::DelimitedText,
                    csv: CsvOptions {
                        delimiter: Some(delimiter),
                        has_header: header,
                        ..Default::default()
                    },
                    delimited: DelimitedOutputOptions {
                        delimiter: Some(delimiter),
                        header,
                        line_ending: ending,
                    },
                    ..Default::default()
                };
                let report = convert(&input, &output, &options, |_| {}).unwrap();
                let d = delimiter as char;
                let newline = if ending == LineEnding::Crlf {
                    "\r\n"
                } else {
                    "\n"
                };
                let written = std::fs::read_to_string(&output).unwrap();
                assert!(
                    written.starts_with(&format!("\"sep=\"{d}{newline}")),
                    "{delimiter} {header}: {written:?}"
                );
                verify_output(
                    &input,
                    &output,
                    OutputFormat::DelimitedText,
                    report.rows,
                    None,
                    &options.csv,
                    &options.delimited,
                )
                .unwrap_or_else(|e| panic!("{delimiter} {header}: {e}"));
            }
        }
    }
}
