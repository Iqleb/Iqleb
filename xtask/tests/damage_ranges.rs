use std::fs;
use std::process::Command;

fn emitted(format_dir: &str, name: &str) -> String {
    let fixtures = tempfile::tempdir().unwrap();
    let source = format!(
        "{}/../core/tests/fixtures/{format_dir}/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    fs::copy(source, fixtures.path().join(name)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["damage-replay", "--emit-accepted", "--fixtures"])
        .arg(fixtures.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn span(line: &str) -> (usize, usize) {
    let (first, last) = line.split(' ').nth(1).unwrap().split_once('-').unwrap();
    (first.parse().unwrap(), last.parse().unwrap())
}

#[test]
fn xpt_names_labels_and_cells_are_value_ranges() {
    let text = emitted("xpt", "numbers_v5.xpt");
    assert!(
        text.contains("numbers_v5.xpt 648-655 variable name text"),
        "{text}"
    );
    assert!(
        text.contains("numbers_v5.xpt 1040-1199 stored row cells")
            || text.contains("numbers_v5.xpt 1120-1199 stored row cells"),
        "{text}"
    );
    assert!(
        text.contains("656-695 variable label"),
        "format name must stay structural: {text}"
    );
}

#[test]
fn stata_counts_types_and_formats_stay_structural() {
    let text = emitted("stata", "numbers_117_le.dta");
    assert!(
        text.contains("variable name text") && text.contains("stored row cells"),
        "{text}"
    );
    for line in text.lines() {
        let (first, _) = span(line);
        assert!(first > 100, "header offsets must stay structural: {line}");
    }
}

fn ranges(text: &str, name: &str) -> Vec<(usize, usize)> {
    text.lines()
        .filter(|line| line.starts_with(name) && line.contains("stream body"))
        .map(span)
        .collect()
}

#[test]
fn orc_stream_bodies_are_value_ranges_and_the_rest_is_structure() {
    let bytes = fs::read(format!(
        "{}/../core/tests/fixtures/orc-generated/mixed_us_uncompressed.orc",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let text = emitted("orc-generated", "mixed_us_uncompressed.orc");
    let found = ranges(&text, "mixed_us_uncompressed.orc");
    assert!(!found.is_empty(), "{text}");
    let postscript = bytes.len() - 1 - usize::from(bytes[bytes.len() - 1]);
    for (first, last) in found {
        assert!(first >= 3 && last < postscript, "{first}-{last}");
    }
}

#[test]
fn orc_compressed_chunk_headers_stay_structural() {
    let text = emitted("orc-generated", "mixed_us_zlib.orc");
    let found = ranges(&text, "mixed_us_zlib.orc");
    assert!(!found.is_empty(), "{text}");
    let bytes = fs::read(format!(
        "{}/../core/tests/fixtures/orc-generated/mixed_us_zlib.orc",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    for (first, last) in found {
        let header = u32::from(bytes[first - 3])
            | u32::from(bytes[first - 2]) << 8
            | u32::from(bytes[first - 1]) << 16;
        assert_eq!((header >> 1) as usize, last - first + 1, "{first}-{last}");
    }
}

#[test]
fn orc_zstd_compressed_footers_are_decoded() {
    for (name, last, footer) in [
        ("java_longs_v011.orc", 75, 200),
        ("java_longs_v012.orc", 89, 214),
    ] {
        let text = emitted("orc-hardening/java", name);
        assert_eq!(ranges(&text, name), [(64, last)], "{text}");
        assert!(!covered(&text, name, footer), "{text}");
    }
}

fn covered(text: &str, name: &str, offset: usize) -> bool {
    text.lines()
        .filter(|line| line.starts_with(&format!("{name} ")))
        .any(|line| {
            let (first, last) = span(line);
            (first..=last).contains(&offset)
        })
}

#[test]
fn xls_cell_values_are_value_ranges_and_record_headers_stay_structural() {
    let text = emitted("xls", "plain.xls");
    assert!(
        text.contains("plain.xls 1902-1905 stored cell number"),
        "{text}"
    );
    assert!(text.contains("stored cell text, sheet name"), "{text}");
    for header in 1892..1902 {
        assert!(!covered(&text, "plain.xls", header), "{header}");
    }
}

#[test]
fn xls_shared_string_index_stays_structural_when_a_flip_can_leave_the_table() {
    let text = emitted("xls", "plain.xls");
    for index_byte in 1888..=1891 {
        assert!(!covered(&text, "plain.xls", index_byte), "{index_byte}");
    }
}

#[test]
fn xls_workbook_stream_in_the_mini_fat_is_walked() {
    let text = emitted("xls", "truncatable.xls");
    assert!(
        text.contains("truncatable.xls 3138-3139 stored cell text, sheet name"),
        "{text}"
    );
    assert!(covered(&text, "truncatable.xls", 4434), "{text}");
    for header in 4410..4420 {
        assert!(!covered(&text, "truncatable.xls", header), "{header}");
    }
}

#[test]
fn arrow_buffers_and_names_are_value_ranges_and_metadata_stays_structural() {
    let text = emitted("arrow-narrow-decimals", "dec3264.arrow");
    assert!(
        text.contains("dec3264.arrow 100-102 column name text in the schema"),
        "{text}"
    );
    for offset in [454, 462] {
        assert!(covered(&text, "dec3264.arrow", offset), "{offset}: {text}");
    }
    let enum_text = emitted("arrow-polars-shifted-metadata", "polars_1_0_enum.arrow");
    assert!(
        covered(&enum_text, "polars_1_0_enum.arrow", 650),
        "{enum_text}"
    );
    for metadata in [490, 604, 611] {
        assert!(
            !covered(&enum_text, "polars_1_0_enum.arrow", metadata),
            "{metadata}"
        );
    }
}

#[test]
fn parquet_page_bodies_and_names_are_value_ranges_and_headers_stay_structural() {
    let text = emitted("parquet-matrix", "duckdb_enum.parquet");
    assert!(
        text.contains("duckdb_enum.parquet 17-52 page body"),
        "{text}"
    );
    assert!(
        text.contains("duckdb_enum.parquet 97-109 footer column name text"),
        "{text}"
    );
    for structure in (0..17).chain([53, 70, 89, 110, 118, 123]) {
        assert!(
            !covered(&text, "duckdb_enum.parquet", structure),
            "{structure}"
        );
    }
}

#[test]
fn parquet_snappy_page_bodies_are_ranges_without_decoding() {
    let text = emitted("parquet-matrix", "pyarrow_flat_v1_snappy.parquet");
    let bodies: Vec<&str> = text.lines().filter(|l| l.contains("page body")).collect();
    assert!(!bodies.is_empty(), "{text}");
    for line in bodies {
        let (first, _) = span(line);
        assert!(first > 4, "{line}");
        assert!(
            !covered(&text, "pyarrow_flat_v1_snappy.parquet", first - 1),
            "{line}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_replay_without_an_accepted_file_allows_exactly_the_derived_ranges() {
    let name = "numbers_v5.xpt";
    let work = tempfile::tempdir().unwrap();
    fs::create_dir(work.path().join("fixtures")).unwrap();
    fs::copy(
        format!(
            "{}/../core/tests/fixtures/xpt/{name}",
            env!("CARGO_MANIFEST_DIR")
        ),
        work.path().join("fixtures").join(name),
    )
    .unwrap();
    fs::write(work.path().join("convert"), "cp \"$1\" \"$5\"\n").unwrap();
    fs::write(work.path().join("none.txt"), "").unwrap();
    let replay = |extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["damage-replay", "--exe", "/bin/sh", "--seed", "1"])
            .args(["--budget", "300", "--fixtures", "fixtures"])
            .args(extra)
            .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
            .current_dir(work.path())
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    let changes = |text: &str| -> Vec<usize> {
        text.lines()
            .filter(|line| line.starts_with("VALUE CHANGE"))
            .map(|line| line.split(' ').nth(4).unwrap().parse().unwrap())
            .collect()
    };
    let every = changes(&replay(&["--accepted", "none.txt"]));
    let ranges = emitted("xpt", name);
    let mut outside = every.clone();
    outside.retain(|offset| !covered(&ranges, name, *offset));
    assert_eq!(every.len(), 300);
    assert!(!outside.is_empty() && outside.len() < every.len());
    assert_eq!(changes(&replay(&[])), outside);
}
