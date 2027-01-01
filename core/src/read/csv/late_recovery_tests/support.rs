use super::*;

pub(super) const SAMPLE: usize = 10_000;

pub(super) fn run(
    path: &Path,
    to: OutputFormat,
    types: &[(String, ColumnType)],
) -> (ConvertReport, usize) {
    let mut options = ConvertOptions {
        to,
        ..Default::default()
    };
    options.csv.column_types = types.to_vec();
    let output = path.with_extension(to.extension());
    OPENS.set(0);
    let report = convert(path, &output, &options, |_| {}).unwrap();
    (report, OPENS.get())
}

pub(super) fn stream(path: &Path, types: &[(String, ColumnType)]) -> (ConvertReport, Vec<u8>) {
    let mut options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    options.csv.column_types = types.to_vec();
    let mut bytes = Vec::new();
    let report = convert_to_writer(path, &options, &mut bytes, |_| {}).unwrap();
    (report, bytes)
}

pub(super) fn late_int_columns(columns: usize, fail_row: impl Fn(usize) -> usize) -> String {
    let rows = SAMPLE + 40 + columns * 3;
    let mut text = (0..columns)
        .map(|c| format!("c{c}"))
        .collect::<Vec<_>>()
        .join(",");
    text.push('\n');
    for row in 0..rows {
        for column in 0..columns {
            if column > 0 {
                text.push(',');
            }
            if row == fail_row(column) {
                text.push_str("n/a");
            } else {
                write!(text, "{}", row + column).unwrap();
            }
        }
        text.push('\n');
    }
    text
}

pub(super) fn notes(report: &ConvertReport) -> Vec<String> {
    report.notes.iter().map(|n| n.to_string()).collect()
}

pub(super) fn cell(position: usize, column: &str, value: &str) -> crate::error::RejectedCell {
    crate::error::RejectedCell {
        position,
        column: column.to_string(),
        value: value.to_string(),
    }
}

pub(super) fn rejecting(columns: &[(usize, &str, &str)]) -> IqlebError {
    IqlebError::ValueOutOfRange {
        column: columns[0].1.to_string(),
        also: columns[1..]
            .iter()
            .map(|(_, name, _)| name.to_string())
            .collect(),
        rejected: columns.iter().map(|&(p, n, v)| cell(p, n, v)).collect(),
        detail: Detail::foreign("Cannot parse 'x' as an integer at line 5"),
    }
}
