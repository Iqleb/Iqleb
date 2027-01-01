use std::path::Path;

use iqleb_core::{ConvertOptions, OutputFormat};
use tempfile::TempDir;

use super::{converted, sweep_every_route};

const RECORDS: usize = 2000;

fn check(input: &Path) {
    let sweep = sweep_every_route(input, &ConvertOptions::default());
    println!("{}: {sweep:?}", input.display());
}

fn points() -> String {
    let features: Vec<String> = (0..RECORDS)
        .map(|i| {
            format!(
                "{{\"type\":\"Feature\",\"geometry\":{{\"type\":\"Point\",\"coordinates\":[{},{}]}},\"properties\":{{\"name\":\"p{i}\"}}}}",
                i % 90,
                i % 45
            )
        })
        .collect();
    format!(
        "{{\"type\":\"FeatureCollection\",\"features\":[{}]}}",
        features.join(",")
    )
}

fn check_text(name: &str, body: &str) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, body).unwrap();
    check(&path);
}

fn check_converted(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    check(&converted(
        dir.path(),
        "in.geojson",
        points().as_bytes(),
        to,
    ));
}

#[test]
fn geojson_routes_clean_up() {
    check_text("in.geojson", &points());
}

#[test]
fn gpx_routes_clean_up() {
    check_converted(OutputFormat::Gpx);
}

#[test]
fn kml_routes_clean_up() {
    check_converted(OutputFormat::Kml);
}

#[test]
fn kmz_routes_clean_up() {
    check_converted(OutputFormat::Kmz);
}

#[test]
fn vcard_routes_clean_up() {
    let body: String = (0..RECORDS)
        .map(|i| format!("BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Person {i}\r\nEND:VCARD\r\n"))
        .collect();
    check_text("in.vcf", &body);
}

#[test]
fn icalendar_routes_clean_up() {
    let events: String = (0..RECORDS)
        .map(|i| format!("BEGIN:VEVENT\r\nUID:{i}\r\nSUMMARY:Event {i}\r\nDTSTART:20260101T100000Z\r\nEND:VEVENT\r\n"))
        .collect();
    check_text(
        "in.ics",
        &format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{events}END:VCALENDAR\r\n"),
    );
}
