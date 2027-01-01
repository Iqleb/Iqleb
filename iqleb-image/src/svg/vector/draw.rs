use std::collections::HashMap;
use std::fmt::Write;

use tiny_skia::{Path, PathSegment, Point, Transform};
use usvg::{BlendMode, ClipPath, FillRule, LineCap, LineJoin, Node, PaintOrder};

use super::super::render::Meter;
use super::affine::Affine;
use super::paint::Ink;
use super::stream::{fixed, num, Stream};
use super::{
    deflate, Abort, Built, PictureReason, RasterKind, VectorObject, MAX_RASTERISED_PARTS,
    MAX_VECTOR_CONTENT_BYTES, MAX_VECTOR_OBJECTS, RANGE,
};

pub(super) type Drawn = Result<(), Abort>;

pub(super) struct Draw<'a> {
    pub(super) cancelled: &'a (dyn Fn() -> bool + Sync),
    pub(super) canvas: (u32, u32),
    pub(super) scale: &'a (dyn Fn() -> f32 + Sync),
    pub(super) objects: Vec<VectorObject>,
    pub(super) parts: Vec<RasterKind>,
    pub(super) raster_bytes_left: u64,
    pub(super) raster_limit: u64,
    pub(super) meter: Meter<'a>,
    pub(super) shadings: HashMap<usize, usize>,
    pub(super) patterns: HashMap<(usize, String), usize>,
    shapes: usize,
    spent: usize,
}

pub(super) fn in_range(values: &[f32]) -> bool {
    values.iter().all(|value| value.abs() <= RANGE)
}

pub(super) fn transform_in_range(transform: Transform) -> bool {
    in_range(&[
        transform.sx,
        transform.ky,
        transform.kx,
        transform.sy,
        transform.tx,
        transform.ty,
    ])
}

fn blend_name(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal | BlendMode::PlusLighter => "Normal",
        BlendMode::Multiply => "Multiply",
        BlendMode::Screen => "Screen",
        BlendMode::Overlay => "Overlay",
        BlendMode::Darken => "Darken",
        BlendMode::Lighten => "Lighten",
        BlendMode::ColorDodge => "ColorDodge",
        BlendMode::ColorBurn => "ColorBurn",
        BlendMode::HardLight => "HardLight",
        BlendMode::SoftLight => "SoftLight",
        BlendMode::Difference => "Difference",
        BlendMode::Exclusion => "Exclusion",
        BlendMode::Hue => "Hue",
        BlendMode::Saturation => "Saturation",
        BlendMode::Color => "Color",
        BlendMode::Luminosity => "Luminosity",
    }
}

fn point(transform: Transform, mut at: Point) -> String {
    transform.map_point(&mut at);
    format!("{} {}", num(f64::from(at.x)), num(f64::from(at.y)))
}

pub(super) fn write_path(out: &mut String, data: &Path, transform: Transform) {
    let mut current = Point::zero();
    for segment in data.segments() {
        let _ = match segment {
            PathSegment::MoveTo(to) => {
                current = to;
                writeln!(out, "{} m", point(transform, to))
            }
            PathSegment::LineTo(to) => {
                current = to;
                writeln!(out, "{} l", point(transform, to))
            }
            PathSegment::QuadTo(control, to) => {
                let toward = |from: Point| {
                    Point::from_xy(
                        from.x + (control.x - from.x) * 2.0 / 3.0,
                        from.y + (control.y - from.y) * 2.0 / 3.0,
                    )
                };
                let first = toward(current);
                let second = toward(to);
                current = to;
                writeln!(
                    out,
                    "{} {} {} c",
                    point(transform, first),
                    point(transform, second),
                    point(transform, to)
                )
            }
            PathSegment::CubicTo(first, second, to) => {
                current = to;
                writeln!(
                    out,
                    "{} {} {} c",
                    point(transform, first),
                    point(transform, second),
                    point(transform, to)
                )
            }
            PathSegment::Close => writeln!(out, "h"),
        };
    }
}

struct ClipChain<'t> {
    shapes: Vec<(&'t usvg::Path, Transform)>,
    hides: bool,
}

