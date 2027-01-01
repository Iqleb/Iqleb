use iqleb_core::OutputFormat;

use super::support::{convert_file, staged_bytes, text_of};

const NAMESPACE: &str = "https://github.com/Iqleb/Iqleb";

fn features(list: &str) -> String {
    format!(r#"{{"type":"FeatureCollection","features":[{list}]}}"#)
}

#[test]
fn an_extension_column_has_a_namespace_of_its_own_and_reads_back() {
    for (geometry, table) in [
        (r#"{"type":"Point","coordinates":[1,2]}"#, "waypoints"),
        (
            r#"{"type":"LineString","coordinates":[[1,2],[3,4]]}"#,
            "routes",
        ),
        (
            r#"{"type":"MultiLineString","coordinates":[[[1,2],[3,4]]]}"#,
            "tracks",
        ),
    ] {
        let json = features(&format!(
            r#"{{"type":"Feature","properties":{{"name":"A","pop":5}},"geometry":{geometry}}}"#
        ));
        let staged = staged_bytes("p.geojson", json.as_bytes());
        let (gpx, _) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
        let text = std::fs::read_to_string(&gpx).unwrap();
        assert!(
            text.contains(&format!(
                r#"<extensions><pop xmlns="{NAMESPACE}">5</pop></extensions>"#
            )),
            "{text}"
        );
        let csv = text_of(&gpx, OutputFormat::Csv, Some(table));
        assert!(csv.starts_with("geometry,name,pop"), "{csv}");
        assert!(csv.trim_end().ends_with(",A,5"), "{csv}");
    }
}
