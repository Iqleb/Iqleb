use std::path::Path;

use super::with_temp_file;
use crate::audio::{AlacEncoder, AlacStreamConfig, ALAC_BIT_DEPTHS, FRAME_FRAMES};
use crate::cancel::ConversionCancellation;
use crate::format::OutputFormat;
use crate::image_pdf::{PdfOrientation, PdfPageOptions, PdfPageSize, SvgPdfRoute};
use crate::video::{self, Container, UnknownDiskSpace, VideoLimits, VideoOptions, VideoRequest};
use crate::{convert_with_resources, ConvertOptions, IqlebError, OnExisting, ResourceArbiter};

const MEMORY_BUDGET_BYTES: usize = 256 * 1024 * 1024;

const IMAGE_SIGNATURES: [(&[u8], &str); 5] = [
    (b"\x89PNG", "png"),
    (b"\xff\xd8", "jpg"),
    (b"GIF8", "gif"),
    (b"BM", "bmp"),
    (b"RIFF", "webp"),
];

fn convert_file(bytes: &[u8], ext: &str, to: OutputFormat) -> Result<u64, IqlebError> {
    convert_with(
        bytes,
        ext,
        ConvertOptions {
            to,
            ..ConvertOptions::default()
        },
    )
}

fn convert_with(bytes: &[u8], ext: &str, options: ConvertOptions) -> Result<u64, IqlebError> {
    with_temp_file(bytes, ext, |input| convert_path(input, &options))
}

fn convert_path(input: &Path, options: &ConvertOptions) -> Result<u64, IqlebError> {
    convert_checked(input, options, |_| {})
}

fn convert_checked(
    input: &Path,
    options: &ConvertOptions,
    check: impl FnOnce(&Path),
) -> Result<u64, IqlebError> {
    let dir = tempfile::Builder::new()
        .prefix("iqleb-fuzz-out-")
        .tempdir()
        .expect("create temp directory for fuzz output");
    let output = dir
        .path()
        .join(format!("output.{}", options.to.extension()));
    let resources = ResourceArbiter::new(1, MEMORY_BUDGET_BYTES);
    let report = convert_with_resources(input, &output, options, &resources, |_| {})?;
    check(&output);
    Ok(report.rows)
}

fn tabular(bytes: &[u8], ext: &str) -> Result<u64, IqlebError> {
    convert_file(bytes, ext, OutputFormat::Csv)
}

const SEVEN_ZIP_SIGNATURE: &[u8] = b"7z\xbc\xaf\x27\x1c";

const TEXT_DOCUMENT_OUTPUTS: [OutputFormat; 5] = [
    OutputFormat::Docx,
    OutputFormat::Markdown,
    OutputFormat::Html,
    OutputFormat::Epub,
    OutputFormat::Odt,
];

const SLIDE_OUTPUTS: [OutputFormat; 3] = [OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Pdf];

const PDF_TABLE_OUTPUTS: [OutputFormat; 9] = [
    OutputFormat::Xlsx,
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Parquet,
    OutputFormat::Arrow,
    OutputFormat::Ods,
];

fn pick<T: Copy>(bytes: &[u8], choices: &[T]) -> T {
    choices[usize::from(bytes.last().copied().unwrap_or(0)) % choices.len()]
}

pub fn comic_extension(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(SEVEN_ZIP_SIGNATURE) {
        "cb7"
    } else {
        "cbz"
    }
}

pub fn comic_pdf(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, comic_extension(bytes), OutputFormat::Pdf)
}

pub fn jsonl_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "jsonl")
}

pub fn text_document_output(bytes: &[u8]) -> OutputFormat {
    pick(bytes, &TEXT_DOCUMENT_OUTPUTS)
}

pub fn text_document(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "txt", text_document_output(bytes))
}

pub fn slide_extension(bytes: &[u8]) -> &'static str {
    let head = &bytes[..bytes.len().min(128)];
    if head
        .windows(b"opendocument.presentation".len())
        .any(|window| window == b"opendocument.presentation")
    {
        "odp"
    } else {
        "pptx"
    }
}

pub fn slide_output(bytes: &[u8]) -> OutputFormat {
    SLIDE_OUTPUTS[bytes.len() % SLIDE_OUTPUTS.len()]
}

pub fn slide_render(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, slide_extension(bytes), slide_output(bytes))
}

pub fn pdf_table_output(bytes: &[u8]) -> OutputFormat {
    pick(bytes, &PDF_TABLE_OUTPUTS)
}

