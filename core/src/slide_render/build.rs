use std::collections::BTreeMap;
use std::f32::consts::PI;

use super::fonts;
use super::geometry;
use super::scene::{
    DocumentInfo, HatchOp, ImageOp, Matrix, Op, PathOp, RenderReport, Scene, ScenePage, Segment,
    ShadingGeometry, ShadingOp, Stroke, TextOp, TiledOp,
};
use super::text::{lay_out, Block, LaidLine, Style, Tabs, MAX_PARAGRAPH_CHARACTERS};
use super::{RenderError, RenderLimits};
use crate::cancel::ConversionCancellation;
use crate::rich_content::{
    AutoFit, BitmapFill, BitmapMode, Bullet, CanvasRect, CanvasSize, GradientFill,
    GradientPathKind, GradientShape, HatchFill, Image, MediaId, ObjectContent, ObjectFrame,
    Paragraph, ParagraphAlignment, ParagraphSpacing, PictureCrop, Presentation, RgbColor, Run,
    RunDetail, ShapeContent, ShapeFill, ShapeGeometry, SimpleTable, Slide, SlideElement,
    SlideObject, Spacing, TabAlignment, TabStop, TableDetail, TextAnchor, TextBody, TextDirection,
    TextStyle, FULL_CROP_THOUSANDTHS, FULL_GRADIENT_THOUSANDTHS, INHERITED_SHAPES,
};

const SHAPE_TRANSFORM: &str = "shape transform";
const READER_LOSSES: [&str; 7] = [
    INHERITED_SHAPES,
    "table cell fill",
    "shape skew",
    SHAPE_TRANSFORM,
    "picture crop",
    "bitmap fill",
    "comments",
];
const EMU_PER_POINT: f32 = 12_700.0;
const DEFAULT_SLIDE: CanvasSize = CanvasSize {
    width_emu: 12_192_000,
    height_emu: 6_858_000,
};
const DEFAULT_SIZE: f32 = 18.0;
const MAX_SIZE: f32 = 4_000.0;
const INSET_X: f32 = 7.2;
const INSET_Y: f32 = 3.6;
const DEFAULT_LINE: f32 = 0.75;
const FULL_GRADIENT: f32 = FULL_GRADIENT_THOUSANDTHS as f32;
const ANGLE_UNIT: f32 = 60_000.0;
const GAP_EM: f32 = 0.25;
const UNBOUNDED: f32 = 1.0e9;
const HATCH_STEP: f32 = 8.0;
const MAX_HATCH_LINES: f32 = 512.0;
const HATCH_LINE_WIDTH: f32 = 0.5;
const LABEL_SIZE_HALF_POINTS: u16 = 24;
const UNDERLINE_OFFSET_EM: f32 = 0.12;
const UNDERLINE_THICKNESS_EM: f32 = 0.06;
const STRIKE_OFFSET_EM: f32 = -0.3;
const SCRIPT_SCALE: f32 = 2.0 / 3.0;
const BASELINE_UNIT: f32 = 100_000.0;
const BLACK: RgbColor = RgbColor {
    red: 0,
    green: 0,
    blue: 0,
};
const PLACEHOLDER_FILL: RgbColor = RgbColor {
    red: 235,
    green: 235,
    blue: 235,
};
const PLACEHOLDER_LINE: RgbColor = RgbColor {
    red: 128,
    green: 128,
    blue: 128,
};
const PLACEHOLDER_HATCH: RgbColor = RgbColor {
    red: 175,
    green: 175,
    blue: 175,
};
const PLACEHOLDER_TEXT: RgbColor = RgbColor {
    red: 64,
    green: 64,
    blue: 64,
};

type Bounds = (f32, f32, f32, f32);

#[derive(Clone, Copy)]
struct BoxText {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    anchor: TextAnchor,
}

impl BoxText {
    const DEFAULT: Self = Self {
        left: INSET_X,
        top: INSET_Y,
        right: INSET_X,
        bottom: INSET_Y,
        anchor: TextAnchor::Top,
    };

    fn of(body: &TextBody) -> Self {
        let inset = |emu: Option<i64>, default: f32| emu.map_or(default, points);
        Self {
            left: inset(body.insets.left_emu, INSET_X),
            top: inset(body.insets.top_emu, INSET_Y),
            right: inset(body.insets.right_emu, INSET_X),
            bottom: inset(body.insets.bottom_emu, INSET_Y),
            anchor: body.anchor.unwrap_or(TextAnchor::Top),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Marks<'a> {
    details: &'a [RunDetail],
    tabs: &'a [TabStop],
}

struct Para<'a> {
    runs: &'a [Run],
    details: &'a [RunDetail],
    tabs: &'a [TabStop],
    align: ParagraphAlignment,
    rtl: bool,
    margin_left: f32,
    indent: f32,
    marker: Option<String>,
    spacing: ParagraphSpacing,
}

struct FlowLine {
    line: LaidLine,
    top: f32,
    offset: f32,
    align: ParagraphAlignment,
}

struct Marker {
    line: LaidLine,
    first_line: usize,
    offset: f32,
    rtl: bool,
}

struct Flowed {
    lines: Vec<FlowLine>,
    markers: Vec<Marker>,
    height: f32,
}

struct Builder<'a> {
    presentation: &'a Presentation,
    limits: &'a RenderLimits,
    cancellation: &'a ConversionCancellation,
    report: RenderReport,
    pictures: BTreeMap<MediaId, bool>,
    glyphs: u64,
    characters: u64,
    slide: usize,
}

pub(super) fn build<'a>(
    presentation: &'a Presentation,
    limits: &RenderLimits,
    cancellation: &ConversionCancellation,
) -> Result<Scene<'a>, RenderError> {
    build_slides(presentation, limits, cancellation, None)
}

