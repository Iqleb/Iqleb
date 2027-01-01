use super::*;
use crate::format::InputEncoding;

pub(crate) fn one_of_each_ours() -> Vec<Ours> {
    vec![
        Ours::QualityRange,
        Ours::JsonArrayOfObjects,
        Ours::SqliteDatabase,
        Ours::ExcelWritableSpreadsheet,
        Ours::TabularData,
        Ours::ObjectOrArrayOfObjects,
        Ours::NoHeaderRow,
        Ours::SheetIsEmpty {
            sheet: "Sheet1".into(),
            errors_only: false,
        },
        Ours::SheetIsChart {
            sheet: "Chart1".into(),
        },
        Ours::SheetIsDialog {
            sheet: "Dialog1".into(),
        },
        Ours::SheetIsMacro {
            sheet: "Macro1".into(),
        },
        Ours::NoSheetHoldsCells {
            sheets: "1 chart sheet (Chart1)".into(),
        },
        Ours::JsonArrayHasNoRecords,
        Ours::NoJsonLines,
        Ours::TableHasNoColumns {
            table: "orders".into(),
        },
        Ours::QualityGiven { given: "0".into() },
        Ours::DimensionOutsideGrid {
            sheet: "Sheet1".into(),
            dim: "A1:XFE1".into(),
            columns: "16,384".into(),
            rows: "1,048,576".into(),
        },
        Ours::DimensionReversed {
            sheet: "Sheet1".into(),
            dim: "C5:A1".into(),
        },
        Ours::OdsCellOutsideGrid {
            sheet: "Sheet1".into(),
            columns: "16,384".into(),
            rows: "1,048,576".into(),
        },
        Ours::JsonRecordNotObject {
            record: 3,
            found: ValueType::JsonNumber,
        },
        Ours::JsonlLineNotObject {
            line: 17,
            found: ValueType::JsonArray,
        },
        Ours::JsonlLineNotJson {
            line: 17,
            col: 1,
            message: "expected value".into(),
        },
        Ours::LooksLikeJsonLines {
            line: 2,
            col: 1,
            wrapper: ".gz".into(),
        },
        Ours::SqliteHeaderMissing,
        Ours::SqliteFileEndsBeforeHeaderSize,
        Ours::SqliteDatabaseDamaged,
        Ours::SqlitePathNotUnicode,
        Ours::SqlitePathAliased,
        Ours::SqliteHotJournal,
        Ours::SqliteWalNeedsWritableFolder,
        Ours::ImagesAreNotTabular,
        Ours::OrcTopLevelNotStruct {
            root: "bigint".into(),
        },
        Ours::OrcUndecodable,
        Ours::OrcCodecUnsupported {
            codec: "LZO".into(),
        },
        Ours::OrcColumnUndecodable {
            column: "event_time".into(),
        },
        Ours::ExcelUndecodable,
        Ours::ZipPackageDamaged,
        Ours::ParquetPanicked {
            what: ParquetStage::FooterDecode,
        },
        Ours::ParquetFooterOverruns {
            message: "stopped 39 bytes into 608".into(),
        },
        Ours::ArrowIpcDamaged {
            message: "the footer or schema of the Arrow IPC file is damaged".into(),
        },
        Ours::InputVariantUnsupported {
            message: "the Avro codec 'xz' isn't supported".into(),
        },
        Ours::OdsOutputTooLarge {
            message: "the table's content.xml would be larger than the limit".into(),
        },
        Ours::SplitTooManySheets { limit: 200 },
        Ours::SplitColumnNotFound {
            column: "Citty".into(),
            available: "'id', 'City', 'amount', …".into(),
            closest: Some("City".into()),
        },
        Ours::SplitPendingRows {
            limit: "256.0 MiB".into(),
        },
        Ours::SqliteSchemaTooLarge {
            message: "its schema counts as 60,001 schema objects, and Iqleb reads at most 60,000"
                .into(),
        },
        Ours::WorkbookDamaged {
            message: "its FAT sectors cannot be read".into(),
        },
        Ours::ImageDamaged {
            message: "the PNG data is damaged".into(),
        },
        Ours::ImageRefused {
            message: "no images to put in the icon".into(),
        },
        Ours::NotReadAsTable {
            message: "audio files convert through the audio path, not as tables".into(),
        },
        Ours::CsvOptionRefused {
            message: "column 'a' is given a declared type more than once".into(),
        },
        Ours::PeopleRefused {
            message: "a contact file has no BEGIN:VCARD line".into(),
        },
        Ours::ReadInterrupted {
            message: "the file changed while it was being read".into(),
        },
        Ours::SqliteRefused {
            message: "table 'a' needs the SQLite module 'm', which this build of Iqleb doesn't include".into(),
        },
        Ours::ResourcesHeld {
            message: "process conversion resources are held by an active progress callback; retry this file after the callback returns".into(),
        },
        Ours::MediaRefused {
            message: "a comic archive puts every page image in the PDF, so no page can be chosen (--page on the command line)".into(),
        },
        Ours::BatchOverBudget {
            message: "a record batch decompresses to 64 MiB, above the 32 MiB that can be decoded at once".into(),
        },
        Ours::CsvParseRefused {
            message: "Cannot parse 'x' as a number at line 10022".into(),
        },
        Ours::XmlRecordsRefused {
            message: "it has no element below the root to read as a record".into(),
        },
        Ours::HtmlTablesRefused {
            message: "it has no <table> element to read".into(),
        },
        Ours::OdsRefused {
            message: "column 'a' contains U+000B, a character an XML document such as ODS content can't hold".into(),
        },
        Ours::WorkbookOverLimit {
            message: "one sheet cell exceeds the limit of 100 bytes of XML".into(),
        },
        Ours::AvroRefused {
            message: "one Avro record expands past the 67108864-byte batch safety limit".into(),
        },
        Ours::ReadRefused {
            message: "the file has extra bytes after the end of the compressed data, starting at byte 41".into(),
        },
        Ours::JsonRefused {
            message: "the array under key 'results' holds a number at record 2 rather than an object".into(),
        },
        Ours::MemoryLimitRefused {
            message: "pipeline batch requires 300 MiB; the address-space limit (ulimit -v) binds and leaves 100 MiB after 64 MiB of overhead; raising it to 307200 KiB or more would allow it".into(),
        },
        Ours::OutputRefused {
            message: "verification is not available for PDF output".into(),
        },
        Ours::ParquetCodecUnsupported {
            codec: "LZO".into(),
        },
        Ours::ParquetWideInteger {
            column: "a".into(),
            bits: 128,
        },
        Ours::ParquetEncodingUnsupported {
            encoding: "ALP".into(),
        },
        Ours::ParquetFlbaTimestamp { column: "a".into() },
        Ours::ParquetHeaderOverBudget,
        Ours::ParquetHeaderOverruns {
            message: "end of input".into(),
        },
        Ours::ParquetBitPackedLevels,
        Ours::ParquetDataPageDamaged,
        Ours::ParquetPageChecksumMismatch {
            column: "a".into(),
            row_group: 1,
        },
        Ours::ParquetDeltaLengthsInvalid {
            column: "a".into(),
            row_group: 1,
        },
        Ours::ParquetFooterDamaged,
        Ours::ParquetArrowSchemaDamaged,
        Ours::ParquetFileEndsBeforeFooter,
        Ours::AvroDataBlockDamaged,
        Ours::AvroHeaderDamaged,
        Ours::AvroSchemaDamaged,
        Ours::FileEndsEarly,
        Ours::CompressedDataDamaged,
        Ours::JsonTopLevelNotArray,
        Ours::JsonTopLevelObjectHasNoArray,
        Ours::JsonArrayNotClosed,
        Ours::JsonNestedArrayNotClosed,
        Ours::JsonObjectNotClosed,
        Ours::JsonExpectedColon { line: 3, col: 9 },
        Ours::JsonExpectedStringKey { line: 3, col: 9 },
        Ours::JsonExpectedTopLevelObject,
        Ours::JsonWrappedKeyNotFound,
        Ours::JsonWrappedKeyNotArray,
        Ours::JsonInvalidObjectKey { line: 3, col: 9 },
        Ours::JsonExpectedValue { line: 3, col: 9 },
        Ours::JsonDamaged { line: 3, col: 9 },
        Ours::JsonNestedTooDeep,
        Ours::JsonMaybeDelimitedText {
            line: 3,
            col: 9,
            wrapper: ".gz".into(),
        },
        Ours::JsonComment {
            block: true,
            line: 3,
            col: 9,
        },
        Ours::JsonCutShort {
            open: JsonOpen::String,
            line: 3,
            col: 9,
        },
        Ours::ExcelSheetTooBig {
            sheet: "Sheet1".into(),
            verb: SheetMeasure::Declares,
            cells: "100,000,000".into(),
            size: "3.0 GiB".into(),
            limit: "2.0 GiB".into(),
        },
        Ours::ExcelSheetExtentTooBig {
            sheet: "Sheet1".into(),
            cells: "17,179,869,184".into(),
            limit: "1,073,741,824".into(),
        },
        Ours::CsvRowFieldCount {
            line: 3,
            expected: 2,
            found: 3,
        },
        Ours::CsvTitleAboveHeader {
            line: 3,
            found: 2,
            first_line: 1,
            first_found: 1,
            keeps_one_column: true,
        },
        Ours::ExcelSheetDimensionsDamaged {
            sheet: "Sheet1".into(),
            cells: "4,294,967,296".into(),
            limit: "16,777,216".into(),
        },
        Ours::ImageHeaderTooBig {
            width: 60_000,
            height: 60_000,
            size: "13.4 GiB".into(),
            limit: "2.0 GiB".into(),
        },
        Ours::ImageDecoderLimits {
            max_dimension: "65535".into(),
            max_alloc: "1.0 GiB".into(),
            message: "Image is too large".into(),
        },
        Ours::ImageTooWide {
            size: "40,000".into(),
            limit: "32,768".into(),
        },
        Ours::ImageTooTall {
            size: "40,000".into(),
            limit: "32,768".into(),
        },
        Ours::DecodedPixelBufferDimensions,
        Ours::JsonValueWrongType {
            wanted: ValueType::Integer,
            found: "9e99".into(),
            at: Position::Record(3),
        },
        Ours::JsonLateKey {
            key: "b".into(),
            at: Some(Position::Record(10_001)),
        },
        Ours::ColumnTextNotUtf8 {
            column: "person.name".into(),
            place: Some((TextUnit::RowGroup, 2)),
        },
        Ours::SqliteUnexpectedClass {
            class: ValueType::SqliteBlob,
        },
        Ours::SqliteTextNotUtf8 {
            table: "customers".into(),
            rowid: Some(500),
            row: 500,
            offset: 3,
            byte: 0xE9,
        },
        Ours::OutputDirectoryReservationFailed {
            message: "permission denied".into(),
        },
        Ours::OutputOpenFileLimit {
            message: "Too many open files (os error 24)".into(),
        },
        Ours::InputOpenFileLimit {
            message: "Too many open files (os error 24)".into(),
        },
        Ours::OutputNotRegularFile,
        Ours::OutputNameRejected {
            message: "File name too long (os error 36)".into(),
        },
        Ours::OutputReplaceRefused {
            message: "Operation not permitted (os error 1)".into(),
        },
        Ours::ParquetEncodeWorkersTerminated,
        Ours::LosslessJpegIsLossy,
        Ours::LosslessGifIsQuantized,
        Ours::LosslessImageColorUnsupported {
            color: "L16".into(),
        },
        Ours::LosslessApngReadAt8Bit {
            color: "Rgba16".into(),
        },
        Ours::JpegVariantUnsupported {
            variant: "arithmetic-coded (SOF9)".into(),
        },
        Ours::BmpVariantUnsupported {
            variant: "OS/2 v2 header".into(),
        },
        Ours::TiffPageUnsupported {
            page: 3,
            variant: "compression method Fax3 is unsupported".into(),
        },
        Ours::ImageHoldsOtherFormat {
            actual: "WebP".into(),
            extension: "webp".into(),
        },
        Ours::ComicPageHoldsOtherFormat {
            entry: "art/2.jpg".into(),
            actual: "PNG".into(),
            extension: "png".into(),
        },
        Ours::ImageChunkChecksum {
            chunk: "IDAT".into(),
        },
        Ours::PdfTooManyPages {
            limit: "10,000".into(),
        },
        Ours::PdfOutputTooLarge,
        Ours::JsonTooManyFields {
            limit: 4_096,
            at: Position::Record(4_097),
        },
        Ours::JsonSchemaTooLarge {
            limit: "1.0 MiB".into(),
            at: Position::Line(120),
        },
        Ours::JsonRecordTooLarge {
            limit: "16.0 MiB".into(),
            at: Position::Line(3),
        },
        Ours::JsonMemberTooLarge {
            key: "meta".into(),
            limit: "16.0 MiB".into(),
        },
        Ours::JsonKeyTooLarge {
            limit: "16.0 MiB".into(),
        },
        Ours::NestedCellTooLarge {
            column: "line_items".into(),
            limit: "16.0 MiB".into(),
        },
        Ours::ExcelDateTimeUnparseable {
            value: "2024-13-45T99:99:99".into(),
        },
        Ours::QuotedFieldNotClosed { line: 2 },
        Ours::TextAfterClosingQuote {
            line: 2,
            closing_line: 4,
        },
        Ours::NotUtf8 {
            encoding: TextEncoding::Other,
            line: 2,
            byte: Some(0xEB),
            declarable: false,
        },
        Ours::NotUtf8Delimited {
            line: 2,
            byte: Some(0xEB),
            legacy: LegacyText::Unknown,
        },
        Ours::InvalidEncodedText {
            encoding: InputEncoding::Windows1252,
            line: 2,
            offset: 17,
            byte: Some(0x81),
        },
        Ours::EncodingConflict {
            declared: InputEncoding::Utf16Le,
            found: InputEncoding::Utf16Be,
        },
        Ours::AvroAllocationLimit {
            size: Some("95.8 MiB".into()),
            limit: "64 MiB".into(),
        },
        Ours::AvroValueOverLimit {
            size: "70.0 MiB".into(),
            limit: "64 MiB".into(),
        },
        Ours::DecoderMemoryLimit {
            codec: "xz",
            declared: Some("128 MiB".into()),
            limit: "96 MiB".into(),
        },
        Ours::MemoryRequirement {
            stage: "pipeline batch".into(),
            required_mib: Some(301),
            limit_mib: 256,
            suggest_mib: Some(512),
        },
        Ours::ParquetMetadataLimit {
            columns: 1000,
            row_groups: 83,
            chunks: 83_000,
            limit_chunks: 81_000,
            raised: Some(RaisedMetadataLimit {
                suggest_mib: 640,
                max_chunks: 160_000,
            }),
        },
    ]
}

