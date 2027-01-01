use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, SheetSelector};
use std::path::Path;

pub fn csv_text(book: &Path) -> Result<String, IqlebError> {
    sheet_csv(book, None)
}

pub fn sheet_csv(book: &Path, sheet: Option<SheetSelector>) -> Result<String, IqlebError> {
    let output = book.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).expect("read CSV output"))
}
