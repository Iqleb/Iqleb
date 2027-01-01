use iqleb_core::OutputFormat;

use super::geopackage_support::{blob, wkb_point, wkb_point_z, Gpkg};
use super::support::{convert_file, dropped_count};

const LINE_Z: u32 = 1002;
const LINE_M: u32 = 2002;
const POINT_M: u32 = 2001;

fn line(kind: u32, positions: [[f64; 3]; 3]) -> Vec<u8> {
    let mut bytes = vec![1];
    bytes.extend(kind.to_le_bytes());
    bytes.extend(3u32.to_le_bytes());
    bytes.extend(positions.iter().flatten().flat_map(|v| v.to_le_bytes()));
    bytes
}

fn point_m(m: f64) -> Vec<u8> {
    let mut bytes = wkb_point_z(1.0, 2.0, m);
    bytes[1..5].copy_from_slice(&POINT_M.to_le_bytes());
    bytes
}

#[test]
fn a_line_with_one_missing_height_or_measure_converts_and_counts_the_dropped_ones() {
    for kind in [LINE_Z, LINE_M] {
        let rows = vec![
            Some(blob(
                4326,
                &line(
                    kind,
                    [[1.0, 2.0, f64::NAN], [3.0, 4.0, 5.0], [6.0, 7.0, 8.0]],
                ),
            )),
            Some(blob(4326, &wkb_point(7.0, 8.0))),
        ];
        let (_dir, path) = Gpkg::simple(4326, rows).close();
        let (output, report) = convert_file(&path, OutputFormat::Csv).unwrap();
        assert_eq!(
            std::fs::read_to_string(output).unwrap(),
            "geometry,fid,name\n\"LINESTRING (1 2, 3 4, 6 7)\",1,p1\nPOINT (7 8),2,p2\n"
        );
        assert_eq!(dropped_count(&report), Some(2), "{kind}");
    }
}

#[test]
fn a_missing_x_or_y_beside_a_number_and_infinite_values_are_refused() {
    for wkb in [
        wkb_point(f64::NAN, 1.0),
        wkb_point(1.0, f64::NAN),
        wkb_point(1.0, f64::NEG_INFINITY),
        wkb_point_z(1.0, 2.0, f64::INFINITY),
        point_m(f64::NEG_INFINITY),
        line(
            LINE_Z,
            [[f64::NAN, f64::NAN, 1.0], [3.0, 4.0, 5.0], [6.0, 7.0, 8.0]],
        ),
    ] {
        let (_dir, path) = Gpkg::simple(4326, vec![Some(blob(4326, &wkb))]).close();
        let message = convert_file(&path, OutputFormat::Csv)
            .unwrap_err()
            .to_string();
        assert!(message.contains("not a finite number"), "{message}");
    }
}