#[test]
fn decoder_memory_limit_names_the_declared_size_or_only_the_limit() {
    let declared = Ours::DecoderMemoryLimit {
        codec: "zstd",
        declared: Some("256 MiB".into()),
        limit: "128 MiB".into(),
    };
    assert_eq!(
            declared.to_string(),
            "it needs a 256 MiB zstd window, but Iqleb reads zstd files with a window up to 128 MiB. The file itself is fine; only Iqleb's memory guard refuses it. Recompress it with a smaller window (zstd --long=27) or decompress it first."
        );
    let unknown = Ours::DecoderMemoryLimit {
        codec: "lzma",
        declared: None,
        limit: "96 MiB".into(),
    };
    assert_eq!(
        unknown.params(),
        vec![
            ("codec", "lzma".to_string()),
            ("limit", "96 MiB".to_string())
        ]
    );
    assert_eq!(
            unknown.to_string(),
            "it needs a larger lzma dictionary than the 96 MiB Iqleb reads. The file itself is fine; only Iqleb's memory guard refuses it. Recompress it with a smaller dictionary (xz --format=lzma --lzma1=dict=64MiB) or decompress it first."
        );
}

#[test]
fn memory_requirement_renders_the_cli_sentence_in_both_shapes() {
    let plain = Ours::MemoryRequirement {
        stage: "pipeline batch".into(),
        required_mib: Some(301),
        limit_mib: 256,
        suggest_mib: None,
    };
    assert_eq!(plain.tag(), "memory-requirement");
    assert_eq!(
        plain.params(),
        vec![
            ("stage", "pipeline batch".to_string()),
            ("requiredMib", "301".to_string()),
            ("limitMib", "256".to_string()),
        ]
    );
    assert_eq!(
        plain.to_string(),
        "pipeline batch requires 301 MiB; limit is 256 MiB"
    );

    let advised = Ours::MemoryRequirement {
        stage: "conversion working set".into(),
        required_mib: Some(256),
        limit_mib: 255,
        suggest_mib: Some(256),
    };
    assert_eq!(
        advised.params().last(),
        Some(&("suggestMib", "256".to_string()))
    );
    assert_eq!(
            advised.to_string(),
            "conversion working set requires 256 MiB; limit is 255 MiB. Close other apps and try again, or set IQLEB_MEMORY_BUDGET_MB to 256 or more to raise the limit."
        );
}