fn clip_chain<'t>(clip: &'t ClipPath, chain: &mut ClipChain<'t>) -> bool {
    let mut paths = Vec::new();
    for node in clip.root().children() {
        match node {
            Node::Path(path) if path.is_visible() && path.fill().is_some() => paths.push(&**path),
            Node::Path(path) if !path.is_visible() || path.fill().is_none() => {}
            _ => return false,
        }
    }
    let transform = clip.transform();
    let bounds = paths.first().map(|path| path.data().bounds());
    let in_bounds = bounds.is_none_or(|bounds| {
        in_range(&[bounds.left(), bounds.top(), bounds.right(), bounds.bottom()])
    });
    if paths.len() > 1 || !in_bounds || !transform_in_range(transform) {
        return false;
    }
    match paths.first() {
        Some(path) => chain.shapes.push((path, transform)),
        None => chain.hides = true,
    }
    clip.clip_path()
        .is_none_or(|nested| clip_chain(nested, chain))
}

impl<'a> Draw<'a> {
    pub(super) fn new(
        width: u32,
        height: u32,
        scale: &'a (dyn Fn() -> f32 + Sync),
        cancelled: &'a (dyn Fn() -> bool + Sync),
    ) -> Self {
        let raster_limit = crate::guard::decode_alloc_bytes(crate::guard::Decoding::Still(Some(
            image::ImageFormat::Png,
        )));
        Draw {
            cancelled,
            canvas: (width, height),
            scale,
            objects: Vec::new(),
            parts: Vec::new(),
            raster_bytes_left: raster_limit,
            raster_limit,
            meter: Meter::new(cancelled),
            shadings: HashMap::new(),
            patterns: HashMap::new(),
            shapes: 0,
            spent: 0,
        }
    }

