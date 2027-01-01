use iqleb_core::OutputFormat;

use super::geopackage_support::*;
use super::support::convert_file;

fn refusal(geometry: Vec<u8>) -> String {
    let gpkg = Gpkg::simple(
        4326,
        vec![Some(blob(4326, &wkb_point(0.0, 0.0))), Some(geometry)],
    );
    let (_dir, path) = gpkg.close();
    convert_file(&path, OutputFormat::Csv)
        .expect_err("the blob should be refused")
        .to_string()
}

#[test]
fn a_blob_without_the_gp_magic_or_with_another_version_refuses_naming_its_row() {
    let message = refusal(b"XX\0\x01\0\0\0\0".to_vec());
    assert!(
        message.contains("row 2") && message.contains("GP"),
        "{message}"
    );
    let mut versioned = blob(4326, &wkb_point(1.0, 1.0));
    versioned[2] = 7;
    let message = refusal(versioned);
    assert!(message.contains("version is 7"), "{message}");
}

#[test]
fn extended_binary_reserved_flags_and_bad_envelope_indicators_refuse() {
    let point = wkb_point(1.0, 1.0);
    let message = refusal(blob_with_flags(0x21, &[], &point));
    assert!(message.contains("ExtendedGeoPackageBinary"), "{message}");
    let message = refusal(blob_with_flags(0x41, &[], &point));
    assert!(message.contains("reserved"), "{message}");
    let message = refusal(blob_with_flags(0x0F, &[0; 64], &point));
    assert!(message.contains("envelope indicator is 7"), "{message}");
    let message = refusal(blob_with_flags(0x09, &[0; 8], &point));
    assert!(message.contains("row 2"), "{message}");
}

#[test]
fn curves_and_surfaces_refuse_by_name() {
    let mut circular = vec![1u8];
    circular.extend(8u32.to_le_bytes());
    circular.extend(0u32.to_le_bytes());
    let message = refusal(blob(4326, &circular));
    assert!(message.contains("CircularString"), "{message}");
    let mut surface = vec![1u8];
    surface.extend(12u32.to_le_bytes());
    surface.extend(0u32.to_le_bytes());
    let message = refusal(blob(4326, &surface));
    assert!(message.contains("MultiSurface"), "{message}");
}

#[test]
fn hostile_counts_refuse_without_allocating() {
    let mut line = vec![1u8];
    line.extend(2u32.to_le_bytes());
    line.extend(u32::MAX.to_le_bytes());
    let message = refusal(blob(4326, &line));
    assert!(message.contains("more than"), "{message}");
    let mut collection = vec![1u8];
    collection.extend(7u32.to_le_bytes());
    collection.extend(u32::MAX.to_le_bytes());
    let message = refusal(blob(4326, &collection));
    assert!(message.contains("more than"), "{message}");
}

#[test]
fn truncated_geometry_trailing_bytes_and_bad_byte_order_refuse() {
    let mut truncated = wkb_linestring(&[(0.0, 0.0), (1.0, 1.0)]);
    truncated.truncate(truncated.len() - 4);
    let message = refusal(blob(4326, &truncated));
    assert!(
        message.contains("more than") || message.contains("ends inside"),
        "{message}"
    );
    let mut trailing = wkb_point(1.0, 1.0);
    trailing.push(0);
    let message = refusal(blob(4326, &trailing));
    assert!(message.contains("1 bytes follow"), "{message}");
    let message = refusal(blob(4326, &[9, 1, 0, 0, 0]));
    assert!(message.contains("byte-order marker of 9"), "{message}");
}

#[test]
fn collections_nested_deeper_than_the_limit_refuse() {
    let mut nested = wkb_point(1.0, 1.0);
    for _ in 0..20 {
        nested = wkb_multi(7, &[nested]);
    }
    let message = refusal(blob(4326, &nested));
    assert!(message.contains("nest deeper"), "{message}");
}

#[test]
fn non_finite_coordinates_and_non_blob_geometry_values_refuse() {
    let message = refusal(blob(4326, &wkb_point(f64::INFINITY, 1.0)));
    assert!(message.contains("not a finite number"), "{message}");
    let gpkg = Gpkg::new();
    gpkg.features("places", "geom", 4326, ", name TEXT");
    gpkg.conn
        .execute("INSERT INTO places (geom, name) VALUES ('text', 'x')", [])
        .unwrap();
    let (_dir, path) = gpkg.close();
    let message = convert_file(&path, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("not a blob"), "{message}");
}