pub fn pdf_tables(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "pdf", pdf_table_output(bytes))
}

pub fn svg_pdf_options(bytes: &[u8]) -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Pdf,
        pdf: PdfPageOptions::default().with_svg_route(pick(bytes, &SvgPdfRoute::ALL)),
        ..ConvertOptions::default()
    }
}

pub fn svg_pdf(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_with(bytes, "svg", svg_pdf_options(bytes))
}

pub fn read_xlsx(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "xlsx")
}

pub fn read_xls(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "xls")
}

pub fn read_xlsb(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "xlsb")
}

pub fn read_ods(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "ods")
}

pub fn read_avro(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "avro")
}

pub fn read_stata(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "dta")
}

pub fn read_xml(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "xml")
}

pub fn read_html_tables(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "html-tables")
}

pub fn read_xpt(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "xpt")
}

pub fn read_cab(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "cab", OutputFormat::Zip)
}

pub fn read_iso(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "iso", OutputFormat::Zip)
}

pub fn read_geojson(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "geojson")
}

pub fn read_gpx(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "gpx")
}

pub fn read_kml(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "kml")
}

pub fn read_kmz(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "kmz")
}

pub fn read_geopackage(bytes: &[u8]) -> Result<u64, IqlebError> {
    tabular(bytes, "gpkg")
}

const SHAPE_HEADER_BYTES: usize = 100;

fn shapefile_index(shp: &[u8]) -> (Vec<u8>, usize) {
    let mut entries = Vec::new();
    let mut at = SHAPE_HEADER_BYTES;
    while let Some(head) = shp.get(at..at + 8) {
        let words = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let Some(end) = words
            .checked_mul(2)
            .and_then(|bytes| (at + 8).checked_add(bytes))
        else {
            break;
        };
        if end > shp.len() {
            break;
        }
        entries.extend(((at / 2) as u32).to_be_bytes());
        entries.extend((words as u32).to_be_bytes());
        at = end;
    }
    let count = entries.len() / 8;
    let mut shx = vec![0u8; SHAPE_HEADER_BYTES];
    shx[..4].copy_from_slice(&9994u32.to_be_bytes());
    shx[24..28].copy_from_slice(&(((SHAPE_HEADER_BYTES + entries.len()) / 2) as u32).to_be_bytes());
    shx[28..32].copy_from_slice(&1000u32.to_le_bytes());
    if let Some(kind) = shp.get(32..36) {
        shx[32..36].copy_from_slice(kind);
    }
    shx.extend(entries);
    (shx, count)
}

fn shapefile_table(records: usize) -> Vec<u8> {
    let mut table = vec![0u8; 32];
    table[0] = 0x03;
    table[4..8].copy_from_slice(&(records as u32).to_le_bytes());
    table[8..10].copy_from_slice(&65u16.to_le_bytes());
    table[10..12].copy_from_slice(&2u16.to_le_bytes());
    table[29] = 0x03;
    let mut field = [0u8; 32];
    field[..2].copy_from_slice(b"ID");
    field[11] = b'C';
    field[16] = 1;
    table.extend(field);
    table.push(0x0D);
    for _ in 0..records {
        table.extend(b" 1");
    }
    table.push(0x1A);
    table
}

pub fn read_shapefile(bytes: &[u8]) -> Result<u64, IqlebError> {
    let (shx, records) = shapefile_index(bytes);
    with_temp_file(bytes, "shp", |input| {
        std::fs::write(input.with_extension("shx"), &shx).expect("write fuzz Shapefile index");
        std::fs::write(input.with_extension("dbf"), shapefile_table(records))
            .expect("write fuzz Shapefile table");
        convert_path(
            input,
            &ConvertOptions {
                to: OutputFormat::Csv,
                ..ConvertOptions::default()
            },
        )
    })
}

pub fn pdf_to_docx(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "pdf", OutputFormat::Docx)
}

pub fn pdf_to_pptx(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "pdf", OutputFormat::Pptx)
}

pub fn docx_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "docx", OutputFormat::Markdown)
}

pub fn epub_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "epub", OutputFormat::Markdown)
}

pub fn odp_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "odp", OutputFormat::Pptx)
}

pub fn odt_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "odt", OutputFormat::Markdown)
}

pub fn fb2_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "fb2", OutputFormat::Markdown)
}

pub fn ipynb_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "ipynb", OutputFormat::Html)
}

