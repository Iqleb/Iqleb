use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub(crate) const SEED_SIZE_CAP: u64 = 256 * 1024;

const IMAGES: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp"];

pub(crate) fn formats(target: &str) -> &'static [&'static str] {
    match target {
        "xlsx_read" => &["xlsx", "xlsm"],
        "xls_read" => &["xls"],
        "xlsb_read" => &["xlsb"],
        "ods_read" => &["ods"],
        "excel_dimensions" => &["xlsx", "ods"],
        "zip_expansion" => &["xlsx", "ods", "docx"],
        "archive_sevenz" => &["7z"],
        "comic_pdf" => &["cbz", "cb7"],
        "avro_read" => &["avro"],
        "dbf_read" => &["dbf"],
        "fwf_read" => &["fwf"],
        "stata_read" => &["dta"],
        "xpt_read" => &["xpt"],
        "cab_read" => &["cab"],
        "iso_read" => &["iso"],
        "xml_read" => &["xml"],
        "html_tables_read" => &["html"],
        "geojson_read" => &["geojson"],
        "gpx_read" => &["gpx"],
        "kml_read" => &["kml"],
        "kmz_read" => &["kmz"],
        "shapefile_read" => &["shp"],
        "geopackage_read" => &["gpkg"],
        "archive_zip" => &["zip"],
        "archive_gzip" => &["gz"],
        "archive_tar" => &["tar"],
        "archive_targz" => &["tgz"],
        "archive_zstd" => &["zst"],
        "archive_xz" => &["xz"],
        "archive_bzip2" => &["bz2"],
        "archive_lz4" => &["lz4"],
        "archive_tarzst" => &["tzst"],
        "archive_tarxz" => &["txz"],
        "archive_tarbz2" => &["tbz2"],
        "pdf_to_docx" => &["pdf"],
        "pdf_to_pptx" => &["pdf"],
        "docx_import" => &["docx"],
        "epub_import" => &["epub"],
        "fb2_import" => &["fb2"],
        "odp_import" => &["odp"],
        "odt_import" => &["odt"],
        "ipynb_import" => &["ipynb"],
        "eml_import" => &["eml"],
        "mbox_import" => &["mbox"],
        "pptx_inspect" => &["pptx"],
        "markdown_import" => &["md", "markdown"],
        "rtf_import" => &["rtf"],
        "rtfd_import" => &["rtfd"],
        "text_clipping_import" => &["textclipping"],
        "html_import" => &["html", "htm"],
        "lrc_read" => &["lrc"],
        "asciidoc_import" => &["adoc", "asciidoc"],
        "rst_import" => &["rst"],
        "ass_read" => &["ass", "ssa"],
        "ttml_read" => &["ttml", "dfxp"],
        "sbv_read" => &["sbv"],
        "microdvd_read" => &["sub"],
        "image_decode" | "image_header" | "image_pdf" => IMAGES,
        "tga_decode" => &["tga"],
        "pnm_decode" => &["pbm", "pgm", "ppm", "pnm", "pam"],
        "qoi_decode" => &["qoi"],
        "ico_decode" => &["ico"],
        "icns_decode" => &["icns"],
        "wav_decode" => &["wav"],
        "aiff_decode" => &["aiff", "aif"],
        "flac_decode" => &["flac"],
        "mp3_decode" => &["mp3"],
        "ogg_vorbis_decode" => &["ogg", "oga"],
        "m4a_decode" => &["m4a"],
        "caf_decode" => &["caf"],
        "au_decode" => &["au", "snd"],
        "bmff_remux" => &["mp4", "mov", "m4v", "3gp", "3g2"],
        "matroska_remux" => &["mkv", "webm"],
        "ts_remux" => &["ts", "mts", "m2ts"],
        "ps_remux" => &["mpg", "mpeg", "vob"],
        "svg_decode" => &["svg"],
        "psd_decode" => &["psd", "psb"],
        "raw_preview_decode" => &["dng", "cr2", "cr3", "nef", "nrw", "pef", "srw"],
        "document_security" => &["docx", "pdf"],
        "parquet_read" | "parquet_walk_diff" | "parquet_page_header" => &["parquet"],
        "orc_read" => &["orc"],
        "arrow_ipc_read" => &["arrow"],
        "sqlite_read" => &["sqlite", "db"],
        "srt_read" => &["srt"],
        "vtt_read" => &["vtt"],
        "vcard_read" => &["vcf"],
        "icalendar_read" => &["ics"],
        "csv_infer" | "sniff_delimiter" => &["csv"],
        "json_read" | "nested_json" => &["json"],
        "msgpack_read" => &["msgpack", "mpk"],
        "bson_read" => &["bson"],
        "cbor_read" => &["cbor"],
        _ => &[],
    }
}

pub(crate) fn conformance_seeds(
    manifest: &str,
    cache: &Path,
    target: &str,
    cap: u64,
) -> Result<Vec<PathBuf>, String> {
    let wanted = formats(target);
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let manifest: Value = serde_json::from_str(manifest).map_err(|e| e.to_string())?;
    let mut seeds = Vec::new();
    for source in manifest["sources"].as_array().into_iter().flatten() {
        let id = source["id"].as_str().unwrap_or_default();
        for file in source["files"].as_array().into_iter().flatten() {
            let path = file["path"].as_str().unwrap_or_default();
            let ext = file["ext"]
                .as_str()
                .or_else(|| Path::new(path).extension()?.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !wanted.contains(&ext.as_str()) || file["size"].as_u64().unwrap_or(u64::MAX) > cap {
                continue;
            }
            let cached = path
                .split('/')
                .fold(cache.join(id), |dir, part| dir.join(part));
            if cached.is_file() {
                seeds.push(cached);
            }
        }
    }
    seeds.sort();
    Ok(seeds)
}

pub(crate) fn cache_base(
    env: impl Fn(&str) -> Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    if cfg!(windows) {
        return env("LOCALAPPDATA").or_else(|| home.map(|h| h.join("AppData").join("Local")));
    }
    if cfg!(target_os = "macos") {
        return home.map(|h| h.join("Library").join("Caches"));
    }
    env("XDG_CACHE_HOME").or_else(|| home.map(|h| h.join(".cache")))
}

pub(crate) fn default_cache(
    env: impl Fn(&str) -> Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    env("IQLEB_CORPUS_CACHE").or_else(|| cache_base(env, home).map(|d| d.join("iqleb-corpus")))
}

pub(crate) fn default_artifacts(
    env: impl Fn(&str) -> Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    env("IQLEB_FUZZ_ARTIFACTS")
        .or_else(|| cache_base(env, home).map(|d| d.join("iqleb-fuzz-artifacts")))
}

pub(crate) fn committed_corpus(fuzz_dir: &Path, target: &str) -> PathBuf {
    let seeds = match target {
        "image_pdf" => "image_decode",
        other => other,
    };
    fuzz_dir.join("corpus").join(seeds)
}

pub(crate) fn stage_corpus(
    destination: &Path,
    committed: &Path,
    extra: &[PathBuf],
) -> Result<usize, String> {
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    let mut sources: Vec<PathBuf> = match fs::read_dir(committed) {
        Ok(entries) => entries
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.is_file())
            .collect(),
        Err(_) => Vec::new(),
    };
    sources.sort();
    sources.extend(extra.iter().cloned());
    for (index, source) in sources.iter().enumerate() {
        fs::copy(source, destination.join(format!("seed-{index:05}")))
            .map_err(|e| format!("copy seed {}: {e}", source.display()))?;
    }
    Ok(sources.len())
}
