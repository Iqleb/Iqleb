use super::{count, pictures, read_limit};

pub(super) fn parse(text: &str) -> usvg::Tree {
    usvg::Tree::from_str(text, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap()
}

#[test]
fn a_cancelled_estimate_stops_the_walk() {
    let text = r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64"/></svg>"#;
    let tree = parse(text);
    let work = |cancelled: bool| {
        count(&tree, 64, 64, 1.0, pictures::Held::default(), &|| cancelled)
            .unwrap()
            .0
    };
    assert!(work(true) < work(false));
}

fn drawing_work(path: &str) -> u64 {
    let text =
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512">{path}</svg>"#);
    let tree = parse(&text);
    count(&tree, 512, 512, 1.0, pictures::Held::default(), &|| false)
        .unwrap()
        .0
}

#[test]
fn seeded_svg_estimate_follows_drawn_work() {
    let lines = |end: u32| {
        drawing_work(&format!(
            r#"<path fill="none" stroke="black" stroke-width="0.5" d="M0 1{}"/>"#,
            format!("L{end} 1L0 1").repeat(32)
        ))
    };
    assert!(lines(400) > 2 * lines(4));
}

#[test]
fn seeded_svg_estimate_counts_all_work() {
    let edges = |count: usize| {
        drawing_work(&format!(
            r#"<path d="M0 1{}"/>"#,
            "l8 0.01l8 -0.01".repeat(count)
        ))
    };
    assert!(edges(160) - edges(20) > 280 * 300);
}

fn seeded(state: &mut u64, below: u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1);
    (*state >> 33) % below
}

fn read_curves(data: &str) -> u64 {
    let text = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><path d="{data}"/></svg>"#
    );
    let tree = parse(&text);
    let Some(usvg::Node::Path(path)) = tree.root().children().first() else {
        return 0;
    };
    path.data()
        .segments()
        .filter(|segment| matches!(segment, usvg::tiny_skia_path::PathSegment::CubicTo(..)))
        .count() as u64
}

#[test]
fn seeded_svg_reader_count_matches_library() {
    let mut state = 5612;
    for case in 0..400 {
        let mut next = |below| seeded(&mut state, below) + 1;
        let data = format!(
            "M{} {}h{}v{}z{} {} {} {} {} {} {} {}",
            next(90),
            next(90),
            next(90),
            next(90),
            if case % 2 == 0 { "A" } else { "a" },
            next(900),
            next(900),
            next(360),
            next(2) - 1,
            next(2) - 1,
            next(900),
            next(900),
        );
        let mut counted = 0;
        read_limit::count_steps(&data, |pieces| counted += pieces);
        assert!(counted.abs_diff(read_curves(&data)) <= 1, "case {case}");
    }
}

#[test]
fn reading_a_seeded_svg_applies_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("seeded.svg");
    std::fs::write(
        &file,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><path d="M0 0a8 8 0 0 1 8 8"/></svg>"#,
    )
    .unwrap();
    assert!(super::header_path(&file).is_ok());
    super::LOWERED_READ_BUDGET.set(Some(0));
    let refused = super::header_path(&file);
    super::LOWERED_READ_BUDGET.set(None);
    assert!(refused.is_err());
}

#[test]
fn seeded_svg_estimate_keeps_its_lower_bound() {
    let path = format!(
        r#"<path fill="none" stroke="black" stroke-width="0.5" d="M8 1{}"/>"#,
        "V501V1".repeat(32)
    );
    assert!(drawing_work(&path) >= 64 * 500 * 250);
}

#[test]
fn seeded_svg_reader_count_stops_with_library() {
    const PIECES: [&str; 14] = [
        ",", ",,", " ", "\t", "e", "m", "L", "z", "x", "A", "-", ".", "0", "1 1",
    ];
    let mut state = 5613;
    for case in 0..4000 {
        let mut data = String::from("M10 20L30 40A50 50 0 0 1 90 90 60 60 0 1 0 10 20z");
        for _ in 0..=seeded(&mut state, 2) {
            let at = seeded(&mut state, data.len() as u64 + 1) as usize;
            let piece = PIECES[seeded(&mut state, PIECES.len() as u64) as usize];
            data.insert_str(at, piece);
        }
        let mut counted = 0;
        read_limit::count_steps(&data, |pieces| counted += pieces);
        assert!(
            counted.abs_diff(read_curves(&data)) <= 2,
            "case {case}: {data:?} {counted}"
        );
    }
}

#[test]
fn seeded_svg_reader_count_skips_what_library_rejects() {
    for data in [
        "A8 8 0 0 1 8 8",
        "L1 1A8 8 0 0 1 8 8",
        ",M0 0A8 8 0 0 1 8 8",
        "M0 0,,A8 8 0 0 1 8 8",
        "M0 0A,8 8 0 0 1 8 8",
        "M0 0A8 8 0 0 ,1 8 8",
        "M0 0\x0cA8 8 0 0 1 8 8",
        "M0 0LA8 8 0 0 1 8 8",
        "M0 0XA8 8 0 0 1 8 8",
        "M0 0z,A8 8 0 0 1 8 8",
        "M0 0A8 8 0 0 1 8 8e",
        "M5 5a9 9 0 0 1 0 0",
    ] {
        let mut counted = 0;
        read_limit::count_steps(data, |pieces| counted += pieces);
        assert_eq!(counted, 0, "{data:?}");
    }
}