pub fn eml_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "eml", OutputFormat::Markdown)
}

pub fn mbox_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "mbox", OutputFormat::Html)
}

pub fn pptx_inspect(bytes: &[u8]) -> Result<u64, IqlebError> {
    with_temp_file(bytes, "pptx", |input| {
        crate::inspect(input, None)
            .map(|inspection| inspection.presentation.map_or(0, |deck| deck.slides as u64))
    })
}

pub fn markdown_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "md", OutputFormat::Docx)
}

pub fn html_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "html", OutputFormat::Docx)
}

pub fn lrc_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "lrc", OutputFormat::Srt)
}

pub fn srt_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "srt", OutputFormat::Vtt)
}

pub fn vtt_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "vtt", OutputFormat::Srt)
}

pub fn asciidoc_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "adoc", OutputFormat::Docx)
}

pub fn ass_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "ass", OutputFormat::Srt)?;
    convert_file(bytes, "ssa", OutputFormat::Ass)
}

pub fn ttml_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "ttml", OutputFormat::Srt)
}

pub fn sbv_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "sbv", OutputFormat::Ttml)
}

pub fn microdvd_read(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_with(
        bytes,
        "sub",
        ConvertOptions {
            to: OutputFormat::Srt,
            frame_rate: Some(25.0),
            ..ConvertOptions::default()
        },
    )
}

pub fn rst_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "rst", OutputFormat::Docx)
}

pub fn rtf_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "rtf", OutputFormat::Docx)
}

fn refused(
    path: &str,
    stage: &'static str,
    code: &'static str,
    error: impl ToString,
) -> IqlebError {
    IqlebError::DocumentRefused {
        path: path.to_owned(),
        code,
        stage,
        message: error.to_string(),
    }
}

fn write_text_outputs(document: &crate::rich_content::Document) -> Result<u64, IqlebError> {
    crate::rich_content::write_markdown(document)
        .map_err(|error| refused("output.md", "markdown-write", error.kind(), error))?;
    crate::rich_content::write_plain_text(document)
        .map_err(|error| refused("output.txt", "plain-text-write", error.kind(), error))?;
    Ok(document.sections.len() as u64)
}

pub fn rtfd_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    let mut attachments: std::collections::BTreeMap<String, &[u8]> =
        std::collections::BTreeMap::new();
    let txt_rtf = if bytes.starts_with(b"{\\rtf") || bytes.is_empty() {
        bytes
    } else {
        let count = usize::from(bytes[0]).min(16);
        let mut cursor = 1usize;
        for _ in 0..count {
            let Some(&[name_len, len_hi, len_lo]) = bytes.get(cursor..cursor + 3) else {
                break;
            };
            cursor += 3;
            let name_end = cursor
                .saturating_add(usize::from(name_len))
                .min(bytes.len());
            let name = String::from_utf8_lossy(&bytes[cursor..name_end]).into_owned();
            cursor = name_end;
            let data_len = usize::from(u16::from_be_bytes([len_hi, len_lo]));
            let data_end = cursor.saturating_add(data_len).min(bytes.len());
            attachments.insert(name, &bytes[cursor..data_end]);
            cursor = data_end;
        }
        &bytes[cursor..]
    };
    let report = crate::rich_content::read_rtfd_entries(txt_rtf, &attachments)
        .map_err(|error| refused("input.rtfd", "rtfd-read", error.kind(), error))?;
    write_text_outputs(&report.document)
}

pub fn text_clipping_import(bytes: &[u8]) -> Result<u64, IqlebError> {
    if bytes.starts_with(b"bplist00") || crate::rich_content::is_xml_plist_prefix(bytes) {
        return convert_file(bytes, "textClipping", OutputFormat::Docx);
    }
    let report = crate::rich_content::read_text_clipping_resource_fork(bytes).map_err(|error| {
        refused(
            "input.textClipping",
            "text-clipping-read",
            error.kind(),
            error,
        )
    })?;
    write_text_outputs(&report.document)
}

pub fn tga_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "tga", OutputFormat::Png)
}

pub fn pnm_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "pnm", OutputFormat::Png)
}

pub fn qoi_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "qoi", OutputFormat::Png)
}

pub fn ico_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "ico", OutputFormat::Png)
}

pub fn icns_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "icns", OutputFormat::Png)
}

pub fn wav_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "wav", OutputFormat::Flac)
}

pub fn aiff_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "aiff", OutputFormat::Wav)
}

