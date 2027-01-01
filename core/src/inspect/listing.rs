use crate::format::{InputFormat, Sheet, SheetSelector};
use crate::{read, IqlebError};
use std::path::Path;

pub fn sheet_names(input: &Path) -> Result<Vec<String>, IqlebError> {
    let format = InputFormat::from_path(input)?;
    read::refuse_empty_file(input)?;
    read::sheet_names(input, format)
}

pub fn check_listed_selector(
    input: &Path,
    format: InputFormat,
    selector: &SheetSelector,
) -> Result<(), IqlebError> {
    match format {
        InputFormat::Sqlite => read::sqlite::check_table(input, Some(selector)),
        InputFormat::Icalendar => read::people::icalendar_table(input, Some(selector)).map(|_| ()),
        InputFormat::Xpt => read::xpt::resolve(input, Some(selector)).map(|_| ()),
        InputFormat::Xml => read::xml_records::resolve(input, Some(selector)).map(|_| ()),
        InputFormat::HtmlTables => read::html_tables::resolve(input, Some(selector)).map(|_| ()),
        InputFormat::Gpx => read::geodata::resolve(input, format, Some(selector)).map(|_| ()),
        InputFormat::Geopackage => {
            read::geodata::geopackage::resolve(input, Some(selector)).map(|_| ())
        }
        InputFormat::Mbox => crate::convert::check_mailbox_selector(input, selector),
        _ if format.is_workbook() => {
            read::excel::check_listed_selector(input, format, Some(selector))
        }
        _ => Ok(()),
    }
}

pub fn sheets(input: &Path) -> Result<Vec<Sheet>, IqlebError> {
    let format = InputFormat::from_path(input)?;
    read::refuse_empty_file(input)?;
    read::sheets(input, format)
}

#[doc(hidden)]
pub fn workbook_part_reads() -> usize {
    read::dimensions::workbook_part_reads()
}

pub fn sheet_may_hold_data(input: &Path, sheet: &str, budget: &mut u64) -> bool {
    read::excel::sheet_may_hold_data(input, sheet, budget)
}
