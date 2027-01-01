use super::support::*;

fn noted(deck: &iqleb_core::rich_content::Presentation) -> bool {
    constructs(deck)
        .iter()
        .any(|construct| construct.starts_with("shape "))
}

fn placed(transform: &str) -> ([f64; 5], bool) {
    let slide = format!(
        "<draw:rect draw:transform=\"{transform}\" svg:width=\"7.619cm\" svg:height=\"2.539cm\"/>"
    );
    let deck = read_pages(&page("A", &slide));
    let frame = objects(&deck, 0)[0].frame;
    let bounds = frame.bounds.unwrap();
    let centimetres = |emu: i64| emu as f64 / 360_000.0;
    (
        [
            centimetres(bounds.x_emu) + centimetres(bounds.width_emu) / 2.0,
            centimetres(bounds.y_emu) + centimetres(bounds.height_emu) / 2.0,
            centimetres(bounds.width_emu),
            centimetres(bounds.height_emu),
            f64::from(frame.rotation_60000ths) / 60_000.0,
        ],
        noted(&deck),
    )
}

fn assert_close(transform: &str, expected: [f64; 5]) {
    let (found, _) = placed(transform);
    for (found, expected) in found.iter().zip(expected) {
        assert!((found - expected).abs() < 0.02, "{transform}: {found}");
    }
}

#[test]
fn a_transform_gives_the_size_and_turn_libreoffice_saves_for_it() {
    for (transform, width, height, radians) in [
        ("skewX (0.2) translate (3cm 2cm)", 7.619, 2.539, 0.0),
        (
            "skewX (0.2) rotate (-0.261799387799149) translate (2.999cm 1.597cm)",
            7.619,
            2.539,
            -0.261799387799149,
        ),
        (
            "rotate (-0.2618) skewX (0.2) translate (3cm 2cm)",
            7.234,
            2.674,
            -0.276111087665503,
        ),
        ("skewY (0.2) translate (3cm 2cm)", 7.774, 2.488, 0.20001473),
        ("scale (0.5 2) translate (3cm 2cm)", 3.809, 5.079, 0.0),
        ("scale (0.5) translate (3cm 2cm)", 3.809, 2.539, 0.0),
        ("matrix (0.5 0 0 2 3cm 2cm)", 3.809, 5.079, 0.0),
        (
            "matrix (0.9 0.3 -0.3 0.9 3cm 2cm)",
            7.228,
            2.409,
            -0.321664181142555,
        ),
        (
            "rotate (-0.2618) scale (0.5 2) translate (3cm 2cm)",
            5.394,
            3.587,
            -0.819955682586936,
        ),
        (
            "rotate(-0.2618),translate(3cm,2cm)",
            7.619,
            2.539,
            -0.261799387799149,
        ),
    ] {
        let ([_, _, found_width, found_height, degrees], _) = placed(transform);
        assert!((found_width - width).abs() < 0.002, "{transform}");
        assert!((found_height - height).abs() < 0.002, "{transform}");
        let expected = (-f64::to_degrees(radians)).rem_euclid(360.0);
        assert!((degrees - expected).abs() < 0.02, "{transform}: {degrees}");
    }
}

#[test]
fn a_transform_moves_the_centre_of_the_shape() {
    let turn = 15.0;
    assert_close(
        "skewX (0.2) rotate (-0.261799387799149) translate (2.999cm 1.597cm)",
        [6.1015, 3.7426, 7.619, 2.539, turn],
    );
    assert_close(
        "scale (0.5 2) translate (3cm 2cm)",
        [4.9048, 4.539, 3.8095, 5.078, 0.0],
    );
    assert_close(
        "scale (-1 1) translate (12cm 2cm)",
        [8.1905, 3.2695, 7.619, 2.539, 0.0],
    );
}

#[test]
fn a_part_of_a_transform_that_is_lost_is_reported() {
    for transform in [
        "skewX (0.2) translate (3cm 2cm)",
        "skewY (0.2)",
        "perspective (4) translate (3cm 2cm)",
        "rotate (x) translate (3cm 2cm)",
        "translate (3cm 2cm",
        "(4) translate (3cm 2cm)",
    ] {
        assert!(placed(transform).1, "{transform}");
    }
    for transform in [
        "",
        "rotate (0.523598775598299) translate (12.405cm 10.33cm)",
        "skewX (0) rotate (-1.2) translate (3cm 2cm)",
        "scale (0.5 2) translate (3cm 2cm)",
        "scale (-1 1) translate (12cm 2cm)",
        "matrix (0.9 0.3 -0.3 0.9 3cm 2cm)",
    ] {
        assert!(!placed(transform).1, "{transform}");
    }
}

