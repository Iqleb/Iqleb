#![cfg(target_os = "linux")]

#[path = "common/peak_resident.rs"]
mod peak_resident;

use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use peak_resident::peak_resident_bytes;
use std::path::Path;
use std::process::Command;

const MIB: u64 = 1024 * 1024;
const TARGET: &str = "IQLEB_SMALL_DELIMITED_TARGET";
const INPUT_BYTES: usize = 64 * 1024;

fn blank_columns(columns: usize) -> String {
    let row = format!("{}\n", ",".repeat(columns - 1));
    row.repeat(INPUT_BYTES / row.len())
}

fn ordinary() -> Vec<String> {
    let rows = (0..1800).map(|n| format!("{n},name {n},{n}.5,2026-01-01\n"));
    let mut shapes = vec![
        format!("id,name,price,day\n{}", rows.collect::<String>()),
        format!("a\n{}", "b\n".repeat(INPUT_BYTES / 2 - 1)),
    ];
    shapes.extend((1..=17).map(|columns| {
        let names = (0..columns).map(|n| format!("c{n}")).collect::<Vec<_>>();
        let row = format!("{}\n", vec!["z"; columns].join(","));
        format!("{}\n{}", names.join(","), row.repeat(60_000 / row.len()))
    }));
    shapes
}

fn wide() -> Vec<String> {
    let names = (0..5400).map(|n| format!("c{n}")).collect::<Vec<_>>();
    let one_row = format!("{}\n{}\n", names.join(","), vec!["x"; 5400].join(","));
    let mut shapes = vec![one_row];
    shapes.extend([1000, 4000, 6000, 12_000, 16_000, 32_000].map(blank_columns));
    shapes
}

fn convert_text(dir: &Path, name: &str, text: &str, to: OutputFormat) -> Result<(), IqlebError> {
    let input = dir.join(format!("{name}.csv"));
    std::fs::write(&input, text).unwrap();
    assert!(text.len() <= INPUT_BYTES, "{name}");
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    convert(&input, &dir.join(format!("{name}.out")), &options, |_| {}).map(|_| ())
}

#[test]
fn the_conversions_of_one_target_stay_inside_the_cap() {
    let Ok(target) = std::env::var(TARGET) else {
        return;
    };
    let to = match target.as_str() {
        "xlsx" => OutputFormat::Xlsx,
        "ods" => OutputFormat::Ods,
        "pdf" => OutputFormat::Pdf,
        "json" => OutputFormat::Json,
        "cbor" => OutputFormat::Cbor,
        "tsv" => OutputFormat::Tsv,
        "arrow" => OutputFormat::Arrow,
        "parquet" => OutputFormat::Parquet,
        other => panic!("{other}"),
    };
    let cap = std::env::var("IQLEB_MEMORY_BUDGET_MB")
        .unwrap()
        .parse::<u64>()
        .unwrap()
        * MIB;
    let dir = tempfile::tempdir().unwrap();
    convert_text(dir.path(), "first", "a,b\n1,2\n", to).unwrap();
    let before = peak_resident_bytes();
    let ordinary = ordinary();
    let wide = wide();
    for (index, text) in ordinary.iter().chain(&wide).enumerate() {
        let converted = convert_text(dir.path(), &index.to_string(), text, to);
        if index < ordinary.len() {
            converted.unwrap_or_else(|error| panic!("shape {index} to {target}: {error}"));
        }
        let grown = peak_resident_bytes() - before;
        assert!(grown < cap, "shape {index} to {target}: {grown} bytes");
    }
}

#[test]
fn small_delimited_files_convert_under_a_small_cap_and_stay_inside_it() {
    for (target, cap) in [
        ("xlsx", "32"),
        ("ods", "32"),
        ("pdf", "32"),
        ("json", "32"),
        ("cbor", "32"),
        ("tsv", "32"),
        ("arrow", "32"),
        ("arrow", "112"),
        ("parquet", "112"),
    ] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "the_conversions_of_one_target_stay_inside_the_cap",
            ])
            .env(TARGET, target)
            .env("IQLEB_MEMORY_BUDGET_MB", cap)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{target} under {cap} MiB\n{text}");
        assert!(text.contains("1 passed"), "{text}");
    }
}
