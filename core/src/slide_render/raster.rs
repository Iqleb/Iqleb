use std::collections::BTreeMap;

use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder,
    Pattern, Pixmap, PixmapPaint, PixmapRef, Point, RadialGradient, Rect, Shader, SpreadMode,
    Stroke, Transform,
};

use super::fonts::faces;
use super::scene::{Matrix, Op, Scene, Segment, ShadingGeometry, ShadingOp};
use super::{RenderError, MAX_DPI, MIN_DPI};
use crate::cancel::ConversionCancellation;
use crate::rich_content::{MediaId, RgbColor};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RasterImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

const CANCEL_STRIDE: usize = 64;

fn transform(matrix: &Matrix, scale: f32) -> Transform {
    Transform::from_row(matrix.a, matrix.b, matrix.c, matrix.d, matrix.e, matrix.f)
        .post_scale(scale, scale)
}

fn paint(color: RgbColor) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(color.red, color.green, color.blue, 255));
    paint.anti_alias = true;
    paint
}

fn shader(shading: &ShadingOp) -> Option<Shader<'static>> {
    let stops = shading
        .stops
        .iter()
        .map(|&(position, color)| {
            GradientStop::new(
                position,
                Color::from_rgba8(color.red, color.green, color.blue, 255),
            )
        })
        .collect();
    match shading.geometry {
        ShadingGeometry::Axial { from, to } => LinearGradient::new(
            Point::from_xy(from.0, from.1),
            Point::from_xy(to.0, to.1),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ),
        ShadingGeometry::Radial { center, radius } => {
            let center = Point::from_xy(center.0, center.1);
            RadialGradient::new(
                center,
                0.0,
                center,
                radius,
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            )
        }
    }
}

fn builder(segments: &[Segment], builder: &mut PathBuilder) {
    for segment in segments {
        match *segment {
            Segment::Move(x, y) => builder.move_to(x, y),
            Segment::Line(x, y) => builder.line_to(x, y),
            Segment::Cubic(x1, y1, x2, y2, x, y) => builder.cubic_to(x1, y1, x2, y2, x, y),
            Segment::Close => builder.close(),
        }
    }
}

fn outline(segments: &[Segment]) -> Option<Path> {
    let mut path = PathBuilder::new();
    builder(segments, &mut path);
    path.finish()
}

fn placement(picture: &Pixmap, matrix: &Matrix, scale: f32) -> (Transform, FilterQuality) {
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    let magnified =
        (matrix.a.hypot(matrix.b) * scale) > width || (matrix.c.hypot(matrix.d) * scale) > height;
    let quality = if magnified {
        FilterQuality::Nearest
    } else {
        FilterQuality::Bilinear
    };
    (Transform::from_scale(1.0 / width, 1.0 / height), quality)
}

pub(super) fn size(scene: &Scene, page: usize, dpi: f32) -> Result<(u32, u32), RenderError> {
    if !(MIN_DPI..=MAX_DPI).contains(&dpi) {
        return Err(RenderError::Resolution(dpi));
    }
    let slide = scene
        .pages
        .get(page)
        .ok_or(RenderError::NoSuchSlide(page + 1))?;
    let scale = dpi / 72.0;
    let width = (slide.width * scale).round().max(1.0) as u32;
    let height = (slide.height * scale).round().max(1.0) as u32;
    let limits = &scene.limits;
    if width > limits.raster_side || height > limits.raster_side {
        return Err(RenderError::Limit {
            what: "pixels along one side of a slide image",
            limit: u64::from(limits.raster_side),
        });
    }
    if u64::from(width) * u64::from(height) > limits.raster_pixels {
        return Err(RenderError::Limit {
            what: "pixels in a slide image",
            limit: limits.raster_pixels,
        });
    }
    Ok((width, height))
}