pub fn flac_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "flac", OutputFormat::Aiff)
}

fn font_collection_members(bytes: &[u8]) -> Result<u64, IqlebError> {
    let limits = crate::font::FontLimits::default();
    let collection = crate::font::read_collection(bytes, &limits)
        .map_err(|error| IqlebError::read(std::path::Path::new("fuzz.ttc"), error))?;
    let mut written = 0_u64;
    for index in 0..collection.len() {
        if let Ok(font) = crate::font::read_member(bytes, &collection, index, &limits) {
            for to in [crate::font::FontFormat::Ttf, crate::font::FontFormat::Woff2] {
                if let Ok(out) = crate::font::write_font(&font, to) {
                    written += out.len() as u64;
                }
            }
        }
    }
    Ok(written)
}

pub fn font_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    match crate::font::detect(bytes) {
        Some(crate::font::FontFormat::Woff) => convert_file(bytes, "woff", OutputFormat::Woff2),
        Some(crate::font::FontFormat::Woff2) => convert_file(bytes, "woff2", OutputFormat::Woff),
        Some(crate::font::FontFormat::Otf) => convert_file(bytes, "otf", OutputFormat::Woff2),
        Some(crate::font::FontFormat::Eot) => convert_file(bytes, "eot", OutputFormat::Woff2),
        Some(crate::font::FontFormat::Collection) => font_collection_members(bytes),
        _ => convert_file(bytes, "ttf", OutputFormat::Woff2),
    }
}

pub fn mp3_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "mp3", OutputFormat::Wav)
}

pub fn ogg_vorbis_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "ogg", OutputFormat::Wav)
}

pub fn m4a_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "m4a", OutputFormat::Wav)
}

pub fn caf_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "caf", OutputFormat::Wav)
}

pub fn au_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "au", OutputFormat::Wav)
}

pub fn alac_encode(bytes: &[u8]) -> Result<u64, IqlebError> {
    let [depth, channels, rest @ ..] = bytes else {
        return Ok(0);
    };
    let config = AlacStreamConfig {
        sample_rate: 44_100,
        channels: u16::from(channels % 8) + 1,
        bit_depth: ALAC_BIT_DEPTHS[usize::from(depth % 4)],
    };
    let mut encoder = AlacEncoder::new(config).expect("a valid ALAC configuration");
    let samples: Vec<i32> = rest
        .chunks(4)
        .map(|word| {
            word.iter()
                .rev()
                .fold(0, |value, byte| (value << 8) | i32::from(*byte))
        })
        .collect();
    let bound = FRAME_FRAMES * usize::from(config.channels) * ((10 + 32) / 8) + 1;
    let mut total = 0;
    for packet in samples.chunks(FRAME_FRAMES * usize::from(config.channels)) {
        let whole = packet.len() / usize::from(config.channels) * usize::from(config.channels);
        if whole == 0 {
            break;
        }
        let encoded = encoder
            .encode_packet(&packet[..whole])
            .expect("a whole packet encodes");
        assert!(encoded.len() <= bound, "an ALAC packet exceeds its bound");
        total += encoded.len() as u64;
    }
    Ok(total)
}

pub fn model_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    let Some((&selector, body)) = bytes.split_first() else {
        return Ok(0);
    };
    let formats = [
        ("stl", OutputFormat::Stl),
        ("obj", OutputFormat::Obj),
        ("ply", OutputFormat::Ply),
    ];
    let (extension, _) = formats[usize::from(selector) % formats.len()];
    let mut rows = 0;
    for (_, target) in formats.iter().filter(|(name, _)| *name != extension) {
        rows += convert_file(body, extension, *target)?;
    }
    Ok(rows)
}

pub fn svg_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "svg", OutputFormat::Png)
}

pub fn psd_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, "psd", OutputFormat::Png)
}

pub fn raw_preview_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    let extension = if bytes.get(4..8) == Some(b"ftyp") {
        "cr3"
    } else {
        "dng"
    };
    convert_file(bytes, extension, OutputFormat::Png)
}

pub fn image_extension(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 4 && (bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*")) {
        return "tiff";
    }
    IMAGE_SIGNATURES
        .iter()
        .find(|(signature, _)| bytes.starts_with(signature))
        .map_or("png", |(_, ext)| ext)
}

pub fn image_output(bytes: &[u8]) -> OutputFormat {
    if image_extension(bytes) == "bmp" {
        OutputFormat::Png
    } else {
        OutputFormat::Bmp
    }
}

