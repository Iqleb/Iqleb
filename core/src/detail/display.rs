use std::fmt;

use super::comment_marker;
use super::{
    LegacyText, Ours, TextEncoding, OPEN_FILE_LIMIT_ADVICE, OUTPUT_REPLACE_REFUSED_ADVICE,
    PARQUET_READABLE_CODECS,
};

impl fmt::Display for Ours {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ours::QualityRange => f.write_str("a quality between 1 and 100"),
            Ours::JsonArrayOfObjects => f.write_str("a JSON array of objects"),
            Ours::SqliteDatabase => f.write_str("a SQLite database"),
            Ours::ExcelWritableSpreadsheet => f.write_str("a spreadsheet Excel could have written"),
            Ours::TabularData => f.write_str("tabular data"),
            Ours::ObjectOrArrayOfObjects => f.write_str("an object or an array of objects"),
            Ours::NoHeaderRow => f.write_str(" — no header row found"),
            Ours::SheetIsEmpty {
                sheet,
                errors_only: true,
            } => write!(f, " — sheet '{sheet}' holds only error values"),
            Ours::SheetIsEmpty { sheet, .. } => write!(f, " — sheet '{sheet}' is empty"),
            Ours::SheetIsChart { sheet } => write!(
                f,
                " — sheet '{sheet}' is a chart sheet, which holds no cells"
            ),
            Ours::SheetIsDialog { sheet } => write!(
                f,
                " — sheet '{sheet}' is a dialog sheet, which holds no cells"
            ),
            Ours::SheetIsMacro { sheet } => write!(
                f,
                " — sheet '{sheet}' is a macro sheet, which Iqleb does not read"
            ),
            Ours::NoSheetHoldsCells { sheets } => {
                write!(f, " — it has no sheet that holds cells: {sheets}")
            }
            Ours::JsonArrayHasNoRecords => f.write_str(" — the array has no records"),
            Ours::NoJsonLines => f.write_str(" — no JSON lines found"),
            Ours::TableHasNoColumns { table } => write!(f, " — table '{table}' has no columns"),
            Ours::QualityGiven { given } => write!(f, "got {given}"),
            Ours::DimensionOutsideGrid {
                sheet,
                dim,
                columns,
                rows,
            } => write!(
                f,
                "sheet '{sheet}' declares <dimension ref=\"{dim}\">, \
                 which names a cell outside Excel's {columns} × {rows} grid"
            ),
            Ours::OdsCellOutsideGrid {
                sheet,
                columns,
                rows,
            } => write!(
                f,
                "sheet '{sheet}' holds a cell outside Excel's {columns} × {rows} grid"
            ),
            Ours::DimensionReversed { sheet, dim } => write!(
                f,
                "sheet '{sheet}' declares <dimension ref=\"{dim}\">, \
                 whose last cell precedes its first"
            ),
            Ours::JsonRecordNotObject { record, found } => {
                write!(f, "record {record} is {found} rather than an object")
            }
            Ours::JsonlLineNotObject { line, found } => {
                write!(f, "line {line}: expected an object, found {found}")
            }
            Ours::JsonlLineNotJson { line, col, message } => {
                write!(f, "{message} at line {line}, col {col}")
            }
            Ours::LooksLikeJsonLines { line, col, wrapper } => write!(
                f,
                "unexpected trailing content after root JSON value at line {line}, col {col}. The file looks like JSON Lines (one JSON object per line); name it .jsonl{wrapper} or .ndjson{wrapper} to read it"
            ),
            Ours::SqliteHeaderMissing => {
                f.write_str("the file does not begin with SQLite's \"SQLite format 3\" header")
            }
            Ours::SqliteFileEndsBeforeHeaderSize => {
                f.write_str("the file is shorter than its header says")
            }
            Ours::SqliteDatabaseDamaged => {
                f.write_str("SQLite could not read this database; it is probably damaged")
            }
            Ours::SqlitePathNotUnicode => f.write_str(
                "SQLite on Windows needs a path that contains only valid Unicode characters. \
                 Rename the database file or its parent folders, then try again.",
            ),
            Ours::SqlitePathAliased => f.write_str(
                "Windows would open a different database than the one you selected, because a folder name in its path ends with a dot. \
                 Rename that folder so its name does not end with a dot, then try again.",
            ),
            Ours::SqliteHotJournal => f.write_str(
                "a crashed writer left an unfinished transaction journal beside this database, and SQLite can't roll it back while Iqleb reads read-only. \
                 Open the database once in SQLite to recover it, or copy the database file without its -journal file.",
            ),
            Ours::SqliteWalNeedsWritableFolder => f.write_str(
                "this database is in SQLite's WAL mode, so SQLite must create a <name>-shm file beside it to read it, and it can't in this folder. \
                 Copy the database file to a folder you can write to, then try again.",
            ),
            Ours::ImagesAreNotTabular => f.write_str(
                "image formats aren't opened as Arrow record batches — \
                 verification of image conversions isn't available yet",
            ),
            Ours::OrcTopLevelNotStruct { root } => write!(
                f,
                "Iqleb reads ORC files whose root type is a struct; this file's root is {root}"
            ),
            Ours::OrcUndecodable => {
                f.write_str("the ORC reader could not decode this file; it is probably damaged")
            }
            Ours::OrcCodecUnsupported { codec } => write!(
                f,
                "the file uses the ORC compression {codec}, which Iqleb can't read. It reads uncompressed, zlib, snappy, lz4 and zstd; re-save the file with one of them."
            ),
            Ours::OrcColumnUndecodable { column } => write!(
                f,
                "the ORC reader could not decode column '{column}'; the file is probably damaged"
            ),
            Ours::ExcelUndecodable => {
                f.write_str("the Excel reader could not decode this file; it is probably damaged")
            }
            Ours::ZipPackageDamaged => {
                f.write_str("the file is cut short or is not a ZIP package")
            }
            Ours::ParquetPanicked { what } => write!(f, "corrupt Parquet file: {what}"),
            Ours::ParquetCodecUnsupported { codec } => write!(
                f,
                "the file uses the Parquet codec {codec}, which Iqleb can't read. It reads {PARQUET_READABLE_CODECS}; re-save the file with one of them."
            ),
            Ours::ParquetWideInteger { column, bits } => write!(
                f,
                "column '{column}' is a {bits}-bit integer, which Iqleb can't read. Cast it to Int64 or Decimal in the program that wrote the file."
            ),
            Ours::ParquetEncodingUnsupported { encoding } => write!(
                f,
                "the file uses the Parquet encoding {encoding}, which Iqleb can't read. Re-save the file without it."
            ),
            Ours::ParquetFlbaTimestamp { column } => write!(
                f,
                "column '{column}' stores a FIXED_LEN_BYTE_ARRAY TIMESTAMP, which Iqleb can't read. Re-save it as an INT64 timestamp in the program that wrote the file."
            ),
            Ours::ParquetFooterOverruns { .. } => f.write_str("the footer is damaged"),
            Ours::ArrowIpcDamaged { message }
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
            | Ours::AvroRefused { message }
            | Ours::ReadRefused { message }
            | Ours::JsonRefused { message }
            | Ours::MemoryLimitRefused { message }
            | Ours::OutputRefused { message }
            | Ours::WorkbookOverLimit { message } => f.write_str(message),
            Ours::ParquetHeaderOverBudget => {
                f.write_str("page header exceeds its column chunk's byte budget")
            }
            Ours::ParquetHeaderOverruns { .. } => f.write_str("a page header is damaged"),
            Ours::ParquetBitPackedLevels => f.write_str(
                "a data page stores its levels with the deprecated BIT_PACKED encoding, which Iqleb can't read",
            ),
            Ours::ParquetDataPageDamaged => f.write_str("a data page is damaged"),
            Ours::ParquetPageChecksumMismatch { column, row_group } => write!(
                f,
                "a data page is damaged: column '{column}' (row group {row_group}) holds a page whose bytes do not match its stored checksum"
            ),
            Ours::ParquetDeltaLengthsInvalid { column, row_group } => write!(
                f,
                "a data page is damaged: column '{column}' (row group {row_group}) holds a delta-encoded page whose lengths contradict one another"
            ),
            Ours::ParquetFooterDamaged => f.write_str("the footer is damaged"),
            Ours::ParquetArrowSchemaDamaged => {
                f.write_str("the embedded Arrow schema is damaged")
            }
            Ours::ParquetFileEndsBeforeFooter => {
                f.write_str("the file is shorter than its footer says")
            }
            Ours::AvroDataBlockDamaged => f.write_str("a data block is damaged"),
            Ours::AvroHeaderDamaged => f.write_str("the header is damaged"),
            Ours::AvroSchemaDamaged => f.write_str("the schema is damaged or not valid"),
            Ours::FileEndsEarly => f.write_str(
                "the file ends early, so it looks incomplete; download or copy it again",
            ),
            Ours::CompressedDataDamaged => f.write_str(
                "the compressed data is damaged or cut short; download or copy the file again",
            ),
            Ours::JsonTopLevelNotArray => f.write_str("the top-level value is not an array"),
            Ours::JsonTopLevelObjectHasNoArray => {
                f.write_str("the top-level object contains no array of objects")
            }
            Ours::JsonArrayNotClosed => {
                f.write_str("the array is not closed before the end of the file")
            }
            Ours::JsonNestedArrayNotClosed => {
                f.write_str("an array is not closed before the end of the file")
            }
            Ours::JsonObjectNotClosed => {
                f.write_str("the object is not closed before the end of the file")
            }
            Ours::JsonExpectedColon { line, col } => write!(f, "expected ':' after an object key at line {line}, col {col}"),
            Ours::JsonExpectedStringKey { line, col } => write!(f, "expected a string key in the object at line {line}, col {col}"),
            Ours::JsonExpectedTopLevelObject => f.write_str("expected a top-level object"),
            Ours::JsonWrappedKeyNotFound => f.write_str("the wrapped array key was not found"),
            Ours::JsonWrappedKeyNotArray => f.write_str("the wrapped array key is not an array"),
            Ours::JsonInvalidObjectKey { line, col } => write!(f, "invalid object key at line {line}, col {col}"),
            Ours::JsonExpectedValue { line, col } => write!(f, "expected a value at line {line}, col {col}"),
            Ours::JsonNestedTooDeep => {
                f.write_str("the JSON is nested deeper than the parser's recursion limit allows")
            }
            Ours::JsonDamaged { line, col } => write!(f, "the JSON is damaged or not valid at line {line}, col {col}"),
            Ours::JsonMaybeDelimitedText { line, col, wrapper } => write!(
                f,
                "the JSON is damaged or not valid at line {line}, col {col}. If this is delimited text, name it .csv{wrapper}, .tsv{wrapper} or .psv{wrapper}"
            ),
            Ours::JsonComment { block, line, col } => write!(
                f,
                "JSON has no comments; remove the {} comment at line {line}, col {col}",
                comment_marker(*block)
            ),
            Ours::JsonCutShort { open, line, col } => write!(
                f,
                "{} before the end of the file at line {line}, col {col}",
                open.sentence()
            ),
            Ours::ExcelSheetTooBig {
                sheet,
                verb,
                cells,
                size,
                limit,
            } => write!(
                f,
                "sheet '{sheet}' {verb} {cells} cells (~{size}) — above the {limit} safety limit. \
                 Split the workbook or export a smaller range."
            ),
            Ours::ExcelSheetExtentTooBig {
                sheet,
                cells,
                limit,
            } => write!(
                f,
                "a sheet '{sheet}' that spans {cells} cells, above the limit of {limit} cells. \
                 Most of the range is empty; export the populated range."
            ),
            Ours::CsvRowFieldCount {
                line,
                expected,
                found,
            } => {
                let noun = if *found == 1 { "field" } else { "fields" };
                write!(
                    f,
                    "line {line} has {found} {noun} where {expected} expected; every row must have as many fields as the first row, so "
                )?;
                if found > expected {
                    write!(f, "remove the extra values from line {line}, or put double quotes around a value that holds the delimiter")
                } else {
                    write!(f, "add the missing values to line {line}, or delete the line if it is a note such as a footer")
                }
            }
            Ours::CsvTitleAboveHeader {
                line,
                found,
                first_line,
                first_found,
                keeps_one_column,
            } => {
                write!(
                    f,
                    "line {line} has {found} fields and line {first_line} has {first_found}, so the lines above line {line} look like a title, not the header row; delete every line above line {line} in a text editor, or, if line {first_line} is the header row, make it name all {found} columns"
                )?;
                if *keeps_one_column {
                    write!(f, "; to keep one column, set the delimiter to a comma (--delimiter ',' on the command line)")?;
                }
                Ok(())
            }
            Ours::ExcelSheetDimensionsDamaged {
                sheet,
                cells,
                limit,
            } => write!(
                f,
                "sheet '{sheet}' declares {cells} cells, more than the {limit} cells any valid sheet holds; the file is damaged"
            ),
            Ours::ImageHeaderTooBig {
                width,
                height,
                size,
                limit,
            } => write!(
                f,
                "its header declares {width}×{height} pixels (~{size} decoded) — \
                 above the {limit} safety limit. Convert a smaller image instead."
            ),
            Ours::ImageDecoderLimits {
                max_dimension,
                max_alloc,
                message,
            } => write!(
                f,
                "the decoder refused it against Iqleb's limits \
                 ({max_dimension} per axis, {max_alloc} of working memory): {message}"
            ),
            Ours::ImageTooWide { size, limit } => write!(
                f,
                "{size} px wide; Iqleb reads images at most {limit} px wide and tall"
            ),
            Ours::ImageTooTall { size, limit } => write!(
                f,
                "{size} px tall; Iqleb reads images at most {limit} px wide and tall"
            ),
            Ours::DecodedPixelBufferDimensions => {
                f.write_str("internal: decoded pixel buffer has wrong dimensions")
            }
            Ours::JsonValueWrongType { wanted, found, at } => {
                write!(f, "expected {wanted} but found '{found}' at {at}")
            }
            Ours::JsonLateKey { key, at: Some(at) } => write!(
                f,
                "'{key}' first appears at {at}, after the columns for this read were fixed — \
                 if the file is being written to while Iqleb reads it, convert a copy instead"
            ),
            Ours::JsonLateKey { key, at: None } => write!(
                f,
                "'{key}' first appears after the columns for this read were fixed — if the \
                 file is being written to while Iqleb reads it, convert a copy instead"
            ),
            Ours::SqliteUnexpectedClass { class } => write!(
                f,
                "the table was measured as holding no {class} in this column, but a row does \
                 — is another program writing to this database?"
            ),
            Ours::SqliteTextNotUtf8 {
                table,
                rowid,
                row,
                offset,
                byte,
            } => {
                write!(f, "in table '{table}', ")?;
                match rowid {
                    Some(rowid) => write!(f, "row id {rowid}")?,
                    None => write!(f, "row {row}")?,
                }
                write!(
                    f,
                    ": the TEXT value isn't valid UTF-8 (byte 0x{byte:02X} at offset {offset}). \
                     Iqleb doesn't replace bytes; re-save the value as UTF-8 and try again"
                )
            }
            Ours::ColumnTextNotUtf8 { column, place } => {
                write!(f, "column '{column}' holds a string that isn't valid UTF-8")?;
                if let Some((unit, number)) = place {
                    write!(f, " ({unit} {number})")?;
                }
                f.write_str(
                    ". Iqleb doesn't replace bytes; have the file's writer store the text as UTF-8 and try again",
                )
            }
            Ours::OutputDirectoryReservationFailed { message } => write!(
                f,
                "{message}. Choose another output directory, create it, or make it writable, \
                 then try again."
            ),
            Ours::OutputOpenFileLimit { message } | Ours::InputOpenFileLimit { message } => {
                write!(f, "{message}. {OPEN_FILE_LIMIT_ADVICE}")
            }
            Ours::OutputNotRegularFile => f.write_str(
                "Iqleb replaces only regular files, not symbolic links, devices, pipes or \
                 directories — choose a folder for converted files (--output-dir on the command \
                 line).",
            ),
            Ours::OutputNameRejected { message } => write!(
                f,
                "{message}. The file name is too long or contains a character the file system \
                 doesn't allow. Shorten the name or remove that character, then try again."
            ),
            Ours::OutputReplaceRefused { message } => {
                write!(f, "{message}{OUTPUT_REPLACE_REFUSED_ADVICE}")
            }
            Ours::ParquetEncodeWorkersTerminated => {
                f.write_str("encode workers terminated unexpectedly")
            }
            Ours::LosslessJpegIsLossy => f.write_str(
                "its compression is lossy by design — choose PNG, BMP, TIFF or WebP for \
                 lossless output.",
            ),
            Ours::LosslessGifIsQuantized => f.write_str(
                "it is palette-quantized by design — choose PNG, BMP, TIFF or WebP for \
                 lossless output.",
            ),
            Ours::LosslessImageColorUnsupported { color } => write!(
                f,
                "its encoder cannot preserve {color} sample depth and channels."
            ),
            Ours::LosslessApngReadAt8Bit { color } => write!(
                f,
                "Iqleb reads a 16-bit animated PNG ({color}) at 8 bits, so exact sample preservation can't be kept for any target."
            ),
            Ours::JpegVariantUnsupported { variant } => write!(
                f,
                "it is a JPEG variant Iqleb can't read ({variant}); re-save it as a baseline or progressive Huffman JPEG"
            ),
            Ours::BmpVariantUnsupported { variant } => write!(
                f,
                "it is a BMP variant Iqleb can't read ({variant})"
            ),
            Ours::TiffPageUnsupported { page, variant } => write!(
                f,
                "page {page} uses a TIFF variant Iqleb can't read ({variant})"
            ),
            Ours::ImageHoldsOtherFormat { actual, extension } => write!(
                f,
                "the file holds {actual} data; rename it to .{extension}"
            ),
            Ours::ComicPageHoldsOtherFormat {
                entry,
                actual,
                extension,
            } => write!(
                f,
                "the entry '{entry}' inside the archive holds {actual} data; rename that entry to .{extension}"
            ),
            Ours::ImageChunkChecksum { chunk } => write!(
                f,
                "the checksum (CRC) of the {chunk} chunk does not match its data; the file is damaged"
            ),
            Ours::PdfTooManyPages { limit } => write!(
                f,
                "it would hold more than {limit} pages, the most Iqleb puts in one PDF"
            ),
            Ours::PdfOutputTooLarge => f.write_str(
                "the PDF would be larger than 9,999,999,999 bytes, the most a PDF can address",
            ),
            Ours::SplitTooManySheets { limit } => write!(
                f,
                "the split needs more than {limit} sheets, the most Iqleb writes to one \
                 workbook. Split the table into fewer, larger sheets"
            ),
            Ours::SplitColumnNotFound {
                column,
                available,
                closest,
            } => {
                write!(f, "the table has no column '{column}' to split by")?;
                if let Some(closest) = closest {
                    write!(f, ". Did you mean '{closest}'?")?;
                } else {
                    f.write_str(".")?;
                }
                write!(f, " Columns in the table: {available}")
            }
            Ours::SplitPendingRows { limit } => write!(
                f,
                "the latest rows of its sheets hold more than {limit} together, the most Iqleb \
                 keeps in memory for a split. Split the table into fewer sheets"
            ),
            Ours::TablePdfTextLimit { limit } => write!(
                f,
                "its values hold more than {limit} of text, the most Iqleb lays out in one PDF"
            ),
            Ours::TablePdfCellLimit { limit, row, column } => write!(
                f,
                "the cell in row {row}, column {column} holds more than {limit} characters, \
                 the most Iqleb lays out in one table cell"
            ),
            Ours::TablePdfGlyphLimit { limit } => write!(
                f,
                "its values shape to more than {limit} glyphs, the most Iqleb lays out in one PDF"
            ),
            Ours::TablePdfRowTooTall { row } => write!(
                f,
                "row {row} is taller than a page, and Iqleb never splits a row across pages"
            ),
            Ours::JsonTooManyFields { limit, at } => write!(
                f,
                "more than {} fields had been sampled by {at} — this is more likely a \
                 crafted or corrupted file than a real export",
                crate::read::dimensions::group_digits(*limit as u64)
            ),
            Ours::JsonSchemaTooLarge { limit, at } => write!(
                f,
                "the sampled schema's field names and nested structure grew past {limit} by \
                 {at} — this is more likely a crafted or corrupted file than a real export"
            ),
            Ours::JsonRecordTooLarge { limit, at } => write!(
                f,
                "{at} is larger than the {limit} safety limit for a single JSON \
                 record — this is more likely a crafted or corrupted file than a real export"
            ),
            Ours::JsonMemberTooLarge { key, limit } => write!(
                f,
                "the value of the top-level member '{key}' is larger than the {limit} safety \
                 limit for a single JSON record — this is more likely a crafted or corrupted \
                 file than a real export"
            ),
            Ours::JsonKeyTooLarge { limit } => write!(
                f,
                "an object key in the top-level JSON wrapper is larger than the {limit} safety \
                 limit for a single JSON record — this is more likely a crafted or corrupted \
                 file than a real export"
            ),
            Ours::NestedCellTooLarge { column, limit } => write!(
                f,
                "a value in nested column '{column}' renders to more than the {limit} safety \
                 limit for a single flattened cell — this is more likely a crafted or corrupted \
                 file than a real export"
            ),
            Ours::ExcelDateTimeUnparseable { value } => write!(
                f,
                "'{value}' is not a date or date-time value Iqleb recognizes — expected an ISO \
                 8601 date (YYYY-MM-DD) or date-time, optionally ending in 'Z' or a ±HH:MM offset"
            ),
            Ours::QuotedFieldNotClosed { line } => write!(
                f,
                "the quoted field starting on line {line} is not closed before the end of the file, \
                 so add the closing quote where the value ends, or, if the quote is part of the \
                 text, double it and put quotes around the whole value"
            ),
            Ours::TextAfterClosingQuote { line, closing_line } => write!(
                f,
                "the quoted field starting on line {line} has text after its closing quote on \
                 line {closing_line}"
            ),
            Ours::NotUtf8 {
                encoding,
                line,
                byte,
                declarable,
            } => {
                if let (TextEncoding::Utf16Le | TextEncoding::Utf16Be, Some(0), false) =
                    (encoding, byte, declarable)
                {
                    return write!(
                        f,
                        "the file is in {encoding} with no byte order mark (NUL bytes alternate from line {line}) — Iqleb reads UTF-8 only; re-save the file as UTF-8 and try again"
                    );
                }
                if let (TextEncoding::Utf32Le | TextEncoding::Utf32Be, None) = (encoding, byte) {
                    return write!(
                        f,
                        "the file is in {encoding} with no byte order mark (NUL bytes fill three of every four bytes from line {line}) — Iqleb reads UTF-8 only; re-save the file as UTF-8 and try again"
                    );
                }
                if let (TextEncoding::Utf16Le | TextEncoding::Utf16Be, Some(0)) = (encoding, byte) {
                    let tag = encoding.tag();
                    return write!(
                        f,
                        "the file is in {encoding} with no byte order mark (NUL bytes alternate from line {line}) — set the input encoding to {tag} (--input-encoding {tag} on the command line) or re-save the file as UTF-8"
                    );
                }
                write!(f, "the file is in {encoding} (")?;
                match byte {
                    Some(byte) => write!(f, "invalid byte 0x{byte:02X} on line {line}")?,
                    None => write!(f, "invalid UTF-8 on line {line}")?,
                }
                f.write_str(") — Iqleb reads UTF-8 only; re-save the file as UTF-8 and try again")
            }
            Ours::NotUtf8Delimited { line, byte, legacy } => {
                f.write_str("the file is in an encoding other than UTF-8 (")?;
                match byte {
                    Some(byte) => write!(f, "invalid byte 0x{byte:02X} on line {line}")?,
                    None => write!(f, "invalid UTF-8 on line {line}")?,
                }
                f.write_str(match legacy {
                    LegacyText::NonLatin => {
                        ") — its bytes look like text in a non-Latin script (Arabic, Hebrew, Cyrillic or Greek), but several code pages read the same bytes as different text, so Iqleb does not guess: set the input encoding to windows-1256, windows-1255, iso-8859-6, windows-1251 or windows-1253, the page that wrote the file (Text encoding in the desktop app, or --input-encoding on the command line); otherwise re-save the file as UTF-8 and try again"
                    }
                    LegacyText::DoubleByte => {
                        ") — its bytes look like Chinese text in a double-byte encoding: set the input encoding to gbk or big5 (Text encoding in the desktop app, or --input-encoding on the command line); otherwise re-save the file as UTF-8 and try again"
                    }
                    LegacyText::Unknown => {
                        ") — if its text is Western European, set the input encoding to windows-1252, if it is Central European, windows-1250, or if it is Turkish, windows-1254 (Text encoding in the desktop app, or --input-encoding on the command line); otherwise re-save the file as UTF-8 and try again"
                    }
                })
            }
            Ours::InvalidEncodedText {
                encoding,
                line,
                offset,
                byte,
            } => {
                write!(f, "the file is not valid {encoding} text (")?;
                if let Some(byte) = byte {
                    write!(f, "invalid byte 0x{byte:02X} at ")?;
                }
                write!(
                    f,
                    "byte offset {offset} on line {line}) — check the input encoding or re-save the file as UTF-8"
                )
            }
            Ours::EncodingConflict { declared, found } => write!(
                f,
                "the file starts with a {found} byte order mark but the input encoding is set to \
                 {declared} — remove the setting or choose {found}"
            ),
            Ours::AvroAllocationLimit { size, limit } => {
                match size {
                    Some(size) => write!(f, "an Avro data block or value is {size}, past")?,
                    None => f.write_str("an Avro data block inflates to more than")?,
                }
                write!(
                    f,
                    " the {limit} Iqleb reads at once — the same data written in smaller blocks (a smaller sync_interval or block size in the writer) converts"
                )
            }
            Ours::AvroValueOverLimit { size, limit } => write!(
                f,
                "one Avro value (a string or bytes) is {size}, larger than the {limit} Iqleb reads at once, \
                 so the file cannot be converted — split the value in the source system and export again"
            ),
            Ours::DecoderMemoryLimit {
                codec,
                declared,
                limit,
            } => {
                let (noun, advice) = match *codec {
                    "xz" => ("dictionary", "xz --lzma2=dict=64MiB"),
                    "lzma" => ("dictionary", "xz --format=lzma --lzma1=dict=64MiB"),
                    _ => ("window", "zstd --long=27"),
                };
                match declared {
                    Some(declared) => write!(
                        f,
                        "it needs a {declared} {codec} {noun}, but Iqleb reads {codec} files with a {noun} up to {limit}"
                    )?,
                    None => write!(
                        f,
                        "it needs a larger {codec} {noun} than the {limit} Iqleb reads"
                    )?,
                }
                write!(
                    f,
                    ". The file itself is fine; only Iqleb's memory guard refuses it. Recompress it with a smaller {noun} ({advice}) or decompress it first."
                )
            }
            Ours::MemoryRequirement {
                stage,
                required_mib,
                limit_mib,
                suggest_mib,
            } => {
                match required_mib {
                    Some(required) => {
                        write!(f, "{stage} requires {required} MiB; limit is {limit_mib} MiB")?
                    }
                    None => write!(f, "{stage} requires more than the {limit_mib} MiB limit")?,
                }
                if let Some(suggest) = suggest_mib {
                    write!(
                        f,
                        ". Close other apps and try again, or set IQLEB_MEMORY_BUDGET_MB to {suggest} or more to raise the limit."
                    )?;
                }
                Ok(())
            }
            Ours::ParquetMetadataLimit {
                columns,
                row_groups,
                chunks,
                limit_chunks,
                raised,
            } => {
                write!(
                    f,
                    "Parquet file metadata ran out at {} columns across {} row groups, {} column chunks, and the table needs at least that many; about {} fit",
                    crate::read::dimensions::group_digits(*columns),
                    crate::read::dimensions::group_digits(*row_groups),
                    crate::read::dimensions::group_digits(*chunks),
                    crate::read::dimensions::group_digits(*limit_chunks)
                )?;
                match raised {
                    Some(raised) => write!(
                        f,
                        ". Set IQLEB_MEMORY_BUDGET_MB to {} or more to raise the limit to about {} column chunks, or convert a subset of the columns or split the rows into several files.",
                        raised.suggest_mib,
                        crate::read::dimensions::group_digits(raised.max_chunks)
                    ),
                    None => f.write_str(
                        ". No memory setting raises this limit; convert a subset of the columns or split the rows into several files.",
                    ),
                }
            }
        }
    }
}
