use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use harfrust::{Direction, Font, Script, ShapePlan};
use unicode_bidi::BidiClass;

#[cfg(test)]
mod tests;

pub(super) const FACE_COUNT: usize = 3;

const DATA: [&[u8]; FACE_COUNT] = [
    include_bytes!("../../fonts/NotoSans-Regular.ttf"),
    include_bytes!("../../fonts/NotoSansArabic-Regular.ttf"),
    include_bytes!("../../fonts/NotoSansHebrew-Regular.ttf"),
];

const NAMES: [&str; FACE_COUNT] = [
    "NotoSans-Regular",
    "NotoSansArabic-Regular",
    "NotoSansHebrew-Regular",
];

pub(super) struct Face {
    pub(super) font: Font,
    plans: Mutex<Vec<Arc<ShapePlan>>>,
    pub(super) data: &'static [u8],
    pub(super) name: &'static str,
    pub(super) scale: f32,
    pub(super) ascent: f32,
    pub(super) descent: f32,
    pub(super) bounds: [f32; 4],
}

impl Face {
    pub(super) fn plan(&self, direction: Direction, script: Option<Script>) -> Arc<ShapePlan> {
        let mut plans = self.plans.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = plans
            .iter()
            .find(|plan| plan.direction() == direction && plan.script() == script);
        if let Some(plan) = kept {
            return plan.clone();
        }
        let plan = Arc::new(ShapePlan::new(&self.font, direction, script, None, &[]));
        plans.push(plan.clone());
        plan
    }

    pub(super) fn covers(&self, c: char) -> bool {
        self.font.charmap().map_unicode(c).is_some()
    }

    pub(super) fn advance(&self, glyph: u16) -> f32 {
        self.font
            .glyph_metrics()
            .h_advance(harfrust::GlyphId::new(u32::from(glyph)))
            * self.scale
    }
}

pub(super) fn faces() -> &'static [Face; FACE_COUNT] {
    static FACES: OnceLock<[Face; FACE_COUNT]> = OnceLock::new();
    FACES.get_or_init(|| {
        std::array::from_fn(|index| {
            let data = DATA[index];
            let font = Font::new(data, 0).expect("a bundled font parses");
            let scale = 1000.0 / f32::from(font.units_per_em());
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
                plans: Mutex::default(),
                data,
                name: NAMES[index],
                scale,
                ascent,
                descent,
            }
        })
    })
}

pub(super) fn face_for(c: char, current: Option<usize>) -> usize {
    let faces = faces();
    if let Some(face) = current {
        if !is_strong(c) && faces[face].covers(c) {
            return face;
        }
    }
    (0..FACE_COUNT)
        .find(|&face| faces[face].covers(c))
        .or(current)
        .unwrap_or(0)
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