pub fn image_decode(bytes: &[u8]) -> Result<u64, IqlebError> {
    convert_file(bytes, image_extension(bytes), image_output(bytes))
}

pub fn image_pdf(bytes: &[u8]) -> Result<u64, IqlebError> {
    let choice = usize::from(bytes.last().copied().unwrap_or(0));
    let pdf = PdfPageOptions::new(PdfPageSize::ALL[choice % 3], (choice / 9 % 3) as u32 * 10)
        .expect("fuzz margin within bounds")
        .with_orientation(PdfOrientation::ALL[choice / 3 % 3]);
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        pdf,
        ..ConvertOptions::default()
    };
    with_temp_file(bytes, image_extension(bytes), |input| {
        convert_checked(input, &options, assert_pdf_written)
    })
}

fn assert_pdf_written(output: &Path) {
    let written = std::fs::read(output).expect("read the written PDF");
    assert!(written.starts_with(b"%PDF-"), "image_pdf wrote no PDF");
}

fn remux_bytes(bytes: &[u8], ext: &str, target: Container) -> Result<u64, IqlebError> {
    remux_opened(bytes, ext, target, |input, limits| {
        video::open_demuxer(input, limits).map_err(|e| IqlebError::read(input, e))
    })
}

fn remux_opened<D: video::Demuxer>(
    bytes: &[u8],
    ext: &str,
    target: Container,
    open: impl FnOnce(&std::path::Path, &VideoLimits) -> Result<D, IqlebError>,
) -> Result<u64, IqlebError> {
    with_temp_file(bytes, ext, |input| {
        let dir = tempfile::Builder::new()
            .prefix("iqleb-fuzz-out-")
            .tempdir()
            .expect("create temp directory for fuzz output");
        let output = dir.path().join(format!("output.{}", target.name()));
        let limits = VideoLimits {
            memory_bytes: Some(MEMORY_BUDGET_BYTES),
            ..VideoLimits::default()
        };
        let mut demuxer = open(input, &limits)?;
        let Some(mut muxer) = video::muxer_for(target) else {
            return Ok(0);
        };
        let cancellation = ConversionCancellation::new();
        let request = VideoRequest {
            input,
            output: &output,
            options: &VideoOptions::default(),
            limits: &limits,
            on_existing: OnExisting::Replace,
            cancellation: &cancellation,
            disk: &UnknownDiskSpace,
        };
        let report = video::convert_video(&request, &mut demuxer, &mut muxer, |_| {})?;
        assert_eq!(
            packets_in(&output, &limits),
            report.packets_copied,
            "the {target:?} writer produced a file its own reader reads differently"
        );
        Ok(report.packets_copied)
    })
}

fn packets_in(path: &std::path::Path, limits: &VideoLimits) -> u64 {
    let mut demuxer = video::open_demuxer(path, limits)
        .unwrap_or_else(|e| panic!("the writer produced a file its own reader refuses: {e}"));
    let mut packets = 0;
    while video::Demuxer::next_packet(&mut demuxer)
        .unwrap_or_else(|e| panic!("the writer produced a file its own reader refuses: {e}"))
        .is_some()
    {
        packets += 1;
    }
    packets
}

pub fn bmff_remux(bytes: &[u8]) -> Result<u64, IqlebError> {
    let mut copied = 0;
    let mut failure = None;
    for target in [Container::Mkv, Container::ThreeGp, Container::M4v] {
        match remux_bytes(bytes, "mp4", target) {
            Ok(packets) => copied += packets,
            Err(error) => failure = failure.or(Some(error)),
        }
    }
    match failure {
        Some(error) if copied == 0 => Err(error),
        _ => Ok(copied),
    }
}

pub fn matroska_remux(bytes: &[u8]) -> Result<u64, IqlebError> {
    remux_bytes(bytes, "mkv", Container::Mp4)
}

pub fn ts_remux(bytes: &[u8]) -> Result<u64, IqlebError> {
    remux_opened(bytes, "ts", Container::Mp4, |input, limits| {
        video::TsDemuxer::open(input, limits).map_err(|e| IqlebError::read(input, e))
    })
}

pub fn ps_remux(bytes: &[u8]) -> Result<u64, IqlebError> {
    remux_opened(bytes, "mpg", Container::Mkv, |input, limits| {
        video::PsDemuxer::open(input, limits).map_err(|e| IqlebError::read(input, e))
    })
}

#[cfg(test)]
mod tests;
