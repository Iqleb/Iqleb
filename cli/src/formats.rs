use serde::Serialize;
use std::collections::BTreeMap;

use iqleb_core::{
    allowed_outputs, routes, Family, InputFormat, Maturity, ADDON_ROUTES,
    COMPOUND_INPUT_EXTENSIONS, COMPRESSION_EXTENSIONS, FAMILY_AVAILABILITY, INPUT_EXTENSIONS,
};

use crate::output::out;

mod providers;

use providers::AddonProvider;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FormatsCatalog {
    pub(crate) schema_version: u32,
    pub(crate) formats: Vec<FormatCapability>,
    pub(crate) compression_extensions: Vec<String>,
    pub(crate) family_availability: BTreeMap<String, FamilyStatus>,
    pub(crate) addon_routes: Vec<AddonCapability>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddonCapability {
    pub(crate) input: &'static str,
    pub(crate) output: &'static str,
    pub(crate) family: Family,
    pub(crate) options: &'static [&'static str],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) providers: Vec<AddonProvider>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FormatCapability {
    pub(crate) canonical_format: String,
    pub(crate) format: String,
    pub(crate) family: Family,
    pub(crate) accepted_extensions: Vec<String>,
    pub(crate) extensions: Vec<String>,
    pub(crate) allowed_outputs: Vec<String>,
    pub(crate) maturity: Vec<Maturity>,
    pub(crate) inspection_only: bool,
    pub(crate) input_only: bool,
    pub(crate) supports_compression: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FamilyStatus {
    pub(crate) registered_input: bool,
    pub(crate) registered_output: bool,
    pub(crate) available: bool,
}

pub(crate) fn run(json: bool) -> Result<(), String> {
    let catalog = build_catalog();

    if json {
        let rendered = serde_json::to_string_pretty(&catalog)
            .map_err(|error| format!("could not serialize formats catalog: {error}"))?;
        out(format_args!("{rendered}"));
        return Ok(());
    }

    render_human(&catalog);
    Ok(())
}

pub(crate) fn build_catalog() -> FormatsCatalog {
    let mut ext_map: Vec<(InputFormat, Vec<String>)> = Vec::new();
    for &ext in INPUT_EXTENSIONS.iter().chain(COMPOUND_INPUT_EXTENSIONS) {
        if let Some(format) = InputFormat::from_extension(ext) {
            if let Some((_, exts)) = ext_map.iter_mut().find(|(f, _)| *f == format) {
                exts.push(ext.to_ascii_lowercase());
            } else {
                ext_map.push((format, vec![ext.to_ascii_lowercase()]));
            }
        }
    }

    ext_map.push((InputFormat::PlainText, vec!["txt".to_string()]));
    ext_map.push((InputFormat::HtmlTables, Vec::new()));
    for format in [
        InputFormat::Gzip,
        InputFormat::Zstd,
        InputFormat::Xz,
        InputFormat::Bzip2,
    ] {
        ext_map.push((format, Vec::new()));
    }

    let mut formats = Vec::new();
    for (format, mut extensions) in ext_map {
        extensions.sort();
        let canonical_name = format_name(format).to_string();
        let family = format.family();
        let outputs = allowed_outputs(format);
        let allowed_output_tokens: Vec<String> =
            outputs.iter().map(|o| o.token().to_string()).collect();
        let inspection_only = allowed_output_tokens.is_empty();
        formats.push(FormatCapability {
            canonical_format: canonical_name.clone(),
            format: canonical_name,
            family,
            accepted_extensions: extensions.clone(),
            extensions,
            allowed_outputs: allowed_output_tokens,
            maturity: routes(format).iter().map(|route| route.maturity).collect(),
            inspection_only,
            input_only: format.is_input_only(),
            supports_compression: format.reads_compressed(),
        });
    }

    formats.sort_by(|a, b| a.canonical_format.cmp(&b.canonical_format));

    let mut compression_extensions: Vec<String> = COMPRESSION_EXTENSIONS
        .iter()
        .map(|s| s.to_string())
        .collect();
    compression_extensions.sort();

    let mut family_availability = BTreeMap::new();
    for entry in FAMILY_AVAILABILITY {
        let key = family_name(entry.family).to_string();
        let available = entry.registered_input || entry.registered_output;
        family_availability.insert(
            key,
            FamilyStatus {
                registered_input: entry.registered_input,
                registered_output: entry.registered_output,
                available,
            },
        );
    }

    let claims = providers::claims();
    FormatsCatalog {
        schema_version: 1,
        formats,
        compression_extensions,
        family_availability,
        addon_routes: ADDON_ROUTES
            .iter()
            .map(|route| AddonCapability {
                input: route.input,
                output: route.output,
                family: route.family,
                options: route.options,
                providers: providers::providers(route, &claims),
            })
            .collect(),
    }
}

pub(crate) fn format_name(format: InputFormat) -> &'static str {
    match format {
        InputFormat::Csv => "csv",
        InputFormat::Tsv => "tsv",
        InputFormat::Psv => "psv",
        InputFormat::Txt => "txt",
        InputFormat::PlainText => "plain-text",
        InputFormat::Json => "json",
        InputFormat::Jsonl => "jsonl",
        InputFormat::Msgpack => "msgpack",
        InputFormat::Bson => "bson",
        InputFormat::Cbor => "cbor",
        InputFormat::Xlsx => "xlsx",
        InputFormat::Xls => "xls",
        InputFormat::Xlsb => "xlsb",
        InputFormat::Ods => "ods",
        InputFormat::Pdf => "pdf",
        InputFormat::Docx => "docx",
        InputFormat::Markdown => "markdown",
        InputFormat::Rtf => "rtf",
        InputFormat::Rtfd => "rtfd",
        InputFormat::TextClipping => "text-clipping",
        InputFormat::Html => "html",
        InputFormat::Asciidoc => "asciidoc",
        InputFormat::Rst => "rst",
        InputFormat::Epub => "epub",
        InputFormat::Fb2 => "fb2",
        InputFormat::Odt => "odt",
        InputFormat::Ipynb => "ipynb",
        InputFormat::Eml => "eml",
        InputFormat::Mbox => "mbox",
        InputFormat::Parquet => "parquet",
        InputFormat::Avro => "avro",
        InputFormat::Orc => "orc",
        InputFormat::Arrow => "arrow",
        InputFormat::Sqlite => "sqlite",
        InputFormat::Vcard => "vcard",
        InputFormat::Icalendar => "icalendar",
        InputFormat::Dbf => "dbf",
        InputFormat::Fwf => "fwf",
        InputFormat::Stata => "stata",
        InputFormat::Xpt => "xpt",
        InputFormat::Xml => "xml",
        InputFormat::HtmlTables => "html-tables",
        InputFormat::Geojson => "geojson",
        InputFormat::Gpx => "gpx",
        InputFormat::Kml => "kml",
        InputFormat::Kmz => "kmz",
        InputFormat::Shapefile => "shapefile",
        InputFormat::Geopackage => "geopackage",
        InputFormat::Png => "png",
        InputFormat::Jpeg => "jpeg",
        InputFormat::Bmp => "bmp",
        InputFormat::Tiff => "tiff",
        InputFormat::Webp => "webp",
        InputFormat::Gif => "gif",
        InputFormat::Tga => "tga",
        InputFormat::Pnm => "pnm",
        InputFormat::Qoi => "qoi",
        InputFormat::Ico => "ico",
        InputFormat::Icns => "icns",
        InputFormat::Wav => "wav",
        InputFormat::Aiff => "aiff",
        InputFormat::Flac => "flac",
        InputFormat::Mp3 => "mp3",
        InputFormat::OggVorbis => "oggvorbis",
        InputFormat::M4a => "m4a",
        InputFormat::Caf => "caf",
        InputFormat::Au => "au",
        InputFormat::Mp4 => "mp4",
        InputFormat::Mov => "mov",
        InputFormat::Mkv => "mkv",
        InputFormat::Webm => "webm",
        InputFormat::ThreeGp => "threegp",
        InputFormat::ThreeG2 => "threeg2",
        InputFormat::M4v => "m4v",
        InputFormat::Mpegts => "mpegts",
        InputFormat::Mpegps => "mpegps",
        InputFormat::Srt => "srt",
        InputFormat::Vtt => "vtt",
        InputFormat::Ass => "ass",
        InputFormat::Ssa => "ssa",
        InputFormat::Ttml => "ttml",
        InputFormat::Sbv => "sbv",
        InputFormat::MicroDvd => "microdvd",
        InputFormat::Lrc => "lrc",
        InputFormat::Svg => "svg",
        InputFormat::Psd => "psd",
        InputFormat::Zip => "zip",
        InputFormat::Tar => "tar",
        InputFormat::TarGz => "targz",
        InputFormat::TarZst => "tarzst",
        InputFormat::TarXz => "tarxz",
        InputFormat::TarBz2 => "tarbz2",
        InputFormat::SevenZ => "sevenz",
        InputFormat::Gzip => "gzip",
        InputFormat::Zstd => "zstd",
        InputFormat::Xz => "xz",
        InputFormat::Bzip2 => "bzip2",
        InputFormat::Lz4 => "lz4",
        InputFormat::Cab => "cab",
        InputFormat::Iso => "iso",
        InputFormat::Cbz => "cbz",
        InputFormat::Cb7 => "cb7",
        InputFormat::Ttf => "ttf",
        InputFormat::Otf => "otf",
        InputFormat::Woff => "woff",
        InputFormat::Woff2 => "woff2",
        InputFormat::Eot => "eot",
        InputFormat::Ttc => "ttc",
        InputFormat::Otc => "otc",
        InputFormat::Stl => "stl",
        InputFormat::Obj => "obj",
        InputFormat::Ply => "ply",
        InputFormat::Pptx => "pptx",
        InputFormat::Odp => "odp",
        InputFormat::Raw => "raw",
    }
}

