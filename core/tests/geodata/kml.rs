use iqleb_core::OutputFormat;

use super::support::{convert_file, csv_of, dropped_count, stage, staged_bytes, text_of};

#[test]
fn placemarks_keep_names_folders_timestamps_and_extended_data() {
    assert_eq!(
        csv_of("earth.kml", None),
        "geometry,folder,name,description,timestamp,rank\n\
         POINT Z (35.2137 31.7683 754),My places/مدن,القدس,<b>Old city</b> &amp; more,2026-10-03T10:00:00Z,1\n\
         \"LINESTRING Z (35.2 31.7 0, 35.3 31.8 10)\",My places/مدن,Route,,,\n\
         \"POLYGON ((35 31, 36 31, 36 32, 35 31))\",My places/مدن,Area,,,\n"
    );
}

#[test]
fn styles_overlays_and_network_links_are_counted_and_dropped() {
    let staged = stage("earth.kml");
    let (_, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    assert_eq!(dropped_count(&report), Some(3));
    let text = report.notes.join("\n");
    assert!(
        text.contains("1 styles, 1 overlays, 1 network links"),
        "{text}"
    );
}

#[test]
fn a_network_link_is_never_fetched() {
    let staged = staged_bytes(
        "link.kml",
        br#"<kml xmlns="http://www.opengis.net/kml/2.2"><NetworkLink><Link><href>http://127.0.0.1:1/never.kml</href></Link></NetworkLink><Placemark><name>p</name></Placemark></kml>"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,name\n,p\n"
    );
}

#[test]
fn a_multi_geometry_is_a_geometry_collection() {
    let staged = staged_bytes(
        "multi.kml",
        br#"<kml><Placemark><name>m</name><MultiGeometry><Point><coordinates>1,2</coordinates></Point><LineString><coordinates>0,0 1,1</coordinates></LineString></MultiGeometry></Placemark></kml>"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,name\n\"GEOMETRYCOLLECTION (POINT (1 2), LINESTRING (0 0, 1 1))\",m\n"
    );
}

#[test]
fn a_polygon_with_a_hole_keeps_its_rings_in_order() {
    let staged = staged_bytes(
        "hole.kml",
        br#"<kml><Placemark><Polygon>
            <outerBoundaryIs><LinearRing><coordinates>0,0 4,0 4,4 0,0</coordinates></LinearRing></outerBoundaryIs>
            <innerBoundaryIs><LinearRing><coordinates>1,1 2,1 2,2 1,1</coordinates></LinearRing></innerBoundaryIs>
        </Polygon></Placemark></kml>"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry\n\"POLYGON ((0 0, 4 0, 4 4, 0 0), (1 1, 2 1, 2 2, 1 1))\"\n"
    );
}

#[test]
fn a_google_extension_track_becomes_a_line_and_its_times_are_counted() {
    let staged = staged_bytes(
        "track.kml",
        br#"<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2"><Placemark><name>t</name>
            <gx:Track><when>2026-01-01T00:00:00Z</when><when>2026-01-01T00:00:05Z</when>
            <gx:coord>35.0 31.0 10</gx:coord><gx:coord>35.1 31.1 12</gx:coord></gx:Track></Placemark></kml>"#,
    );
    let (output, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "geometry,name\n\"LINESTRING Z (35 31 10, 35.1 31.1 12)\",t\n"
    );
    assert!(report.notes.join("\n").contains("2 track timestamps"));
}

#[test]
fn a_kmz_is_read_through_its_main_document() {
    let staged = stage("earth.kml");
    let (kmz, _) = convert_file(&staged.input, OutputFormat::Kmz).unwrap();
    let renamed = staged.dir.path().join("again.kmz");
    std::fs::rename(kmz, &renamed).unwrap();
    assert_eq!(
        text_of(&renamed, OutputFormat::Csv, None),
        csv_of("earth.kml", None)
    );
}

#[test]
fn every_entry_names_the_unix_host_on_any_build_host() {
    let staged = stage("earth.kml");
    let (kmz, _) = convert_file(&staged.input, OutputFormat::Kmz).unwrap();
    crate::common::zip_hosts::assert_every_entry_names_the_unix_host(&kmz);
}
