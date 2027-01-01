use iqleb_core::OutputFormat;

use super::shapefile_support::{
    clockwise_square as outer, convert_text, counter_clockwise_square as hole, files, polygon,
    simple_dbf, Bundle,
};

type Ring = Vec<(f64, f64)>;

fn read(rings: &[Ring]) -> Result<String, String> {
    let bundle = Bundle::new(&files(5, &[polygon(rings)]), &simple_dbf(1));
    convert_text(&bundle.shp, OutputFormat::Jsonl).map_err(|error| error.to_string())
}

fn ring_text(ring: &Ring) -> String {
    let points: Vec<String> = ring.iter().map(|(x, y)| format!("{x} {y}")).collect();
    format!("({})", points.join(", "))
}

fn assert_grouped(rings: &[Ring], groups: &[&[usize]]) {
    let polygons: Vec<String> = groups
        .iter()
        .map(|group| {
            let rings: Vec<String> = group.iter().map(|at| ring_text(&rings[*at])).collect();
            format!("({})", rings.join(", "))
        })
        .collect();
    let expected = match polygons.as_slice() {
        [one] => format!("\"POLYGON {one}\""),
        several => format!("\"MULTIPOLYGON ({})\"", several.join(", ")),
    };
    let text = read(rings).unwrap();
    assert!(text.contains(&expected), "{expected}\n{text}");
}

#[test]
fn a_hole_goes_to_the_polygon_that_contains_it_in_any_order() {
    let two = [
        outer(0.0, 0.0, 10.0),
        outer(20.0, 0.0, 10.0),
        hole(2.0, 2.0, 2.0),
        hole(22.0, 2.0, 2.0),
    ];
    assert_grouped(&two, &[&[0, 2], &[1, 3]]);
    assert_grouped(&[hole(2.0, 2.0, 2.0), outer(0.0, 0.0, 10.0)], &[&[1, 0]]);
}

#[test]
fn a_hole_of_an_island_goes_to_the_island_and_a_later_one_to_the_land_around() {
    let rings = [
        outer(0.0, 0.0, 20.0),
        hole(2.0, 2.0, 16.0),
        outer(4.0, 4.0, 10.0),
        hole(6.0, 6.0, 2.0),
        hole(0.5, 0.5, 1.0),
    ];
    assert_grouped(&rings, &[&[0, 1, 4], &[2, 3]]);
}

#[test]
fn a_hole_never_belongs_to_a_smaller_ring_inside_it() {
    let rings = [hole(0.0, 0.0, 20.0), outer(9.0, 9.0, 2.0)];
    assert_grouped(&rings, &[&[0], &[1]]);
}

#[test]
fn a_hole_above_the_first_edges_of_its_outer_ring_is_found() {
    let split_right_side: Ring = vec![
        (0.0, 0.0),
        (0.0, 10.0),
        (10.0, 10.0),
        (10.0, 5.0),
        (10.0, 0.0),
        (0.0, 0.0),
    ];
    assert_grouped(&[split_right_side, hole(2.0, 6.0, 2.0)], &[&[0, 1]]);
}

#[test]
fn a_hole_that_an_island_fills_stays_in_the_land_around() {
    let rings = [
        outer(2.0, 2.0, 16.0),
        outer(0.0, 0.0, 20.0),
        hole(2.0, 2.0, 16.0),
    ];
    assert_grouped(&rings, &[&[0], &[1, 2]]);
}

#[test]
fn a_hole_that_touches_its_outer_ring_or_fills_it_stays_a_hole() {
    for side in [2.0, 10.0] {
        let rings = [
            outer(0.0, 0.0, 10.0),
            outer(20.0, 0.0, 10.0),
            hole(0.0, 0.0, side),
        ];
        assert_grouped(&rings, &[&[0, 2], &[1]]);
    }
}

#[test]
fn a_counter_clockwise_ring_outside_every_outer_ring_is_a_polygon() {
    let beside = [outer(0.0, 0.0, 10.0), hole(20.0, 0.0, 5.0)];
    assert_grouped(&beside, &[&[0], &[1]]);
    let notch: Ring = vec![
        (0.0, 0.0),
        (0.0, 10.0),
        (10.0, 10.0),
        (10.0, 8.0),
        (2.0, 8.0),
        (2.0, 0.0),
        (0.0, 0.0),
    ];
    assert_grouped(&[notch, hole(4.0, 2.0, 2.0)], &[&[0], &[1]]);
    let left_of_the_column: Ring = vec![
        (0.0, 8.0),
        (0.0, 10.0),
        (10.0, 10.0),
        (10.0, 0.0),
        (8.0, 0.0),
        (8.0, 8.0),
        (0.0, 8.0),
    ];
    let beside = [left_of_the_column, hole(4.0, 2.0, 2.0)];
    assert_grouped(&beside, &[&[0], &[1]]);
    let only = [hole(0.0, 0.0, 10.0), hole(2.0, 2.0, 5.0)];
    assert_grouped(&only, &[&[0], &[1]]);
}

#[test]
fn a_small_hole_far_from_the_origin_is_a_hole() {
    let rings = [
        outer(400_000.0, 4_000_000.0, 10.0),
        hole(400_002.0, 4_000_002.0, 0.0078125),
        outer(400_020.0, 4_000_000.0, 10.0),
    ];
    assert_grouped(&rings, &[&[0, 1], &[2]]);
}

#[test]
fn many_polygons_in_a_row_each_keep_their_hole() {
    let mut rings: Vec<Ring> = Vec::new();
    for at in 0..7_000 {
        rings.push(outer(f64::from(at) * 20.0, 0.0, 10.0));
        rings.push(hole(f64::from(at) * 20.0 + 2.0, 2.0, 2.0));
    }
    let groups: Vec<[usize; 2]> = (0..7_000).map(|at| [2 * at, 2 * at + 1]).collect();
    let groups: Vec<&[usize]> = groups.iter().map(|group| group.as_slice()).collect();
    assert_grouped(&rings, &groups);
}

#[test]
fn rings_that_all_overlap_are_refused_instead_of_compared_without_end() {
    let mut rings: Vec<Ring> = Vec::new();
    for at in 0..4_900 {
        let x = f64::from(at) / 1_000.0;
        rings.push(vec![(x, 0.0), (x, 1.0), (x + 100.0, 1.0)]);
        rings.push(vec![(x + 100.0, 1.0), (x, 1.0), (x, 0.0)]);
    }
    let refused = read(&rings).unwrap_err();
    assert!(refused.contains("too many steps"), "{refused}");
}
