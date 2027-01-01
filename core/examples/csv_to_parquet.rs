use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

pub fn csv_to_parquet(input: &Path, output: &Path) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    convert(input, output, &options, |_progress| {})
}

pub fn paths(mut arguments: impl Iterator<Item = OsString>) -> Option<(OsString, OsString)> {
    arguments.next()?;
    Some((arguments.next()?, arguments.next()?))
}

fn main() -> ExitCode {
    let Some((input, output)) = paths(std::env::args_os()) else {
        eprintln!("usage: csv_to_parquet <input.csv> <output.parquet>");
        return ExitCode::from(2);
    };
    match csv_to_parquet(Path::new(&input), Path::new(&output)) {
        Ok(report) => {
            println!("{} rows", report.rows);
            for note in &report.notes {
                println!("note: {note}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error} ({})", error.kind());
            ExitCode::FAILURE
        }
    }
}
