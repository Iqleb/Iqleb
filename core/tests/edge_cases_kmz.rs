use std::io::Write;

use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

const KML: &str = r#"<kml><Placemark><name>x</name><Point><coordinates>2,1</coordinates></Point></Placemark></kml>"#;

fn kmz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn assert_refused(bytes: &[u8]) {
    refused("case.kmz", bytes, OutputFormat::Csv);
}

fn link(target: &str) -> String {
    format!("<kml><NetworkLink><Link><href>{target}</href></Link></NetworkLink></kml>")
}

#[test]
fn a_whole_archive_converts_one_row() {
    let outcome = run(
        "case.kmz",
        &kmz(&[("doc.kml", KML.as_bytes())]),
        OutputFormat::Csv,
    );
    assert_eq!(outcome.converted.unwrap().rows, 1);
}

#[test]
fn every_truncation_is_refused() {
    let whole = kmz(&[("doc.kml", KML.as_bytes())]);
    for length in 0..whole.len() {
        assert_refused(&whole[..length]);
    }
}

#[test]
fn content_that_is_not_a_zip_is_refused() {
    let hostile: [&[u8]; 4] = [b"x", KML.as_bytes(), b"PK\x03\x04", &[0xFF; 64]];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn an_archive_without_a_usable_kml_is_refused() {
    assert_refused(&kmz(&[]));
    assert_refused(&kmz(&[("notes.txt", KML.as_bytes())]));
    for data in [&b""[..], b"  \n", b"<kml>", b"<gpx/>", b"\xff\xfe<\0"] {
        assert_refused(&kmz(&[("doc.kml", data)]));
    }
}

#[test]
fn a_damaged_entry_is_refused() {
    let mut bytes = kmz(&[("doc.kml", KML.as_bytes())]);
    let at = bytes.windows(3).position(|w| w == b"2,1").unwrap();
    bytes[at] = b'3';
    assert_refused(&bytes);
}

#[test]
fn links_that_cycle_or_nest_too_deeply_are_refused() {
    let looped = kmz(&[
        ("doc.kml", link("b.kml").as_bytes()),
        ("b.kml", link("doc.kml").as_bytes()),
    ]);
    assert_refused(&looped);
    let names: Vec<String> = (0..32).map(|at| format!("{at}.kml")).collect();
    let bodies: Vec<String> = (1..=32).map(|at| link(&format!("{at}.kml"))).collect();
    let mut entries = vec![("doc.kml", bodies[0].as_bytes())];
    for at in 1..31 {
        entries.push((names[at].as_str(), bodies[at].as_bytes()));
    }
    assert_refused(&kmz(&entries));
}

#[test]
fn links_that_leave_the_archive_are_not_followed() {
    for target in [
        "../../outside.kml",
        "/etc/passwd",
        "http://example.invalid/a.kml",
        "a\\b.kml",
        "missing.kml",
    ] {
        let both = format!(
            "<kml><Document>{}{}</Document></kml>",
            link(target),
            &KML[5..KML.len() - 6]
        );
        run(
            "case.kmz",
            &kmz(&[("doc.kml", both.as_bytes())]),
            OutputFormat::Csv,
        );
    }
}
