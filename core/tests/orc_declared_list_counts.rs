#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use crate::orc_support_files::uncompressed_orc;
use iqleb_core::OutputFormat;
use orc_rust::proto::column_encoding::Kind as EncodingKind;
use orc_rust::proto::r#type::Kind;
use orc_rust::proto::stream::Kind as StreamKind;
use orc_rust::proto::{ColumnEncoding, Footer, Stream, StripeFooter, StripeInformation, Type};
use prost::Message;
use std::path::Path;
use std::process::Command;

const CHILD_ENV: &str = "IQLEB_ORC_DECLARED_LISTS_CHILD";
const RUN: u64 = 512;

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn repeated(count: u64, value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut left = count;
    while left > 0 {
        let run = left.min(RUN);
        out.push(0xc0 | (((run - 1) >> 8) as u8));
        out.push(((run - 1) & 0xff) as u8);
        varint(&mut out, value);
        out.push(0);
        left -= run;
    }
    out
}

fn nested_types(columns: usize, maps: bool) -> Vec<Type> {
    let mut types = vec![Type {
        kind: Some(Kind::Struct as i32),
        subtypes: (0..columns as u32).map(|k| 1 + 3 * k).collect(),
        field_names: (0..columns).map(|k| format!("c{k}")).collect(),
        ..Default::default()
    }];
    for k in 0..columns as u32 {
        let base = 1 + 3 * k;
        types.push(if maps {
            Type {
                kind: Some(Kind::Map as i32),
                subtypes: vec![base + 1, base + 2],
                ..Default::default()
            }
        } else {
            Type {
                kind: Some(Kind::List as i32),
                subtypes: vec![base + 1],
                ..Default::default()
            }
        });
        types.push(if maps {
            Type {
                kind: Some(Kind::Long as i32),
                ..Default::default()
            }
        } else {
            Type {
                kind: Some(Kind::List as i32),
                subtypes: vec![base + 2],
                ..Default::default()
            }
        });
        types.push(Type {
            kind: Some(Kind::Long as i32),
            ..Default::default()
        });
    }
    types
}

fn declared_lists_file(path: &Path, columns: usize, rows: u64, outer: u64, maps: bool) {
    let mut data = Vec::new();
    let mut streams = Vec::new();
    for k in 0..columns as u32 {
        let base = 1 + 3 * k;
        for (column, kind, bytes) in [
            (base, StreamKind::Length, repeated(rows, outer)),
            (
                base + 1,
                if maps {
                    StreamKind::Data
                } else {
                    StreamKind::Length
                },
                repeated(rows * outer, if maps { 2 } else { 1 }),
            ),
            (base + 2, StreamKind::Data, repeated(rows * outer, 2)),
        ] {
            streams.push(Stream {
                kind: Some(kind as i32),
                column: Some(column),
                length: Some(bytes.len() as u64),
            });
            data.extend(bytes);
        }
    }
    let stripe_footer = StripeFooter {
        streams,
        columns: (0..1 + 3 * columns)
            .map(|_| ColumnEncoding {
                kind: Some(EncodingKind::DirectV2 as i32),
                dictionary_size: None,
                bloom_encoding: None,
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec();
    let footer = Footer {
        header_length: Some(3),
        content_length: Some((data.len() + stripe_footer.len()) as u64),
        stripes: vec![StripeInformation {
            offset: Some(3),
            index_length: Some(0),
            data_length: Some(data.len() as u64),
            footer_length: Some(stripe_footer.len() as u64),
            number_of_rows: Some(rows),
            ..Default::default()
        }],
        types: nested_types(columns, maps),
        number_of_rows: Some(rows),
        ..Default::default()
    };
    let mut file = b"ORC".to_vec();
    file.extend(data);
    file.extend(stripe_footer);
    std::fs::write(path, uncompressed_orc(file, &footer, None)).unwrap();
}

fn run_child(
    name: &str,
    columns: usize,
    rows: u64,
    outer: u64,
    maps: bool,
    budget_mb: Option<u64>,
    refused: bool,
) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(1 << 30);
        let path = Path::new(&path);
        let options = options_for(OutputFormat::Csv);
        let result = iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {});
        if refused {
            let error = result.unwrap_err();
            assert_eq!(error.kind(), "needs-memory", "{error}");
            assert!(
                error.to_string().contains("IQLEB_MEMORY_BUDGET_MB"),
                "{error}"
            );
        } else {
            result.unwrap();
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lists.orc");
    declared_lists_file(&path, columns, rows, outer, maps);
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, &path);
    match budget_mb {
        Some(mb) => child.env("IQLEB_MEMORY_BUDGET_MB", mb.to_string()),
        None => child.env_remove("IQLEB_MEMORY_BUDGET_MB"),
    };
    let output = child.output().unwrap();
    assert!(
        output.status.success(),
        "{:?}\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn declared_list_elements_are_refused_under_a_lowered_budget() {
    run_child(
        "orc_declared_list_counts::declared_list_elements_are_refused_under_a_lowered_budget",
        4,
        8192,
        1000,
        false,
        Some(256),
        true,
    );
}

#[test]
fn declared_list_elements_are_refused_under_the_default_budget() {
    let columns = 600;
    run_child(
        "orc_declared_list_counts::declared_list_elements_are_refused_under_the_default_budget",
        columns,
        8192,
        1000,
        false,
        None,
        true,
    );
}

#[test]
fn declared_list_elements_across_batches_are_charged() {
    run_child(
        "orc_declared_list_counts::declared_list_elements_across_batches_are_charged",
        1,
        16384,
        400,
        false,
        Some(160),
        true,
    );
}

#[test]
fn declared_list_elements_across_batches_convert_under_a_larger_budget() {
    run_child(
        "orc_declared_list_counts::declared_list_elements_across_batches_convert_under_a_larger_budget",
        1,
        16384,
        100,
        false,
        Some(1024),
        false,
    );
}

#[test]
fn declared_map_entries_are_refused_under_a_lowered_budget() {
    run_child(
        "orc_declared_list_counts::declared_map_entries_are_refused_under_a_lowered_budget",
        1,
        8192,
        1000,
        true,
        Some(200),
        true,
    );
}
