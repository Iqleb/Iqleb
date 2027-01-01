use std::collections::BTreeMap;
use std::sync::Arc;

use crate::rich_content::{EmbeddedMedia, MediaId, RgbColor};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(x: f32, y: f32) -> Matrix {
        Matrix {
            e: x,
            f: y,
            ..Matrix::IDENTITY
        }
    }

    pub fn scale(x: f32, y: f32) -> Matrix {
        Matrix {
            a: x,
            d: y,
            ..Matrix::IDENTITY
        }
    }

    pub fn rotate(radians: f32) -> Matrix {
        let (sin, cos) = radians.sin_cos();
        Matrix {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn then(self, next: Matrix) -> Matrix {
        Matrix {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    pub fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

impl Segment {
    pub fn transformed(self, matrix: &Matrix) -> Segment {
        match self {
            Segment::Move(x, y) => {
                let (x, y) = matrix.apply((x, y));
                Segment::Move(x, y)
            }
            Segment::Line(x, y) => {
                let (x, y) = matrix.apply((x, y));
                Segment::Line(x, y)
            }
            Segment::Cubic(x1, y1, x2, y2, x, y) => {
                let (x1, y1) = matrix.apply((x1, y1));
                let (x2, y2) = matrix.apply((x2, y2));
                let (x, y) = matrix.apply((x, y));
                Segment::Cubic(x1, y1, x2, y2, x, y)
            }
            Segment::Close => Segment::Close,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: RgbColor,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PathOp {
    pub segments: Vec<Segment>,
    pub fill: Option<RgbColor>,
    pub stroke: Option<Stroke>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShadingGeometry {
    Axial { from: (f32, f32), to: (f32, f32) },
    Radial { center: (f32, f32), radius: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadingOp {
    pub segments: Vec<Segment>,
    pub geometry: ShadingGeometry,
    pub stops: Vec<(f32, RgbColor)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HatchOp {
    pub clip: Vec<Segment>,
    pub lines: Vec<Segment>,
    pub color: RgbColor,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageOp {
    pub media: MediaId,
    pub matrix: Matrix,
    pub clip: Option<Matrix>,
    pub outline: Option<Vec<Segment>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TiledOp {
    pub media: MediaId,
    pub matrix: Matrix,
    pub outline: Vec<Segment>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    pub text: Option<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextOp {
    pub face: usize,
    pub size: f32,
    pub color: RgbColor,
    pub matrix: Matrix,
    pub rtl: bool,
    pub width: f32,
    pub link: Option<Arc<str>>,
    pub source: String,
    pub glyphs: Vec<PlacedGlyph>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Path(PathOp),
    Shading(ShadingOp),
    Hatch(HatchOp),
    Image(ImageOp),
    Tiled(TiledOp),
    Text(TextOp),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScenePage {
    pub slide: usize,
    pub width: f32,
    pub height: f32,
    pub ops: Vec<Op>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Substitution {
    pub requested: String,
    pub used: &'static str,
    pub slides: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissingGlyphs {
    pub count: u64,
    pub first: Vec<(char, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderReport {
    pub hidden_slides: Vec<usize>,
    pub unsupported: BTreeMap<String, Vec<usize>>,
    pub downgrades: BTreeMap<String, Vec<usize>>,
    pub substitutions: Vec<Substitution>,
    pub animation_slides: Vec<usize>,
    pub transition_slides: Vec<usize>,
    pub slides_with_notes: usize,
    pub missing_glyphs: MissingGlyphs,
    substitution_index: BTreeMap<String, usize>,
}

pub const LISTED_MISSING: usize = 20;

#[cfg(test)]
thread_local! {
    pub(super) static SEARCH_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl RenderReport {
    pub(super) fn unsupported(&mut self, kind: &str, slide: usize) {
        push_slide(self.unsupported.entry(kind.to_owned()).or_default(), slide);
    }

    pub(super) fn downgrade(&mut self, feature: &str, slide: usize) {
        push_slide(
            self.downgrades.entry(feature.to_owned()).or_default(),
            slide,
        );
    }

    pub(super) fn substituted(&mut self, requested: &str, used: &'static str, slide: usize) {
        #[cfg(test)]
        SEARCH_STEPS.with(|steps| steps.set(steps.get() + 1));
        let index = match self.substitution_index.get(requested) {
            Some(&index) => index,
            None => {
                let index = self.substitutions.len();
                self.substitutions.push(Substitution {
                    requested: requested.to_owned(),
                    used,
                    slides: Vec::new(),
                });
                self.substitution_index.insert(requested.to_owned(), index);
                index
            }
        };
        push_slide(&mut self.substitutions[index].slides, slide);
    }

    pub(super) fn missing(&mut self, c: char, slide: usize) {
        self.missing_glyphs.count += 1;
        if self.missing_glyphs.first.len() < LISTED_MISSING {
            self.missing_glyphs.first.push((c, slide));
        }
    }
}

fn push_slide(slides: &mut Vec<usize>, slide: usize) {
    if slides.last() != Some(&slide) {
        slides.push(slide);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentInfo {
    pub title: Option<String>,
    pub author: Option<String>,
}

#[derive(Debug)]
pub struct Scene<'a> {
    pub pages: Vec<ScenePage>,
    pub info: DocumentInfo,
    pub report: RenderReport,
    pub(super) media: &'a BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) limits: super::RenderLimits,
}
