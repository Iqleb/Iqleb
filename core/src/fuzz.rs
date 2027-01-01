//! Fuzzing shims for bounded parser entry points.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Mutex, Once, OnceLock};

use serde_json::Value;

use crate::cancel::ConversionCancellation;
use crate::format::{CsvOptions, InputFormat};
use crate::{read, Detail, IqlebError, Ours, Position};

#[cfg(feature = "addons")]
mod addons;
mod archives;
mod conversions;

#[cfg(feature = "addons")]
pub use addons::{addon_manifest, addon_output, addon_protocol};
pub use archives::{
    archive_bzip2, archive_gzip, archive_lz4, archive_tar, archive_tarbz2, archive_targz,
    archive_tarxz, archive_tarzst, archive_xz, archive_zip, archive_zstd,
};
pub use conversions::{
    aiff_decode, alac_encode, asciidoc_import, ass_read, au_decode, bmff_remux, caf_decode,
    comic_extension, comic_pdf, docx_import, eml_import, epub_import, fb2_import, flac_decode,
    font_decode, html_import, icns_decode, ico_decode, image_decode, image_extension, image_output,
    image_pdf, ipynb_import, jsonl_read, lrc_read, m4a_decode, markdown_import, matroska_remux,
    mbox_import, microdvd_read, model_decode, mp3_decode, odp_import, odt_import,
    ogg_vorbis_decode, pdf_table_output, pdf_tables, pdf_to_docx, pdf_to_pptx, pnm_decode,
    pptx_inspect, ps_remux, psd_decode, qoi_decode, raw_preview_decode, read_avro, read_cab,
    read_geojson, read_geopackage, read_gpx, read_html_tables, read_iso, read_kml, read_kmz,
    read_ods, read_shapefile, read_stata, read_xls, read_xlsb, read_xlsx, read_xml, read_xpt,
    rst_import, rtf_import, rtfd_import, sbv_read, slide_extension, slide_output, slide_render,
    srt_read, svg_decode, svg_pdf, svg_pdf_options, text_clipping_import, text_document,
    text_document_output, tga_decode, ts_remux, ttml_read, vtt_read, wav_decode,
};

pub fn install_panic_hook() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let libfuzzer_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if crate::panic_scope::in_recovered_region() {
                report_recovered(info);
                return;
            }
            libfuzzer_hook(info);
        }));
    });
}

fn report_recovered(info: &std::panic::PanicHookInfo<'_>) {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

    let location = match info.location() {
        Some(l) => format!("{}:{}:{}", l.file(), l.line(), l.column()),
        None => "<unknown location>".to_string(),
    };
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));

    let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.insert(location.clone()) {
        return;
    }

    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "<non-string panic payload>".to_string());
    eprintln!("iqleb: recovered panic at {location}: {message}");
}

pub fn detect_format(path: &str) -> Option<InputFormat> {
    InputFormat::from_path(Path::new(path)).ok()
}

pub fn sniff_delimiter(bytes: &[u8]) -> Option<u8> {
    match crate::sniff::sniff_bytes(bytes) {
        crate::sniff::TxtSniff::Delimited(d) => Some(d),
        _ => None,
    }
}

pub fn infer_csv(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "csv", InputFormat::Csv)
}

pub fn read_dbf(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "dbf", InputFormat::Dbf)
}

pub fn read_fixed_width(bytes: &[u8]) -> Result<usize, IqlebError> {
    let csv = CsvOptions {
        fixed_widths: Some(std::sync::Arc::new(
            crate::format::FixedWidths::parse("4,6,5").expect("fixed layout"),
        )),
        ..CsvOptions::default()
    };
    with_temp_file(bytes, "fwf", |path| {
        let source = read::open(
            path,
            InputFormat::Fwf,
            None,
            &csv,
            &[],
            read::SchemaScope::Complete(&mut |_| {}),
            &ConversionCancellation::new(),
        )?;
        let mut rows = 0usize;
        for batch in source.batches {
            rows += batch?.num_rows();
        }
        Ok(rows)
    })
}

pub fn read_json(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "json", InputFormat::Json)
}

pub fn read_sqlite(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "sqlite", InputFormat::Sqlite)
}

pub fn read_vcard(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "vcf", InputFormat::Vcard)
}

pub fn read_icalendar(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "ics", InputFormat::Icalendar)
}

pub fn read_msgpack(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "msgpack", InputFormat::Msgpack)
}

