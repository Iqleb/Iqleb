use super::{Ours, ParquetStage};

impl Ours {
    pub(crate) fn panicked(stage: ParquetStage) -> Ours {
        match stage {
            ParquetStage::PageHeaders => Ours::ParquetHeaderOverruns {
                message: "panic".to_owned(),
            },
            ParquetStage::PageData => Ours::ParquetDataPageDamaged,
            what => Ours::ParquetPanicked { what },
        }
    }

    pub(crate) fn tag(&self) -> &'static str {
        match self {
            Ours::QualityRange => "quality-range",
            Ours::JsonArrayOfObjects => "json-array-of-objects",
            Ours::SqliteDatabase => "sqlite-database",
            Ours::ExcelWritableSpreadsheet => "excel-writable-spreadsheet",
            Ours::TabularData => "tabular-data",
            Ours::ObjectOrArrayOfObjects => "object-or-array-of-objects",
            Ours::NoHeaderRow => "no-header-row",
            Ours::SheetIsEmpty { .. } => "sheet-is-empty",
            Ours::SheetIsChart { .. } => "sheet-is-chart",
            Ours::SheetIsDialog { .. } => "sheet-is-dialog",
            Ours::SheetIsMacro { .. } => "sheet-is-macro",
            Ours::NoSheetHoldsCells { .. } => "no-sheet-holds-cells",
            Ours::JsonArrayHasNoRecords => "json-array-has-no-records",
            Ours::NoJsonLines => "no-json-lines",
            Ours::TableHasNoColumns { .. } => "table-has-no-columns",
            Ours::QualityGiven { .. } => "quality-given",
            Ours::DimensionOutsideGrid { .. } => "dimension-outside-grid",
            Ours::DimensionReversed { .. } => "dimension-reversed",
            Ours::OdsCellOutsideGrid { .. } => "ods-cell-outside-grid",
            Ours::JsonRecordNotObject { .. } => "json-record-not-object",
            Ours::JsonlLineNotObject { .. } => "jsonl-line-not-object",
            Ours::JsonlLineNotJson { .. } => "jsonl-line-not-json",
            Ours::LooksLikeJsonLines { .. } => "looks-like-json-lines",
            Ours::SqliteHeaderMissing => "sqlite-header-missing",
            Ours::SqliteFileEndsBeforeHeaderSize => "sqlite-file-ends-before-header-size",
            Ours::SqliteDatabaseDamaged => "sqlite-database-damaged",
            Ours::SqlitePathNotUnicode => "sqlite-path-not-unicode",
            Ours::SqlitePathAliased => "sqlite-path-aliased",
            Ours::SqliteHotJournal => "sqlite-hot-journal",
            Ours::SqliteWalNeedsWritableFolder => "sqlite-wal-needs-writable-folder",
            Ours::ImagesAreNotTabular => "images-are-not-tabular",
            Ours::OrcTopLevelNotStruct { .. } => "orc-top-level-not-struct",
            Ours::OrcUndecodable => "orc-undecodable",
            Ours::OrcCodecUnsupported { .. } => "orc-codec-unsupported",
            Ours::OrcColumnUndecodable { .. } => "orc-column-undecodable",
            Ours::ExcelUndecodable => "excel-undecodable",
            Ours::ZipPackageDamaged => "zip-package-damaged",
            Ours::ParquetPanicked { .. } => "parquet-panicked",
            Ours::ParquetFooterOverruns { .. } => "parquet-footer-overruns",
            Ours::ArrowIpcDamaged { .. } => "arrow-ipc-damaged",
            Ours::InputVariantUnsupported { .. } => "input-variant-unsupported",
            Ours::OdsOutputTooLarge { .. } => "ods-output-too-large",
            Ours::SplitTooManySheets { .. } => "split-too-many-sheets",
            Ours::SplitColumnNotFound { .. } => "split-column-not-found",
            Ours::SplitPendingRows { .. } => "split-pending-rows",
            Ours::SqliteSchemaTooLarge { .. } => "sqlite-schema-too-large",
            Ours::WorkbookDamaged { .. } => "workbook-damaged",
            Ours::ImageDamaged { .. } => "image-damaged",
            Ours::ImageRefused { .. } => "image-refused",
            Ours::NotReadAsTable { .. } => "not-read-as-table",
            Ours::CsvOptionRefused { .. } => "csv-option-refused",
            Ours::PeopleRefused { .. } => "people-refused",
            Ours::ReadInterrupted { .. } => "read-interrupted",
            Ours::SqliteRefused { .. } => "sqlite-refused",
            Ours::ResourcesHeld { .. } => "resources-held",
            Ours::MediaRefused { .. } => "media-refused",
            Ours::BatchOverBudget { .. } => "batch-over-budget",
            Ours::CsvParseRefused { .. } => "csv-parse-refused",
            Ours::XmlRecordsRefused { .. } => "xml-records-refused",
            Ours::HtmlTablesRefused { .. } => "html-tables-refused",
            Ours::OdsRefused { .. } => "ods-refused",
            Ours::WorkbookOverLimit { .. } => "workbook-over-limit",
            Ours::AvroRefused { .. } => "avro-refused",
            Ours::ReadRefused { .. } => "read-refused",
            Ours::JsonRefused { .. } => "json-refused",
            Ours::MemoryLimitRefused { .. } => "memory-limit-refused",
            Ours::OutputRefused { .. } => "output-refused",
            Ours::ParquetCodecUnsupported { .. } => "parquet-codec-unsupported",
            Ours::ParquetWideInteger { .. } => "parquet-wide-integer",
            Ours::ParquetEncodingUnsupported { .. } => "parquet-encoding-unsupported",
            Ours::ParquetFlbaTimestamp { .. } => "parquet-flba-timestamp",
            Ours::ParquetHeaderOverBudget => "parquet-header-over-budget",
            Ours::ParquetHeaderOverruns { .. } => "parquet-header-overruns",
            Ours::ParquetBitPackedLevels => "parquet-bit-packed-levels",
            Ours::ParquetDataPageDamaged => "parquet-data-page-damaged",
            Ours::ParquetPageChecksumMismatch { .. } => "parquet-page-checksum-mismatch",
            Ours::ParquetDeltaLengthsInvalid { .. } => "parquet-delta-lengths-invalid",
            Ours::ParquetFooterDamaged => "parquet-footer-damaged",
            Ours::ParquetArrowSchemaDamaged => "parquet-arrow-schema-damaged",
            Ours::ParquetFileEndsBeforeFooter => "parquet-file-ends-before-footer",
            Ours::JsonTopLevelNotArray => "json-top-level-not-array",
            Ours::JsonTopLevelObjectHasNoArray => "json-top-level-object-has-no-array",
            Ours::JsonArrayNotClosed => "json-array-not-closed",
            Ours::JsonNestedArrayNotClosed => "json-nested-array-not-closed",
            Ours::JsonObjectNotClosed => "json-object-not-closed",
            Ours::JsonExpectedColon { .. } => "json-expected-colon",
            Ours::JsonExpectedStringKey { .. } => "json-expected-string-key",
            Ours::JsonExpectedTopLevelObject => "json-expected-top-level-object",
            Ours::JsonWrappedKeyNotFound => "json-wrapped-key-not-found",
            Ours::JsonWrappedKeyNotArray => "json-wrapped-key-not-array",
            Ours::JsonInvalidObjectKey { .. } => "json-invalid-object-key",
            Ours::JsonExpectedValue { .. } => "json-expected-value",
            Ours::JsonDamaged { .. } => "json-damaged",
            Ours::JsonNestedTooDeep => "json-nested-too-deep",
            Ours::JsonMaybeDelimitedText { .. } => "json-maybe-delimited-text",
            Ours::JsonComment { .. } => "json-comment",
            Ours::JsonCutShort { .. } => "json-cut-short",
            Ours::ExcelSheetTooBig { .. } => "excel-sheet-too-big",
            Ours::ExcelSheetExtentTooBig { .. } => "excel-sheet-extent-too-big",
            Ours::CsvRowFieldCount { .. } => "csv-row-field-count",
            Ours::CsvTitleAboveHeader { .. } => "csv-title-above-header",
            Ours::ExcelSheetDimensionsDamaged { .. } => "excel-sheet-dimensions-damaged",
            Ours::ImageHeaderTooBig { .. } => "image-header-too-big",
            Ours::ImageDecoderLimits { .. } => "image-decoder-limits",
            Ours::ImageTooWide { .. } => "image-too-wide",
            Ours::ImageTooTall { .. } => "image-too-tall",
            Ours::DecodedPixelBufferDimensions => "decoded-pixel-buffer-dimensions",
            Ours::JsonValueWrongType { .. } => "json-value-wrong-type",
            Ours::JsonLateKey { .. } => "json-late-key",
            Ours::SqliteUnexpectedClass { .. } => "sqlite-unexpected-class",
            Ours::SqliteTextNotUtf8 { .. } => "sqlite-text-not-utf8",
            Ours::ColumnTextNotUtf8 { .. } => "column-text-not-utf8",
            Ours::OutputDirectoryReservationFailed { .. } => "output-directory-reservation-failed",
            Ours::OutputOpenFileLimit { .. } => "output-open-file-limit",
            Ours::InputOpenFileLimit { .. } => "input-open-file-limit",
            Ours::OutputNotRegularFile => "output-not-regular-file",
            Ours::OutputNameRejected { .. } => "output-name-rejected",
            Ours::OutputReplaceRefused { .. } => "output-replace-refused",
            Ours::ParquetEncodeWorkersTerminated => "parquet-encode-workers-terminated",
            Ours::LosslessJpegIsLossy => "lossless-jpeg-is-lossy",
            Ours::LosslessGifIsQuantized => "lossless-gif-is-quantized",
            Ours::LosslessImageColorUnsupported { .. } => "lossless-image-color-unsupported",
            Ours::LosslessApngReadAt8Bit { .. } => "lossless-apng-read-at-8-bit",
            Ours::JpegVariantUnsupported { .. } => "jpeg-variant-unsupported",
            Ours::BmpVariantUnsupported { .. } => "bmp-variant-unsupported",
            Ours::TiffPageUnsupported { .. } => "tiff-page-unsupported",
            Ours::ImageHoldsOtherFormat { .. } => "image-holds-other-format",
            Ours::ComicPageHoldsOtherFormat { .. } => "comic-page-holds-other-format",
            Ours::ImageChunkChecksum { .. } => "image-chunk-checksum",
            Ours::PdfTooManyPages { .. } => "pdf-too-many-pages",
            Ours::PdfOutputTooLarge => "pdf-output-too-large",
            Ours::TablePdfTextLimit { .. } => "table-pdf-text-limit",
            Ours::TablePdfCellLimit { .. } => "table-pdf-cell-limit",
            Ours::TablePdfGlyphLimit { .. } => "table-pdf-glyph-limit",
            Ours::TablePdfRowTooTall { .. } => "table-pdf-row-too-tall",
            Ours::JsonTooManyFields { .. } => "json-too-many-fields",
            Ours::JsonSchemaTooLarge { .. } => "json-schema-too-large",
            Ours::JsonRecordTooLarge { .. } => "json-record-too-large",
            Ours::JsonMemberTooLarge { .. } => "json-member-too-large",
            Ours::JsonKeyTooLarge { .. } => "json-key-too-large",
            Ours::NestedCellTooLarge { .. } => "nested-cell-too-large",
            Ours::ExcelDateTimeUnparseable { .. } => "excel-date-time-unparseable",
            Ours::QuotedFieldNotClosed { .. } => "quoted-field-not-closed",
            Ours::TextAfterClosingQuote { .. } => "text-after-closing-quote",
            Ours::NotUtf8 { .. } => "not-utf8",
            Ours::NotUtf8Delimited { .. } => "not-utf8-delimited",
            Ours::InvalidEncodedText { .. } => "invalid-encoded-text",
            Ours::EncodingConflict { .. } => "encoding-conflict",
            Ours::AvroAllocationLimit { .. } => "avro-allocation-limit",
            Ours::AvroValueOverLimit { .. } => "avro-value-over-limit",
            Ours::AvroDataBlockDamaged => "avro-data-block-damaged",
            Ours::AvroHeaderDamaged => "avro-header-damaged",
            Ours::AvroSchemaDamaged => "avro-schema-damaged",
            Ours::FileEndsEarly => "file-ends-early",
            Ours::CompressedDataDamaged => "compressed-data-damaged",
            Ours::DecoderMemoryLimit { .. } => "decoder-memory-limit",
            Ours::MemoryRequirement { .. } => "memory-requirement",
            Ours::ParquetMetadataLimit { .. } => "parquet-metadata-limit",
        }
    }

    pub(crate) fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Ours::QualityRange
            | Ours::JsonArrayOfObjects
            | Ours::SqliteDatabase
            | Ours::ExcelWritableSpreadsheet
            | Ours::TabularData
            | Ours::ObjectOrArrayOfObjects
            | Ours::NoHeaderRow
            | Ours::JsonArrayHasNoRecords
            | Ours::NoJsonLines
            | Ours::SqliteHeaderMissing
            | Ours::SqliteFileEndsBeforeHeaderSize
            | Ours::SqliteDatabaseDamaged
            | Ours::SqlitePathNotUnicode
            | Ours::SqlitePathAliased
            | Ours::SqliteHotJournal
            | Ours::SqliteWalNeedsWritableFolder
            | Ours::ImagesAreNotTabular
            | Ours::OrcUndecodable
            | Ours::ExcelUndecodable
            | Ours::ZipPackageDamaged
            | Ours::ParquetHeaderOverBudget
            | Ours::ParquetBitPackedLevels
            | Ours::ParquetDataPageDamaged
            | Ours::ParquetFooterDamaged
            | Ours::ParquetArrowSchemaDamaged
            | Ours::ParquetFileEndsBeforeFooter
            | Ours::AvroDataBlockDamaged
            | Ours::AvroHeaderDamaged
            | Ours::AvroSchemaDamaged
            | Ours::FileEndsEarly
            | Ours::CompressedDataDamaged
            | Ours::JsonTopLevelNotArray
            | Ours::JsonTopLevelObjectHasNoArray
            | Ours::JsonArrayNotClosed
            | Ours::JsonNestedArrayNotClosed
            | Ours::JsonNestedTooDeep
            | Ours::JsonObjectNotClosed
            | Ours::JsonExpectedTopLevelObject
            | Ours::JsonWrappedKeyNotFound
            | Ours::JsonWrappedKeyNotArray
            | Ours::DecodedPixelBufferDimensions
            | Ours::OutputNotRegularFile
            | Ours::ParquetEncodeWorkersTerminated
            | Ours::LosslessJpegIsLossy
            | Ours::LosslessGifIsQuantized
            | Ours::PdfOutputTooLarge => Vec::new(),

            Ours::SheetIsEmpty {
                sheet,
                errors_only: true,
            } => vec![("sheet", sheet.clone()), ("errorsOnly", "true".to_string())],
            Ours::SheetIsEmpty { sheet, .. }
            | Ours::SheetIsChart { sheet }
            | Ours::SheetIsDialog { sheet }
            | Ours::SheetIsMacro { sheet } => {
                vec![("sheet", sheet.clone())]
            }
            Ours::NoSheetHoldsCells { sheets } => vec![("sheets", sheets.clone())],
            Ours::TableHasNoColumns { table } => vec![("table", table.clone())],
            Ours::QualityGiven { given } => vec![("quality", given.clone())],
            Ours::LosslessImageColorUnsupported { color } => vec![("color", color.clone())],
            Ours::LosslessApngReadAt8Bit { color } => vec![("color", color.clone())],
            Ours::JpegVariantUnsupported { variant } => vec![("variant", variant.clone())],
            Ours::BmpVariantUnsupported { variant } => vec![("variant", variant.clone())],
            Ours::TiffPageUnsupported { page, variant } => {
                vec![
                    ("page", page.to_string()),
                    ("innerMessage", variant.clone()),
                ]
            }
            Ours::ImageHoldsOtherFormat { actual, extension } => {
                vec![("actual", actual.clone()), ("extension", extension.clone())]
            }
            Ours::ComicPageHoldsOtherFormat {
                entry,
                actual,
                extension,
            } => vec![
                ("entry", entry.clone()),
                ("actual", actual.clone()),
                ("extension", extension.clone()),
            ],
            Ours::ImageChunkChecksum { chunk } => vec![("chunk", chunk.clone())],
            Ours::SplitTooManySheets { limit } => vec![("limit", limit.to_string())],
            Ours::SplitColumnNotFound {
                column,
                available,
                closest,
            } => {
                let mut params = vec![("column", column.clone()), ("available", available.clone())];
                params.extend(closest.clone().map(|name| ("closest", name)));
                params
            }
            Ours::SplitPendingRows { limit } => vec![("limit", limit.clone())],
            Ours::PdfTooManyPages { limit } => vec![("pageLimit", limit.clone())],
            Ours::TablePdfTextLimit { limit } | Ours::TablePdfGlyphLimit { limit } => {
                vec![("limit", limit.clone())]
            }
            Ours::TablePdfCellLimit { limit, row, column } => vec![
                ("limit", limit.clone()),
                ("row", row.to_string()),
                ("column", column.to_string()),
            ],
            Ours::TablePdfRowTooTall { row } => vec![("row", row.to_string())],
            Ours::DimensionOutsideGrid {
                sheet,
                dim,
                columns,
                rows,
            } => vec![
                ("sheet", sheet.clone()),
                ("dim", dim.clone()),
                ("gridColumns", columns.clone()),
                ("gridRows", rows.clone()),
            ],
            Ours::DimensionReversed { sheet, dim } => {
                vec![("sheet", sheet.clone()), ("dim", dim.clone())]
            }
            Ours::OdsCellOutsideGrid {
                sheet,
                columns,
                rows,
            } => vec![
                ("sheet", sheet.clone()),
                ("gridColumns", columns.clone()),
                ("gridRows", rows.clone()),
            ],
            Ours::JsonRecordNotObject { record, found } => vec![
                ("record", record.to_string()),
                ("found", found.tag().to_string()),
            ],
            Ours::JsonlLineNotObject { line, found } => vec![
                ("line", line.to_string()),
                ("found", found.tag().to_string()),
            ],
            Ours::JsonlLineNotJson { line, col, message } => vec![
                ("line", line.to_string()),
                ("col", col.to_string()),
                ("innerMessage", message.clone()),
            ],
            Ours::LooksLikeJsonLines { line, col, wrapper } => vec![
                ("line", line.to_string()),
                ("col", col.to_string()),
                ("wrapper", wrapper.clone()),
            ],
            Ours::JsonExpectedColon { line, col } => {
                vec![("line", line.to_string()), ("col", col.to_string())]
            }
            Ours::JsonExpectedStringKey { line, col } => {
                vec![("line", line.to_string()), ("col", col.to_string())]
            }
            Ours::JsonInvalidObjectKey { line, col } => {
                vec![("line", line.to_string()), ("col", col.to_string())]
            }
            Ours::JsonExpectedValue { line, col } => {
                vec![("line", line.to_string()), ("col", col.to_string())]
            }
            Ours::JsonDamaged { line, col } => {
                vec![("line", line.to_string()), ("col", col.to_string())]
            }
            Ours::JsonMaybeDelimitedText { line, col, wrapper } => vec![
                ("line", line.to_string()),
                ("col", col.to_string()),
                ("wrapper", wrapper.clone()),
            ],
            Ours::JsonComment { block, line, col } => vec![
                ("kind", if *block { "block" } else { "line" }.to_string()),
                ("line", line.to_string()),
                ("col", col.to_string()),
            ],
            Ours::JsonCutShort { open, line, col } => vec![
                ("open", open.tag().to_string()),
                ("line", line.to_string()),
                ("col", col.to_string()),
            ],
            Ours::ParquetPanicked { what } => vec![("stage", what.tag().to_string())],
            Ours::OrcTopLevelNotStruct { root } => vec![("root", root.clone())],
            Ours::ParquetCodecUnsupported { codec } | Ours::OrcCodecUnsupported { codec } => {
                vec![("codec", codec.clone())]
            }
            Ours::ParquetWideInteger { column, bits } => {
                vec![("column", column.clone()), ("bits", bits.to_string())]
            }
            Ours::ParquetEncodingUnsupported { encoding } => {
                vec![("encoding", encoding.clone())]
            }
            Ours::ParquetFlbaTimestamp { column } => vec![("column", column.clone())],
            Ours::ParquetPageChecksumMismatch { column, row_group }
            | Ours::ParquetDeltaLengthsInvalid { column, row_group } => {
                vec![
                    ("column", column.clone()),
                    ("rowGroup", row_group.to_string()),
                ]
            }
            Ours::OutputDirectoryReservationFailed { message }
            | Ours::OutputOpenFileLimit { message }
            | Ours::InputOpenFileLimit { message }
            | Ours::OutputNameRejected { message }
            | Ours::OutputReplaceRefused { message }
            | Ours::ParquetFooterOverruns { message }
            | Ours::ArrowIpcDamaged { message }
            | Ours::InputVariantUnsupported { message }
            | Ours::OdsOutputTooLarge { message }
            | Ours::SqliteSchemaTooLarge { message }
            | Ours::WorkbookDamaged { message }
            | Ours::ImageDamaged { message }
            | Ours::ImageRefused { message }
            | Ours::NotReadAsTable { message }
            | Ours::CsvOptionRefused { message }
            | Ours::PeopleRefused { message }
            | Ours::ReadInterrupted { message }
            | Ours::SqliteRefused { message }
            | Ours::ResourcesHeld { message }
            | Ours::MediaRefused { message }
            | Ours::BatchOverBudget { message }
            | Ours::CsvParseRefused { message }
            | Ours::XmlRecordsRefused { message }
            | Ours::HtmlTablesRefused { message }
            | Ours::OdsRefused { message }
            | Ours::WorkbookOverLimit { message }
            | Ours::AvroRefused { message }
            | Ours::ReadRefused { message }
            | Ours::JsonRefused { message }
            | Ours::MemoryLimitRefused { message }
            | Ours::OutputRefused { message }
            | Ours::ParquetHeaderOverruns { message } => {
                vec![("innerMessage", message.clone())]
            }
            Ours::ExcelSheetTooBig {
                sheet,
                verb,
                cells,
                size,
                limit,
            } => vec![
                ("sheet", sheet.clone()),
                ("measure", verb.tag().to_string()),
                ("cells", cells.clone()),
                ("size", size.clone()),
                ("sizeLimit", limit.clone()),
            ],
            Ours::ExcelSheetExtentTooBig {
                sheet,
                cells,
                limit,
            } => vec![
                ("sheet", sheet.clone()),
                ("cells", cells.clone()),
                ("cellLimit", limit.clone()),
            ],
            Ours::CsvRowFieldCount {
                line,
                expected,
                found,
            } => vec![
                ("line", line.to_string()),
                ("expected", expected.to_string()),
                ("found", found.to_string()),
            ],
            Ours::CsvTitleAboveHeader {
                line,
                found,
                first_line,
                first_found,
                keeps_one_column,
            } => {
                let mut fields = vec![
                    ("line", line.to_string()),
                    ("found", found.to_string()),
                    ("firstLine", first_line.to_string()),
                    ("firstFound", first_found.to_string()),
                ];
                if *keeps_one_column {
                    fields.push(("keepsOneColumn", "true".to_owned()));
                }
                fields
            }
            Ours::ExcelSheetDimensionsDamaged {
                sheet,
                cells,
                limit,
            } => vec![
                ("sheet", sheet.clone()),
                ("cells", cells.clone()),
                ("cellLimit", limit.clone()),
            ],
            Ours::ImageHeaderTooBig {
                width,
                height,
                size,
                limit,
            } => vec![
                ("width", width.to_string()),
                ("height", height.to_string()),
                ("size", size.clone()),
                ("sizeLimit", limit.clone()),
            ],
            Ours::ImageDecoderLimits {
                max_dimension,
                max_alloc,
                message,
            } => vec![
                ("maxDimension", max_dimension.clone()),
                ("maxAlloc", max_alloc.clone()),
                ("innerMessage", message.clone()),
            ],
            Ours::ImageTooWide { size, limit } | Ours::ImageTooTall { size, limit } => {
                vec![("size", size.clone()), ("sizeLimit", limit.clone())]
            }
            Ours::JsonValueWrongType { wanted, found, at } => vec![
                ("wanted", wanted.tag().to_string()),
                ("found", found.clone()),
                ("atKind", at.tag().to_string()),
                ("atNumber", at.number().to_string()),
            ],
            Ours::JsonLateKey { key, at } => {
                let mut params = vec![("key", key.clone())];
                if let Some(at) = at {
                    params.push(("atKind", at.tag().to_string()));
                    params.push(("atNumber", at.number().to_string()));
                }
                params
            }
            Ours::SqliteUnexpectedClass { class } => {
                vec![("class", class.tag().to_string())]
            }
            Ours::OrcColumnUndecodable { column } => vec![("column", column.clone())],
            Ours::ColumnTextNotUtf8 { column, place } => {
                let mut params = vec![("column", column.clone())];
                if let Some((unit, number)) = place {
                    params.push(("unit", unit.tag().to_string()));
                    params.push(("number", number.to_string()));
                }
                params
            }
            Ours::SqliteTextNotUtf8 {
                table,
                rowid,
                row,
                offset,
                byte,
            } => {
                let mut params = vec![("table", table.clone())];
                match rowid {
                    Some(rowid) => params.push(("rowId", rowid.to_string())),
                    None => params.push(("row", row.to_string())),
                }
                params.push(("offset", offset.to_string()));
                params.push(("byte", format!("0x{byte:02X}")));
                params
            }
            Ours::JsonTooManyFields { limit, at } => vec![
                ("limit", limit.to_string()),
                ("atKind", at.tag().to_string()),
                ("atNumber", at.number().to_string()),
            ],
            Ours::JsonSchemaTooLarge { limit, at } => vec![
                ("limit", limit.clone()),
                ("atKind", at.tag().to_string()),
                ("atNumber", at.number().to_string()),
            ],
            Ours::JsonRecordTooLarge { limit, at } => vec![
                ("limit", limit.clone()),
                ("atKind", at.tag().to_string()),
                ("atNumber", at.number().to_string()),
            ],
            Ours::JsonMemberTooLarge { key, limit } => {
                vec![("key", key.clone()), ("limit", limit.clone())]
            }
            Ours::JsonKeyTooLarge { limit } => vec![("limit", limit.clone())],
            Ours::NestedCellTooLarge { column, limit } => {
                vec![("column", column.clone()), ("limit", limit.clone())]
            }
            Ours::ExcelDateTimeUnparseable { value } => vec![("value", value.clone())],
            Ours::QuotedFieldNotClosed { line } => vec![("line", line.to_string())],
            Ours::TextAfterClosingQuote { line, closing_line } => vec![
                ("line", line.to_string()),
                ("closingLine", closing_line.to_string()),
            ],
            Ours::NotUtf8 {
                encoding,
                line,
                byte,
                ..
            } => {
                let mut params = vec![
                    ("encoding", encoding.tag().to_string()),
                    ("line", line.to_string()),
                ];
                if let Some(byte) = byte {
                    params.push(("byte", format!("0x{byte:02X}")));
                }
                params
            }
            Ours::NotUtf8Delimited { line, byte, legacy } => {
                let mut params = vec![("line", line.to_string())];
                if let Some(byte) = byte {
                    params.push(("byte", format!("0x{byte:02X}")));
                }
                if let Some(legacy) = legacy.tag() {
                    params.push(("legacy", legacy.to_string()));
                }
                params
            }
            Ours::InvalidEncodedText {
                encoding,
                line,
                offset,
                byte,
            } => {
                let mut params = vec![
                    ("encoding", encoding.to_string()),
                    ("line", line.to_string()),
                    ("offset", offset.to_string()),
                ];
                if let Some(byte) = byte {
                    params.push(("byte", format!("0x{byte:02X}")));
                }
                params
            }
            Ours::EncodingConflict { declared, found } => vec![
                ("declared", declared.to_string()),
                ("found", found.to_string()),
            ],
            Ours::AvroAllocationLimit { size, limit } => {
                let mut params = vec![("limit", limit.clone())];
                if let Some(size) = size {
                    params.push(("size", size.clone()));
                }
                params
            }
            Ours::AvroValueOverLimit { size, limit } => {
                vec![("limit", limit.clone()), ("size", size.clone())]
            }
            Ours::DecoderMemoryLimit {
                codec,
                declared,
                limit,
            } => {
                let mut params = vec![("codec", codec.to_string())];
                if let Some(declared) = declared {
                    params.push(("declared", declared.clone()));
                }
                params.push(("limit", limit.clone()));
                params
            }
            Ours::MemoryRequirement {
                stage,
                required_mib,
                limit_mib,
                suggest_mib,
            } => {
                let mut params = vec![("stage", stage.clone())];
                if let Some(required) = required_mib {
                    params.push(("requiredMib", required.to_string()));
                }
                params.push(("limitMib", limit_mib.to_string()));
                if let Some(suggest) = suggest_mib {
                    params.push(("suggestMib", suggest.to_string()));
                }
                params
            }
            Ours::ParquetMetadataLimit {
                columns,
                row_groups,
                chunks,
                limit_chunks,
                raised,
            } => {
                let mut params = vec![
                    ("columns", columns.to_string()),
                    ("rowGroups", row_groups.to_string()),
                    ("chunks", chunks.to_string()),
                    ("limitChunks", limit_chunks.to_string()),
                ];
                if let Some(raised) = raised {
                    params.push(("suggestMib", raised.suggest_mib.to_string()));
                    params.push(("maxChunks", raised.max_chunks.to_string()));
                }
                params
            }
        }
    }
}
