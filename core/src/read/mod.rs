//! Reader dispatch, streaming layers, and expansion ceilings.

pub(crate) mod arrow_ipc;
pub(crate) mod avro;
pub(crate) mod binary_json;
#[cfg(target_os = "linux")]
mod cgroup;
pub(crate) mod code_page;
pub(crate) mod csv;
pub(crate) mod dbf;
pub(crate) mod decoder_limit;
mod decompress;
pub(crate) mod dimensions;
pub(crate) mod encoding;
pub(crate) mod excel;
mod expansion_probe;
pub(crate) mod fields;
mod fixed_width;
pub(crate) mod geodata;
pub(crate) mod guard;
pub(crate) mod html_tables;
pub(crate) mod json;
pub(crate) mod jsonl;
pub(crate) mod knockout;
mod members;
mod nested_leaf;
pub(crate) mod orc;
pub(crate) mod parquet;
pub(crate) mod parquet_flagged;
pub(crate) mod parquet_guard;
pub(crate) mod people;
pub(crate) mod sqlite;
pub(crate) mod stata;
mod text_head;
mod text_leaves;
pub(crate) mod text_open;
pub(crate) mod text_parallel;
pub(crate) mod transcode;
mod xml_attributes;
pub(crate) mod xml_records;
pub(crate) mod xpt;

pub(crate) use fields::*;
pub(crate) use text_head::*;
pub(crate) use text_open::*;

use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use crate::cancel::ConversionCancellation;
use crate::format::{CsvOptions, InputFormat, Sheet, SheetKind, SheetSelector};
use crate::{Detail, IqlebError, Ours};

pub(crate) const BATCH_SIZE: usize = 8192;

pub(crate) const INFER_SAMPLE_ROWS: usize = 10_000;

/// How much of a record-oriented input a reader examines before it fixes the output schema.
///
/// Only JSON and JSONL, whose records carry their own keys, can answer this differently; every
/// other reader has a schema its container states up front and ignores the choice.
pub(crate) enum SchemaScope<'a> {
    /// The first `INFER_SAMPLE_ROWS` records decide the schema. One traversal, bounded latency,
    /// and a key or type first seen later is not represented — what a preview wants.
    Sample,
    /// Every record decides the schema before decoding starts, reporting bytes examined as the
    /// scan proceeds. What conversion wants: the written schema is the input's own.
    Complete(&'a mut dyn FnMut(u64)),
}

/// One discovery progress report per this many records, so a long scan stays visible without
/// paying for a callback per record.
pub(crate) const DISCOVERY_TICK: usize = 4_096;

pub struct BatchSource {
    pub schema: SchemaRef,
    pub total_rows: Option<u64>,
    pub bytes_read: Option<Arc<AtomicU64>>,
    pub batches: Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send>,
    pub note: Option<crate::Note>,
    #[allow(clippy::type_complexity)]
    pub metadata_stats: Option<
        Box<dyn FnOnce() -> Option<(Vec<crate::ColumnStats>, Option<crate::StatsGaps>)> + Send>,
    >,
}

impl BatchSource {
    fn streamed(
        schema: SchemaRef,
        note: Option<crate::Note>,
        batches: Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send>,
        bytes_read: Arc<AtomicU64>,
    ) -> Self {
        Self {
            schema,
            total_rows: None,
            bytes_read: Some(bytes_read),
            batches,
            note,
            metadata_stats: None,
        }
    }
}

/// Whether `SchemaScope::Complete` costs this format an extra traversal of the input. Only
/// the readers of formats whose records carry their own keys have anything to discover.
pub(crate) fn rescans_for_complete_schema(format: InputFormat) -> bool {
    matches!(
        format,
        InputFormat::Json
            | InputFormat::Jsonl
            | InputFormat::Msgpack
            | InputFormat::Bson
            | InputFormat::Cbor
    )
}