pub(super) fn build_slides<'a>(
    presentation: &'a Presentation,
    limits: &RenderLimits,
    cancellation: &ConversionCancellation,
    only: Option<usize>,
) -> Result<Scene<'a>, RenderError> {
    presentation
        .validate()
        .map_err(|error| RenderError::Invalid(format!("{error:?}")))?;
    if presentation.slides.len() > limits.slides {
        return Err(RenderError::Limit {
            what: "slides",
            limit: limits.slides as u64,
        });
    }
    if let Some(index) = only {
        if index >= presentation.slides.len() {
            return Err(RenderError::NoSuchSlide(index + 1));
        }
    }
    let mut builder = Builder {
        presentation,
        limits,
        cancellation,
        report: RenderReport::default(),
        pictures: BTreeMap::new(),
        glyphs: 0,
        characters: 0,
        slide: 0,
    };
    let mut pages = Vec::new();
    for (index, slide) in presentation.slides.iter().enumerate() {
        if only.is_some_and(|only| only != index) {
            continue;
        }
        builder.check_cancelled()?;
        builder.slide = index + 1;
        pages.push(builder.page(slide)?);
    }
    Ok(Scene {
        pages,
        info: DocumentInfo {
            title: presentation.metadata.title.clone(),
            author: (!presentation.metadata.authors.is_empty())
                .then(|| presentation.metadata.authors.join(", ")),
        },
        report: builder.report,
        media: &presentation.media,
        limits: limits.clone(),
    })
}

fn points(emu: i64) -> f32 {
    emu as f32 / EMU_PER_POINT
}

fn rect(bounds: CanvasRect) -> Bounds {
    (
        points(bounds.x_emu),
        points(bounds.y_emu),
        points(bounds.width_emu).max(0.0),
        points(bounds.height_emu).max(0.0),
    )
}

fn frame_matrix(
    (x, y, w, h): Bounds,
    flip_horizontal: bool,
    flip_vertical: bool,
    degrees: f32,
) -> Matrix {
    let flip = Matrix::scale(
        if flip_horizontal { -1.0 } else { 1.0 },
        if flip_vertical { -1.0 } else { 1.0 },
    )
    .then(Matrix::translate(
        if flip_horizontal { w } else { 0.0 },
        if flip_vertical { h } else { 0.0 },
    ));
    flip.then(Matrix::translate(-w / 2.0, -h / 2.0))
        .then(Matrix::rotate(degrees * PI / 180.0))
        .then(Matrix::translate(w / 2.0 + x, h / 2.0 + y))
}

fn text_matrix(bounds: Bounds, degrees: f32) -> Matrix {
    frame_matrix(bounds, false, false, degrees)
}

fn stroke_of(color: RgbColor, width: f32) -> Option<Stroke> {
    Some(Stroke { color, width })
}

