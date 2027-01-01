use std::sync::OnceLock;

use harfrust::font::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use harfrust::{Font, Script};
use unicode_bidi::BidiClass;

use super::scene::Segment;

pub(super) const FACE_COUNT: usize = 11;

const NOTO_SANS: usize = 0;
const NOTO_ARABIC: usize = 1;
const NOTO_HEBREW: usize = 2;
const CARLITO: usize = 3;
const ARIMO: usize = 7;

const DATA: [&[u8]; FACE_COUNT] = [
    include_bytes!("../../fonts/NotoSans-Regular.ttf"),
    include_bytes!("../../fonts/NotoSansArabic-Regular.ttf"),
    include_bytes!("../../fonts/NotoSansHebrew-Regular.ttf"),
    include_bytes!("../../fonts/Carlito-Regular.ttf"),
    include_bytes!("../../fonts/Carlito-Bold.ttf"),
    include_bytes!("../../fonts/Carlito-Italic.ttf"),
    include_bytes!("../../fonts/Carlito-BoldItalic.ttf"),
    include_bytes!("../../fonts/Arimo-Regular.ttf"),
    include_bytes!("../../fonts/Arimo-Bold.ttf"),
    include_bytes!("../../fonts/Arimo-Italic.ttf"),
    include_bytes!("../../fonts/Arimo-BoldItalic.ttf"),
];

const NAMES: [&str; FACE_COUNT] = [
    "NotoSans-Regular",
    "NotoSansArabic-Regular",
    "NotoSansHebrew-Regular",
    "Carlito-Regular",
    "Carlito-Bold",
    "Carlito-Italic",
    "Carlito-BoldItalic",
    "Arimo-Regular",
    "Arimo-Bold",
    "Arimo-Italic",
    "Arimo-BoldItalic",
];

pub(super) struct Face {
    pub(super) font: Font,
    pub(super) data: &'static [u8],
    pub(super) name: &'static str,
    pub(super) units_per_em: f32,
    pub(super) scale: f32,
    pub(super) ascent: f32,
    pub(super) descent: f32,
    pub(super) bounds: [f32; 4],
}

impl Face {
    pub(super) fn covers(&self, c: char) -> bool {
        self.font.charmap().map_unicode(c).is_some()
    }

    pub(super) fn advance(&self, glyph: u16) -> f32 {
        self.font
            .glyph_metrics()
            .h_advance(harfrust::GlyphId::new(u32::from(glyph)))
            * self.scale
    }

    pub(super) fn outline(&self, glyph: u16) -> Vec<Segment> {
        let Some(drawn) = self
            .font
            .outline_glyphs()
            .get(harfrust::GlyphId::new(u32::from(glyph)))
        else {
            return Vec::new();
        };
        let mut sink = Outline::default();
        if drawn
            .draw(&DrawOptions::new(), DrawMemory::Scratch, &mut sink)
            .is_err()
        {
            return Vec::new();
        }
        sink.segments
    }
}

#[derive(Default)]
struct Outline {
    segments: Vec<Segment>,
    last: (f32, f32),
}

impl PathSink for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.segments.push(Segment::Move(x, y));
        self.last = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.segments.push(Segment::Line(x, y));
        self.last = (x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (x0, y0) = self.last;
        self.curve_to(
            x0 + 2.0 / 3.0 * (cx - x0),
            y0 + 2.0 / 3.0 * (cy - y0),
            x + 2.0 / 3.0 * (cx - x),
            y + 2.0 / 3.0 * (cy - y),
            x,
            y,
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.segments.push(Segment::Cubic(x1, y1, x2, y2, x, y));
        self.last = (x, y);
    }

    fn close(&mut self) {
        self.segments.push(Segment::Close);
    }
}

pub(super) fn faces() -> &'static [Face; FACE_COUNT] {
    static FACES: OnceLock<[Face; FACE_COUNT]> = OnceLock::new();
    FACES.get_or_init(|| {
        std::array::from_fn(|index| {
            let data = DATA[index];
            let font = Font::new(data, 0).expect("a bundled font parses");
            let units_per_em = f32::from(font.units_per_em());
            let scale = 1000.0 / units_per_em;
            let (ascent, descent) = font.metrics().hhea_line.map(|line| line.extents()).map_or(
                (1000.0, -250.0),
                |line| {
                    (
                        line.ascender.to_f32() * scale,
                        line.descender.to_f32() * scale,
                    )
                },
            );
            let bounds = font.metrics().bounds;
            let bounds = [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max]
                .map(|value| value.to_f32() * scale);
            Face {
                bounds,
                font,
                data,
                name: NAMES[index],
                units_per_em,
                scale,
                ascent,
                descent,
            }
        })
    })
}

pub(super) const FALLBACK: [usize; 3] = [NOTO_SANS, NOTO_ARABIC, NOTO_HEBREW];

pub(super) struct Resolved {
    pub(super) chain: Vec<usize>,
    pub(super) substitute: Option<&'static str>,
    pub(super) missing_style: Option<&'static str>,
}

pub(super) fn resolve(family: Option<&str>, bold: bool, italic: bool) -> Resolved {
    let lowered = family.map(str::to_lowercase);
    let (base, substitute) = match lowered.as_deref() {
        None => (Some(CARLITO), None),
        Some("calibri" | "calibri light") => (Some(CARLITO), Some("Carlito")),
        Some("arial" | "helvetica") => (Some(ARIMO), Some("Arimo")),
        Some("noto sans") => (None, None),
        Some(_) => (None, Some("Noto Sans")),
    };
    let mut chain = Vec::with_capacity(FALLBACK.len() + 1);
    let mut missing_style = None;
    match base {
        Some(base) => chain.push(base + usize::from(bold) + 2 * usize::from(italic)),
        None => {
            missing_style = match (bold, italic) {
                (true, true) => Some("bold italic"),
                (true, false) => Some("bold"),
                (false, true) => Some("italic"),
                (false, false) => None,
            };
        }
    }
    chain.extend(FALLBACK);
    Resolved {
        chain,
        substitute,
        missing_style,
    }
}

pub(super) fn face_for(c: char, current: Option<usize>, chain: &[usize]) -> usize {
    let faces = faces();
    if let Some(face) = current {
        if !is_strong(c) && faces[face].covers(c) {
            return face;
        }
    }
    chain
        .iter()
        .copied()
        .find(|&face| faces[face].covers(c))
        .or(current)
        .unwrap_or(NOTO_SANS)
}

pub(super) fn real_script(c: char) -> Option<Script> {
    let script = harfrust::unicode::script(u32::from(c));
    (script != Script::COMMON && script != Script::INHERITED && script != Script::UNKNOWN)
        .then_some(script)
}

fn is_strong(c: char) -> bool {
    matches!(
        unicode_bidi::bidi_class(c),
        BidiClass::L | BidiClass::R | BidiClass::AL
    )
}