pub(crate) fn open(
    path: &Path,
    format: InputFormat,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
    force_string: &[String],
    scope: SchemaScope,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    refuse_other_columnar(path, format)?;
    if matches!(scope, SchemaScope::Complete(_)) && expansion_probe::probed(format) {
        expansion_probe::refuse_early(path)?;
    }
    match format {
        InputFormat::Txt | InputFormat::Fwf if csv.fixed_widths.is_some() => {
            let fixed = CsvOptions {
                delimiter: Some(b','),
                all_strings: true,
                ..csv.clone()
            };
            csv::open(path, InputFormat::Txt, &fixed, force_string)
        }
        InputFormat::Fwf => Err(IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::not_read_as_table(
                "a fixed-width file needs its column layout: pass --fixed-widths with widths such as 10,5,8, or start-end pairs such as 1-10,11-15",
            ),
        }),
        InputFormat::Csv | InputFormat::Tsv | InputFormat::Psv | InputFormat::Txt => {
            csv::open(path, format, csv, force_string)
        }
        InputFormat::Dbf => dbf::open(path, csv),
        InputFormat::Shapefile => geodata::shapefile::open(path, csv, cancellation),
        InputFormat::Geopackage => geodata::geopackage::open(path, sheet, cancellation),
        InputFormat::Json if geodata::is_geojson(path) => {
            geodata::open(path, InputFormat::Geojson, sheet)
        }
        InputFormat::Json => json::open(path, force_string, scope, cancellation),
        InputFormat::Jsonl => jsonl::open(path, force_string, scope, cancellation),
        InputFormat::Msgpack | InputFormat::Bson | InputFormat::Cbor => {
            binary_json::open(path, format, force_string, scope, cancellation)
        }
        InputFormat::Xlsx | InputFormat::Xls | InputFormat::Xlsb | InputFormat::Ods => {
            excel::open_by_content(path, format, sheet, cancellation)
        }
        InputFormat::Parquet => parquet::open(path),
        InputFormat::Avro => avro::open(path),
        InputFormat::Orc => orc::open(path),
        InputFormat::Arrow => arrow_ipc::open(path),
        InputFormat::Sqlite => sqlite::open(
            path,
            sheet,
            matches!(scope, SchemaScope::Sample),
            cancellation,
        ),
        InputFormat::Stata => stata::open(path, matches!(scope, SchemaScope::Complete(_))),
        InputFormat::Xpt => xpt::open(
            path,
            sheet,
            matches!(scope, SchemaScope::Complete(_)),
            csv.encoding,
        ),
        InputFormat::Xml => xml_records::open(path, sheet),
        InputFormat::HtmlTables => html_tables::open(path, sheet, cancellation),
        InputFormat::Geojson | InputFormat::Gpx | InputFormat::Kml | InputFormat::Kmz => {
            geodata::open(path, format, sheet)
        }
        InputFormat::Vcard => people::open_vcard(path),
        InputFormat::Icalendar => people::open_icalendar(path, sheet),
        InputFormat::Pdf
        | InputFormat::Docx
        | InputFormat::Markdown
        | InputFormat::Html
        | InputFormat::PlainText
        | InputFormat::Asciidoc
        | InputFormat::Rst
        | InputFormat::Epub
        | InputFormat::Fb2
        | InputFormat::Odt
        | InputFormat::Ipynb
        | InputFormat::Eml
        | InputFormat::Mbox
        | InputFormat::Rtf
        | InputFormat::Rtfd
        | InputFormat::TextClipping => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::TabularData),
            detail: Detail::not_read_as_table("document content uses a dedicated document reader"),
        }),
        InputFormat::Png
        | InputFormat::Jpeg
        | InputFormat::Bmp
        | InputFormat::Tiff
        | InputFormat::Webp
        | InputFormat::Gif
        | InputFormat::Tga
        | InputFormat::Pnm
        | InputFormat::Qoi
        | InputFormat::Ico
        | InputFormat::Icns
        | InputFormat::Svg
        | InputFormat::Psd
        | InputFormat::Raw => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::TabularData),
            detail: Detail::ours(Ours::ImagesAreNotTabular),
        }),
        InputFormat::Wav
        | InputFormat::Aiff
        | InputFormat::Flac
        | InputFormat::Mp3
        | InputFormat::M4a
        | InputFormat::Caf
        | InputFormat::Au
        | InputFormat::OggVorbis => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::TabularData),
            detail: Detail::not_read_as_table("audio files convert through the audio path, not as tables"),
        }),
        InputFormat::Srt
        | InputFormat::Vtt
        | InputFormat::Ass
        | InputFormat::Ssa
        | InputFormat::Ttml
        | InputFormat::Sbv
        | InputFormat::MicroDvd
        | InputFormat::Lrc => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::TabularData),
            detail: Detail::not_read_as_table("caption files convert through the caption path, not as tables"),
        }),
        InputFormat::Zip
        | InputFormat::Tar
        | InputFormat::TarGz
        | InputFormat::TarZst
        | InputFormat::TarXz
        | InputFormat::TarBz2
        | InputFormat::Gzip
        | InputFormat::Zstd
        | InputFormat::Xz
        | InputFormat::Bzip2
        | InputFormat::Lz4
        | InputFormat::Cab
        | InputFormat::Iso
        | InputFormat::SevenZ
        | InputFormat::Cbz
        | InputFormat::Cb7 => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::TabularData),
            detail: Detail::not_read_as_table("archives convert through the archive path, not as tables"),
        }),
        InputFormat::Mp4
        | InputFormat::Mov
        | InputFormat::Mkv
        | InputFormat::Webm
        | InputFormat::ThreeGp
        | InputFormat::ThreeG2
        | InputFormat::M4v
        | InputFormat::Mpegts
        | InputFormat::Mpegps => {
            Err(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::ours(Ours::TabularData),
                detail: Detail::not_read_as_table("video files convert through the video path, not as tables"),
            })
        }
        InputFormat::Ttf
        | InputFormat::Otf
        | InputFormat::Woff
        | InputFormat::Woff2
        | InputFormat::Eot
        | InputFormat::Ttc
        | InputFormat::Otc => {
            Err(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::ours(Ours::TabularData),
                detail: Detail::not_read_as_table("fonts convert through the font path, not as tables"),
            })
        }
        InputFormat::Stl | InputFormat::Obj | InputFormat::Ply => {
            Err(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::ours(Ours::TabularData),
                detail: Detail::not_read_as_table("3D models convert through the model path, not as tables"),
            })
        }
        InputFormat::Pptx | InputFormat::Odp => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::TabularData),
            detail: Detail::not_read_as_table("presentations are read by the presentation reader, not as tables"),
        }),
    }
}

