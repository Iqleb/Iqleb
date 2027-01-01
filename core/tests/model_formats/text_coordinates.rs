use iqleb_core::model::ModelFormat::{self, Obj, Stl};

use super::support::read;

const NARROWED: &str = "coordinates narrowed to single precision";

fn model(format: ModelFormat, vertices: [&str; 3]) -> String {
    let [a, b, c] = vertices;
    match format {
        Obj => format!("v {a}\nv {b}\nv {c}\nf 1 2 3\n"),
        _ => format!("solid s\nfacet normal 0.577350269 0.577350269 0.577350269\nouter loop\nvertex {a}\nvertex {b}\nvertex {c}\nendloop\nendfacet\nendsolid s\n"),
    }
}

fn dropped(format: ModelFormat, vertices: [&str; 3]) -> Vec<(String, u64)> {
    read(format, model(format, vertices).as_bytes()).dropped
}

#[test]
fn text_coordinates_that_change_are_counted() {
    for format in [Obj, Stl] {
        assert_eq!(
            dropped(
                format,
                [
                    "334567.891 4649776.123 12.345",
                    "334568.001 4649776.123 12.345",
                    "334567.891 4649776.333 12.345",
                ]
            ),
            [(NARROWED.to_owned(), 6)],
            "{format:?}"
        );
        assert_eq!(
            dropped(format, ["16777217 0 0", "0 1 0", "0 0 0.100000003"]),
            [(NARROWED.to_owned(), 2)],
            "{format:?}"
        );
    }
}

#[test]
fn text_coordinates_that_read_back_as_written_are_not_counted() {
    for format in [Obj, Stl] {
        assert_eq!(
            dropped(
                format,
                ["0.1 -0.0 1.000000e+00", "+2.5 0.7 -12.345", "1.5E3 .25 7."]
            ),
            [],
            "{format:?}"
        );
    }
}

#[test]
fn a_float_printed_with_more_digits_than_it_needs_is_not_counted() {
    for format in [Obj, Stl] {
        assert_eq!(
            dropped(
                format,
                [
                    "505.123444 0.100000001 1073741824",
                    "5.05123444e+02 505.1234436035156 1073741800",
                    "-505.123444 9.99999975e-06 5.05123444E2",
                ]
            ),
            [],
            "{format:?}"
        );
    }
}

#[test]
fn only_the_coordinates_of_an_obj_vertex_are_counted() {
    let text = "v 0 0 0 0.123456789\nv 1 0 0\nv 0 1 0\nvt 0.123456789 0\nvn 0.577350269 0 1\nf 1/1/1 2/1/1 3/1/1\n";

    assert_eq!(
        read(Obj, text.as_bytes()).dropped,
        [("vertex weights".to_owned(), 1)]
    );
}

#[test]
fn a_float_printed_half_a_unit_of_its_last_digit_away_is_not_counted() {
    for format in [Obj, Stl] {
        assert_eq!(
            dropped(
                format,
                ["65536.007812 10000.0312 -65536.007812", "1 0 0", "0 1 0"]
            ),
            [],
            "{format:?}"
        );
    }
}
