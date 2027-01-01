use super::support::{copy_fixture, every_route_round_trips, to, write};
use crate::common::packages::zip_with;
use iqleb_core::{InputFormat, OutputFormat};

use crate::geodata::{geopackage_support, shapefile_support};

const KML: &str = r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document><Placemark><name>Cairo</name><Point><coordinates>31.2,30.1</coordinates></Point></Placemark><Placemark><name>Giza</name><Point><coordinates>31.1,29.9</coordinates></Point></Placemark></Document></kml>"#;

#[test]
fn every_geojson_gpx_and_kml_route_round_trips() {
    for (input, name, text) in [
        (
            InputFormat::Geojson,
            "places.geojson",
            r#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[31.2,30.1]},"properties":{"name":"Cairo"}},{"type":"Feature","geometry":{"type":"Point","coordinates":[31.1,29.9]},"properties":{"name":"Giza"}}]}"#,
        ),
        (InputFormat::Kml, "places.kml", KML),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let source = write(dir.path(), name, text.as_bytes());
        every_route_round_trips(input, &source, &to(OutputFormat::Jsonl));
    }
    let dir = tempfile::tempdir().unwrap();
    let source = copy_fixture(dir.path(), "geodata/watch.gpx", "watch.gpx");
    every_route_round_trips(InputFormat::Gpx, &source, &to(OutputFormat::Jsonl));
}

#[test]
fn every_kmz_route_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = zip_with(&[("doc.kml", KML.as_bytes())]);
    let source = write(dir.path(), "places.kmz", &bytes);
    every_route_round_trips(InputFormat::Kmz, &source, &to(OutputFormat::Jsonl));
}

#[test]
fn every_shapefile_route_round_trips() {
    let bundle = shapefile_support::Bundle::new(
        &shapefile_support::files(
            1,
            &[
                shapefile_support::point(31.2, 30.1),
                shapefile_support::point(-1.5, 2.0),
            ],
        ),
        &shapefile_support::simple_dbf(2),
    )
    .with("prj", shapefile_support::WGS84_PRJ.as_bytes());
    every_route_round_trips(
        InputFormat::Shapefile,
        &bundle.shp,
        &to(OutputFormat::Jsonl),
    );
}

#[test]
fn every_geopackage_route_round_trips() {
    let gpkg = geopackage_support::Gpkg::simple(
        4326,
        vec![
            Some(geopackage_support::blob(
                4326,
                &geopackage_support::wkb_point(31.2, 30.1),
            )),
            Some(geopackage_support::blob(
                4326,
                &geopackage_support::wkb_point(-1.5, 2.0),
            )),
        ],
    );
    every_route_round_trips(
        InputFormat::Geopackage,
        &gpkg.path,
        &to(OutputFormat::Jsonl),
    );
}
