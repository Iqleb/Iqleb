use crate::{Detail, IqlebError};

pub(super) use super::super::damaged::xml_error;

pub(super) fn parse_error(what: &str) -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::workbook_damaged(format!("could not parse {what} in sheet XML")),
    }
}

pub(super) fn truncated_error() -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::workbook_damaged("truncated sheet XML"),
    }
}
