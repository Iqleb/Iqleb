use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonOpen {
    String,
    Number,
    Word,
    AfterColon,
}

impl JsonOpen {
    pub(super) fn tag(self) -> &'static str {
        match self {
            JsonOpen::String => "string",
            JsonOpen::Number => "number",
            JsonOpen::Word => "word",
            JsonOpen::AfterColon => "colon",
        }
    }

    pub(crate) fn sentence(self) -> &'static str {
        match self {
            JsonOpen::String => "a string is not closed",
            JsonOpen::Number => "a number is not finished",
            JsonOpen::Word => "a word such as true, false or null is not finished",
            JsonOpen::AfterColon => "a value is missing after the colon",
        }
    }
}

pub(crate) fn comment_marker(block: bool) -> &'static str {
    if block {
        "`/* */`"
    } else {
        "`//`"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    JsonNull,
    JsonBoolean,
    JsonNumber,
    JsonString,
    JsonArray,
    JsonObject,

    Integer,
    Number,
    Boolean,

    SqliteNull,
    SqliteInteger,
    SqliteReal,
    SqliteText,
    SqliteBlob,
}

impl ValueType {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            ValueType::JsonNull => "json-null",
            ValueType::JsonBoolean => "json-boolean",
            ValueType::JsonNumber => "json-number",
            ValueType::JsonString => "json-string",
            ValueType::JsonArray => "json-array",
            ValueType::JsonObject => "json-object",
            ValueType::Integer => "integer",
            ValueType::Number => "number",
            ValueType::Boolean => "boolean",
            ValueType::SqliteNull => "sqlite-null",
            ValueType::SqliteInteger => "sqlite-integer",
            ValueType::SqliteReal => "sqlite-real",
            ValueType::SqliteText => "sqlite-text",
            ValueType::SqliteBlob => "sqlite-blob",
        }
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ValueType::JsonNull => "null",
            ValueType::JsonBoolean => "a boolean",
            ValueType::JsonNumber => "a number",
            ValueType::JsonString => "a string",
            ValueType::JsonArray => "an array",
            ValueType::JsonObject => "an object",
            ValueType::Integer => "integer",
            ValueType::Number => "number",
            ValueType::Boolean => "boolean",
            ValueType::SqliteNull => "null",
            ValueType::SqliteInteger => "integer",
            ValueType::SqliteReal => "real",
            ValueType::SqliteText => "text",
            ValueType::SqliteBlob => "blob",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextUnit {
    RowGroup,
    RecordBatch,
    Stripe,
    Row,
}

impl TextUnit {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            TextUnit::RowGroup => "row-group",
            TextUnit::RecordBatch => "record-batch",
            TextUnit::Stripe => "stripe",
            TextUnit::Row => "row",
        }
    }
}

impl fmt::Display for TextUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TextUnit::RowGroup => "row group",
            TextUnit::RecordBatch => "record batch",
            TextUnit::Stripe => "stripe",
            TextUnit::Row => "row",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Record(usize),

    Line(usize),
}

impl Position {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Position::Record(_) => "record",
            Position::Line(_) => "line",
        }
    }

    pub(crate) fn number(self) -> usize {
        match self {
            Position::Record(n) | Position::Line(n) => n,
        }
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Position::Record(n) => write!(f, "record {n}"),
            Position::Line(n) => write!(f, "line {n}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf16Le,
    Utf16Be,
    Utf32Le,
    Utf32Be,
    Other,
}

impl TextEncoding {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            TextEncoding::Utf16Le => "utf-16le",
            TextEncoding::Utf16Be => "utf-16be",
            TextEncoding::Utf32Le => "utf-32le",
            TextEncoding::Utf32Be => "utf-32be",
            TextEncoding::Other => "other",
        }
    }
}

impl fmt::Display for TextEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TextEncoding::Utf16Le => "UTF-16LE",
            TextEncoding::Utf16Be => "UTF-16BE",
            TextEncoding::Utf32Le => "UTF-32LE",
            TextEncoding::Utf32Be => "UTF-32BE",
            TextEncoding::Other => "an encoding other than UTF-8",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyText {
    Unknown,
    NonLatin,
    DoubleByte,
}

impl LegacyText {
    pub fn of(bytes: &[u8]) -> Self {
        let runs: Vec<&[u8]> = bytes
            .split(|&byte| byte < 0x80)
            .filter(|run| !run.is_empty())
            .collect();
        let pairs = |run: &&[u8]| {
            run.len().is_multiple_of(2)
                && run.chunks(2).all(|pair| {
                    (0xA1..=0xF7).contains(&pair[0]) && (0xA1..=0xFE).contains(&pair[1])
                })
        };
        if !runs.is_empty() && runs.iter().all(pairs) {
            LegacyText::DoubleByte
        } else if runs
            .iter()
            .any(|run| run.windows(3).any(|w| w.iter().all(|&byte| byte >= 0xC0)))
        {
            LegacyText::NonLatin
        } else {
            LegacyText::Unknown
        }
    }

    pub(crate) fn tag(self) -> Option<&'static str> {
        match self {
            LegacyText::Unknown => None,
            LegacyText::NonLatin => Some("non-latin"),
            LegacyText::DoubleByte => Some("double-byte"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetMeasure {
    Declares,

    Spans,
}

impl SheetMeasure {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            SheetMeasure::Declares => "declares",
            SheetMeasure::Spans => "spans",
        }
    }
}

impl fmt::Display for SheetMeasure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.tag())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParquetStage {
    FooterPreflight,
    FooterDecode,
    PageHeaders,
    PageData,
}

impl ParquetStage {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            ParquetStage::FooterPreflight => "footer-preflight",
            ParquetStage::FooterDecode => "footer-decode",
            ParquetStage::PageHeaders => "page-headers",
            ParquetStage::PageData => "page-data",
        }
    }
}

impl fmt::Display for ParquetStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ParquetStage::FooterPreflight => "the footer metadata pre-flight could not run",
            ParquetStage::FooterDecode => "its footer metadata could not be decoded",
            ParquetStage::PageHeaders => "its page headers could not be validated",
            ParquetStage::PageData => "a page could not be decoded",
        })
    }
}
