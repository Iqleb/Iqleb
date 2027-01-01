use super::support::*;
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, OutputFormat};

fn seeds(target: &str) -> Vec<(String, Vec<u8>)> {
    let dir = corpus_dir(target);
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read corpus {}: {e}", dir.display()))
        .map(|entry| {
            let path = entry.expect("corpus entry").path();
            let name = path
                .file_name()
                .expect("seed file name")
                .to_string_lossy()
                .into_owned();
            (name, std::fs::read(&path).expect("read seed"))
        })
        .filter(|(name, _)| !name.starts_with('.'))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(!out.is_empty(), "corpus {target} is empty");
    out
}

fn extensions(target: &str) -> &'static [&'static str] {
    match target {
        "zip_expansion" => &[
            "xlsx", "ods", "csv.gz", "csv.zst", "csv.bz2", "csv.xz", "csv.lzma",
        ],
        "excel_dimensions" => &["xlsx", "xlsm", "ods"],
        "nested_json" => &["json", "jsonl"],
        "sqlite_read" => &["sqlite", "db", "sqlite3"],
        "vcard_read" => &["vcf"],
        "icalendar_read" => &["ics"],
        "orc_read" => &["orc"],
        "arrow_ipc_read" => &["arrow"],
        "parquet_read" => &["parquet"],
        "parquet_page_header" => &["parquet"],
        "image_header" => &["png", "jpg", "webp", "gif"],
        "msgpack_read" => &["msgpack"],
        "bson_read" => &["bson"],
        "cbor_read" => &["cbor"],
        "srt_read" => &["srt"],
        "vtt_read" => &["vtt"],
        "archive_zip" => &["zip"],
        "archive_gzip" => &["gz"],
        "archive_tar" => &["tar"],
        "archive_targz" => &["tgz", "tar.gz"],
        "archive_zstd" => &["zst"],
        "archive_xz" => &["xz"],
        "archive_bzip2" => &["bz2"],
        "archive_lz4" => &["lz4"],
        "archive_tarzst" => &["tar.zst"],
        "archive_tarxz" => &["tar.xz"],
        "archive_tarbz2" => &["tar.bz2"],
        _ => &["csv", "txt", "json"],
    }
}

const TARGETS: [&str; 31] = [
    "zip_expansion",
    "excel_dimensions",
    "nested_json",
    "orc_read",
    "arrow_ipc_read",
    "parquet_read",
    "parquet_page_header",
    "image_header",
    "csv_infer",
    "json_read",
    "sqlite_read",
    "vcard_read",
    "icalendar_read",
    "sniff_delimiter",
    "detect_format",
    "msgpack_read",
    "bson_read",
    "cbor_read",
    "srt_read",
    "vtt_read",
    "archive_zip",
    "archive_gzip",
    "archive_tar",
    "archive_targz",
    "archive_zstd",
    "archive_xz",
    "archive_bzip2",
    "archive_lz4",
    "archive_tarzst",
    "archive_tarxz",
    "archive_tarbz2",
];

#[allow(clippy::result_unit_err)]
fn replay(bytes: &[u8], ext: &str, seed: &str) -> Result<Option<&'static str>, ()> {
    let bytes = bytes.to_vec();
    let (ext, seed) = (ext.to_string(), seed.to_string());
    std::panic::catch_unwind(move || outcome(&bytes, &ext, &seed)).map_err(|_| ())
}

#[test]
fn every_committed_seed_returns_cleanly() {
    let mut replayed = 0usize;
    let mut accepted = 0usize;
    let mut panics: Vec<String> = Vec::new();
    for target in TARGETS {
        for (name, bytes) in seeds(target) {
            for ext in extensions(target) {
                let seed = format!("{target}/{name}");
                match replay(&bytes, ext, &seed) {
                    Err(()) => panics.push(format!("{seed} as .{ext}")),
                    Ok(None) => accepted += 1,
                    Ok(Some(_kind)) => {}
                }
                replayed += 1;
            }
        }
    }
    assert!(replayed > 300, "only {replayed} replays — corpus shrank?");
    assert!(
        panics.is_empty(),
        "{} of {replayed} replays panicked instead of returning: {}",
        panics.len(),
        panics.join(", ")
    );
    assert!(
        accepted >= 120,
        "only {accepted} of {replayed} replays were accepted (was 138) — something \
         started rejecting input that used to read. A reader that errors on \
         everything satisfies every other assertion in this file, which is why \
         this floor exists; find what changed rather than lowering it."
    );
}

