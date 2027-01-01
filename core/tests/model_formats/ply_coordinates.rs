use iqleb_core::model::ModelFormat::Ply;

use super::support::read;

const NARROWED: &str = "coordinates narrowed to single precision";

fn header(format: &str, kinds: [&str; 3]) -> String {
    let [x, y, z] = kinds;
    format!("ply\nformat {format} 1.0\nelement vertex 3\nproperty {x} x\nproperty {y} y\nproperty {z} z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n")
}

fn dropped(kinds: [&str; 3], rows: &str) -> Vec<(String, u64)> {
    let text = format!("{}{rows}\n3 0 1 2\n", header("ascii", kinds));
    read(Ply, text.as_bytes()).dropped
}

#[test]
fn whole_number_coordinates_that_change_are_counted() {
    for kind in ["int", "uint32"] {
        assert_eq!(
            dropped([kind; 3], "16777217 0 16777216\n1 16777219 0\n0 1 0"),
            [(NARROWED.to_owned(), 2)],
            "{kind}"
        );
    }
}

#[test]
fn binary_whole_number_coordinates_that_change_are_counted() {
    let mut bytes = header("binary_little_endian", ["int"; 3]).into_bytes();
    for value in [i32::MIN + 1, 0, 0, 1, 0, 0, 0, 1, 0] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.push(3);
    bytes.extend([0, 1, 2].map(i32::to_le_bytes).concat());
    let model = read(Ply, &bytes);

    assert_eq!(model.positions[0][0], -2_147_483_648.0);
    assert_eq!(model.dropped, [(NARROWED.to_owned(), 1)]);
}

#[test]
fn only_the_axes_that_are_wider_than_single_precision_are_counted() {
    assert_eq!(
        dropped(
            ["float", "double", "int"],
            "0.1 0.1 0\n0.7 0 16777217\n0 1 0"
        ),
        [(NARROWED.to_owned(), 2)]
    );
}

#[test]
fn coordinates_that_single_precision_holds_are_not_counted() {
    for kind in ["char", "uchar", "short", "ushort", "int", "uint", "double"] {
        assert_eq!(dropped([kind; 3], "0 0 0\n100 0 0\n0 100 0"), [], "{kind}");
    }
    assert_eq!(dropped(["float"; 3], "0.1 0 0\n16777217 0 0\n0 1 0"), []);
}
