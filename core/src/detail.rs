use std::fmt;

mod display;
mod ours;
#[cfg(test)]
mod ours_sentences_tests;
mod tag;
#[cfg(test)]
pub(crate) mod tests;
mod units;

pub use ours::{Ours, RaisedMetadataLimit};
pub(crate) use units::comment_marker;
pub use units::{
    JsonOpen, LegacyText, ParquetStage, Position, SheetMeasure, TextEncoding, TextUnit, ValueType,
};

pub(crate) const TAG_FOREIGN: &str = "foreign";
pub(crate) const TAG_DOCUMENT_ENCRYPTED: &str = "document-encrypted";
pub(crate) const TAG_DOCUMENT_REFUSED: &str = "document-refused";
pub(crate) const OUTPUT_REPLACE_REFUSED_ADVICE: &str =
    ". The existing file can't be replaced: it may belong to another user in a sticky \
     folder, or be read-only or immutable. Choose another output name or folder (-o or \
     --output-dir on the command line), or remove the file, then try again.";
pub(crate) const TAG_OUTPUT_REPLACE_REFUSED: &str = "output-replace-refused";
pub(crate) const OPEN_FILE_LIMIT_ADVICE: &str =
    "The open-file limit is too low: raise it with `ulimit -n` or run fewer conversions at once (--jobs on the command line), then try again.";

pub(crate) const PARQUET_READABLE_CODECS: &str =
    "uncompressed, snappy, gzip, brotli, lz4, lz4_raw and zstd";

pub(crate) const TAG_NAME: &str = "name";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    Ours(Box<Ours>),

    Name(String),

    Foreign(String),

    None,
}

macro_rules! stated {
    ($($name:ident => $variant:ident,)*) => {
        $(pub(crate) fn $name(message: impl ToString) -> Self {
            Detail::ours(Ours::$variant {
                message: message.to_string(),
            })
        })*
    };
}

impl Detail {
    stated! {
        workbook_damaged => WorkbookDamaged,
        image_refused => ImageRefused,
        not_read_as_table => NotReadAsTable,
        csv_option_refused => CsvOptionRefused,
        people_refused => PeopleRefused,
        sqlite_refused => SqliteRefused,
        batch_over_budget => BatchOverBudget,
        ods_refused => OdsRefused,
        read_interrupted => ReadInterrupted,
        resources_held => ResourcesHeld,
        media_refused => MediaRefused,
        workbook_over_limit => WorkbookOverLimit,
        csv_parse_refused => CsvParseRefused,
        avro_refused => AvroRefused,
        read_refused => ReadRefused,
        json_refused => JsonRefused,
        memory_limit_refused => MemoryLimitRefused,
        output_refused => OutputRefused,
        xml_records_refused => XmlRecordsRefused,
        html_tables_refused => HtmlTablesRefused,
    }

    pub(crate) fn ours(ours: Ours) -> Self {
        Detail::Ours(Box::new(ours))
    }

    pub(crate) fn foreign(source: impl ToString) -> Self {
        Detail::Foreign(source.to_string())
    }

    pub(crate) fn name(name: impl Into<String>) -> Self {
        Detail::Name(name.into())
    }

    pub(crate) fn tag(&self) -> Option<&'static str> {
        match self {
            Detail::Ours(ours) => Some(ours.tag()),
            Detail::Name(_) => Some(TAG_NAME),
            Detail::Foreign(_) => Some(TAG_FOREIGN),
            Detail::None => None,
        }
    }

    pub(crate) fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Detail::Ours(ours) => ours.params(),
            _ => Vec::new(),
        }
    }
}

impl fmt::Display for Detail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Detail::Ours(ours) => ours.fmt(f),
            Detail::Name(text) | Detail::Foreign(text) => f.write_str(text),
            Detail::None => Ok(()),
        }
    }
}
