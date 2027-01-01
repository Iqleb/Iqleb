use iqleb_core::OutputFormat;

use super::geopackage_support::{
    blob, wkb_empty_point, wkb_linestring, wkb_multi, wkb_point_z, wkb_polygon, Gpkg,
};
use super::support::{convert_file, staged_bytes, text_of};

const RING: &str = "[[0,0],[1,0],[1,1],[0,0]]";
const RING_KML: &str = "<LinearRing><coordinates>0,0 1,0 1,1 0,0</coordinates></LinearRing>";

fn geojson(kind: &str, coordinates: &str) -> String {
    format!(r#"{{"type":"{kind}","coordinates":{coordinates}}}"#)
}

fn wkt(name: &str, bytes: &[u8]) -> String {
    let staged = staged_bytes(name, bytes);
    let text = text_of(&staged.input, OutputFormat::Jsonl, None);
    let row: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    row["geometry"].as_str().unwrap().to_owned()
}

fn gpkg_wkt(wkb: &[u8]) -> String {
    let (_dir, path) = Gpkg::simple(4326, vec![Some(blob(4326, wkb))]).close();
    wkt("a.gpkg", &std::fs::read(path).unwrap())
}

fn written(geometry: &str, to: OutputFormat) -> String {
    let staged = staged_bytes("a.geojson", geometry.as_bytes());
    let (output, report) = convert_file(&staged.input, to).unwrap();
    assert!(
        !report.notes.join("\n").contains("not written"),
        "{geometry}"
    );
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn an_empty_part_is_written_as_the_word_empty_at_every_level() {
    let square = "(0 0, 1 0, 1 1, 0 0)";
    for (kind, coordinates, expected) in [
        (
            "Polygon",
            format!("[{RING},[]]"),
            format!("POLYGON ({square}, EMPTY)"),
        ),
        (
            "MultiPolygon",
            format!("[[],[{RING},[]],[[]]]"),
            format!("MULTIPOLYGON (EMPTY, ({square}, EMPTY), (EMPTY))"),
        ),
    ] {
        assert_eq!(
            wkt("a.geojson", geojson(kind, &coordinates).as_bytes()),
            expected
        );
    }
}

#[test]
fn an_empty_member_takes_the_dimension_of_its_collection() {
    let collection = |z: &str| {
        format!(
            r#"{{"type":"GeometryCollection","geometries":[{{"type":"Point","coordinates":[1,2{z}]}},{{"type":"LineString","coordinates":[]}},{{"type":"GeometryCollection","geometries":[{{"type":"Point","coordinates":[]}}]}}]}}"#
        )
    };
    assert_eq!(
        wkt("a.geojson", collection("").as_bytes()),
        "GEOMETRYCOLLECTION (POINT (1 2), LINESTRING EMPTY, GEOMETRYCOLLECTION (POINT EMPTY))"
    );
    assert_eq!(
        wkt("a.geojson", collection(",3").as_bytes()),
        "GEOMETRYCOLLECTION Z (POINT Z (1 2 3), LINESTRING Z EMPTY, GEOMETRYCOLLECTION Z (POINT Z EMPTY))"
    );
}

#[test]
fn a_geopackage_part_without_points_is_empty() {
    let ring = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 0.0)];
    assert_eq!(
        gpkg_wkt(&wkb_multi(
            5,
            &[
                wkb_linestring(&[(0.0, 0.0), (1.0, 1.0)]),
                wkb_linestring(&[])
            ]
        )),
        "MULTILINESTRING ((0 0, 1 1), EMPTY)"
    );
    assert_eq!(
        gpkg_wkt(&wkb_multi(6, &[wkb_polygon(&[]), wkb_polygon(&[ring])])),
        "MULTIPOLYGON (EMPTY, ((0 0, 1 0, 1 1, 0 0)))"
    );
    assert_eq!(
        gpkg_wkt(&wkb_multi(7, &[wkb_empty_point(), wkb_linestring(&[])])),
        "GEOMETRYCOLLECTION (POINT EMPTY, LINESTRING EMPTY)"
    );
}

#[test]
fn geojson_output_keeps_an_empty_part_as_an_empty_array() {
    for (kind, coordinates) in [
        ("MultiLineString", "[[[0.0,0.0],[1.0,1.0]],[]]"),
        (
            "MultiPolygon",
            "[[],[[[0.0,0.0],[1.0,0.0],[1.0,1.0],[0.0,0.0]],[]]]",
        ),
    ] {
        let text = written(&geojson(kind, coordinates), OutputFormat::Geojson);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value["features"][0]["geometry"]["coordinates"].to_string(),
            coordinates
        );
    }
}

#[test]
fn kml_leaves_out_a_part_without_coordinates_and_keeps_the_others() {
    let shell = format!("<outerBoundaryIs>{RING_KML}</outerBoundaryIs>");
    for (kind, coordinates, expected) in [
        (
            "MultiLineString",
            "[[],[[0,0],[1,1]]]".to_owned(),
            "<Placemark><MultiGeometry><LineString><coordinates>0,0 1,1</coordinates></LineString></MultiGeometry></Placemark>".to_owned(),
        ),
        (
            "Polygon",
            format!("[{RING},[],{RING}]"),
            format!("<Placemark><Polygon>{shell}<innerBoundaryIs>{RING_KML}</innerBoundaryIs></Polygon></Placemark>"),
        ),
        (
            "MultiPolygon",
            format!("[[],[[]],[{RING}]]"),
            format!("<Placemark><MultiGeometry><Polygon>{shell}</Polygon></MultiGeometry></Placemark>"),
        ),
        (
            "MultiLineString",
            "[[]]".to_owned(),
            "<Placemark></Placemark>".to_owned(),
        ),
    ] {
        let kml = written(&geojson(kind, &coordinates), OutputFormat::Kml);
        assert!(kml.contains(&expected), "{kml}");
    }
}

#[test]
fn a_hole_never_becomes_the_outline_of_a_polygon_whose_outer_ring_is_empty() {
    let kml = written(
        &geojson("Polygon", &format!("[[],{RING}]")),
        OutputFormat::Kml,
    );
    assert!(
        kml.contains(&format!("<outerBoundaryIs><LinearRing><coordinates></coordinates></LinearRing></outerBoundaryIs><innerBoundaryIs>{RING_KML}</innerBoundaryIs>")),
        "{kml}"
    );
    assert_eq!(
        wkt("a.kml", kml.as_bytes()),
        "POLYGON (EMPTY, (0 0, 1 0, 1 1, 0 0))"
    );
}

#[test]
fn a_track_segment_without_points_stays_a_segment_in_gpx() {
    let gpx = written(
        &geojson("MultiLineString", "[[],[[2,1]]]"),
        OutputFormat::Gpx,
    );
    assert!(
        gpx.contains(
            r#"<trk><trkseg></trkseg><trkseg><trkpt lat="1" lon="2"></trkpt></trkseg></trk>"#
        ),
        "{gpx}"
    );
    assert_eq!(
        wkt("a.gpx", gpx.as_bytes()),
        "MULTILINESTRING (EMPTY, (2 1))"
    );
}

#[test]
fn a_geopackage_z_or_m_that_is_not_a_number_is_no_value() {
    assert_eq!(gpkg_wkt(&wkb_point_z(1.0, 2.0, f64::NAN)), "POINT (1 2)");
    let mut measured = wkb_point_z(1.0, 2.0, f64::NAN);
    measured[1..5].copy_from_slice(&2001u32.to_le_bytes());
    assert_eq!(gpkg_wkt(&measured), "POINT (1 2)");
}