#[test]
fn memory_requirement_without_a_known_size_says_more_than_the_limit() {
    let unknown = Ours::MemoryRequirement {
        stage: "SQLite column 'b' of table 't'".into(),
        required_mib: None,
        limit_mib: 64,
        suggest_mib: None,
    };
    assert_eq!(unknown.tag(), "memory-requirement");
    assert_eq!(
        unknown.params(),
        vec![
            ("stage", "SQLite column 'b' of table 't'".to_string()),
            ("limitMib", "64".to_string()),
        ]
    );
    assert_eq!(
        unknown.to_string(),
        "SQLite column 'b' of table 't' requires more than the 64 MiB limit"
    );
}

#[test]
fn no_ours_tag_collides_with_a_reserved_class_word() {
    for ours in one_of_each_ours() {
        assert_ne!(ours.tag(), TAG_FOREIGN);
        assert_ne!(ours.tag(), TAG_NAME);
    }
}

#[test]
fn every_ours_tag_is_distinct() {
    let mut tags: Vec<&str> = one_of_each_ours().iter().map(|o| o.tag()).collect();
    tags.sort_unstable();
    let before = tags.len();
    tags.dedup();
    assert_eq!(before, tags.len(), "two Ours variants share a tag");
}

#[test]
fn no_ours_variant_renders_runs_of_spaces() {
    for ours in one_of_each_ours() {
        let text = ours.to_string();
        assert!(
            !text.contains("  "),
            "{} has a run of spaces: {text}",
            ours.tag()
        );
        assert!(
            !text.contains("\n "),
            "{} indents a new line: {text}",
            ours.tag()
        );
    }
}

