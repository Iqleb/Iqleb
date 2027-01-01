use super::support::file;
use std::io::Write;
use std::path::Path;

use iqleb_core::{CsvOptions, InputFormat};

use crate::support::{assert_table_parity, inspected};

fn check(input: &Path, format: InputFormat, rows: u64) -> Vec<String> {
    let (info, table) = assert_table_parity(input, &CsvOptions::default(), None);
    assert_eq!(info.format, format);
    assert_eq!(table.objects.len() as u64, rows);
    assert_eq!(info.row_count, Some(rows));
    table.header
}

fn check_tables(input: &Path, format: InputFormat, tables: &[(&str, usize)]) {
    let listed: Vec<&str> = tables.iter().map(|(name, _)| *name).collect();
    for (name, rows) in tables {
        let (info, table) = assert_table_parity(input, &CsvOptions::default(), Some(name));
        assert_eq!(info.format, format);
        assert_eq!(info.inspected_sheet.as_deref(), Some(*name));
        assert_eq!(info.sheet_names, listed);
        assert_eq!(table.objects.len(), *rows, "{name}");
    }
}

#[test]
fn geojson_features_with_uneven_properties_and_geometries() {
    let (_dir, input) = file(
        "a.geojson",
        br#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"name":"a"}},{"type":"Feature","geometry":{"type":"LineString","coordinates":[[0,0],[1,1]]},"properties":{"height":3}},{"type":"Feature","geometry":null,"properties":null}]}"#,
    );
    let header = check(&input, InputFormat::Geojson, 3);
    for name in ["name", "height"] {
        assert!(header.iter().any(|column| column == name), "{header:?}");
    }
}

#[test]
fn gpx_lists_each_table_with_its_own_count() {
    let (_dir, input) = file(
        "a.gpx",
        br#"<?xml version="1.0"?><gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1"><wpt lat="1" lon="2"><name>a</name></wpt><wpt lat="3" lon="4"/><rte><name>r</name><rtept lat="1" lon="1"/></rte><trk><name>t</name><trkseg><trkpt lat="1" lon="1"/><trkpt lat="2" lon="2"/><trkpt lat="3" lon="3"/></trkseg></trk></gpx>"#,
    );
    check_tables(
        &input,
        InputFormat::Gpx,
        &[
            ("waypoints", 2),
            ("routes", 1),
            ("tracks", 1),
            ("track_points", 3),
        ],
    );
}

const KML: &str = r#"<?xml version="1.0"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document><Folder><name>f</name><Placemark><name>a</name><Point><coordinates>1,2,0</coordinates></Point></Placemark></Folder><Placemark><description>d</description><LineString><coordinates>0,0 1,1</coordinates></LineString></Placemark></Document></kml>"#;

#[test]
fn kml_counts_placemarks_in_folders_and_outside() {
    let (_dir, input) = file("a.kml", KML.as_bytes());
    check(&input, InputFormat::Kml, 2);
}

#[test]
fn kmz_reports_what_its_kml_reports() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("a.kmz");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&input).expect("create"));
    zip.start_file("doc.kml", zip::write::SimpleFileOptions::default())
        .expect("entry");
    zip.write_all(KML.as_bytes()).expect("body");
    zip.finish().expect("finish");
    let header = check(&input, InputFormat::Kmz, 2);
    let (_kml_dir, kml) = file("a.kml", KML.as_bytes());
    assert_eq!(header, check(&kml, InputFormat::Kml, 2));
}

#[test]
fn vcard_counts_cards_and_unions_their_properties() {
    let (_dir, input) = file(
        "a.vcf",
        b"BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ada\r\nTEL:1\r\nTEL:2\r\nEND:VCARD\r\nBEGIN:VCARD\r\nVERSION:4.0\r\nFN:Bo\r\nEMAIL:bo@example.com\r\nNOTE:long\r\n  folded\r\nEND:VCARD\r\nBEGIN:VCARD\r\nVERSION:2.1\r\nFN:Cy\r\nEND:VCARD\r\n",
    );
    check(&input, InputFormat::Vcard, 3);
}

#[test]
fn icalendar_lists_events_and_todos_with_their_own_counts() {
    let (_dir, input) = file(
        "a.ics",
        b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:one\r\nDTSTART:20240101T100000Z\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:2\r\nDTSTART;VALUE=DATE:20240102\r\nEND:VEVENT\r\nBEGIN:VTODO\r\nUID:3\r\nSUMMARY:do\r\nEND:VTODO\r\nEND:VCALENDAR\r\n",
    );
    check_tables(
        &input,
        InputFormat::Icalendar,
        &[("events", 2), ("todos", 1)],
    );
    let default = inspected(&input, &CsvOptions::default(), None);
    assert_eq!(default.inspected_sheet.as_deref(), Some("events"));
    assert_table_parity(&input, &CsvOptions::default(), None);
}
