use std::path::PathBuf;

use iqleb_core::{ConvertOptions, CsvOptions, FixedWidths};
use tempfile::TempDir;

use super::{sweep_every_route, Sweep};

const ROWS: usize = 3000;

fn fixture(name: &str, bytes: &[u8]) -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn rows(header: &str, row: impl Fn(usize) -> String, footer: &str) -> Vec<u8> {
    let mut text = String::from(header);
    for index in 0..ROWS {
        text.push_str(&row(index));
    }
    text.push_str(footer);
    text.into_bytes()
}

fn check(name: &str, bytes: &[u8], options: &ConvertOptions) -> Sweep {
    let (_dir, input) = fixture(name, bytes);
    let sweep = sweep_every_route(&input, options);
    println!("{name}: {sweep:?}");
    assert!(
        !sweep.stopped_by_progress.is_empty(),
        "{name}: no route was stopped from its progress callback"
    );
    sweep
}

fn delimited(separator: char) -> Vec<u8> {
    rows(
        &format!("id{separator}name\n"),
        |i| format!("{i}{separator}name{i}\n"),
        "",
    )
}

#[test]
fn csv_routes_clean_up() {
    check("in.csv", &delimited(','), &ConvertOptions::default());
}

#[test]
fn tsv_routes_clean_up() {
    check("in.tsv", &delimited('\t'), &ConvertOptions::default());
}

#[test]
fn psv_routes_clean_up() {
    check("in.psv", &delimited('|'), &ConvertOptions::default());
}

#[test]
fn json_routes_clean_up() {
    let mut body = rows("[", |i| format!("{{\"id\":{i},\"name\":\"n{i}\"}},"), "");
    body.pop();
    body.push(b']');
    check("in.json", &body, &ConvertOptions::default());
}

#[test]
fn jsonl_routes_clean_up() {
    let body = rows("", |i| format!("{{\"id\":{i},\"name\":\"n{i}\"}}\n"), "");
    check("in.jsonl", &body, &ConvertOptions::default());
}

#[test]
fn xml_record_routes_clean_up() {
    let body = rows(
        "<rows>",
        |i| format!("<row><id>{i}</id><name>n{i}</name></row>"),
        "</rows>",
    );
    check("in.xml", &body, &ConvertOptions::default());
}

#[test]
fn html_table_routes_clean_up() {
    let body = rows(
        "<table><tr><th>id</th><th>name</th></tr>",
        |i| format!("<tr><td>{i}</td><td>n{i}</td></tr>"),
        "</table>",
    );
    check("in.html-tables", &body, &ConvertOptions::default());
}

#[test]
fn dbf_routes_clean_up() {
    let mut body = vec![0u8; 32];
    body[0] = 0x03;
    body[29] = 0x57;
    body[1..4].copy_from_slice(&[26, 10, 30]);
    body[4..8].copy_from_slice(&(ROWS as u32).to_le_bytes());
    body[8..10].copy_from_slice(&65u16.to_le_bytes());
    body[10..12].copy_from_slice(&11u16.to_le_bytes());
    let mut column = [0u8; 32];
    column[..4].copy_from_slice(b"NAME");
    column[11] = b'C';
    column[16] = 10;
    body.extend(column);
    body.push(0x0D);
    for index in 0..ROWS {
        body.extend(format!(" {:<10}", format!("n{index}")).into_bytes());
    }
    body.push(0x1A);
    check("in.dbf", &body, &ConvertOptions::default());
}

#[test]
fn fixed_width_routes_clean_up() {
    let body = rows("id   name      \n", |i| format!("{i:<5}{:<10}\n", "n"), "");
    let options = ConvertOptions {
        csv: CsvOptions {
            fixed_widths: Some(FixedWidths::parse("5,10").unwrap().into()),
            ..CsvOptions::default()
        },
        ..ConvertOptions::default()
    };
    check("in.fwf", &body, &options);
}
