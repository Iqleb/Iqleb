use iqleb_image::{
    decode_from_path, decode_svg_sized_cancellable, inspect_summary, read_header_from_path,
    svg_picture, svg_picture_sized, ImageError, SvgSize,
};

#[path = "svg_seeded/drawing.rs"]
mod drawing;

use drawing::{costly, curved, drawing, joined, layered, placed, repeated, stroke};

const ROUTES: [&str; 6] = [
    "header",
    "inspect",
    "picture",
    "sized picture",
    "PDF",
    "sized PDF",
];

fn on_every_route(text: &str) -> [Option<ImageError>; 6] {
    let dir = tempfile::tempdir().unwrap();
    let path = &dir.path().join("seeded.svg");
    std::fs::write(path, text).unwrap();
    let size = Some(SvgSize::Scale { milli: 2000 });
    [
        read_header_from_path(path).err(),
        inspect_summary(path, None).err(),
        decode_from_path(path).err(),
        decode_svg_sized_cancellable(path, size, || false).err(),
        svg_picture(path, &|| false).err(),
        svg_picture_sized(path, size, &|| false).err(),
    ]
}

fn stopped(seeds: impl IntoIterator<Item = u64>, make: fn(u64) -> String) -> Vec<String> {
    let mut stopped = Vec::new();
    for seed in seeds {
        for (route, error) in ROUTES.iter().zip(on_every_route(&make(seed))) {
            if error.is_some_and(|error| error.to_string().contains("stopped")) {
                stopped.push(format!("{route} of {seed}"));
            }
        }
    }
    stopped
}

fn assert_refused(text: &str, seed: u64, reason: &str) {
    let refusals = on_every_route(text);
    for (route, refusal) in ROUTES.iter().zip(refusals).skip(2) {
        let refusal = refusal.map_or_else(String::new, |error| error.to_string());
        assert!(refusal.contains(reason), "{route} of {seed}: {refusal}");
    }
}

#[test]
fn seeded_drawings_never_stop_a_route() {
    let seeds = (0..40).chain([219, 287, 779]);
    assert_eq!(stopped(seeds, drawing), Vec::<String>::new());
}

#[test]
fn seeded_strokes_never_stop_a_route() {
    let seeds = [1005053, 1005988, 1012557, 1014990];
    assert_eq!(stopped(seeds, stroke), Vec::<String>::new());
}

#[test]
fn seeded_strokes_out_of_reach_are_refused() {
    for seed in [1000543, 1000653, 1001843] {
        assert_refused(&stroke(seed), seed, "reaches further");
    }
}

#[test]
fn seeded_layers_never_stop_a_route() {
    let seeds = (2000000..2000020).chain([
        2000198, 2000212, 2000528, 2000592, 2000603, 2000614, 2000641, 2000674, 2000685, 2000825,
        2000863,
    ]);
    assert_eq!(stopped(seeds, layered), Vec::<String>::new());
}

#[test]
fn seeded_placements_never_stop_a_route() {
    let seeds = (4000000..4000020).chain([4000028, 4000029, 4000032, 4000036]);
    assert_eq!(stopped(seeds, placed), Vec::<String>::new());
}

#[test]
fn seeded_joins_never_stop_a_route() {
    let seeds = [7000005, 7000006, 7000007, 7000009];
    assert_eq!(stopped(seeds, joined), Vec::<String>::new());
}

#[test]
fn seeded_layers_within_the_limits_are_still_drawn() {
    let filled = layered(2000212).replace(r#"fill="none" stroke="red""#, r#"fill="red""#);
    for text in [filled, layered(2000000), layered(2000009), layered(2000034)] {
        for (route, error) in ROUTES.iter().zip(on_every_route(&text)) {
            assert!(error.is_none(), "{route}: {error:?}");
        }
    }
}

#[test]
fn seeded_costly_drawings_are_refused() {
    for seed in [7, 38, 71, 77] {
        assert_refused(&costly(seed), seed, "an estimated");
    }
}

fn assert_read_is_refused(seeds: std::ops::Range<u64>, make: fn(u64) -> String) {
    for seed in seeds {
        for (route, refusal) in ROUTES.iter().zip(on_every_route(&make(seed))) {
            let refusal = refusal.map_or_else(String::new, |error| error.to_string());
            assert!(
                refusal.contains("reading it would take longer"),
                "{route} of {seed}: {refusal}"
            );
        }
    }
}

#[test]
fn seeded_curves_too_slow_to_read_are_refused() {
    assert_read_is_refused(0..8, curved);
}

#[test]
fn seeded_repeats_too_slow_to_read_are_refused() {
    assert_read_is_refused(0..1, repeated);
}