pub(super) fn draw(
    scene: &Scene,
    page: usize,
    dpi: f32,
    cancellation: &ConversionCancellation,
) -> Result<RasterImage, RenderError> {
    let (width, height) = size(scene, page, dpi)?;
    let slide = &scene.pages[page];
    let scale = dpi / 72.0;
    let limits = &scene.limits;
    let mut pixmap = Pixmap::new(width, height).ok_or(RenderError::Limit {
        what: "pixels in a slide image",
        limit: limits.raster_pixels,
    })?;
    pixmap.fill(Color::WHITE);
    let base = Transform::from_scale(scale, scale);
    let mut pictures: BTreeMap<MediaId, Pixmap> = BTreeMap::new();
    for (index, op) in slide.ops.iter().enumerate() {
        if index % CANCEL_STRIDE == 0 && cancellation.is_cancelled() {
            return Err(RenderError::Cancelled);
        }
        match op {
            Op::Path(path) => {
                let Some(shape) = outline(&path.segments) else {
                    continue;
                };
                if let Some(fill) = path.fill {
                    pixmap.fill_path(&shape, &paint(fill), FillRule::Winding, base, None);
                }
                if let Some(stroke) = path.stroke {
                    let style = Stroke {
                        width: stroke.width,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&shape, &paint(stroke.color), &style, base, None);
                }
            }
            Op::Shading(shading) => {
                let (Some(shape), Some(shader)) = (outline(&shading.segments), shader(shading))
                else {
                    continue;
                };
                let gradient = Paint {
                    shader,
                    anti_alias: true,
                    ..Paint::default()
                };
                pixmap.fill_path(&shape, &gradient, FillRule::Winding, base, None);
            }
            Op::Hatch(hatch) => {
                let (Some(clip), Some(lines)) = (outline(&hatch.clip), outline(&hatch.lines))
                else {
                    continue;
                };
                let Some(mut mask) = Mask::new(width, height) else {
                    continue;
                };
                mask.fill_path(&clip, FillRule::Winding, true, base);
                let style = Stroke {
                    width: hatch.width,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&lines, &paint(hatch.color), &style, base, Some(&mask));
            }
            Op::Text(text) => {
                let face = &faces()[text.face];
                let unit = text.size / face.units_per_em;
                let mut path_builder = PathBuilder::new();
                for glyph in &text.glyphs {
                    let placed: Vec<Segment> = face
                        .outline(glyph.id)
                        .into_iter()
                        .map(|segment| {
                            segment.transformed(&Matrix {
                                a: unit,
                                b: 0.0,
                                c: 0.0,
                                d: -unit,
                                e: glyph.x,
                                f: glyph.y,
                            })
                        })
                        .collect();
                    builder(&placed, &mut path_builder);
                }
                if let Some(shape) = path_builder.finish() {
                    pixmap.fill_path(
                        &shape,
                        &paint(text.color),
                        FillRule::Winding,
                        transform(&text.matrix, scale),
                        None,
                    );
                }
            }
            Op::Tiled(tiled) => {
                if !pictures.contains_key(&tiled.media) {
                    pictures.insert(tiled.media.clone(), decode(scene, &tiled.media)?);
                }
                let picture = &pictures[&tiled.media];
                let Some(shape) = outline(&tiled.outline) else {
                    continue;
                };
                let matrix = &tiled.matrix;
                let (unit, quality) = placement(picture, matrix, scale);
                let pattern = Paint {
                    shader: Pattern::new(
                        picture.as_ref(),
                        SpreadMode::Repeat,
                        quality,
                        1.0,
                        unit.post_concat(Transform::from_row(
                            matrix.a, matrix.b, matrix.c, matrix.d, matrix.e, matrix.f,
                        )),
                    ),
                    anti_alias: true,
                    ..Paint::default()
                };
                pixmap.fill_path(&shape, &pattern, FillRule::Winding, base, None);
            }
            Op::Image(image) => {
                if !pictures.contains_key(&image.media) {
                    pictures.insert(image.media.clone(), decode(scene, &image.media)?);
                }
                let picture = &pictures[&image.media];
                let (unit, quality) = placement(picture, &image.matrix, scale);
                let paint = PixmapPaint {
                    quality,
                    ..PixmapPaint::default()
                };
                let mask = match (&image.outline, image.clip) {
                    (Some(segments), _) => {
                        let Some(path) = outline(segments) else {
                            continue;
                        };
                        Mask::new(width, height).map(|mut mask| {
                            mask.fill_path(&path, FillRule::Winding, true, base);
                            mask
                        })
                    }
                    (None, clip) => clip.and_then(|clip| {
                        let path = {
                            let mut builder = PathBuilder::new();
                            builder.push_rect(Rect::from_xywh(0.0, 0.0, 1.0, 1.0)?);
                            builder.finish()?
                        };
                        let mut mask = Mask::new(width, height)?;
                        mask.fill_path(&path, FillRule::Winding, true, transform(&clip, scale));
                        Some(mask)
                    }),
                };
                pixmap.draw_pixmap(
                    0,
                    0,
                    picture.as_ref(),
                    &paint,
                    unit.post_concat(transform(&image.matrix, scale)),
                    mask.as_ref(),
                );
            }
        }
    }
    Ok(RasterImage {
        width,
        height,
        rgba: pixmap.take(),
    })
}

fn decode(scene: &Scene, media: &MediaId) -> Result<Pixmap, RenderError> {
    let embedded = scene
        .media
        .get(media)
        .ok_or_else(|| RenderError::Picture(format!("{} is missing", media.0)))?;
    let decoded = iqleb_image::decode_from_memory(&embedded.bytes)
        .map_err(|error| RenderError::Picture(error.to_string()))?;
    let (width, height, mut rgba) = decoded.to_rgba8();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    PixmapRef::from_bytes(&rgba, width, height)
        .map(|reference| reference.to_owned())
        .ok_or_else(|| RenderError::Picture("the picture has no pixels".to_owned()))
}
