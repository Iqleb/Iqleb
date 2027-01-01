pub(super) const INEXACT: &str = "concave polygons triangulated inexactly";

pub(super) const MAX_TRIED_CORNERS: usize = 64;
const INVERTED_SHARE: f64 = 1e-6;

fn minus(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

pub(super) fn fan_start(corners: usize, point: impl Fn(usize) -> [f32; 3]) -> Option<usize> {
    let corner = |at: usize| point(at % corners).map(f64::from);
    let edges = |start: usize| {
        let first = corner(start);
        (start + 1..start + corners - 1)
            .map(move |at| (minus(corner(at), first), minus(corner(at + 1), first)))
    };
    let normal = edges(0).fold([0.0; 3], |sum, (a, b)| {
        let span = cross(a, b);
        [sum[0] + span[0], sum[1] + span[1], sum[2] + span[2]]
    });
    let largest = (0..corners)
        .flat_map(corner)
        .fold(0.0, |largest: f64, value| largest.max(value.abs()));
    let doubled_area = length(normal);
    let rounding = largest * f64::from(f32::EPSILON);
    let inverted = |(a, b)| {
        let allowed = INVERTED_SHARE * doubled_area + rounding * (length(a) + length(b));
        dot(cross(a, b), normal) < -allowed * doubled_area
    };
    let tried = if corners > MAX_TRIED_CORNERS {
        1
    } else {
        corners
    };
    (0..tried).find(|&start| !edges(start).any(inverted))
}