#[test]
fn the_seeds_that_are_well_formed_files_are_accepted() {
    let must_read = [
        ("zip_expansion", "minimal_xlsx", "xlsx", 1),
        ("zip_expansion", "gzip_multimember", "csv.gz", 3),
        ("excel_dimensions", "normal", "xlsx", 1),
        ("excel_dimensions", "normal", "xlsm", 1),
        ("excel_dimensions", "no_dimension", "xlsx", 1),
        ("excel_dimensions", "rel_target_absolute", "xlsx", 1),
        ("orc_read", "apache_test1", "orc", 12),
        ("parquet_read", "people", "parquet", 6),
        ("nested_json", "struct_column", "json", 2),
        ("nested_json", "list_column", "json", 2),
        ("nested_json", "wide_struct", "json", 1),
        ("csv_infer", "people", "csv", 6),
        ("csv_infer", "mixed_types", "csv", 3),
        ("json_read", "people", "json", 6),
        ("json_read", "nested", "json", 3),
        ("sqlite_read", "quoted_identifiers", "sqlite", 3),
        ("sniff_delimiter", "delimited_comma", "csv", 2),
        ("sniff_delimiter", "delimited_tab", "txt", 2),
        ("msgpack_read", "people_array", "msgpack", 3),
        ("msgpack_read", "people_stream", "msgpack", 3),
        ("msgpack_read", "types", "msgpack", 10),
        ("cbor_read", "people_array", "cbor", 3),
        ("cbor_read", "people_indefinite", "cbor", 3),
        ("cbor_read", "types", "cbor", 10),
        ("bson_read", "people_stream", "bson", 3),
        ("bson_read", "types", "bson", 7),
    ];
    for (target, name, ext, columns) in must_read {
        let case = place(&seed(target, name), ext);
        let info = inspect(&case.path, None).unwrap_or_else(|e| {
            panic!("{target}/{name} as .{ext} is a well-formed file and must read, got {e}")
        });
        assert_eq!(
            info.columns.len(),
            columns,
            "{target}/{name} as .{ext}: column count changed"
        );
        assert!(
            !info.columns.is_empty(),
            "{target}/{name} as .{ext}: read with no columns"
        );
    }
}

#[test]
fn malformed_archives_convert_or_fail_cleanly() {
    for target in [
        "zip_expansion",
        "excel_dimensions",
        "sqlite_read",
        "orc_read",
        "arrow_ipc_read",
        "parquet_read",
    ] {
        for (name, bytes) in seeds(target) {
            for ext in extensions(target) {
                let seed = format!("{target}/{name}");
                let case = place(&bytes, ext);
                let out = case.path.with_extension("out.csv");
                let options = options_for(OutputFormat::Csv);
                match convert(&case.path, &out, &options, |_| {}) {
                    Ok(report) => assert!(
                        out.exists(),
                        "{seed} as .{ext}: reported {} rows but wrote no file",
                        report.rows
                    ),
                    Err(e) => {
                        assert!(!e.kind().is_empty(), "{seed} as .{ext}: unclassified error")
                    }
                }
            }
        }
    }
}

#[test]
fn the_well_formed_image_seeds_are_inspected_as_images() {
    for (name, ext, size) in [
        ("png_4x4", "png", (4, 4)),
        ("gif_4x4", "gif", (4, 4)),
        ("webp_4x4_lossless", "webp", (4, 4)),
        ("jpeg_16x16", "jpg", (16, 16)),
        ("jpeg_16x16_exif_orientation_6", "jpg", (16, 16)),
        ("jpeg_16x16_exif_orientation_invalid", "jpg", (16, 16)),
    ] {
        let case = place(&seed("image_header", name), ext);
        let info = inspect(&case.path, None)
            .unwrap_or_else(|e| panic!("{name} as .{ext} is a real image and must read, got {e}"));
        let image = info
            .image
            .unwrap_or_else(|| panic!("{name} inspected without image details"));
        assert_eq!((image.width, image.height), size, "{name}");
        assert!(
            info.columns.is_empty() && info.row_count.is_none(),
            "{name}: an image must not report a tabular schema"
        );
    }
}
