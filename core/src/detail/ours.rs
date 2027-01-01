use super::{
    JsonOpen, LegacyText, ParquetStage, Position, SheetMeasure, TextEncoding, TextUnit, ValueType,
};
use crate::format::InputEncoding;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ours {
    QualityRange,
    JsonArrayOfObjects,
    SqliteDatabase,
    ExcelWritableSpreadsheet,
    TabularData,
    ObjectOrArrayOfObjects,

    NoHeaderRow,

    SheetIsEmpty {
        sheet: String,
        errors_only: bool,
    },

    SheetIsChart {
        sheet: String,
    },

    SheetIsDialog {
        sheet: String,
    },

    SheetIsMacro {
        sheet: String,
    },

    NoSheetHoldsCells {
        sheets: String,
    },

    JsonArrayHasNoRecords,

    NoJsonLines,

    TableHasNoColumns {
        table: String,
    },

    QualityGiven {
        given: String,
    },

    DimensionOutsideGrid {
        sheet: String,
        dim: String,
        columns: String,
        rows: String,
    },

    DimensionReversed {
        sheet: String,
        dim: String,
    },

    OdsCellOutsideGrid {
        sheet: String,
        columns: String,
        rows: String,
    },

    JsonRecordNotObject {
        record: usize,
        found: ValueType,
    },

    JsonlLineNotObject {
        line: usize,
        found: ValueType,
    },

    JsonlLineNotJson {
        line: usize,
        col: usize,
        message: String,
    },

    LooksLikeJsonLines {
        line: usize,
        col: usize,
        wrapper: String,
    },

    SqliteHeaderMissing,
    SqliteFileEndsBeforeHeaderSize,
    SqliteDatabaseDamaged,
    SqlitePathNotUnicode,
    SqlitePathAliased,
    SqliteHotJournal,
    SqliteWalNeedsWritableFolder,

    ImagesAreNotTabular,

    OrcTopLevelNotStruct {
        root: String,
    },
    OrcUndecodable,

    OrcCodecUnsupported {
        codec: String,
    },
    OrcColumnUndecodable {
        column: String,
    },

    ExcelUndecodable,

    ZipPackageDamaged,

    ParquetPanicked {
        what: ParquetStage,
    },

    ParquetFooterOverruns {
        message: String,
    },

    ArrowIpcDamaged {
        message: String,
    },

    InputVariantUnsupported {
        message: String,
    },

    OdsOutputTooLarge {
        message: String,
    },

    SplitTooManySheets {
        limit: u64,
    },

    SplitColumnNotFound {
        column: String,
        available: String,
        closest: Option<String>,
    },

    SplitPendingRows {
        limit: String,
    },

    SqliteSchemaTooLarge {
        message: String,
    },

    WorkbookDamaged {
        message: String,
    },

    ImageDamaged {
        message: String,
    },

    ImageRefused {
        message: String,
    },

    NotReadAsTable {
        message: String,
    },

    CsvOptionRefused {
        message: String,
    },

    PeopleRefused {
        message: String,
    },

    ReadInterrupted {
        message: String,
    },

    SqliteRefused {
        message: String,
    },

    ResourcesHeld {
        message: String,
    },

    MediaRefused {
        message: String,
    },

    BatchOverBudget {
        message: String,
    },

    CsvParseRefused {
        message: String,
    },

    XmlRecordsRefused {
        message: String,
    },

    HtmlTablesRefused {
        message: String,
    },

    OdsRefused {
        message: String,
    },

    WorkbookOverLimit {
        message: String,
    },

    AvroRefused {
        message: String,
    },

    ReadRefused {
        message: String,
    },

    JsonRefused {
        message: String,
    },

    MemoryLimitRefused {
        message: String,
    },

    OutputRefused {
        message: String,
    },

    ParquetCodecUnsupported {
        codec: String,
    },

    ParquetWideInteger {
        column: String,
        bits: i32,
    },

    ParquetEncodingUnsupported {
        encoding: String,
    },

    ParquetFlbaTimestamp {
        column: String,
    },

    ParquetHeaderOverBudget,

    ParquetHeaderOverruns {
        message: String,
    },
    ParquetBitPackedLevels,
    ParquetDataPageDamaged,
    ParquetPageChecksumMismatch {
        column: String,
        row_group: u64,
    },
    ParquetDeltaLengthsInvalid {
        column: String,
        row_group: u64,
    },
    ParquetFooterDamaged,
    ParquetArrowSchemaDamaged,
    ParquetFileEndsBeforeFooter,

    JsonTopLevelNotArray,
    JsonTopLevelObjectHasNoArray,
    JsonArrayNotClosed,
    JsonNestedArrayNotClosed,
    JsonObjectNotClosed,
    JsonExpectedColon {
        line: usize,
        col: usize,
    },
    JsonExpectedStringKey {
        line: usize,
        col: usize,
    },
    JsonExpectedTopLevelObject,
    JsonWrappedKeyNotFound,
    JsonWrappedKeyNotArray,
    JsonInvalidObjectKey {
        line: usize,
        col: usize,
    },
    JsonExpectedValue {
        line: usize,
        col: usize,
    },
    JsonDamaged {
        line: usize,
        col: usize,
    },
    JsonNestedTooDeep,
    JsonMaybeDelimitedText {
        line: usize,
        col: usize,
        wrapper: String,
    },
    JsonComment {
        block: bool,
        line: usize,
        col: usize,
    },
    JsonCutShort {
        open: JsonOpen,
        line: usize,
        col: usize,
    },

    ExcelSheetTooBig {
        sheet: String,
        verb: SheetMeasure,
        cells: String,
        size: String,
        limit: String,
    },

    ExcelSheetExtentTooBig {
        sheet: String,
        cells: String,
        limit: String,
    },

    CsvRowFieldCount {
        line: usize,
        expected: usize,
        found: usize,
    },

    CsvTitleAboveHeader {
        line: usize,
        found: usize,
        first_line: usize,
        first_found: usize,
        keeps_one_column: bool,
    },

    ExcelSheetDimensionsDamaged {
        sheet: String,
        cells: String,
        limit: String,
    },

    ImageHeaderTooBig {
        width: u32,
        height: u32,
        size: String,
        limit: String,
    },

    ImageDecoderLimits {
        max_dimension: String,
        max_alloc: String,
        message: String,
    },

    ImageTooWide {
        size: String,
        limit: String,
    },

    ImageTooTall {
        size: String,
        limit: String,
    },

    DecodedPixelBufferDimensions,

    JsonValueWrongType {
        wanted: ValueType,
        found: String,
        at: Position,
    },

    JsonLateKey {
        key: String,
        at: Option<Position>,
    },

    SqliteUnexpectedClass {
        class: ValueType,
    },

    SqliteTextNotUtf8 {
        table: String,
        rowid: Option<i64>,
        row: u64,
        offset: usize,
        byte: u8,
    },

    ColumnTextNotUtf8 {
        column: String,
        place: Option<(TextUnit, u64)>,
    },

    OutputDirectoryReservationFailed {
        message: String,
    },

    OutputOpenFileLimit {
        message: String,
    },

    InputOpenFileLimit {
        message: String,
    },

    OutputNotRegularFile,

    OutputNameRejected {
        message: String,
    },

    OutputReplaceRefused {
        message: String,
    },

    ParquetEncodeWorkersTerminated,

    LosslessJpegIsLossy,
    LosslessGifIsQuantized,
    LosslessImageColorUnsupported {
        color: String,
    },
    LosslessApngReadAt8Bit {
        color: String,
    },

    JpegVariantUnsupported {
        variant: String,
    },

    BmpVariantUnsupported {
        variant: String,
    },

    TiffPageUnsupported {
        page: usize,
        variant: String,
    },

    ImageHoldsOtherFormat {
        actual: String,
        extension: String,
    },

    ComicPageHoldsOtherFormat {
        entry: String,
        actual: String,
        extension: String,
    },

    ImageChunkChecksum {
        chunk: String,
    },

    PdfTooManyPages {
        limit: String,
    },

    PdfOutputTooLarge,

    TablePdfTextLimit {
        limit: String,
    },

    TablePdfCellLimit {
        limit: String,
        row: usize,
        column: usize,
    },

    TablePdfGlyphLimit {
        limit: String,
    },

    TablePdfRowTooTall {
        row: usize,
    },

    JsonTooManyFields {
        limit: usize,
        at: Position,
    },

    JsonSchemaTooLarge {
        limit: String,
        at: Position,
    },

    JsonRecordTooLarge {
        limit: String,
        at: Position,
    },

    JsonMemberTooLarge {
        key: String,
        limit: String,
    },

    JsonKeyTooLarge {
        limit: String,
    },

    NestedCellTooLarge {
        column: String,
        limit: String,
    },

    ExcelDateTimeUnparseable {
        value: String,
    },

    QuotedFieldNotClosed {
        line: usize,
    },

    TextAfterClosingQuote {
        line: usize,
        closing_line: usize,
    },

    NotUtf8 {
        encoding: TextEncoding,
        line: usize,
        byte: Option<u8>,
        declarable: bool,
    },

    NotUtf8Delimited {
        line: usize,
        byte: Option<u8>,
        legacy: LegacyText,
    },

    InvalidEncodedText {
        encoding: InputEncoding,
        line: usize,
        offset: u64,
        byte: Option<u8>,
    },

    EncodingConflict {
        declared: InputEncoding,
        found: InputEncoding,
    },

    AvroAllocationLimit {
        size: Option<String>,
        limit: String,
    },

    AvroValueOverLimit {
        size: String,
        limit: String,
    },
    AvroDataBlockDamaged,
    AvroHeaderDamaged,
    AvroSchemaDamaged,
    FileEndsEarly,

    CompressedDataDamaged,

    DecoderMemoryLimit {
        codec: &'static str,
        declared: Option<String>,
        limit: String,
    },

    MemoryRequirement {
        stage: String,
        required_mib: Option<u64>,
        limit_mib: u64,
        suggest_mib: Option<u64>,
    },
    ParquetMetadataLimit {
        columns: u64,
        row_groups: u64,
        chunks: u64,
        limit_chunks: u64,
        raised: Option<RaisedMetadataLimit>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaisedMetadataLimit {
    pub suggest_mib: u64,
    pub max_chunks: u64,
}