pub(crate) fn refuse_empty_file(path: &Path) -> Result<(), IqlebError> {
    if matches!(
        InputFormat::from_path(path),
        Ok(InputFormat::Markdown
            | InputFormat::Asciidoc
            | InputFormat::Rst
            | InputFormat::Csv
            | InputFormat::Tsv
            | InputFormat::Psv
            | InputFormat::Txt
            | InputFormat::Jsonl
            | InputFormat::PlainText
            | InputFormat::Rtfd
            | InputFormat::TextClipping)
    ) {
        return Ok(());
    }
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.len() == 0 => Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        }),
        _ => Ok(()),
    }
}

pub(crate) fn sheets(path: &Path, format: InputFormat) -> Result<Vec<Sheet>, IqlebError> {
    match format {
        _ if format.is_workbook() => excel::sheets_by_content(path, format),
        InputFormat::Sqlite => Ok(sqlite::table_names(path)?
            .into_iter()
            .map(|name| Sheet {
                name,
                kind: SheetKind::Worksheet,
                hidden: false,
            })
            .collect()),
        InputFormat::Icalendar => people::icalendar_table_names(path),
        InputFormat::Xpt => xpt::table_names(path),
        InputFormat::Pdf => crate::convert::pdf_table_sheets(path),
        InputFormat::Xml => xml_records::table_names(path),
        InputFormat::HtmlTables => html_tables::table_names(path),
        InputFormat::Gpx => geodata::table_names(path, format),
        InputFormat::Geopackage => geodata::geopackage::table_names(path),
        InputFormat::Mbox => crate::convert::mailbox_message_sheets(path),
        _ => Ok(Vec::new()),
    }
}

pub(crate) fn sheet_names(path: &Path, format: InputFormat) -> Result<Vec<String>, IqlebError> {
    Ok(sheets(path, format)?
        .into_iter()
        .filter(|sheet| sheet.kind.holds_cells())
        .map(|sheet| sheet.name)
        .collect())
}

#[cfg(test)]
mod tests;