pub fn read_bson(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "bson", InputFormat::Bson)
}

pub fn read_cbor(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_all(bytes, "cbor", InputFormat::Cbor)
}

pub fn read_parquet(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_columnar(bytes, "parquet", InputFormat::Parquet)
}

pub fn read_orc(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_columnar(bytes, "orc", InputFormat::Orc)
}

pub fn read_arrow_ipc(bytes: &[u8]) -> Result<usize, IqlebError> {
    read_columnar(bytes, "arrow", InputFormat::Arrow)
}

pub fn walk_page_header(bytes: &[u8]) -> Result<(), IqlebError> {
    crate::read::parquet_guard::fuzz_walk_page_header(bytes)
}

pub fn zip_expansion(bytes: &[u8]) -> Result<(), IqlebError> {
    let outcomes = [
        with_temp_file(bytes, "xlsx", |path| {
            read::guard::check_zip_expansion(
                path,
                read::guard::memory_budget_from_available_memory(0),
            )
        }),
        with_temp_file(bytes, "csv.gz", drain_compressed),
        with_temp_file(bytes, "csv.zst", drain_compressed),
        with_temp_file(bytes, "csv.bz2", drain_compressed),
        with_temp_file(bytes, "csv.xz", drain_compressed),
        with_temp_file(bytes, "csv.lzma", drain_compressed),
    ];
    outcomes
        .into_iter()
        .find_map(Result::err)
        .map_or(Ok(()), Err)
}

pub fn archive_sevenz(bytes: &[u8]) -> Result<u64, IqlebError> {
    use crate::archive::{
        open_reader, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveRequest,
    };

    with_temp_file(bytes, "7z", |path| {
        let output = path.with_file_name("output.zip");
        let mut reader = open_reader(ArchiveFormat::SevenZ, path)
            .map_err(|error| IqlebError::read(path, error))?;
        let limits = ArchiveLimits {
            max_total_bytes: 1 << 20,
            max_entry_bytes: 1 << 20,
            memory_bytes: Some(256 << 20),
            ..ArchiveLimits::default()
        };
        let options = ArchiveOptions::default();
        let cancellation = ConversionCancellation::new();
        let request = ArchiveRequest::new(path, &output, &options, &limits, &cancellation);
        let report = repack(
            &request,
            &mut reader,
            &mut writer(ArchiveFormat::Zip).unwrap(),
            |_| {},
        )?;
        Ok(report.entries_out)
    })
}

pub fn document_security(bytes: &[u8]) -> Result<(), String> {
    use crate::document_security::{
        preflight_pdf, validate_ooxml, validate_xml_bytes, CancellationToken, ProcessingLimits,
        WorkControl,
    };

    let limits = ProcessingLimits::default();

    let control = WorkControl::without_deadline(CancellationToken::new());
    let mut package_input = std::io::Cursor::new(bytes);
    let package = validate_ooxml(&mut package_input, &limits, &control).map(|_| ());
    let xml = validate_xml_bytes("word/_rels/document.xml.rels", bytes, &limits.xml, &control)
        .map(|_| ());
    let envelope = preflight_pdf(bytes, &limits.pdf, &control);
    let budget = fuzz_pdf_budget(bytes, limits.pdf, &control);

    [package, xml, envelope, budget]
        .into_iter()
        .find_map(Result::err)
        .map_or(Ok(()), |error| Err(error.to_string()))
}

fn fuzz_pdf_budget(
    bytes: &[u8],
    limits: crate::document_security::PdfLimits,
    control: &crate::document_security::WorkControl,
) -> Result<(), crate::document_security::SafetyError> {
    use crate::document_security::{PdfActionKind, PdfBudget, PdfObjectRef};

    let mut budget = PdfBudget::new(limits, control);
    let mut references = Vec::new();

    for event in bytes.chunks(3) {
        let opcode = event[0] & 7;
        let amount = u16::from_le_bytes([
            event.get(1).copied().unwrap_or(0),
            event.get(2).copied().unwrap_or(0),
        ]) as u64;
        match opcode {
            0 => budget.object(amount)?,
            1 => budget.page()?,
            2 => budget.decoded_stream_chunk(amount.min(255), 0, amount)?,
            3 => budget.text(amount)?,
            5 => references.push(budget.resolve(PdfObjectRef::new(amount as u32, 0))?),
            6 => {
                let action = match amount % 6 {
                    0 => PdfActionKind::Launch,
                    1 => PdfActionKind::GoToRemote,
                    2 => PdfActionKind::SubmitForm,
                    3 => PdfActionKind::ImportData,
                    4 => PdfActionKind::JavaScript,
                    _ => PdfActionKind::ExternalFile,
                };
                budget.external_action(action)?;
            }
            _ => budget.encrypted()?,
        }
    }
    Ok(())
}