    pub(super) fn run(mut self, tree: &usvg::Tree) -> Result<Built, Abort> {
        let mut stream = Stream::default();
        self.children(
            &mut stream,
            tree.root(),
            tree.root().abs_transform(),
            Affine::IDENTITY,
        )?;
        self.spend(0)?;
        let (width, height) = self.canvas;
        let dictionary = format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 {width} {height}] /Matrix [1 0 0 -1 0 {height}] \
             /Resources {} /Filter /FlateDecode",
            stream.resources()
        );
        let form = self.add(VectorObject {
            dictionary,
            data: Some(deflate(stream.content.as_bytes())),
        })?;
        Ok(Built {
            objects: self.objects,
            form,
            parts: self.parts,
            shapes: self.shapes,
        })
    }

    pub(super) fn add(&mut self, object: VectorObject) -> Result<usize, Abort> {
        if self.objects.len() >= MAX_VECTOR_OBJECTS {
            return Err(Abort::Picture(PictureReason::TooComplex));
        }
        self.objects.push(object);
        Ok(self.objects.len() - 1)
    }

    pub(super) fn poll(&self) -> Drawn {
        if (self.cancelled)() {
            return Err(Abort::Cancelled);
        }
        Ok(())
    }

    fn spend(&mut self, bytes: usize) -> Drawn {
        self.spent = self.spent.saturating_add(bytes);
        if self.spent > MAX_VECTOR_CONTENT_BYTES || self.parts.len() > MAX_RASTERISED_PARTS {
            return Err(Abort::Picture(PictureReason::TooComplex));
        }
        Ok(())
    }

    fn children(
        &mut self,
        stream: &mut Stream,
        group: &usvg::Group,
        abs: Transform,
        rel: Affine,
    ) -> Drawn {
        for node in group.children() {
            self.poll()?;
            let drawn = match node {
                Node::Group(child) => self.group(stream, child, rel),
                Node::Path(path) => self.path(stream, path, rel),
                Node::Text(text) => self.group(stream, text.flattened(), rel),
                Node::Image(_) => Err(Abort::Raster(RasterKind::Picture)),
            };
            match drawn {
                Err(Abort::Raster(kind)) => self.picture(stream, node, abs, kind)?,
                other => other?,
            }
        }
        Ok(())
    }

    fn group(&mut self, stream: &mut Stream, group: &usvg::Group, rel: Affine) -> Drawn {
        if !group.has_children() {
            return Ok(());
        }
        let mut chain = ClipChain {
            shapes: Vec::new(),
            hides: false,
        };
        let fault = if !group.filters().is_empty() {
            Some(RasterKind::Filter)
        } else if group.mask().is_some() {
            Some(RasterKind::Mask)
        } else if group
            .clip_path()
            .is_some_and(|clip| !clip_chain(clip, &mut chain))
        {
            Some(RasterKind::Clip)
        } else if !transform_in_range(group.transform()) {
            Some(RasterKind::Range)
        } else {
            None
        };
        let blend = group.blend_mode();
        if blend == BlendMode::PlusLighter || (blend != BlendMode::Normal && fault.is_some()) {
            return Err(Abort::Picture(PictureReason::BlendMode));
        }
        if let Some(kind) = fault {
            return Err(Abort::Raster(kind));
        }
        if chain.hides {
            return Ok(());
        }
        let abs = group.abs_transform();
        let opacity = f64::from(group.opacity().get());
        let frame = if opacity < 1.0 || blend != BlendMode::Normal || group.isolate() {
            match self.frame(abs) {
                Some(frame) => Some(frame),
                None => return Ok(()),
            }
        } else {
            None
        };
        let transform = Affine::from(group.transform());
        stream.content.push_str("q\n");
        if !transform.is_identity() {
            let _ = writeln!(stream.content, "{} cm", transform.operands());
        }
        for (path, clip_transform) in &chain.shapes {
            write_path(&mut stream.content, path.data(), *clip_transform);
            let rule = path.fill().map_or(FillRule::NonZero, |fill| fill.rule());
            stream.content.push_str(match rule {
                FillRule::NonZero => "W n\n",
                FillRule::EvenOdd => "W* n\n",
            });
        }
        match frame {
            Some(frame) => {
                let mut inner = Stream::default();
                self.children(&mut inner, group, abs, Affine::IDENTITY)?;
                self.spend(0)?;
                let dictionary = format!(
                    "/Type /XObject /Subtype /Form /BBox [{frame}] \
                     /Group << /S /Transparency /I true /CS /DeviceRGB >> /Resources {} /Filter /FlateDecode",
                    inner.resources()
                );
                let object = self.add(VectorObject {
                    dictionary,
                    data: Some(deflate(inner.content.as_bytes())),
                })?;
                let form = stream.xobject(object);
                let state = stream.gstate(format!(
                    "<< /ca {0} /CA {0} /BM /{1} >>",
                    num(opacity),
                    blend_name(blend)
                ));
                let _ = writeln!(stream.content, "/{state} gs\n/{form} Do");
            }
            None => self.children(stream, group, abs, transform.then(rel))?,
        }
        stream.content.push_str("Q\n");
        Ok(())
    }

    fn frame(&self, abs: Transform) -> Option<String> {
        let inverse = Affine::from(abs).invert()?;
        let (width, height) = (f64::from(self.canvas.0), f64::from(self.canvas.1));
        let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)].map(|(x, y)| {
            (
                inverse.a * x + inverse.c * y + inverse.e,
                inverse.b * x + inverse.d * y + inverse.f,
            )
        });
        let low = |pick: fn(&(f64, f64)) -> f64| corners.iter().map(pick).fold(f64::MAX, f64::min);
        let high = |pick: fn(&(f64, f64)) -> f64| corners.iter().map(pick).fold(f64::MIN, f64::max);
        let (x0, y0) = (low(|c| c.0) - 1.0, low(|c| c.1) - 1.0);
        let (x1, y1) = (high(|c| c.0) + 1.0, high(|c| c.1) + 1.0);
        let finite = [x0, y0, x1, y1].iter().all(|value| value.is_finite());
        finite.then(|| [x0, y0, x1, y1].map(|value| fixed(value, 3)).join(" "))
    }

    fn path(&mut self, stream: &mut Stream, path: &usvg::Path, rel: Affine) -> Drawn {
        if !path.is_visible() {
            return Ok(());
        }
        let (fill, stroke) = (path.fill(), path.stroke());
        if fill.is_none() && stroke.is_none() {
            return Ok(());
        }
        let bounds = path.data().bounds();
        if !in_range(&[bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]) {
            return Err(Abort::Raster(RasterKind::Range));
        }
        if stroke.is_some_and(|stroke| {
            stroke.linejoin() == LineJoin::MiterClip || !in_range(&[stroke.width().get()])
        }) {
            return Err(Abort::Raster(RasterKind::Join));
        }
        let fill_ink = fill.map(|fill| self.ink(fill.paint(), rel)).transpose()?;
        let stroke_ink = stroke
            .map(|stroke| self.ink(stroke.paint(), rel))
            .transpose()?;
        let before = stream.content.len();
        let mut data = String::new();
        write_path(&mut data, path.data(), Transform::identity());
        let fill_opacity = fill.map_or(1.0, |fill| f64::from(fill.opacity().get()));
        let stroke_opacity = stroke.map_or(1.0, |stroke| f64::from(stroke.opacity().get()));
        let even_odd = fill.is_some_and(|fill| fill.rule() == FillRule::EvenOdd);
        let paint_fill = |stream: &mut Stream, data: &str, operator: &str| {
            if let Some(ink) = &fill_ink {
                set_ink(stream, ink, false, fill_opacity);
            }
            stream.content.push_str(data);
            stream.content.push_str(operator);
            stream.content.push('\n');
        };
        stream.content.push_str("q\n");
        match (fill_ink.as_ref(), stroke_ink.as_ref(), stroke) {
            (Some(fill_ink), Some(ink), Some(stroke))
                if path.paint_order() == PaintOrder::FillAndStroke
                    && fill_opacity == 1.0
                    && stroke_opacity == 1.0 =>
            {
                set_ink(stream, fill_ink, false, 1.0);
                set_ink(stream, ink, true, 1.0);
                set_stroke_style(stream, stroke);
                stream.content.push_str(&data);
                stream
                    .content
                    .push_str(if even_odd { "B*\n" } else { "B\n" });
            }
            (fill_ink, stroke_ink, stroke) => {
                let stroke_first = path.paint_order() == PaintOrder::StrokeAndFill;
                for stroking in if stroke_first {
                    [true, false]
                } else {
                    [false, true]
                } {
                    match (stroking, stroke_ink, stroke) {
                        (true, Some(ink), Some(stroke)) => {
                            set_ink(stream, ink, true, stroke_opacity);
                            set_stroke_style(stream, stroke);
                            stream.content.push_str(&data);
                            stream.content.push_str("S\n");
                        }
                        (false, _, _) if fill_ink.is_some() => {
                            paint_fill(stream, &data, if even_odd { "f*" } else { "f" })
                        }
                        _ => {}
                    }
                }
            }
        }
        stream.content.push_str("Q\n");
        self.shapes += 1;
        self.spend(stream.content.len() - before)
    }
}