#[test]
fn a_kind_parameter_travels_as_a_tag_not_as_english() {
    let ours = Ours::JsonRecordNotObject {
        record: 3,
        found: ValueType::JsonNumber,
    };
    let params = ours.params();
    let found = &params.iter().find(|(n, _)| *n == "found").unwrap().1;
    assert_eq!(found, "json-number");
    assert_ne!(found, &ValueType::JsonNumber.to_string());

    assert_eq!(
        ours.to_string(),
        "record 3 is a number rather than an object"
    );
}

#[test]
fn an_absent_detail_sends_no_tag() {
    assert_eq!(Detail::None.tag(), None);
    assert_eq!(Detail::None.to_string(), "");
    assert!(Detail::None.params().is_empty());
}

#[test]
fn a_name_and_a_quotation_are_their_own_content() {
    let name = Detail::name("Parquet");
    assert_eq!(name.tag(), Some(TAG_NAME));
    assert_eq!(name.to_string(), "Parquet");
    assert!(name.params().is_empty());

    let foreign = Detail::foreign(std::io::Error::other("boom"));
    assert_eq!(foreign.tag(), Some(TAG_FOREIGN));
    assert_eq!(foreign.to_string(), "boom");
    assert!(foreign.params().is_empty());
}

#[test]
fn a_late_key_without_a_position_still_renders_and_carries_no_at_params() {
    let ours = Ours::JsonLateKey {
        key: "meta.b".into(),
        at: None,
    };
    assert_eq!(
        ours.to_string(),
        "'meta.b' first appears after the columns for this read were fixed — if the file \
             is being written to while Iqleb reads it, convert a copy instead"
    );
    assert_eq!(ours.params(), vec![("key", "meta.b".to_string())]);
}

