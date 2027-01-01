use super::{AddonCode, IqlebError};

macro_rules! error_kinds {
    ($($variant:ident $pattern:tt => $kind:literal,)+) => {
                impl IqlebError {
            pub const KINDS: &'static [&'static str] = &[$($kind),+];

            pub fn kind(&self) -> &'static str {
                match self {
                    $(IqlebError::$variant $pattern => $kind,)+
                }
            }
        }
    };
}

error_kinds! {
    Io { .. } => "io",
    UnsupportedInputFormat(_) => "unsupported-input",
    UnsupportedCompressedInput(_) => "unsupported-compressed-input",
    MissingAddon(_) => "missing-addon",
    Addon { code: AddonCode::Disabled, .. } => "addon-disabled",
    Addon { code: AddonCode::Changed, .. } => "addon-changed",
    Addon { code: AddonCode::Incompatible, .. } => "addon-incompatible",
    Addon { code: AddonCode::Crashed, .. } => "addon-crashed",
    Addon { code: AddonCode::Timeout, .. } => "addon-timeout",
    Addon { code: AddonCode::Protocol, .. } => "addon-protocol",
    Addon { code: AddonCode::OutputRejected, .. } => "addon-output-rejected",
    Addon { code: AddonCode::ProgramMissing, .. } => "program-missing",
    Addon { code: AddonCode::SandboxUnavailable, .. } => "sandbox-unavailable",
    Addon { code: AddonCode::Refused(_), .. } => "addon-refused",
    UnsupportedConversion { .. } => "unsupported-conversion",
    DuplicateColumn { .. } => "duplicate-column",
    OutputIsInput { .. } => "output-is-input",
    UnsupportedCompressedOutput { .. } => "unsupported-compressed-output",
    EmptyInput { .. } => "empty-input",
    InvalidData { .. } => "invalid-data",
    SheetNotFound { .. } => "sheet-not-found",
    SheetIndexOutOfRange { .. } => "sheet-index-out-of-range",
    TableNotFound { .. } => "table-not-found",
    TableIndexOutOfRange { .. } => "table-index-out-of-range",
    FrameIndexOutOfRange { .. } => "frame-index-out-of-range",
    InvalidPageSelector { .. } => "invalid-page-selector",
    NoLosslessMode { .. } => "no-lossless-mode",
    ExcelRowLimit { .. } => "excel-row-limit",
    ExcelDateOutOfRange { .. } => "excel-date-out-of-range",
    ExcelColumnLimit { .. } => "excel-column-limit",
    JsonFieldLimit { .. } => "json-field-limit",
    JsonSchemaLimit { .. } => "json-schema-limit",
    JsonRecordLimit { .. } => "json-record-limit",
    ExcelCellLength { .. } => "excel-cell-length",
    DecompressionBomb { .. } => "decompression-bomb",
    NeedsMemory { .. } => "needs-memory",
    UnsupportedParquetColumn { .. } => "unsupported-parquet-column",
    UnsupportedArrowColumn { .. } => "unsupported-arrow-column",
    SchemaTooDeep { .. } => "schema-too-deep",
    ValueOutOfRange { .. } => "value-out-of-range",
    TemporalOutOfRange { .. } => "temporal-out-of-range",
    MapKeyCollision { .. } => "map-key-collision",
    DocumentRefused { .. } => "document-refused",
    Cancelled { .. } => "cancelled",
    VerifyMismatch { .. } => "verify-mismatch",
    ReadFailed { .. } => "read-failed",
    WriteFailed { .. } => "write-failed",
    VerifyReadFailed { .. } => "verify-read-failed",
    VerifyImageMismatch { .. } => "verify-image-mismatch",
    InvalidRowGroupSize { .. } => "invalid-row-group-size",
    InvalidZstdLevel { .. } => "invalid-zstd-level",
    UnknownCodec { .. } => "unknown-codec",
    UnsupportedStreamingOutput { .. } => "unsupported-streaming-output",
    UnsupportedOutputDelimiter { .. } => "unsupported-output-delimiter",
    InvalidOutputDelimiter { .. } => "invalid-output-delimiter",
    InvalidCsvDialect { .. } => "invalid-csv-dialect",
    InvalidLineEnding { .. } => "invalid-line-ending",
    FidelityLoss { .. } => "fidelity-loss",
    AudioRefused { .. } => "audio-refused",
    ArchiveRefused { .. } => "archive-refused",
    VideoRefused { .. } => "video-refused",
    FontRefused { .. } => "font-refused",
    ModelRefused { .. } => "model-refused",
}