pub fn excel_dimensions(bytes: &[u8]) -> Result<(), IqlebError> {
    const FALLBACKS: [&str; 4] = ["Sales", "Sheet1", "people", ""];

    let memory_budget = read::guard::memory_budget_from_available_memory(0);
    with_temp_file(bytes, "xlsx", |path| {
        let mut first: Option<IqlebError> = None;
        let mut candidates: Vec<String> = read::dimensions::workbook_sheet_list(path)
            .unwrap_or_default()
            .iter()
            .map(|sheet| sheet.name.clone())
            .collect();
        candidates.extend(FALLBACKS.into_iter().map(str::to_owned));
        let mut seen = HashSet::new();
        for sheet in candidates {
            if !seen.insert(sheet.clone()) {
                continue;
            }
            if let Err(e) = read::dimensions::check_declared_cells(path, &sheet, memory_budget) {
                if first.is_none() {
                    first = Some(e);
                }
            }
            if let Err(e) = read::dimensions::check_measured_extent(path, &sheet, memory_budget) {
                if first.is_none() {
                    first = Some(e);
                }
            }
        }
        if let Err(e) = read::dimensions::check_ods_document(path, memory_budget) {
            if first.is_none() {
                first = Some(e);
            }
        }
        first.map_or(Ok(()), Err)
    })
}

fn json_from_value(value: Value) -> read::json::tree::Json {
    use read::json::tree::Json;
    match value {
        Value::Null => Json::Null,
        Value::Bool(v) => Json::Bool(v),
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| Json::Num(n.to_string().into()), Json::Int),
        Value::String(text) => Json::Str(text),
        Value::Array(items) => Json::Array(items.into_iter().map(json_from_value).collect()),
        Value::Object(map) => Json::Object(
            map.into_iter()
                .map(|(key, value)| (key, json_from_value(value)))
                .collect(),
        ),
    }
}

pub fn infer_nested_json(bytes: &[u8]) -> Result<usize, IqlebError> {
    const MAX_RECORDS: usize = 512;

    let foreign = |detail: &str| IqlebError::InvalidData {
        path: "<fuzz>".to_string(),
        expected: Detail::ours(Ours::ObjectOrArrayOfObjects),
        detail: Detail::foreign(detail),
    };

    let value: Value = serde_json::from_slice(bytes).map_err(|e| foreign(&e.to_string()))?;
    let items = match value {
        Value::Array(items) => items,
        Value::Object(wrapper) => {
            let mut selected: Option<(usize, Vec<Value>)> = None;
            for (_, value) in wrapper {
                let Value::Array(items) = value else {
                    continue;
                };
                let objects = items.iter().filter(|item| item.is_object()).count();
                if objects > 0 && selected.as_ref().is_none_or(|(best, _)| objects > *best) {
                    selected = Some((objects, items));
                }
            }
            selected
                .map(|(_, items)| items)
                .ok_or_else(|| IqlebError::InvalidData {
                    path: "<fuzz>".to_string(),
                    expected: Detail::ours(Ours::JsonArrayOfObjects),
                    detail: Detail::ours(Ours::JsonTopLevelObjectHasNoArray),
                })?
        }
        _ => {
            return Err(IqlebError::InvalidData {
                path: "<fuzz>".to_string(),
                expected: Detail::ours(Ours::JsonArrayOfObjects),
                detail: Detail::ours(Ours::JsonTopLevelNotArray),
            })
        }
    };
    let mut records: Vec<read::json::tree::Record> =
        Vec::with_capacity(items.len().min(MAX_RECORDS));
    for (index, item) in items.into_iter().enumerate() {
        let Value::Object(map) = item else {
            return Err(IqlebError::InvalidData {
                path: "<fuzz>".to_string(),
                expected: Detail::ours(Ours::JsonArrayOfObjects),
                detail: Detail::ours(Ours::JsonRecordNotObject {
                    record: index + 1,
                    found: read::json::json_value_type(&item),
                }),
            });
        };
        if records.len() < MAX_RECORDS {
            records.push(
                map.into_iter()
                    .map(|(key, value)| (key, json_from_value(value)))
                    .collect(),
            );
        }
    }
    if records.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: "<fuzz>".to_string(),
            detail: Detail::ours(Ours::JsonArrayHasNoRecords),
        });
    }

    let mut columns = read::json::JsonColumns::default();
    for (index, record) in records.iter().enumerate() {
        columns.scan_record(Path::new("<fuzz>"), record, Position::Record(index + 1))?;
    }
    let ui_types = columns.ui_types_forcing(&[]);
    let schema = columns.schema_with(&ui_types);

    let _ = columns.needs_value_stringify(&ui_types);
    let _ = crate::nested::schema_has_nested(&schema);

    let batch = read::json::JsonBatcher::new(schema, columns.names.clone(), ui_types).build(
        std::path::Path::new("fuzz"),
        records,
        |i| Position::Record(i + 1),
        &read::json::NestedLedger::new(read::guard::Budget::for_conversion(std::path::Path::new(
            "fuzz",
        ))),
    )?;

    for column in batch.columns() {
        for row in 0..batch.num_rows() {
            let _ = crate::nested::array_value_to_json(
                column.as_ref(),
                row,
                Path::new("<fuzz>"),
                "<fuzz>",
            );
        }
        if crate::nested::is_nested(column.data_type()) {
            let _ = crate::nested::nested_to_json_string(column, Path::new("<fuzz>"), "<fuzz>");
        }
    }
    Ok(columns.names.len())
}