#[test]
fn a_position_splits_its_noun_from_its_number() {
    assert_eq!(Position::Record(3).to_string(), "record 3");
    assert_eq!(Position::Line(17).to_string(), "line 17");
    assert_eq!(Position::Record(3).tag(), "record");
    assert_eq!(Position::Line(17).number(), 17);
}

#[test]
fn value_type_tags_are_distinct_even_where_the_english_collides() {
    let all = [
        ValueType::JsonNull,
        ValueType::JsonBoolean,
        ValueType::JsonNumber,
        ValueType::JsonString,
        ValueType::JsonArray,
        ValueType::JsonObject,
        ValueType::Integer,
        ValueType::Number,
        ValueType::Boolean,
        ValueType::SqliteNull,
        ValueType::SqliteInteger,
        ValueType::SqliteReal,
        ValueType::SqliteText,
        ValueType::SqliteBlob,
    ];
    let mut tags: Vec<&str> = all.iter().map(|v| v.tag()).collect();
    tags.sort_unstable();
    let before = tags.len();
    tags.dedup();
    assert_eq!(before, tags.len());
    assert_eq!(ValueType::SqliteNull.to_string(), "null");
    assert_eq!(ValueType::JsonNull.to_string(), "null");
    assert_ne!(ValueType::SqliteNull.tag(), ValueType::JsonNull.tag());
}

