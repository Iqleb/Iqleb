use crate::support::{assert_all_deterministic, fixture};
use iqleb_core::OutputFormat;

fn geodata_is_deterministic(to: OutputFormat) {
    let inputs = ["gis_export.geojson", "phone.gpx", "earth.kml"]
        .map(|name| fixture(&format!("geodata/{name}")));
    assert_all_deterministic(&inputs, to);
}

#[test]
fn geojson_writer_is_deterministic() {
    geodata_is_deterministic(OutputFormat::Geojson);
}

#[test]
fn gpx_writer_is_deterministic() {
    let inputs = ["phone.gpx", "watch.gpx"].map(|name| fixture(&format!("geodata/{name}")));
    assert_all_deterministic(&inputs, OutputFormat::Gpx);
}

#[test]
fn kml_writer_is_deterministic() {
    geodata_is_deterministic(OutputFormat::Kml);
}

#[test]
fn kmz_writer_is_deterministic() {
    geodata_is_deterministic(OutputFormat::Kmz);
}