pub fn decode_image_header(bytes: &[u8]) -> Result<(u32, u32), IqlebError> {
    let fuzz_path = Path::new("<fuzz>");
    iqleb_image::read_header_from_memory(bytes)
        .map(|header| (header.width, header.height))
        .map_err(|e| crate::image::map_error(fuzz_path, fuzz_path, e))
}

fn drain_compressed(path: &Path) -> Result<(), IqlebError> {
    let read::TextInput { reader, trip } = read::open_after_bom(path)?;
    let mut bounded = reader.take(read::guard::MIN_DECOMPRESSED_BYTES + 1);
    std::io::copy(&mut bounded, &mut std::io::sink())
        .map(|_| ())
        .map_err(|e| trip.promote(IqlebError::io(path, e)))
}

fn with_temp_file<T>(
    bytes: &[u8],
    ext: &str,
    run: impl FnOnce(&Path) -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    let dir = tempfile::Builder::new()
        .prefix("iqleb-fuzz-")
        .tempdir()
        .expect("create temp directory for fuzz input");
    let path = dir.path().join(format!("input.{ext}"));
    let mut file = std::fs::File::create(&path).expect("create temp file for fuzz input");
    file.write_all(bytes).expect("write fuzz input");
    file.flush().expect("flush fuzz input");
    drop(file);
    run(&path)
}

#[cfg(test)]
mod tests;

fn read_all(bytes: &[u8], ext: &str, format: InputFormat) -> Result<usize, IqlebError> {
    with_temp_file(bytes, ext, |path| {
        let source = read::open(
            path,
            format,
            None,
            &CsvOptions::default(),
            &[],
            read::SchemaScope::Complete(&mut |_| {}),
            &ConversionCancellation::new(),
        )?;
        let mut rows = 0usize;
        for batch in source.batches {
            rows += batch?.num_rows();
        }
        Ok(rows)
    })
}

fn read_columnar(bytes: &[u8], ext: &str, format: InputFormat) -> Result<usize, IqlebError> {
    with_temp_file(bytes, ext, |path| {
        let source = read::open(
            path,
            format,
            None,
            &CsvOptions::default(),
            &[],
            read::SchemaScope::Complete(&mut |_| {}),
            &ConversionCancellation::new(),
        )?;
        let mut rows = 0usize;
        for batch in source.batches {
            let batch = batch?;
            rows += batch.num_rows();
            for column in batch.columns() {
                for row in 0..batch.num_rows() {
                    let _ = crate::nested::array_value_to_json(
                        column.as_ref(),
                        row,
                        Path::new("<fuzz>"),
                        "<fuzz>",
                    );
                }
                if crate::nested::is_nested(column.data_type()) {
                    let _ =
                        crate::nested::nested_to_json_string(column, Path::new("<fuzz>"), "<fuzz>");
                }
            }
        }
        Ok(rows)
    })
}
