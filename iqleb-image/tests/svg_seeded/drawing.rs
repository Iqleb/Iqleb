struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }

    fn number(&mut self) -> f32 {
        match self.below(8) {
            0 => f32::from_bits(self.next() as u32 & 0x7FFF_FFFF),
            1 => f32::MAX,
            2 => -f32::from_bits(self.next() as u32 & 0x7FFF_FFFF),
            _ => self.below(9) as f32,
        }
    }

    fn finite(&mut self) -> f32 {
        let number = self.number();
        if number.is_finite() {
            number
        } else {
            1.0
        }
    }

    fn attributes(&mut self, names: &[&str]) -> String {
        names
            .iter()
            .map(|name| format!(r#" {name}="{}""#, self.finite()))
            .collect()
    }
}

const ASPECTS: [&str; 3] = ["none", "xMidYMid", "xMidYMid slice"];
const PICTURES: [&str; 2] = [
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAAABCAIAAADhDz9AAAAADklEQVR4nGP4z8AwpBEASck/wbcK7W0AAAAASUVORK5CYII=",
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAABACAIAAABUc4oXAAAAD0lEQVR4nGP4z8DAMIIxACKgP8EJAgRkAAAAAElFTkSuQmCC",
];

fn definitions(seeded: &mut Seeded) -> String {
    let region = ["x", "y", "width", "height"];
    let mut text = String::new();
    for (tag, id, content) in [
        ("mask", "m", r#"<rect width="9" height="9"/>"#),
        ("pattern", "p", r#"<rect width="1" height="1"/>"#),
        ("filter", "f", r#"<feOffset dx="1"/>"#),
    ] {
        let units = if seeded.below(3) > 0 || tag == "pattern" {
            seeded.attributes(&region)
        } else {
            String::new()
        };
        text += &format!(r#"<{tag} id="{id}"{units}>{content}</{tag}>"#);
    }
    let marker = seeded.attributes(&["markerWidth", "markerHeight"]);
    text + &format!(r#"<marker id="k"{marker}><rect width="1" height="1"/></marker>"#)
}

fn effects(seeded: &mut Seeded) -> String {
    let mut text = String::new();
    if seeded.below(3) == 0 {
        text += r##" mask="url(#m)""##;
    }
    if seeded.below(3) == 0 {
        text += seeded.pick(&[
            r##" filter="url(#f)""##,
            r#" filter="blur(1)""#,
            r#" filter="grayscale(1)""#,
        ]);
    }
    if seeded.below(2) == 0 {
        text += r##" fill="url(#p)""##;
    }
    if seeded.below(2) == 0 {
        let sizes = seeded.attributes(&["stroke-width", "stroke-dasharray"]);
        text += &format!(r#" stroke="red"{sizes}"#);
    }
    text
}

fn shape(seeded: &mut Seeded) -> String {
    let effects = effects(seeded);
    let region = seeded.attributes(&["x", "y", "width", "height"]);
    let points: Vec<String> = (0..8).map(|_| seeded.finite().to_string()).collect();
    match seeded.below(4) {
        0 => {
            let (aspect, picture) = (seeded.pick(&ASPECTS), seeded.pick(&PICTURES));
            format!(r#"<image{region}{effects} preserveAspectRatio="{aspect}" href="{picture}"/>"#)
        }
        1 | 2 => format!("<rect{region}{effects}/>"),
        _ => format!(
            r##"<path d="M{} {}L{} {}Q{} {} {} {}" marker-mid="url(#k)"{effects}/>"##,
            points[0], points[1], points[2], points[3], points[4], points[5], points[6], points[7]
        ),
    }
}

pub fn drawing(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let size = if seeded.below(8) == 0 {
        seeded.attributes(&["width", "height"])
    } else {
        r#" width="8" height="8""#.to_string()
    };
    let definitions = definitions(seeded);
    let shapes: String = (0..3).map(|_| shape(seeded)).collect();
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg"{size}>{definitions}{shapes}</svg>"#)
}

pub fn stroke(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let widths = seeded.attributes(&["stroke-width", "stroke-dasharray"]);
    let points: Vec<String> = (0..6).map(|_| seeded.finite().to_string()).collect();
    let line = seeded.pick(&["M0 0L1 0L1 2L0 2Z", ""]);
    let curve = format!(
        "M{} {}Q{} {} {} {}",
        points[0], points[1], points[2], points[3], points[4], points[5]
    );
    let data = if line.is_empty() { &curve } else { line };
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><g opacity="0.5">"#;
    format!(r#"{head}<path d="{data}" stroke="red"{widths}/></g></svg>"#)
}

pub fn layered(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let steps = seeded.below(10);
    let unit = 10_f64.powi(4 * steps as i32);
    let length = |seeded: &mut Seeded| (seeded.below(401) as f64 / 10.0 - 200.0) * unit;
    let points: Vec<String> = (0..8).map(|_| length(seeded).to_string()).collect();
    let width = seeded.pick(&["0.01", "0.5", "0.9", "1", "30"]);
    let width = width.parse::<f64>().unwrap() * unit;
    let miter = seeded.pick(&["1", "4", "1000000", "1e30", "1e39"]);
    let mut style = format!(r#" stroke-width="{width}" stroke-miterlimit="{miter}""#);
    if seeded.below(2) == 0 {
        let dash = (1 + seeded.below(40)) as f64 * unit;
        style += &format!(r#" stroke-dasharray="{dash}""#);
    }
    style += seeded.pick(&["", r#" shape-rendering="crispEdges""#]);
    style += seeded.pick(&[
        "",
        r#" stroke-linejoin="round""#,
        r#" stroke-linecap="square""#,
    ]);
    let curve = seeded.pick(&["Q", "L", "C"]);
    let end = if curve == "C" {
        &points[2..8]
    } else {
        &points[2..6]
    };
    let data = format!("M{} {}{curve}{}", points[0], points[1], end.join(" "));
    let turn = seeded.pick(&[
        "",
        r#" transform="rotate(45)""#,
        r#" transform="skewX(30)""#,
    ]);
    let open = r#"<g transform="scale(0.0001)">"#.repeat(steps);
    let close = "</g>".repeat(steps);
    let body =
        format!(r#"<g{turn}>{open}<path d="{data}" fill="none" stroke="red"{style}/>{close}</g>"#);
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">"#;
    let depth = seeded.below(5);
    if depth == 0 {
        return format!("{head}{body}</svg>");
    }
    let area = r#"width="40" height="40""#;
    let mut text = format!("{head}<mask id=\"m1\">{body}</mask>");
    if seeded.below(2) == 0 {
        let paint = ["fill", "stroke"][seed as usize % 2];
        text = format!(
            r#"{head}<pattern id="p" {area} patternUnits="userSpaceOnUse">{body}</pattern><mask id="m1"><rect {area} stroke-width="40" {paint}="url(#p)"/></mask>"#
        );
    }
    for level in 1..depth {
        let next = level + 1;
        text += &format!(
            r##"<mask id="m{next}" mask="url(#m{level})"><rect {area} fill="#fff"/></mask>"##
        );
    }
    text + &format!(r#"<rect {area} mask="url(#m{depth})"/></svg>"#)
}

pub fn placed(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let (small, steps) = (seeded.below(20) as i32, 1 + seeded.below(5));
    let unit = 10_f64.powi(small);
    let points: Vec<String> = (0..6)
        .map(|_| ((seeded.below(1801) as f64 / 100.0 - 9.0) * unit).to_string())
        .collect();
    let (start, end) = (points[..2].join(" "), points[2..].join(" "));
    let join = seeded.pick(&["miter-clip", "miter"]);
    let turn = seeded.pick(&["rotate(30)", "skewX(20)"]);
    let clip = seeded.pick(&["", r##" clip-path="url(#c)""##]);
    let open = r#"<g transform="scale(10000)">"#.repeat(steps);
    let close = "</g>".repeat(steps);
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><clipPath id="c"><rect x="-9" y="-9" width="1" height="1"/></clipPath>"#;
    format!(
        r#"{head}<g opacity="0.5"{clip}><g transform="{turn}">{open}<path d="M{start}Q{end}" fill="none" stroke="red" stroke-width="{unit}" stroke-linejoin="{join}"/>{close}</g></g></svg>"#
    )
}

pub fn joined(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let first = (1 + seeded.below(9)) as f64 * 1e15;
    let [x, end_x, end_y] = [(); 3].map(|()| {
        let size = 10_f64.powi(23 + seeded.below(3) as i32);
        (seeded.below(19) as f64 - 9.0) * size
    });
    let open = r#"<g transform="scale(0.0001)">"#.repeat(5);
    let close = "</g>".repeat(5);
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">"#;
    format!(
        r#"{head}{open}<path fill="none" stroke="red" stroke-width="1e21" d="M0 0L0 {first}Q{x} {first} {end_x} {end_y}"/>{close}</svg>"#
    )
}

pub fn costly(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let effect = seeded.pick(&["feMorphology", "feGaussianBlur", "feOffset"]);
    let name = seeded.pick(&["radius", "stdDeviation", "dx"]);
    let size = 1_u128 << (60 + seeded.below(8));
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">"#;
    format!(
        r##"{head}<filter id="f"><{effect} {name}="{size}"/></filter><rect width="8" height="8" filter="url(#f)"/></svg>"##
    )
}

pub fn curved(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let radius = (1 + seeded.below(9)) as f64 * 10_f64.powi(16 + seeded.below(4) as i32);
    let end = radius * 2.0;
    let copies = r##"<use href="#a"/>"##.repeat(seeded.below(9));
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">"#;
    format!(r#"{head}<path id="a" d="M0 0A{radius} {radius} 0 1 0 {end} 0"/>{copies}</svg>"#)
}

pub fn repeated(seed: u64) -> String {
    let seeded = &mut Seeded(seed);
    let shapes = r#"<rect width="1" height="1"/>"#.repeat(400 + seeded.below(100));
    let line = "L2 2L3 1".repeat(4000 + seeded.below(1000));
    let head = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">"#;
    format!(
        r##"{head}<marker id="k" markerWidth="2" markerHeight="2">{shapes}</marker><path d="M1 1{line}" marker-mid="url(#k)"/></svg>"##
    )
}
