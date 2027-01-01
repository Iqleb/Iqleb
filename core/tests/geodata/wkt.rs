use iqleb_core::OutputFormat;

use super::support::{staged_bytes, text_of};

fn geojson_wkt(coordinates_json: &str) -> String {
    let staged = staged_bytes("g.geojson", coordinates_json.as_bytes());
    let csv = text_of(&staged.input, OutputFormat::Csv, None);
    csv.lines().nth(1).unwrap().trim_matches('"').to_owned()
}

#[test]
fn empty_geometries_keep_their_type() {
    assert_eq!(
        geojson_wkt(r#"{"type":"LineString","coordinates":[]}"#),
        "LINESTRING EMPTY"
    );
    assert_eq!(
        geojson_wkt(r#"{"type":"MultiPolygon","coordinates":[]}"#),
        "MULTIPOLYGON EMPTY"
    );
}

#[test]
fn numbers_print_as_the_shortest_text_that_parses_back() {
    assert_eq!(
        geojson_wkt(r#"{"type":"Point","coordinates":[0.1,1e-7]}"#),
        "POINT (0.1 0.0000001)"
    );
    assert_eq!(
        geojson_wkt(r#"{"type":"Point","coordinates":[-0.0,123456789012345680000]}"#),
        "POINT (-0 123456789012345680000)"
    );
}

const SOURCE: &str = r#"{"type":"FeatureCollection","features":[
    {"type":"Feature","geometry":{"type":"MultiPolygon","coordinates":[[[[0,0,1],[2,0,1],[2,2,1],[0,0,1]],[[0.5,0.5,1],[1,0.5,1],[1,1,1],[0.5,0.5,1]]]]},"properties":{"a":1}},
    {"type":"Feature","geometry":{"type":"GeometryCollection","geometries":[{"type":"Point","coordinates":[1,2]},{"type":"LineString","coordinates":[[0,0],[1,1]]}]},"properties":{"a":2}}
]}"#;

fn geometries(path: &std::path::Path) -> Vec<String> {
    text_of(path, OutputFormat::Jsonl, None)
        .lines()
        .map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            row["geometry"].as_str().unwrap_or("").to_owned()
        })
        .collect()
}

#[test]
fn geometry_survives_a_round_trip_through_geojson_exactly() {
    let first = staged_bytes("a.geojson", SOURCE.as_bytes());
    let expected = geometries(&first.input);
    let (middle, _) = super::support::convert_file(&first.input, OutputFormat::Geojson).unwrap();
    assert_eq!(geometries(&middle), expected);
}

#[test]
fn kml_holds_every_multi_geometry_as_a_collection_and_keeps_every_vertex() {
    for through in [OutputFormat::Kml, OutputFormat::Kmz] {
        let first = staged_bytes("a.geojson", SOURCE.as_bytes());
        let (middle, _) = super::support::convert_file(&first.input, through).unwrap();
        let renamed = first
            .dir
            .path()
            .join(format!("again.{}", through.extension()));
        std::fs::rename(middle, &renamed).unwrap();
        assert_eq!(
            geometries(&renamed),
            [
                "GEOMETRYCOLLECTION Z (POLYGON Z ((0 0 1, 2 0 1, 2 2 1, 0 0 1), (0.5 0.5 1, 1 0.5 1, 1 1 1, 0.5 0.5 1)))",
                "GEOMETRYCOLLECTION (POINT (1 2), LINESTRING (0 0, 1 1))",
            ],
            "{through:?}"
        );
    }
}
