use std::path::Path;

use iqleb_image::{decode_svg_cancellable, svg_picture, ImageError};

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;
const CASES: u64 = 400;
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGD4DwABBAEAX+XDSwAAAABJRU5ErkJggg==";

struct Family(u64);

impl Family {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }

    fn number(&mut self) -> f64 {
        let small = self.next(220) as f64 - 20.0;
        let scale = (1u64 << (10 + self.next(30))) as f64;
        match self.next(3) {
            0 => small,
            1 => scale + small,
            _ => -scale - small,
        }
    }

    fn shape(&mut self) -> String {
        let paint = match self.next(3) {
            0 => r##"fill="#000""##,
            1 => r##"fill="none" stroke="#000" stroke-width="3""##,
            _ => r##"fill="none" stroke="#000" stroke-width="0.5""##,
        };
        if self.next(2) == 0 {
            let (cx, cy, radius) = (self.next(200), self.next(200), self.number().abs());
            return format!(r#"<ellipse cx="{cx}" cy="{cy}" rx="{radius}" {paint}/>"#);
        }
        let n: Vec<f64> = (0..8).map(|_| self.number()).collect();
        format!(
            r#"<path d="M{} {} C{} {} {} {} {} {} Z" {paint}/>"#,
            n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7]
        )
    }

    fn drawing(&mut self) -> String {
        let shape = self.shape();
        let body = match self.next(4) {
            0 => format!(
                r##"<clipPath id="c">{shape}</clipPath><rect width="160" height="120" clip-path="url(#c)"/>"##
            ),
            1 => format!(
                r##"<mask id="m">{shape}</mask><rect width="160" height="120" mask="url(#m)"/>"##
            ),
            _ => shape,
        };
        format!(r#"<svg {NS} viewBox="0 0 160 120">{body}</svg>"#)
    }
}

fn check(outcome: Result<(), ImageError>, svg: &str) {
    if let Err(error) = outcome {
        assert!(
            matches!(error, ImageError::UnsupportedSvg { .. }),
            "{svg}: {error}"
        );
    }
}

fn both_routes(path: &Path, svg: &str) {
    std::fs::write(path, svg).unwrap();
    check(decode_svg_cancellable(path, || false).map(drop), svg);
    check(svg_picture(path, &|| false).map(drop), svg);
}

fn placed(size: u32) -> [String; 10] {
    let double = size * 2;
    let rect = format!(r#"<rect width="{size}" height="8"/>"#);
    [
        rect.clone(),
        format!(r#"<image width="{size}" height="8" preserveAspectRatio="none" href="{PIXEL}"/>"#),
        format!(r##"<path d="M0 4 L8 4" fill="none" stroke="#000" stroke-width="{double}"/>"##),
        format!(
            r##"<filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="{size}" height="1"><feOffset/></filter><g transform="matrix(1 0 1 0.00001 0 0)" filter="url(#f)"><rect width="8" height="8"/></g>"##
        ),
        format!(
            r##"<path d="M0 4 C0 {size} 8 {size} 8 4" fill="none" stroke="#000" stroke-width="0.5"/>"##
        ),
        format!(r##"<path d="M0 4 L{size} 4" stroke="#000" stroke-width="2"/>"##),
        format!(
            r##"<clipPath id="c">{rect}</clipPath><rect width="8" height="8" clip-path="url(#c)"/>"##
        ),
        format!(r##"<mask id="m">{rect}</mask><rect width="8" height="8" mask="url(#m)"/>"##),
        format!(
            r##"<mask id="m" maskUnits="userSpaceOnUse" width="{size}" height="8"><rect width="8" height="8" fill="#fff"/></mask><rect width="8" height="8" mask="url(#m)"/>"##
        ),
        format!(
            r##"<pattern id="p" width="4" height="4" patternUnits="userSpaceOnUse">{rect}</pattern><rect width="8" height="8" fill="url(#p)"/>"##
        ),
    ]
}

#[test]
fn a_drawing_is_converted_or_refused_at_every_drawing_step() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("steps.svg");
    let cases = placed(1_000_000).into_iter().zip(placed(1_100_000));
    for (near, far) in cases {
        let svg = |body: &str| format!(r#"<svg {NS} width="16" height="16">{body}</svg>"#);
        std::fs::write(&path, svg(&near)).unwrap();
        decode_svg_cancellable(&path, || false).expect(&near);
        svg_picture(&path, &|| false).expect(&near);
        std::fs::write(&path, svg(&far)).unwrap();
        for error in [
            decode_svg_cancellable(&path, || false).map(drop),
            svg_picture(&path, &|| false).map(drop),
        ] {
            let error = error.expect_err(&far).to_string();
            assert!(error.contains("1,048,576 pixels"), "{far}: {error}");
        }
    }
}

#[test]
fn a_drawing_that_ends_exactly_on_the_limit_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("edge.svg");
    let edge = r#"<path d="M-1048576 -1048576 H1048576 V1048576 H-1048576 Z"/>"#;
    std::fs::write(
        &path,
        format!(r#"<svg {NS} width="16" height="16">{edge}</svg>"#),
    )
    .unwrap();
    decode_svg_cancellable(&path, || false).unwrap();
    svg_picture(&path, &|| false).unwrap();
}

#[test]
fn seeded_svg_geometry_is_converted_or_refused_on_both_routes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("seeded.svg");
    let mut family = Family(0x9e37_79b9_7f4a_7c15);
    for _ in 0..CASES {
        both_routes(&path, &family.drawing());
    }
}