fn set_ink(stream: &mut Stream, ink: &Ink, stroking: bool, opacity: f64) {
    if opacity < 1.0 {
        let key = if stroking { "CA" } else { "ca" };
        let state = stream.gstate(format!("<< /{key} {} >>", num(opacity)));
        let _ = writeln!(stream.content, "/{state} gs");
    }
    match (ink, stroking) {
        (Ink::Rgb(color), false) => {
            let _ = writeln!(stream.content, "{color} rg");
        }
        (Ink::Rgb(color), true) => {
            let _ = writeln!(stream.content, "{color} RG");
        }
        (Ink::Pattern(object), stroking) => {
            let name = stream.pattern(*object);
            let (space, set) = if stroking {
                ("CS", "SCN")
            } else {
                ("cs", "scn")
            };
            let _ = writeln!(stream.content, "/Pattern {space}\n/{name} {set}");
        }
    }
}

fn set_stroke_style(stream: &mut Stream, stroke: &usvg::Stroke) {
    let cap = match stroke.linecap() {
        LineCap::Butt => 0,
        LineCap::Round => 1,
        LineCap::Square => 2,
    };
    let join = match stroke.linejoin() {
        LineJoin::Round => 1,
        LineJoin::Bevel => 2,
        LineJoin::Miter | LineJoin::MiterClip => 0,
    };
    let _ = writeln!(
        stream.content,
        "{} w {cap} J {join} j {} M",
        num(f64::from(stroke.width().get())),
        num(f64::from(stroke.miterlimit().get()))
    );
    if let Some(dashes) = stroke.dasharray() {
        let list: Vec<String> = dashes.iter().map(|dash| num(f64::from(*dash))).collect();
        let _ = writeln!(
            stream.content,
            "[{}] {} d",
            list.join(" "),
            num(f64::from(stroke.dashoffset()))
        );
    }
}
