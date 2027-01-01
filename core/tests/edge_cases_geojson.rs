use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};
use crate::common::utf16::utf16;
use crate::edge_cases_gpx::{GPX, KML};
use crate::edge_cases_ical::{ICAL, VCARD};

#[derive(Clone, Copy)]
pub(super) struct Source {
    pub(super) name: &'static str,
    pub(super) whole: &'static str,
}

impl Source {
    pub(super) fn refuses(self, bytes: impl AsRef<[u8]>) {
        refused(self.name, bytes.as_ref(), OutputFormat::Csv);
    }

    pub(super) fn refuses_with(self, from: &str, to: &str) {
        self.refuses(self.whole.replace(from, to));
    }

    pub(super) fn settles(self, bytes: impl AsRef<[u8]>) {
        run(self.name, bytes.as_ref(), OutputFormat::Csv);
    }

    pub(super) fn settles_with(self, from: &str, to: &str) {
        self.settles(self.whole.replace(from, to));
    }

    pub(super) fn reads_one_row(self, bytes: impl AsRef<[u8]>) {
        let bytes = bytes.as_ref();
        let outcome = run(self.name, bytes, OutputFormat::Csv);
        let text = bytes[..bytes.len().min(512)].escape_ascii();
        let case = format!("{}: {text}", self.name);
        outcome.inspected.expect(&case);
        assert_eq!(outcome.converted.expect(&case).rows, 1, "{case}");
    }

    pub(super) fn utf16(self) -> [Vec<u8>; 2] {
        [true, false].map(|little| utf16(self.whole, true, little))
    }

    pub(super) fn with_byte(self, at: usize, byte: u8) -> Vec<u8> {
        let mut bytes = self.whole.as_bytes().to_vec();
        bytes[at] = byte;
        bytes
    }
}

const GEOJSON: Source = Source {
    name: "case.geojson",
    whole: r#"{"type":"Feature","properties":{"name":"x"},"geometry":{"type":"Point","coordinates":[1,2]}}"#,
};
const SOURCES: [Source; 5] = [GEOJSON, GPX, KML, ICAL, VCARD];

#[test]
fn a_whole_file_converts_one_row() {
    for source in SOURCES {
        source.reads_one_row(source.whole);
    }
}

#[test]
fn empty_and_blank_files_are_refused() {
    for source in SOURCES {
        for text in ["", " ", "\n", "\r\n\r\n", "  \t\n  "] {
            source.refuses(text);
        }
    }
}

#[test]
fn every_truncation_before_the_closing_token_is_refused() {
    for source in SOURCES {
        for length in 0..source.whole.trim_end().len() {
            source.refuses(&source.whole[..length]);
        }
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 6] = [
        b"x",
        b"PK\x03\x04\x14\x00\x00\x00",
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
        b"a,b\n1,2\n",
        &[0xFF; 64],
        &[0x00; 64],
    ];
    for source in SOURCES {
        for bytes in hostile {
            source.refuses(bytes);
        }
    }
}

#[test]
fn a_byte_order_mark_and_surrounding_whitespace_read_one_row() {
    GEOJSON.reads_one_row(format!("\u{feff}\r\n{}\r\n", GEOJSON.whole));
}

#[test]
fn utf16_and_invalid_utf8_are_refused() {
    for bytes in GEOJSON.utf16() {
        GEOJSON.refuses(bytes);
    }
    GEOJSON.refuses(GEOJSON.with_byte(GEOJSON.whole.find("Point").unwrap(), 0xFF));
    GEOJSON.refuses(format!("{}\0", GEOJSON.whole));
}

#[test]
fn damaged_coordinates_are_refused() {
    for coordinates in ["[]", "[null,null]", "[Infinity,0]", "{}", "1"] {
        GEOJSON.settles_with("[1,2]", coordinates);
    }
    for coordinates in ["[NaN,0]", "[1e999,0]", "[\"1\",\"2\"]", "[1]"] {
        GEOJSON.refuses_with("[1,2]", coordinates);
    }
}

#[test]
fn wrong_shapes_are_refused() {
    for text in [
        "[]",
        "1",
        "null",
        "{}",
        "{\"type\":1}",
        "{\"type\":\"Nonsense\"}",
        "{\"type\":\"FeatureCollection\"}",
        "{\"type\":\"FeatureCollection\",\"features\":{}}",
        "{\"type\":\"FeatureCollection\",\"features\":[1]}",
    ] {
        GEOJSON.refuses(text);
    }
}

#[test]
fn deeply_nested_values_are_refused() {
    let arrays = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    GEOJSON.refuses_with("[1,2]", &arrays);
    GEOJSON.refuses("{\"type\":\"GeometryCollection\",\"geometries\":[".repeat(5000));
}

#[test]
fn duplicate_members_return_a_clean_result() {
    GEOJSON.settles_with("\"name\":\"x\"", "\"name\":\"x\",\"name\":\"y\"");
    GEOJSON.settles_with("\"type\":\"Feature\",", "\"type\":\"Feature\",\"type\":1,");
}

#[test]
fn a_very_long_property_is_read() {
    let long = format!("\"{}\"", "a".repeat(1 << 16));
    GEOJSON.reads_one_row(GEOJSON.whole.replace("\"x\"", &long));
}
