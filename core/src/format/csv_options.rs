use std::fmt;

use crate::{DialectProblem, IqlebError};

pub fn parse_delimiter(raw: &str) -> Option<u8> {
    let delimiter = if raw == "\\t" { "\t" } else { raw };
    match delimiter.as_bytes() {
        [b] => Some(*b),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodePage {
    Cp437,
    Cp720,
    Cp737,
    Cp850,
    Cp852,
    Cp857,
    Cp860,
    Cp861,
    Cp862,
    Cp863,
    Cp864,
    Cp865,
    Cp866,
    Windows874,
    Windows1250,
    Windows1251,
    Windows1253,
    Windows1254,
    Windows1255,
    Windows1256,
    Windows1257,
    Iso8859_6,
}

impl CodePage {
    pub const ALL: [Self; 22] = [
        Self::Cp437,
        Self::Cp720,
        Self::Cp737,
        Self::Cp850,
        Self::Cp852,
        Self::Cp857,
        Self::Cp860,
        Self::Cp861,
        Self::Cp862,
        Self::Cp863,
        Self::Cp864,
        Self::Cp865,
        Self::Cp866,
        Self::Windows874,
        Self::Windows1250,
        Self::Windows1251,
        Self::Windows1253,
        Self::Windows1254,
        Self::Windows1255,
        Self::Windows1256,
        Self::Windows1257,
        Self::Iso8859_6,
    ];

    pub fn tag(self) -> &'static str {
        match self {
            Self::Cp437 => "cp437",
            Self::Cp720 => "cp720",
            Self::Cp737 => "cp737",
            Self::Cp850 => "cp850",
            Self::Cp852 => "cp852",
            Self::Cp857 => "cp857",
            Self::Cp860 => "cp860",
            Self::Cp861 => "cp861",
            Self::Cp862 => "cp862",
            Self::Cp863 => "cp863",
            Self::Cp864 => "cp864",
            Self::Cp865 => "cp865",
            Self::Cp866 => "cp866",
            Self::Windows874 => "windows-874",
            Self::Windows1250 => "windows-1250",
            Self::Windows1251 => "windows-1251",
            Self::Windows1253 => "windows-1253",
            Self::Windows1254 => "windows-1254",
            Self::Windows1255 => "windows-1255",
            Self::Windows1256 => "windows-1256",
            Self::Windows1257 => "windows-1257",
            Self::Iso8859_6 => "iso-8859-6",
        }
    }

    pub fn number(self) -> u16 {
        match self {
            Self::Cp437 => 437,
            Self::Cp720 => 720,
            Self::Cp737 => 737,
            Self::Cp850 => 850,
            Self::Cp852 => 852,
            Self::Cp857 => 857,
            Self::Cp860 => 860,
            Self::Cp861 => 861,
            Self::Cp862 => 862,
            Self::Cp863 => 863,
            Self::Cp864 => 864,
            Self::Cp865 => 865,
            Self::Cp866 => 866,
            Self::Windows874 => 874,
            Self::Windows1250 => 1250,
            Self::Windows1251 => 1251,
            Self::Windows1253 => 1253,
            Self::Windows1254 => 1254,
            Self::Windows1255 => 1255,
            Self::Windows1256 => 1256,
            Self::Windows1257 => 1257,
            Self::Iso8859_6 => 28596,
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let lowered = raw.to_ascii_lowercase();
        Self::ALL.into_iter().find(|page| page.tag() == lowered)
    }
}

impl fmt::Display for CodePage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.number() {
            28596 => f.write_str("ISO-8859-6"),
            number @ 1250..=1257 | number @ 874 => write!(f, "Windows-{number}"),
            number => write!(f, "CP{number}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    Gbk,
    Big5,
    CodePage(CodePage),
}

impl InputEncoding {
    pub const TOKENS: [&'static str; 6] = [
        "utf-8",
        "utf-16le",
        "utf-16be",
        "windows-1252",
        "gbk",
        "big5",
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "utf-8" => Some(Self::Utf8),
            "utf-16le" => Some(Self::Utf16Le),
            "utf-16be" => Some(Self::Utf16Be),
            "windows-1252" => Some(Self::Windows1252),
            "gbk" => Some(Self::Gbk),
            "big5" => Some(Self::Big5),
            other => CodePage::parse(other).map(Self::CodePage),
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Windows1252 => "windows-1252",
            Self::Gbk => "gbk",
            Self::Big5 => "big5",
            Self::CodePage(page) => page.tag(),
        }
    }
}

impl fmt::Display for InputEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Utf8 => f.write_str("UTF-8"),
            Self::Utf16Le => f.write_str("UTF-16LE"),
            Self::Utf16Be => f.write_str("UTF-16BE"),
            Self::Windows1252 => f.write_str("Windows-1252"),
            Self::Gbk => f.write_str("GBK"),
            Self::Big5 => f.write_str("Big5"),
            Self::CodePage(page) => page.fmt(f),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    Text,
    Int64,
    Float64,
    Boolean,
    Date32,
    Timestamp,
}

impl ColumnType {
    pub(crate) fn ui_type(self) -> crate::UiType {
        match self {
            Self::Text => crate::UiType::String,
            Self::Int64 => crate::UiType::Integer,
            Self::Float64 => crate::UiType::Float,
            Self::Boolean => crate::UiType::Boolean,
            Self::Date32 => crate::UiType::Date,
            Self::Timestamp => crate::UiType::Timestamp,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Int64 => "Int64",
            Self::Float64 => "Float64",
            Self::Boolean => "Boolean",
            Self::Date32 => "Date32",
            Self::Timestamp => "Timestamp(us)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvOptions {
    pub encoding: Option<InputEncoding>,
    pub delimiter: Option<u8>,
    pub detect_delimiter: bool,
    pub detect_encoding: bool,
    pub quote: Option<u8>,
    pub escape: Option<u8>,
    pub comment: Option<u8>,
    pub has_header: bool,
    pub all_strings: bool,
    pub column_types: Vec<(String, ColumnType)>,
    pub fixed_widths: Option<std::sync::Arc<super::FixedWidths>>,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            encoding: None,
            delimiter: None,
            detect_delimiter: false,
            detect_encoding: false,
            quote: None,
            escape: None,
            comment: None,
            has_header: true,
            all_strings: false,
            column_types: Vec::new(),
            fixed_widths: None,
        }
    }
}

impl CsvOptions {
    pub(crate) fn input_encoding(&self, path: &std::path::Path) -> Option<InputEncoding> {
        self.encoding.or_else(|| {
            self.detect_encoding
                .then(|| crate::read::csv::guessed_encoding(path))
                .flatten()
        })
    }

    pub(crate) fn has_default_record_boundaries(&self) -> bool {
        self.quote.unwrap_or(b'"') == b'"' && self.escape.is_none() && self.comment.is_none()
    }

    pub(crate) fn validate_dialect(&self, delimiter: u8) -> Result<(), IqlebError> {
        let mut markers = vec![
            ("delimiter", delimiter),
            ("quote", self.quote.unwrap_or(b'"')),
        ];
        if let Some(escape) = self.escape {
            markers.push(("escape", escape));
        }
        if let Some(comment) = self.comment {
            markers.push(("comment", comment));
        }

        for (name, marker) in &markers {
            if marker.is_ascii_control() && *marker != b'\t' {
                return Err(IqlebError::InvalidCsvDialect {
                    problem: DialectProblem::ControlCharacter { marker: name },
                });
            }
        }

        for (index, (left_name, left)) in markers.iter().enumerate() {
            if let Some((right_name, _)) = markers
                .iter()
                .skip(index + 1)
                .find(|(_, right)| right == left)
            {
                return Err(IqlebError::InvalidCsvDialect {
                    problem: DialectProblem::SameMarker {
                        marker: left_name,
                        other: right_name,
                        value: *left,
                    },
                });
            }
        }
        Ok(())
    }
}