impl Builder<'_> {
    fn check_cancelled(&self) -> Result<(), RenderError> {
        if self.cancellation.is_cancelled() {
            Err(RenderError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn page(&mut self, slide: &Slide) -> Result<ScenePage, RenderError> {
        let size = slide
            .canvas
            .or(self.presentation.slide_size)
            .unwrap_or(DEFAULT_SLIDE);
        let (width, height) = (points(size.width_emu), points(size.height_emu));
        let largest = self.limits.page_points;
        if width <= 0.0 || height <= 0.0 || width > largest || height > largest {
            return Err(RenderError::Limit {
                what: "slide size in points",
                limit: largest as u64,
            });
        }
        if slide.hidden {
            self.report.hidden_slides.push(self.slide);
        }
        for diagnostic in &self.presentation.diagnostics {
            if diagnostic.location.slide != u32::try_from(self.slide).ok() {
                continue;
            }
            let construct = diagnostic.construct.as_str();
            let listed = READER_LOSSES.into_iter().find(|&loss| {
                construct == loss || (loss == SHAPE_TRANSFORM && construct.starts_with(loss))
            });
            if let Some(loss) = listed {
                self.report.downgrade(loss, self.slide);
            }
        }
        if slide.has_animation {
            self.report.animation_slides.push(self.slide);
        }
        if slide.has_transition {
            self.report.transition_slides.push(self.slide);
        }
        if !slide.notes.is_empty() {
            self.report.slides_with_notes += 1;
        }
        let mut ops = Vec::new();
        match &slide.background {
            Some(ShapeFill::Solid(color)) => self.path(
                geometry::rectangle(0.0, 0.0, width, height),
                &text_matrix((0.0, 0.0, width, height), 0.0),
                Some(*color),
                None,
                &mut ops,
            ),
            Some(ShapeFill::Gradient(gradient)) => self.shading(
                geometry::rectangle(0.0, 0.0, width, height),
                &text_matrix((0.0, 0.0, width, height), 0.0),
                gradient,
                (0.0, 0.0, width, height),
                &mut ops,
            ),
            Some(ShapeFill::Hatch(hatch)) => self.hatch(
                geometry::rectangle(0.0, 0.0, width, height),
                &text_matrix((0.0, 0.0, width, height), 0.0),
                hatch,
                (width, height),
                &mut ops,
            ),
            Some(ShapeFill::Bitmap(bitmap)) => self.bitmap(
                geometry::rectangle(0.0, 0.0, width, height),
                &text_matrix((0.0, 0.0, width, height), 0.0),
                bitmap,
                (width, height),
                &mut ops,
            )?,
            Some(ShapeFill::Unsupported(kind)) => {
                self.report
                    .downgrade(&format!("{kind} background"), self.slide);
            }
            Some(ShapeFill::None) | None => {}
        }
        let mut objects = 0usize;
        for element in &slide.elements {
            self.element(element, (width, height), &mut objects, &mut ops)?;
        }
        Ok(ScenePage {
            slide: self.slide,
            width,
            height,
            ops,
        })
    }

    fn element(
        &mut self,
        element: &SlideElement,
        page: (f32, f32),
        objects: &mut usize,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        let area = |position: &Option<CanvasRect>| {
            position.map_or(
                (
                    36.0,
                    36.0,
                    (page.0 - 72.0).max(1.0),
                    (page.1 - 72.0).max(1.0),
                ),
                rect,
            )
        };
        match element {
            SlideElement::Paragraph {
                paragraph,
                position,
            } => {
                let bounds = area(position);
                let paras = [self.para(
                    paragraph,
                    0.0,
                    0.0,
                    true,
                    ParagraphSpacing::default(),
                    Marks::default(),
                )];
                self.text_box(
                    &paras,
                    AutoFit::Unspecified,
                    BoxText::DEFAULT,
                    bounds,
                    &text_matrix(bounds, 0.0),
                    ops,
                )
            }
            SlideElement::Table { table, position } => {
                let bounds = area(position);
                self.table(table, None, bounds, &text_matrix(bounds, 0.0), ops)
            }
            SlideElement::Image { image, position } => {
                self.picture(image, area(position), ObjectFrame::default(), None, ops)
            }
            SlideElement::Object(object) => self.object(object, objects, ops),
        }
    }

    fn object(
        &mut self,
        object: &SlideObject,
        objects: &mut usize,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        self.check_cancelled()?;
        *objects += 1;
        if *objects > self.limits.objects_per_slide {
            return Err(RenderError::Limit {
                what: "objects per slide",
                limit: self.limits.objects_per_slide as u64,
            });
        }
        if let ObjectContent::Group(children) = &object.content {
            return children
                .iter()
                .try_for_each(|child| self.object(child, objects, ops));
        }
        let Some(bounds) = object.frame.bounds.map(rect) else {
            self.report.downgrade("object without a frame", self.slide);
            return Ok(());
        };
        let degrees = object.frame.rotation_60000ths as f32 / 60_000.0;
        match &object.content {
            ObjectContent::Shape(shape) => self.shape(shape, bounds, &object.frame, degrees, ops),
            ObjectContent::Picture(image) => {
                self.picture(image, bounds, object.frame, object.detail.crop, ops)
            }
            ObjectContent::Table(table) => self.table(
                table,
                object.detail.table.as_ref(),
                bounds,
                &text_matrix(bounds, degrees),
                ops,
            ),
            ObjectContent::Unsupported(unsupported) => {
                let label = unsupported.kind.token();
                self.report.unsupported(label, self.slide);
                self.placeholder(label, bounds, &object.frame, degrees, ops)
            }
            ObjectContent::Group(_) => Ok(()),
        }
    }

    fn shape(
        &mut self,
        shape: &ShapeContent,
        bounds: Bounds,
        frame: &ObjectFrame,
        degrees: f32,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        let (_, _, w, h) = bounds;
        let matrix = frame_matrix(bounds, frame.flip_horizontal, frame.flip_vertical, degrees);
        let fill = match &shape.fill {
            ShapeFill::Solid(color) => Some(*color),
            ShapeFill::None
            | ShapeFill::Gradient(_)
            | ShapeFill::Hatch(_)
            | ShapeFill::Bitmap(_) => None,
            ShapeFill::Unsupported(kind) => {
                self.report.downgrade(&format!("{kind} fill"), self.slide);
                None
            }
        };
        let stroke = shape.stroke.and_then(|stroke| {
            stroke_of(
                stroke.color.unwrap_or(BLACK),
                stroke.width_emu.map_or(DEFAULT_LINE, points),
            )
        });
        match &shape.geometry {
            ShapeGeometry::Preset(preset) => {
                let segments = geometry::preset(*preset, w, h);
                self.outline(segments, &matrix, shape, fill, stroke, (w, h), ops)?;
            }
            ShapeGeometry::Path(path) => {
                let segments = geometry::custom(path, w, h);
                self.outline(segments, &matrix, shape, fill, stroke, (w, h), ops)?;
            }
            ShapeGeometry::Line => {
                let stroke = stroke.or_else(|| stroke_of(BLACK, DEFAULT_LINE));
                self.path(geometry::line(w, h), &matrix, None, stroke, ops);
            }
            ShapeGeometry::Unsupported(token) => {
                self.report
                    .unsupported(&format!("shape {token}"), self.slide);
                self.placeholder("shape", bounds, frame, degrees, ops)?;
            }
        }
        if let Some(body) = shape.text.as_ref() {
            let turned = degrees + body.rotation_60000ths as f32 / ANGLE_UNIT;
            self.body(body, bounds, &text_matrix(bounds, turned), ops)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn outline(
        &mut self,
        segments: Vec<Segment>,
        matrix: &Matrix,
        shape: &ShapeContent,
        fill: Option<RgbColor>,
        stroke: Option<Stroke>,
        (w, h): (f32, f32),
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        if let ShapeFill::Gradient(gradient) = &shape.fill {
            self.shading(segments.clone(), matrix, gradient, (0.0, 0.0, w, h), ops);
        }
        if let ShapeFill::Hatch(hatch) = &shape.fill {
            self.hatch(segments.clone(), matrix, hatch, (w, h), ops);
        }
        if let ShapeFill::Bitmap(bitmap) = &shape.fill {
            self.bitmap(segments.clone(), matrix, bitmap, (w, h), ops)?;
        }
        self.path(segments, matrix, fill, stroke, ops);
        Ok(())
    }

    fn bitmap(
        &mut self,
        segments: Vec<Segment>,
        matrix: &Matrix,
        fill: &BitmapFill,
        (w, h): (f32, f32),
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        if !self.picture_decodes(&fill.media)? {
            self.report
                .downgrade("bitmap fill (undecodable picture)", self.slide);
            return Ok(());
        }
        let outline: Vec<Segment> = segments
            .into_iter()
            .map(|segment| segment.transformed(matrix))
            .collect();
        ops.push(match fill.mode {
            BitmapMode::Stretch => Op::Image(ImageOp {
                media: fill.media.clone(),
                matrix: Matrix::scale(w, h).then(*matrix),
                clip: None,
                outline: Some(outline),
            }),
            BitmapMode::Tile(tile) => Op::Tiled(TiledOp {
                media: fill.media.clone(),
                matrix: Matrix::scale(points(tile.width_emu), points(tile.height_emu))
                    .then(Matrix::translate(
                        points(tile.offset_x_emu),
                        points(tile.offset_y_emu),
                    ))
                    .then(*matrix),
                outline,
            }),
        });
        Ok(())
    }

    fn path(
        &mut self,
        segments: Vec<Segment>,
        matrix: &Matrix,
        fill: Option<RgbColor>,
        stroke: Option<Stroke>,
        ops: &mut Vec<Op>,
    ) {
        if fill.is_none() && stroke.is_none() {
            return;
        }
        ops.push(Op::Path(PathOp {
            segments: segments
                .into_iter()
                .map(|segment| segment.transformed(matrix))
                .collect(),
            fill,
            stroke,
        }));
    }

    fn shading(
        &mut self,
        segments: Vec<Segment>,
        matrix: &Matrix,
        gradient: &GradientFill,
        (x, y, w, h): Bounds,
        ops: &mut Vec<Op>,
    ) {
        let stops: Vec<(f32, RgbColor)> = gradient
            .stops
            .iter()
            .map(|stop| (stop.position_thousandths as f32 / FULL_GRADIENT, stop.color))
            .collect();
        let center = (x + w / 2.0, y + h / 2.0);
        let geometry = match gradient.shape {
            GradientShape::Linear { angle_60000ths } => {
                let angle = (angle_60000ths as f32 / ANGLE_UNIT).to_radians();
                let (dy, dx) = angle.sin_cos();
                let half = (w * dx.abs() + h * dy.abs()) / 2.0;
                ShadingGeometry::Axial {
                    from: matrix.apply((center.0 - dx * half, center.1 - dy * half)),
                    to: matrix.apply((center.0 + dx * half, center.1 + dy * half)),
                }
            }
            GradientShape::Path { kind, focus } => {
                if kind != GradientPathKind::Circle {
                    self.report
                        .downgrade("rectangular gradient (drawn circular)", self.slide);
                }
                let share = |near: u32, far: u32| {
                    (near + FULL_GRADIENT_THOUSANDTHS - far) as f32 / (2.0 * FULL_GRADIENT)
                };
                let focus_x = x + w * share(focus.left_thousandths, focus.right_thousandths);
                let focus_y = y + h * share(focus.top_thousandths, focus.bottom_thousandths);
                let reach =
                    |edge: f32, size: f32, at: f32| (at - edge).abs().max((edge + size - at).abs());
                ShadingGeometry::Radial {
                    center: matrix.apply((focus_x, focus_y)),
                    radius: reach(x, w, focus_x).hypot(reach(y, h, focus_y)),
                }
            }
        };
        let degenerate = match geometry {
            ShadingGeometry::Axial { from, to } => (to.0 - from.0).hypot(to.1 - from.1) < 1e-3,
            ShadingGeometry::Radial { radius, .. } => radius < 1e-3,
        };
        if degenerate {
            let last = stops.last().map(|stop| stop.1);
            self.path(segments, matrix, last, None, ops);
            return;
        }
        ops.push(Op::Shading(ShadingOp {
            segments: segments
                .into_iter()
                .map(|segment| segment.transformed(matrix))
                .collect(),
            geometry,
            stops,
        }));
    }

    fn hatch(
        &mut self,
        segments: Vec<Segment>,
        matrix: &Matrix,
        fill: &HatchFill,
        (w, h): (f32, f32),
        ops: &mut Vec<Op>,
    ) {
        if let Some(background) = fill.background {
            self.path(segments.clone(), matrix, Some(background), None, ops);
        }
        let radius = w.hypot(h) / 2.0;
        let spacing = points(fill.spacing_emu).max(2.0 * radius / MAX_HATCH_LINES);
        let steps = (radius / spacing).floor() as i32;
        let mut lines = Vec::new();
        for turn in 0..=u8::from(fill.crossed) {
            let angle = (f32::from(fill.angle_tenths) / 10.0 + 90.0 * f32::from(turn)).to_radians();
            let (sin, cos) = angle.sin_cos();
            for step in -steps..=steps {
                let offset = step as f32 * spacing;
                let centre = (w / 2.0 + sin * offset, h / 2.0 + cos * offset);
                lines.push(
                    Segment::Move(centre.0 - cos * radius, centre.1 + sin * radius)
                        .transformed(matrix),
                );
                lines.push(
                    Segment::Line(centre.0 + cos * radius, centre.1 - sin * radius)
                        .transformed(matrix),
                );
            }
        }
        ops.push(Op::Hatch(HatchOp {
            clip: segments
                .into_iter()
                .map(|segment| segment.transformed(matrix))
                .collect(),
            lines,
            color: fill.color,
            width: HATCH_LINE_WIDTH,
        }));
    }

    fn placeholder(
        &mut self,
        label: &str,
        bounds: Bounds,
        frame: &ObjectFrame,
        degrees: f32,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        let (_, _, w, h) = bounds;
        let matrix = frame_matrix(bounds, frame.flip_horizontal, frame.flip_vertical, degrees);
        self.path(
            geometry::rectangle(0.0, 0.0, w, h),
            &matrix,
            Some(PLACEHOLDER_FILL),
            stroke_of(PLACEHOLDER_LINE, DEFAULT_LINE),
            ops,
        );
        self.path(
            geometry::hatch(w, h, HATCH_STEP),
            &matrix,
            None,
            stroke_of(PLACEHOLDER_HATCH, 0.5),
            ops,
        );
        let runs = [Run {
            text: label.to_owned(),
            style: TextStyle {
                font_family: Some("Noto Sans".to_owned()),
                font_size_half_points: Some(LABEL_SIZE_HALF_POINTS),
                color: Some(PLACEHOLDER_TEXT),
                ..TextStyle::default()
            },
            link: None,
            image: None,
        }];
        let paras = [Para {
            runs: &runs,
            details: &[],
            tabs: &[],
            align: ParagraphAlignment::Center,
            rtl: false,
            margin_left: 0.0,
            indent: 0.0,
            marker: None,
            spacing: ParagraphSpacing::default(),
        }];
        let flowed = self.flow(&paras, AutoFit::Unspecified, w.max(1.0))?;
        let top = ((h - flowed.height) / 2.0).max(0.0);
        self.draw(flowed, (0.0, top, w), &text_matrix(bounds, degrees), ops);
        Ok(())
    }

    fn picture(
        &mut self,
        image: &Image,
        bounds: Bounds,
        frame: ObjectFrame,
        crop: Option<PictureCrop>,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        let degrees = if frame.rotation_60000ths != 0 {
            frame.rotation_60000ths as f32 / 60_000.0
        } else {
            f32::from(image.rotation_degrees)
        };
        if !self.picture_decodes(&image.media)? {
            self.report.unsupported("picture-undecodable", self.slide);
            return self.placeholder("picture", bounds, &frame, degrees, ops);
        }
        let (_, _, w, h) = bounds;
        let placed = Matrix::scale(w, h).then(frame_matrix(
            bounds,
            frame.flip_horizontal || image.flip_horizontal,
            frame.flip_vertical || image.flip_vertical,
            degrees,
        ));
        let (matrix, clip) = match crop {
            Some(crop) => {
                let share = |thousandths: u32| thousandths as f32 / FULL_CROP_THOUSANDTHS as f32;
                let (left, top) = (share(crop.left_thousandths), share(crop.top_thousandths));
                let kept_x = 1.0 - left - share(crop.right_thousandths);
                let kept_y = 1.0 - top - share(crop.bottom_thousandths);
                let (scale_x, scale_y) = (1.0 / kept_x, 1.0 / kept_y);
                let source = Matrix {
                    a: scale_x,
                    b: 0.0,
                    c: 0.0,
                    d: scale_y,
                    e: -left * scale_x,
                    f: -top * scale_y,
                };
                (source.then(placed), Some(placed))
            }
            None => (placed, None),
        };
        ops.push(Op::Image(ImageOp {
            media: image.media.clone(),
            matrix,
            clip,
            outline: None,
        }));
        Ok(())
    }

    fn picture_decodes(&mut self, media: &MediaId) -> Result<bool, RenderError> {
        if let Some(&decodes) = self.pictures.get(media) {
            return Ok(decodes);
        }
        let Some(embedded) = self.presentation.media.get(media) else {
            return Ok(false);
        };
        let decodes = match iqleb_image::read_header_from_memory(&embedded.bytes) {
            Err(_) => false,
            Ok(header) => {
                let pixels = u64::from(header.width) * u64::from(header.height);
                if pixels > self.limits.picture_pixels {
                    return Err(RenderError::Limit {
                        what: "pixels in one picture",
                        limit: self.limits.picture_pixels,
                    });
                }
                iqleb_image::decode_from_memory(&embedded.bytes).is_ok()
            }
        };
        self.pictures.insert(media.clone(), decodes);
        Ok(decodes)
    }

    fn table(
        &mut self,
        table: &SimpleTable,
        detail: Option<&TableDetail>,
        bounds: Bounds,
        matrix: &Matrix,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        let (_, _, w, h) = bounds;
        let columns = table
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        if columns == 0 {
            return Ok(());
        }
        let shares = |authored: Option<&Vec<i64>>, count: usize, extent: f32| -> Vec<f32> {
            let total: i64 = authored.map_or(0, |values| values.iter().sum());
            match authored {
                Some(values) if values.len() == count && total > 0 => values
                    .iter()
                    .map(|value| extent * *value as f32 / total as f32)
                    .collect(),
                _ => Vec::new(),
            }
        };
        let widths = shares(detail.map(|detail| &detail.column_widths_emu), columns, w);
        let heights = shares(
            detail.map(|detail| &detail.row_heights_emu),
            table.rows.len(),
            h,
        );
        let even_width = w / columns as f32;
        let even_height = h / table.rows.len() as f32;
        let width_of = |column: usize| {
            widths
                .get(column)
                .copied()
                .filter(|width| *width > 0.0)
                .unwrap_or(even_width)
        };
        let minimum_of = |row: usize| {
            heights
                .get(row)
                .copied()
                .filter(|height| *height > 0.0)
                .unwrap_or(even_height)
        };
        let extent_of = |row: usize, column: usize| {
            detail
                .and_then(|detail| detail.span_at(row, column))
                .filter(|span| span.row == row && span.column == column)
                .map_or((1, 1), |span| {
                    (
                        span.rows.min(table.rows.len() - row),
                        span.columns.min(columns - column),
                    )
                })
        };
        let covered = |row: usize, column: usize| {
            detail
                .and_then(|detail| detail.span_at(row, column))
                .is_some_and(|span| (span.row, span.column) != (row, column))
        };
        let width_over =
            |column: usize, count: usize| -> f32 { (column..column + count).map(width_of).sum() };
        let mut flowed: Vec<Vec<Option<Flowed>>> = Vec::new();
        let mut heights = Vec::new();
        for (row_index, row) in table.rows.iter().enumerate() {
            self.check_cancelled()?;
            let mut cells = Vec::new();
            let mut height = minimum_of(row_index);
            for (column, cell) in row.cells.iter().enumerate() {
                if covered(row_index, column) {
                    cells.push(None);
                    continue;
                }
                let paras: Vec<Para> = cell
                    .paragraphs
                    .iter()
                    .map(|paragraph| {
                        self.para(
                            paragraph,
                            0.0,
                            0.0,
                            true,
                            ParagraphSpacing::default(),
                            Marks::default(),
                        )
                    })
                    .collect();
                let (rows, spanned) = extent_of(row_index, column);
                let inner = (width_over(column, spanned) - 2.0 * INSET_X).max(1.0);
                let cell = self.flow(&paras, AutoFit::Unspecified, inner)?;
                if rows == 1 {
                    height = height.max(cell.height + 2.0 * INSET_Y);
                }
                cells.push(Some(cell));
            }
            heights.push(height);
            flowed.push(cells);
        }
        for (row_index, cells) in flowed.iter().enumerate() {
            for (column, cell) in cells.iter().enumerate() {
                let (rows, _) = extent_of(row_index, column);
                if let (Some(cell), true) = (cell, rows > 1) {
                    let last = row_index + rows - 1;
                    let have: f32 = heights[row_index..=last].iter().sum();
                    heights[last] += (cell.height + 2.0 * INSET_Y - have).max(0.0);
                }
            }
        }
        let bordered = detail.is_some_and(|detail| !detail.cell_borders.is_empty());
        let mut frames = Vec::new();
        let mut top = 0.0f32;
        for (row_index, cells) in flowed.into_iter().enumerate() {
            let mut left = 0.0f32;
            for (column, cell) in cells.into_iter().enumerate() {
                let origin = left;
                left += width_of(column);
                let Some(cell) = cell else { continue };
                let (rows, spanned) = extent_of(row_index, column);
                let (cell_width, cell_height) = (
                    width_over(column, spanned),
                    heights[row_index..row_index + rows].iter().sum::<f32>(),
                );
                let gradient = detail
                    .and_then(|detail| detail.cell_gradients.get(row_index))
                    .and_then(|gradients| gradients.get(column))
                    .and_then(Option::as_ref);
                if let Some(gradient) = gradient {
                    self.shading(
                        geometry::rectangle(origin, top, cell_width, cell_height),
                        matrix,
                        gradient,
                        (origin, top, cell_width, cell_height),
                        ops,
                    );
                }
                let fill = detail
                    .and_then(|detail| detail.cell_fills.get(row_index))
                    .and_then(|fills| fills.get(column))
                    .copied()
                    .flatten()
                    .filter(|_| gradient.is_none());
                self.path(
                    geometry::rectangle(origin, top, cell_width, cell_height),
                    matrix,
                    fill,
                    stroke_of(BLACK, 0.5).filter(|_| !bordered),
                    ops,
                );
                if bordered {
                    frames.push((
                        (row_index, column),
                        (rows, spanned),
                        (origin, top),
                        (cell_width, cell_height),
                    ));
                }
                let inner = (cell_width - 2.0 * INSET_X).max(1.0);
                self.draw(cell, (origin + INSET_X, top + INSET_Y, inner), matrix, ops);
            }
            top += heights[row_index];
        }
        for ((row, column), (rows, spanned), (x, y), (w, h)) in frames {
            let borders = |row: usize, column: usize| {
                detail
                    .and_then(|detail| detail.cell_borders.get(row))
                    .and_then(|cells| cells.get(column))
                    .copied()
                    .unwrap_or_default()
            };
            let (last_row, last_column) = (row + rows - 1, column + spanned - 1);
            let shared_top = row > 0 && borders(row - 1, column).bottom == borders(row, column).top;
            let shared_left =
                column > 0 && borders(row, column - 1).right == borders(row, column).left;
            let sides = [
                (
                    borders(row, column).top.filter(|_| !shared_top),
                    (x, y),
                    (x + w, y),
                ),
                (borders(row, last_column).right, (x + w, y), (x + w, y + h)),
                (borders(last_row, column).bottom, (x, y + h), (x + w, y + h)),
                (
                    borders(row, column).left.filter(|_| !shared_left),
                    (x, y),
                    (x, y + h),
                ),
            ];
            for (side, from, to) in sides {
                let Some(side) = side else { continue };
                let width = side.width_emu.map_or(0.5, points);
                if width > 0.0 {
                    let line = vec![Segment::Move(from.0, from.1), Segment::Line(to.0, to.1)];
                    let color = side.color.unwrap_or(BLACK);
                    self.path(line, matrix, None, stroke_of(color, width), ops);
                }
            }
        }
        Ok(())
    }

    fn body(
        &mut self,
        body: &TextBody,
        bounds: Bounds,
        matrix: &Matrix,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        let paras: Vec<Para> = body
            .paragraphs
            .iter()
            .map(|slide_paragraph| {
                self.para(
                    &slide_paragraph.paragraph,
                    slide_paragraph.margin_left_emu.map_or(0.0, points),
                    slide_paragraph.indent_emu.map_or(0.0, points),
                    slide_paragraph.bullet != Bullet::None,
                    slide_paragraph.spacing,
                    Marks {
                        details: &slide_paragraph.run_details,
                        tabs: &slide_paragraph.tab_stops,
                    },
                )
            })
            .collect();
        self.text_box(&paras, body.autofit, BoxText::of(body), bounds, matrix, ops)
    }

    fn para<'p>(
        &self,
        paragraph: &'p Paragraph,
        margin_left: f32,
        indent: f32,
        bulleted: bool,
        spacing: ParagraphSpacing,
        marks: Marks<'p>,
    ) -> Para<'p> {
        Para {
            runs: &paragraph.runs,
            details: marks.details,
            tabs: marks.tabs,
            align: paragraph.style.alignment,
            rtl: paragraph.style.direction == TextDirection::RightToLeft,
            margin_left,
            indent,
            marker: paragraph
                .list
                .as_ref()
                .filter(|_| bulleted)
                .map(|item| item.marker.clone()),
            spacing,
        }
    }

    fn text_box(
        &mut self,
        paras: &[Para],
        autofit: AutoFit,
        text: BoxText,
        bounds: Bounds,
        matrix: &Matrix,
        ops: &mut Vec<Op>,
    ) -> Result<(), RenderError> {
        let inner = (bounds.2 - text.left - text.right).max(1.0);
        let flowed = self.flow(paras, autofit, inner)?;
        let free = bounds.3 - text.top - text.bottom - flowed.height;
        let top = match text.anchor {
            TextAnchor::Top => text.top,
            TextAnchor::Middle => text.top + free / 2.0,
            TextAnchor::Bottom => text.top + free,
        };
        self.draw(flowed, (text.left, top, inner), matrix, ops);
        Ok(())
    }

    fn block(
        &mut self,
        runs: &[Run],
        details: &[RunDetail],
        rtl: bool,
        font_scale: f32,
    ) -> Result<Block, RenderError> {
        let mut text = String::new();
        let mut spans = Vec::new();
        let mut styles = Vec::new();
        let paragraph_characters: u64 =
            runs.iter().map(|run| run.text.chars().count() as u64).sum();
        let paragraph_limit = self
            .limits
            .paragraph_characters
            .min(MAX_PARAGRAPH_CHARACTERS);
        if paragraph_characters > paragraph_limit {
            return Err(RenderError::Limit {
                what: "characters in one paragraph",
                limit: paragraph_limit,
            });
        }
        for (index, run) in runs
            .iter()
            .enumerate()
            .filter(|(_, run)| !run.text.is_empty())
        {
            self.characters += run.text.chars().count() as u64;
            if self.characters > self.limits.text_characters {
                return Err(RenderError::Limit {
                    what: "characters of slide text",
                    limit: self.limits.text_characters,
                });
            }
            let family = run.style.font_family.as_deref();
            let resolved = fonts::resolve(family, run.style.bold, run.style.italic);
            if let (Some(name), Some(used)) = (family, resolved.substitute) {
                self.report.substituted(name, used, self.slide);
            }
            if let Some(missing) = resolved.missing_style {
                self.report.downgrade(
                    &format!("{missing} text without a {missing} face"),
                    self.slide,
                );
            }
            let size = run
                .style
                .font_size_half_points
                .map_or(DEFAULT_SIZE, |half| f32::from(half) / 2.0);
            let start = text.len();
            text.push_str(&run.text);
            spans.push((start..text.len(), styles.len()));
            let baseline = details
                .get(index)
                .map_or(0, |detail| detail.baseline_thousandths);
            let full = size * font_scale;
            styles.push(Style {
                chain: resolved.chain,
                size: (if baseline == 0 {
                    full
                } else {
                    full * SCRIPT_SCALE
                })
                .clamp(1.0, MAX_SIZE),
                color: run.style.color.unwrap_or(BLACK),
                underline: run.style.underline,
                strikethrough: run.style.strikethrough,
                link: run.link.as_ref().map(|link| link.target.as_str().into()),
                rise: full * baseline as f32 / BASELINE_UNIT,
            });
        }
        if styles.is_empty() {
            styles.push(Style {
                chain: fonts::resolve(None, false, false).chain,
                size: (DEFAULT_SIZE * font_scale).clamp(1.0, MAX_SIZE),
                color: BLACK,
                underline: false,
                strikethrough: false,
                link: None,
                rise: 0.0,
            });
        }
        Ok(Block {
            text,
            spans,
            styles,
            rtl,
            tabs: Tabs::default(),
        })
    }

    fn flow(
        &mut self,
        paras: &[Para],
        autofit: AutoFit,
        width: f32,
    ) -> Result<Flowed, RenderError> {
        let (font_scale, line_scale) = match autofit {
            AutoFit::ShrinkText {
                font_scale_thousandths,
                line_spacing_reduction_thousandths,
            } => (
                font_scale_thousandths.map_or(1.0, |value| value as f32 / 100_000.0),
                1.0 - line_spacing_reduction_thousandths
                    .map_or(0.0, |value| value as f32 / 100_000.0),
            ),
            _ => (1.0, 1.0),
        };
        let mut flowed = Flowed {
            lines: Vec::new(),
            markers: Vec::new(),
            height: 0.0,
        };
        for para in paras {
            self.check_cancelled()?;
            let mut block = self.block(para.runs, para.details, para.rtl, font_scale)?;
            let marker = match &para.marker {
                Some(marker) => {
                    let first = &block.styles[0];
                    let marker_block = Block {
                        text: marker.clone(),
                        spans: vec![(0..marker.len(), 0)],
                        styles: vec![Style {
                            link: None,
                            rise: 0.0,
                            strikethrough: false,
                            ..first.clone()
                        }],
                        rtl: para.rtl,
                        tabs: Tabs::default(),
                    };
                    let mut laid = self.lay_out(&marker_block, |_| UNBOUNDED, 1.0)?;
                    for c in laid.missing.drain(..) {
                        self.report.missing(c, self.slide);
                    }
                    laid.lines.pop()
                }
                None => None,
            };
            let bullet_at = (para.margin_left + para.indent).max(0.0);
            let rest = para.margin_left.max(0.0);
            let first = match &marker {
                Some(marker) => {
                    let gap = block.styles[0].size * GAP_EM;
                    rest.max(bullet_at + marker.width + gap)
                }
                None => bullet_at,
            };
            if para
                .tabs
                .iter()
                .any(|stop| stop.alignment != TabAlignment::Left)
            {
                self.report.downgrade("non-left tab stop", self.slide);
            }
            let mut stops: Vec<f32> = para
                .tabs
                .iter()
                .map(|stop| points(stop.position_emu))
                .collect();
            stops.sort_by(f32::total_cmp);
            block.tabs = Tabs { stops, first, rest };
            let size = block.styles[0].size;
            let spacing_points = |spacing: Option<Spacing>| match spacing {
                Some(Spacing::Points { hundredths }) => hundredths as f32 / 100.0,
                Some(Spacing::Percent { thousandths }) => size * thousandths as f32 / 100_000.0,
                None => 0.0,
            };
            let paragraph_scale = match para.spacing.line {
                Some(Spacing::Percent { thousandths }) => {
                    line_scale * thousandths as f32 / 100_000.0
                }
                _ => line_scale,
            };
            let mut laid = self.lay_out(
                &block,
                |index| (width - if index == 0 { first } else { rest }).max(1.0),
                paragraph_scale,
            )?;
            if let Some(Spacing::Points { hundredths }) = para.spacing.line {
                let exact = hundredths as f32 / 100.0;
                for line in laid.lines.iter_mut().filter(|line| line.height > 0.0) {
                    line.ascent *= exact / line.height;
                    line.height = exact;
                }
            }
            if !flowed.lines.is_empty() {
                flowed.height += spacing_points(para.spacing.before);
            }
            for c in laid.missing {
                self.report.missing(c, self.slide);
            }
            if let Some(line) = marker {
                flowed.markers.push(Marker {
                    line,
                    first_line: flowed.lines.len(),
                    offset: bullet_at,
                    rtl: para.rtl,
                });
            }
            for (index, line) in laid.lines.into_iter().enumerate() {
                let height = line.height;
                flowed.lines.push(FlowLine {
                    line,
                    top: flowed.height,
                    offset: if index == 0 { first } else { rest },
                    align: para.align,
                });
                flowed.height += height;
            }
            flowed.height += spacing_points(para.spacing.after);
        }
        Ok(flowed)
    }

    fn lay_out(
        &mut self,
        block: &Block,
        max_width: impl Fn(usize) -> f32,
        line_scale: f32,
    ) -> Result<super::text::Laid, RenderError> {
        lay_out(
            block,
            max_width,
            line_scale,
            &mut self.glyphs,
            self.limits.glyphs,
        )
        .map_err(|_| RenderError::Limit {
            what: "shaped glyphs",
            limit: self.limits.glyphs,
        })
    }

    fn draw(
        &self,
        flowed: Flowed,
        (x, y, width): (f32, f32, f32),
        matrix: &Matrix,
        ops: &mut Vec<Op>,
    ) {
        let tops: Vec<(f32, f32)> = flowed
            .lines
            .iter()
            .map(|flow| (flow.top, flow.line.ascent))
            .collect();
        for marker in flowed.markers {
            let Some(&(top, ascent)) = tops.get(marker.first_line) else {
                continue;
            };
            let left = if marker.rtl {
                x + width - marker.offset - marker.line.width
            } else {
                x + marker.offset
            };
            line_ops(marker.line, left, y + top + ascent, matrix, ops);
        }
        for flow in flowed.lines {
            let line = &flow.line;
            let available = width - flow.offset;
            let left = match (line.rtl, flow.align) {
                (false, ParagraphAlignment::End) => x + width - line.width,
                (true, ParagraphAlignment::End) => x,
                (_, ParagraphAlignment::Center) => x + (available - line.width) / 2.0,
                (true, _) => x + width - flow.offset - line.width,
                (false, _) => x + flow.offset,
            };
            let baseline = y + flow.top + line.ascent;
            line_ops(flow.line, left, baseline, matrix, ops);
        }
    }
}

fn line_ops(line: LaidLine, left: f32, baseline: f32, matrix: &Matrix, ops: &mut Vec<Op>) {
    for placed in line.items {
        let x = left + placed.x;
        let baseline = baseline - placed.rise;
        for (shown, offset) in [
            (placed.underline, UNDERLINE_OFFSET_EM),
            (placed.strikethrough, STRIKE_OFFSET_EM),
        ] {
            if shown && placed.width > 0.0 {
                ops.push(Op::Path(PathOp {
                    segments: geometry::rectangle(
                        x,
                        baseline + placed.size * offset,
                        placed.width,
                        placed.size * UNDERLINE_THICKNESS_EM,
                    )
                    .into_iter()
                    .map(|segment| segment.transformed(matrix))
                    .collect(),
                    fill: Some(placed.color),
                    stroke: None,
                }));
            }
        }
        if !placed.glyphs.is_empty() {
            ops.push(Op::Text(TextOp {
                face: placed.face,
                size: placed.size,
                color: placed.color,
                matrix: Matrix::translate(x, baseline).then(*matrix),
                rtl: placed.rtl,
                width: placed.width,
                link: placed.link,
                source: placed.source,
                glyphs: placed.glyphs,
            }));
        }
    }
}
