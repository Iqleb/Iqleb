use super::{Meter, Surface};
use crate::svg::tests::parse;

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhWpVHQAAAABJRU5ErkJggg==";

fn corpus() -> Vec<String> {
    let shape = r##"<path d="M2 3 C 20 0 40 60 61 40 L 5 58 Z" fill="url(#g)" stroke="#246" stroke-width="3" stroke-dasharray="4 3"/>"##;
    let gradients = [
        r##"<linearGradient id="g"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>"##,
        r##"<radialGradient id="g" color-interpolation="linearRGB" spreadMethod="reflect" r="0.3"><stop offset="0" stop-color="white"/><stop offset="1" stop-color="green"/></radialGradient>"##,
        r##"<pattern id="g" width="9" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(20)"><g opacity="0.7"><circle cx="4" cy="4" r="3"/></g></pattern>"##,
        r##"<pattern id="g" width="0.25" height="0.25" patternContentUnits="objectBoundingBox"><rect width="0.2" height="0.1" fill="teal"/></pattern>"##,
    ];
    let wrappers = [
        ("", ""),
        (r#"<g opacity="0.6" transform="rotate(15 32 32)">"#, "</g>"),
        (r#"<g style="mix-blend-mode:multiply">"#, "</g>"),
        (r##"<g clip-path="url(#c)">"##, "</g>"),
        (r##"<g mask="url(#m)">"##, "</g>"),
        (r##"<g filter="url(#f)" transform="skewX(10)">"##, "</g>"),
        (r##"<g filter="url(#s)" opacity="0.8">"##, "</g>"),
    ];
    let defs = r##"<clipPath id="d"><circle cx="30" cy="30" r="28"/></clipPath><clipPath id="c" clip-path="url(#d)"><g clip-path="url(#d)"><rect x="4" y="4" width="50" height="40"/></g></clipPath><mask id="n"><rect width="64" height="50" fill="white"/></mask><mask id="m" mask="url(#n)"><rect width="64" height="64" fill="#8ac"/></mask><filter id="f"><feTurbulence baseFrequency="0.1" numOctaves="2"/><feDisplacementMap in="SourceGraphic" scale="6"/><feGaussianBlur stdDeviation="2"/><feMorphology radius="1" operator="dilate"/></filter><filter id="s"><feDropShadow dx="3" dy="3" stdDeviation="1"/><feConvolveMatrix order="3" kernelMatrix="0 1 0 1 1 1 0 1 0"/></filter>"##;
    let mut files = Vec::new();
    for gradient in gradients {
        for (open, close) in wrappers {
            files.push(format!(
                r##"<svg {NS} width="64" height="64"><defs>{gradient}{defs}</defs>{open}{shape}<image x="8" y="8" width="20" height="20" href="data:image/png;base64,{PNG}"/>{close}</svg>"##
            ));
        }
    }
    files
}

#[test]
fn both_passes_and_the_reference_renderer_agree() {
    let never = || false;
    for text in corpus() {
        let tree = parse(&text);
        for scale in [0.5, 1.0, 2.5] {
            let side = (64.0 * scale) as u32;
            let [counted, painted] = [false, true].map(|paint| {
                let mut meter = Meter::new(&never);
                let mut canvas = Surface::new(&mut meter, side, side, paint).unwrap();
                super::tree(&tree, scale, &mut canvas, &mut meter).unwrap();
                (meter.work_ns, canvas.release(&mut meter))
            });
            assert!(painted.0 <= counted.0, "{text}");
            let mut expected = tiny_skia::Pixmap::new(side, side).unwrap();
            resvg::render(
                &tree,
                tiny_skia::Transform::from_scale(scale, scale),
                &mut expected.as_mut(),
            );
            assert!(painted.1.unwrap() == expected, "{scale}: {text}");
        }
    }
}

#[test]
fn a_single_node_matches_the_reference_renderer() {
    let never = || false;
    for text in corpus() {
        let tree = parse(&text);
        for child in tree.root().children() {
            let transform = tiny_skia::Transform::from_scale(2.0, 2.0);
            let mut meter = Meter::new(&never);
            let mut canvas = Surface::new(&mut meter, 96, 96, true).unwrap();
            super::node(child, transform, &mut canvas, &mut meter).unwrap();
            let mut expected = tiny_skia::Pixmap::new(96, 96).unwrap();
            resvg::render_node(child, transform, &mut expected.as_mut());
            assert!(canvas.release(&mut meter).unwrap() == expected, "{text}");
        }
    }
}

fn seeded(width: u32, height: u32, body: &str) -> u64 {
    let never = || false;
    let tree = parse(&format!(
        r#"<svg {NS} width="{width}" height="{height}">{body}</svg>"#
    ));
    let mut meter = Meter::new(&never);
    let mut canvas = Surface::new(&mut meter, width, height, false).unwrap();
    super::tree(&tree, 1.0, &mut canvas, &mut meter).unwrap();
    meter.work_ns
}

fn growth(family: impl Fn(u32) -> u64, n: u32) -> u64 {
    family(8 * n) / family(n)
}

#[test]
fn render_estimate_scales_with_seeded_family_a() {
    let family = |n: u32| {
        let body = format!(
            r#"<path d="M0 32H64" fill="none" stroke="black" stroke-width="{n}" stroke-dasharray="0.01"/>"#
        );
        seeded(64, 64, &body)
    };
    assert!(growth(family, 8) >= 4);
}

fn fan(lines: u32, slant: impl Fn(u32) -> u32) -> String {
    let data: String = (0..lines)
        .map(|i| {
            let (top, bottom) = (i as f32 / lines as f32, slant(i) as f32 / lines as f32);
            format!("M{} 0L{} 2", top * 64.0, bottom * 64.0)
        })
        .collect();
    format!(r#"<path d="{data}" fill="black"/>"#)
}

#[test]
fn render_estimate_scales_with_seeded_family_b() {
    let crossing = |n: u32| seeded(64, 2, &fan(n, |i| n - 1 - i));
    let parallel = |n: u32| seeded(64, 2, &fan(n, |i| i));
    assert!(growth(crossing, 1000) >= 24);
    assert!(growth(parallel, 1000) < 16);
}

fn filtered(side: u32, primitive: &str, uses: u32) -> u64 {
    let shapes = format!(r#"<rect width="{side}" height="{side}" filter="url(#f)"/>"#);
    let body = format!(
        r#"<filter id="f" x="0" y="0" width="1" height="1">{primitive}</filter>{}"#,
        shapes.repeat(uses as usize)
    );
    seeded(side, side, &body)
}

#[test]
fn render_estimate_scales_with_seeded_family_c() {
    let family = |n: u32| {
        let inputs = "<feMergeNode/>".repeat(n as usize);
        filtered(64, &format!("<feMerge>{inputs}</feMerge>"), 1)
    };
    assert!(growth(family, 32) >= 4);
}

#[test]
fn render_estimate_scales_with_seeded_family_d() {
    let family = |n: u32| {
        let values = "0 ".repeat(n as usize);
        let primitive = format!(
            r#"<feComponentTransfer><feFuncR type="table" tableValues="{values}"/></feComponentTransfer>"#
        );
        filtered(1, &primitive, 16)
    };
    assert!(growth(family, 1000) >= 4);
}

fn pattern(id: &str, side: u32, content: &str) -> String {
    format!(
        r#"<pattern id="{id}" width="{side}" height="{side}" patternUnits="userSpaceOnUse">{content}</pattern>"#
    )
}

fn painted(side: u32, id: &str, count: u32) -> String {
    format!(r#"<rect width="{side}" height="{side}" fill="url(#{id})"/>"#).repeat(count as usize)
}

#[test]
fn render_estimate_scales_with_seeded_family_e() {
    let family = |n: u32| {
        let body = format!(
            r##"<filter id="f"><feTurbulence baseFrequency="0.1"/></filter>{}{}"##,
            pattern(
                "p",
                64,
                r#"<rect width="64" height="64" filter="url(#f)"/>"#
            ),
            painted(64, "p", n)
        );
        seeded(64, 64, &body)
    };
    assert!(growth(family, 2) >= 4);
}

#[test]
fn render_estimate_scales_with_seeded_family_f() {
    let family = |n: u32| {
        let mut body = pattern("p0", 16, r#"<rect width="1" height="1"/>"#);
        for level in 1..=3 {
            let content = painted(16, &format!("p{}", level - 1), n);
            body.push_str(&pattern(&format!("p{level}"), 16, &content));
        }
        body.push_str(&painted(16, "p3", 1));
        seeded(16, 16, &body)
    };
    assert!(growth(family, 1) >= 64);
}

#[test]
fn render_estimate_scales_with_seeded_family_g() {
    let family = |n: u32| {
        let (origin, side) = (n * 16, n * 16 + 16);
        let body = format!(
            r##"<filter id="f" filterUnits="userSpaceOnUse" x="-{origin}" y="-{origin}" width="{side}" height="{side}"><feTurbulence baseFrequency="0.1"/></filter><rect width="1" height="1" filter="url(#f)"/>"##
        );
        seeded(64, 64, &body)
    };
    assert!(growth(family, 1) >= 4);
}

#[test]
fn render_estimate_scales_with_seeded_family_h() {
    let family = |n: u32| {
        let content = r#"<rect width="64" height="64"/>"#.repeat(n as usize);
        let body = format!("{}{}", pattern("p", 64, &content), painted(64, "p", 1));
        seeded(64, 64, &body)
    };
    assert!(growth(family, 64) >= 4);
}

#[test]
fn render_estimate_scales_with_seeded_family_i() {
    let filtered = r#"<rect width="1" height="1" filter="url(#f)"/>"#;
    let unit = |id: &str, extra: &str, content: &str| {
        format!(r#"<pattern id="{id}" width="1" height="1" {extra}>{content}</pattern>"#)
    };
    let boxed = r#"patternContentUnits="objectBoundingBox""#;
    let inner = unit("q", r#"patternUnits="userSpaceOnUse""#, filtered);
    let patterns = [
        unit("p", boxed, filtered),
        unit("p", r#"viewBox="0 0 1 1""#, filtered),
        inner + &unit("p", boxed, r#"<rect width="1" height="1" fill="url(#q)"/>"#),
    ];
    let filter = r#"<filter id="f" x="0" y="0" width="1" height="1"><feTurbulence baseFrequency="0.1"/></filter>"#;
    for (index, pattern) in patterns.iter().take(2).enumerate() {
        let family = |n: u32| {
            let body = format!("{filter}{pattern}{}", painted(8 * n, "p", 1));
            seeded(8 * n, 8 * n, &body)
        };
        assert!(growth(family, 4) >= 16, "{index}");
    }
    let nested = |n: u32| {
        let body = format!("{filter}{}{}", patterns[2], painted(8, "p", n));
        seeded(8, 8, &body)
    };
    assert!(growth(nested, 2) >= 4);
}

#[test]
fn render_estimate_scales_with_seeded_family_j() {
    let family = |n: u32| {
        let mask = r##"<filter id="f" x="0" y="0" width="1" height="1"><feTurbulence baseFrequency="0.1"/></filter><mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="1" height="1"><rect width="1" height="1" filter="url(#f)"/></mask>"##;
        let shapes = r#"<g transform="scale(64)" mask="url(#m)"><rect width="1" height="1"/></g>"#
            .repeat(n as usize);
        seeded(64, 64, &format!("{mask}{shapes}"))
    };
    assert!(growth(family, 2) >= 4);
}

#[test]
fn render_estimate_skips_geometry_beside_the_target() {
    let shapes = [
        r#"<path d="M{x} 0h1v4096h-1z"/>"#,
        r#"<path d="M{x} 0v4096" fill="none" stroke="black" stroke-width="3"/>"#,
        r#"<path d="M{x} 0v4096" fill="none" stroke="black"/>"#,
    ];
    for shape in shapes {
        let at = |x: &str| seeded(64, 4096, &shape.replace("{x}", x));
        for beside in ["-8", "68"] {
            assert!(at(beside) * 8 < at("32"), "{beside}: {shape}");
        }
    }
}

#[test]
fn render_estimate_scales_with_seeded_family_k() {
    let family = |n: u32| {
        let body = format!(r#"<rect width="{n}" height="4"/>"#);
        seeded(n, 4, &body)
    };
    assert!(growth(family, 512) >= 4);
}