fn family_name(family: Family) -> &'static str {
    match family {
        Family::Tabular => "tabular",
        Family::Image => "image",
        Family::Document => "document",
        Family::Presentation => "presentation",
        Family::Audio => "audio",
        Family::Video => "video",
        Family::Subtitle => "subtitle",
        Family::Archive => "archive",
        Family::Font => "font",
        Family::Model => "model",
    }
}

fn render_human(catalog: &FormatsCatalog) {
    out(format_args!("Iqleb format and conversion capabilities\n"));

    let rows: Vec<[String; 4]> = catalog
        .formats
        .iter()
        .map(|item| {
            let outputs = if item.inspection_only {
                "(inspection only)".to_string()
            } else {
                item.allowed_outputs
                    .iter()
                    .zip(&item.maturity)
                    .map(|(output, maturity)| match maturity {
                        Maturity::Beta => format!("{output} (beta)"),
                        Maturity::Stable => output.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            [
                item.canonical_format.to_string(),
                family_name(item.family).to_string(),
                item.accepted_extensions.join(", "),
                outputs,
            ]
        })
        .collect();
    let headers = ["Format", "Family", "Extensions", "Allowed outputs"];
    let mut widths = headers.map(str::len);
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let rule = widths.map(|width| "-".repeat(width));
    for cells in std::iter::once(&headers.map(String::from))
        .chain(std::iter::once(&rule))
        .chain(&rows)
    {
        out(format_args!(
            "{:<w0$}  {:<w1$}  {:<w2$}  {}",
            cells[0],
            cells[1],
            cells[2],
            cells[3],
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2]
        ));
    }

    if catalog
        .formats
        .iter()
        .any(|item| item.maturity.iter().any(|maturity| maturity.is_beta()))
    {
        out(format_args!(""));
        out(format_args!(
            "(beta) marks a route that runs normally but is still maturing; see {}",
            crate::maturity::BETA_ROUTES_DOC
        ));
    }

    out(format_args!(""));
    out(format_args!(
        "Compression extensions: {} (transparently decompressed for tabular text inputs)",
        catalog.compression_extensions.join(", ")
    ));

    out(format_args!(""));
    out(format_args!("Family availability:"));
    for (name, status) in &catalog.family_availability {
        let desc = if status.available {
            "supported (offline local conversion)"
        } else {
            "unavailable (no registered input or output formats)"
        };
        out(format_args!("  {:<14} {}", format!("{name}:"), desc));
    }

    providers::render(&catalog.addon_routes);
}