#[test]
fn an_unknown_function_leaves_the_others_in_force() {
    assert_close(
        "perspective (4) translate (3cm 2cm)",
        [6.8095, 3.2695, 7.619, 2.539, 0.0],
    );
}

#[test]
fn a_transform_without_a_usable_result_leaves_the_shape_where_it_was() {
    for transform in [
        "scale (0 1)",
        "scale (1 0)",
        "scale (1e300 1)",
        "skewX (1.5707963267948966)",
        "rotate (nan)",
        "rotate (inf)",
        "matrix (0 0 0 0 0cm 0cm)",
    ] {
        assert_close(transform, [3.8095, 1.2695, 7.619, 2.539, 0.0]);
        assert!(placed(transform).1, "{transform}");
    }
}

#[test]
fn a_note_names_every_part_that_is_lost_on_a_slide() {
    let slide: String = [
        "perspective (4) skewX (0.2)",
        "scale (0 1)",
        "foo (1) translate (3cm 2cm) bar (2)",
        "rotate (0.1",
    ]
    .map(|transform| {
        format!("<draw:rect draw:transform=\"{transform}\" svg:width=\"7cm\" svg:height=\"2cm\"/>")
    })
    .concat();
    let deck = read_pages(&page("A", &slide));
    let messages: Vec<&str> = deck
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    for named in [
        "'perspective'",
        "skewX",
        "no usable size",
        "'foo, bar'",
        "'rotate (0.1'",
    ] {
        assert!(
            messages.iter().any(|message| message.contains(named)),
            "{named}: {messages:?}"
        );
    }
}

#[test]
fn a_long_list_of_unknown_functions_gives_a_short_name() {
    let transform = "unknown (1) ".repeat(50_000);
    let slide =
        format!("<draw:rect draw:transform=\"{transform}\" svg:width=\"7cm\" svg:height=\"2cm\"/>");
    let deck = read_pages(&page("A", &slide));
    assert!(noted(&deck));
    assert!(constructs(&deck).iter().all(|name| name.len() < 120));
}

#[test]
fn a_mirrored_shape_stays_mirrored() {
    for (transform, flag, flipped, degrees) in [
        ("scale (-1 1) translate (12cm 2cm)", "", true, 0),
        ("scale (1 -1) translate (3cm 8cm)", "", true, 180),
        (
            "scale (-1 1) translate (12cm 2cm)",
            "draw:mirror-horizontal=\"true\"",
            false,
            0,
        ),
        (
            "rotate (0) translate (3cm 2cm)",
            "draw:mirror-horizontal=\"true\"",
            true,
            0,
        ),
    ] {
        let slide = format!("<draw:custom-shape draw:transform=\"{transform}\" svg:width=\"7cm\" svg:height=\"2cm\"><draw:enhanced-geometry draw:type=\"right-triangle\" {flag}/></draw:custom-shape>");
        let deck = read_pages(&page("A", &slide));
        let frame = objects(&deck, 0)[0].frame;
        assert_eq!(frame.flip_horizontal, flipped, "{transform} {flag}");
        assert_eq!(frame.rotation_60000ths, degrees * 60_000, "{transform}");
        assert!(!noted(&deck), "{transform}");
    }
}

#[test]
fn a_transform_moves_both_ends_of_a_line() {
    for (transform, x, y, width, height, lost) in [
        ("translate (3cm 8cm)", 4.0, 9.0, 4.0, 2.0, false),
        (
            "rotate (-0.3) translate (3cm 2cm)",
            3.66,
            3.251,
            3.23,
            3.093,
            false,
        ),
        (
            "skewX (0.2) translate (3cm 2cm)",
            3.797,
            3.0,
            3.595,
            2.0,
            false,
        ),
        ("scale (0.5 2)", 0.5, 2.0, 2.0, 4.0, false),
        ("scale (1e300)", 1.0, 1.0, 4.0, 2.0, true),
    ] {
        for kind in ["line", "connector"] {
            let slide = format!("<draw:{kind} draw:transform=\"{transform}\" svg:x1=\"1cm\" svg:y1=\"1cm\" svg:x2=\"5cm\" svg:y2=\"3cm\"/>");
            let deck = read_pages(&page("A", &slide));
            let bounds = objects(&deck, 0)[0].frame.bounds.unwrap();
            let found = [
                bounds.x_emu,
                bounds.y_emu,
                bounds.width_emu,
                bounds.height_emu,
            ];
            for (found, expected) in found.into_iter().zip([x, y, width, height]) {
                let found = found as f64 / 360_000.0;
                assert!((found - expected).abs() < 0.01, "{transform}: {found}");
            }
            assert_eq!(noted(&deck), lost, "{transform}");
        }
    }
}