fn sparse_ours() -> Vec<Ours> {
    let memory = |required_mib, suggest_mib| Ours::MemoryRequirement {
        stage: "pipeline batch".into(),
        required_mib,
        limit_mib: 256,
        suggest_mib,
    };
    vec![
        Ours::SheetIsEmpty {
            sheet: "Sheet1".into(),
            errors_only: true,
        },
        Ours::JsonLateKey {
            key: "b".into(),
            at: None,
        },
        Ours::ColumnTextNotUtf8 {
            column: "person.name".into(),
            place: None,
        },
        Ours::SqliteTextNotUtf8 {
            table: "customers".into(),
            rowid: None,
            row: 500,
            offset: 3,
            byte: 0xE9,
        },
        Ours::NotUtf8 {
            encoding: TextEncoding::Other,
            line: 2,
            byte: None,
            declarable: false,
        },
        Ours::NotUtf8Delimited {
            line: 2,
            byte: None,
            legacy: LegacyText::Unknown,
        },
        Ours::NotUtf8Delimited {
            line: 2,
            byte: Some(0xEB),
            legacy: LegacyText::NonLatin,
        },
        Ours::NotUtf8Delimited {
            line: 2,
            byte: Some(0xEB),
            legacy: LegacyText::DoubleByte,
        },
        Ours::InvalidEncodedText {
            encoding: InputEncoding::Windows1252,
            line: 2,
            offset: 17,
            byte: None,
        },
        Ours::CsvTitleAboveHeader {
            line: 3,
            found: 2,
            first_line: 1,
            first_found: 1,
            keeps_one_column: false,
        },
        Ours::SplitColumnNotFound {
            column: "branch".into(),
            available: "'id', 'City'".into(),
            closest: None,
        },
        Ours::AvroAllocationLimit {
            size: None,
            limit: "64 MiB".into(),
        },
        Ours::DecoderMemoryLimit {
            codec: "xz",
            declared: None,
            limit: "96 MiB".into(),
        },
        memory(None, None),
        memory(Some(301), None),
        memory(None, Some(512)),
        Ours::ParquetMetadataLimit {
            columns: 1000,
            row_groups: 83,
            chunks: 83_000,
            limit_chunks: 81_000,
            raised: None,
        },
    ]
}

fn ours_params_table() -> String {
    let mut shapes: std::collections::BTreeMap<
        &str,
        Vec<serde_json::Map<String, serde_json::Value>>,
    > = std::collections::BTreeMap::new();
    for ours in one_of_each_ours().iter().chain(&sparse_ours()) {
        let shape = ours
            .params()
            .into_iter()
            .map(|(name, value)| (name.to_string(), serde_json::Value::String(value)))
            .collect();
        shapes.entry(ours.tag()).or_default().push(shape);
    }
    let table: serde_json::Map<String, serde_json::Value> = shapes
        .into_iter()
        .map(|(tag, shapes)| {
            let in_all = |name: &String| shapes.iter().all(|shape| shape.contains_key(name));
            let mut names: Vec<&String> = shapes.iter().flat_map(|shape| shape.keys()).collect();
            names.sort();
            names.dedup();
            let (required, optional): (Vec<&String>, Vec<&String>) =
                names.into_iter().partition(|name| in_all(name));
            let entry = serde_json::json!({
                "required": required,
                "optional": optional,
                "shapes": shapes,
            });
            (tag.to_string(), entry)
        })
        .collect();
    serde_json::to_string_pretty(&table).unwrap() + "\n"
}

#[test]
fn the_ours_params_table_read_by_the_desktop_tests_matches_the_engine() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/i18n.oursParams.json");
    let expected = ours_params_table();
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == expected,
        "src/i18n.oursParams.json is stale; replace its content with:\n{expected}"
    );
}
