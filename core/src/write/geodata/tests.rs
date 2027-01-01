use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use arrow::datatypes::{DataType, Field, Schema};

use super::{check_crs, is_wgs84, kml, Tally};
use crate::format::OutputFormat;
use crate::progress::ProgressThrottle;
use crate::read::BatchSource;
use crate::write::Destination;

fn source(fields: Vec<Field>) -> BatchSource {
    BatchSource {
        schema: Arc::new(Schema::new(fields)),
        total_rows: None,
        bytes_read: None,
        batches: Box::new(std::iter::empty()),
        note: None,
        metadata_stats: None,
    }
}

fn geometry(crs: Option<&str>) -> Field {
    let field = Field::new("geometry", DataType::Utf8, true);
    match crs {
        Some(crs) => field.with_metadata(HashMap::from([("crs".to_owned(), crs.to_owned())])),
        None => field,
    }
}

#[test]
fn only_wgs_84_longitude_latitude_counts_as_wgs_84() {
    assert!(is_wgs84("OGC:CRS84"));
    assert!(is_wgs84(
        "GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\",SPHEROID[\"WGS_1984\",6378137,298.257223563]]]"
    ));
    assert!(!is_wgs84("EPSG:3857"));
    assert!(is_wgs84("EPSG:4326"));
    assert!(!is_wgs84("undefined"));
    assert!(!is_wgs84(
        "PROJCS[\"WGS_1984_UTM_Zone_37N\",GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\"]]]"
    ));
}

fn prj(datum: &str) -> String {
    format!(
        "GEOGCS[\"GCS\",DATUM[\"{datum}\",SPHEROID[\"WGS_1984\",6378137.0,298.257223563]],PRIMEM[\"Greenwich\",0.0]]"
    )
}

#[test]
fn a_wgs_84_datum_is_accepted_under_each_name_that_programs_write() {
    for datum in [
        "D_WGS_1984",
        "WGS_1984",
        "WGS 84",
        "WGS84",
        "D_WGS84",
        "World Geodetic System 1984",
        "World_Geodetic_System_1984_(G1762)",
        "WGS_1984_(G2139)",
    ] {
        assert!(is_wgs84(&prj(datum)), "{datum}");
    }
}

#[test]
fn another_datum_on_the_wgs_84_ellipsoid_is_not_wgs_84() {
    for datum in [
        "D_Vietnam_2000",
        "Vietnam_2000",
        "D_Yemen_NGN_1996",
        "D_Hartebeesthoek_1994",
        "D_Not_specified_based_on_WGS_84_ellipsoid",
        "D_WGS_1984_Major_Auxiliary_Sphere",
    ] {
        assert!(!is_wgs84(&prj(datum)), "{datum}");
    }
    assert!(!is_wgs84(
        "GEOGCS[\"WGS 84\",SPHEROID[\"WGS_1984\",6378137.0,298.257223563]]"
    ));
}

#[test]
fn a_target_refuses_a_geometry_in_another_coordinate_system_naming_it() {
    for target in [
        OutputFormat::Geojson,
        OutputFormat::Gpx,
        OutputFormat::Kml,
        OutputFormat::Kmz,
    ] {
        let message = check_crs(
            &source(vec![geometry(Some("EPSG:3857"))]),
            Path::new("in.shp"),
            target,
        )
        .unwrap_err()
        .to_string();
        assert!(message.contains("EPSG:3857"), "{message}");
        assert!(message.contains("never reprojects"), "{message}");
    }
}

#[test]
fn a_geometry_with_no_declared_coordinate_system_is_refused_as_undefined() {
    let message = check_crs(
        &source(vec![geometry(None)]),
        Path::new("in.shp"),
        OutputFormat::Kml,
    )
    .unwrap_err()
    .to_string();
    assert!(message.contains("undefined"), "{message}");
}

#[test]
fn a_table_without_a_geometry_column_is_refused() {
    let message = check_crs(
        &source(vec![Field::new("a", DataType::Utf8, true)]),
        Path::new("in.csv"),
        OutputFormat::Gpx,
    )
    .unwrap_err()
    .to_string();
    assert!(message.contains("no 'geometry' column"), "{message}");
}

fn empty_kmz(document_bytes: u64) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.kmz");
    kml::write_kmz(
        source(vec![geometry(Some("OGC:CRS84"))]),
        Path::new("in.geojson"),
        Destination {
            path: &path,
            display: &path,
        },
        std::io::BufWriter::new(std::fs::File::create(&path).unwrap()),
        &mut ProgressThrottle::new(|_| {}, None, 0, None),
        &mut Tally::default(),
        document_bytes,
    )
    .map_err(|error| error.to_string())
}

#[test]
fn a_kmz_document_past_the_limit_is_refused_and_one_at_the_limit_is_written() {
    let document = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\">\n<Document>\n</Document>\n</kml>\n";
    let bytes = document.len() as u64;
    assert_eq!(kml::KMZ_DOCUMENT_BYTES, u64::from(u32::MAX) - 1);
    assert_eq!(empty_kmz(bytes), Ok(()));
    let message = empty_kmz(bytes - 1).unwrap_err();
    assert!(
        message.contains("4 GiB or more; convert to KML instead"),
        "{message}"
    );
}
