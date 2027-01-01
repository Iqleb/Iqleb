// Copyright 2019 the Resvg Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use tiny_skia::PathSegment;

use super::meter::{reach, Meter, Stop, Surface, LAYER_NS_PER_PIXEL};
use super::{edges, Context};

const PIXEL_NS: u64 = 2;
const PATTERN_NS_PER_PIXEL: u64 = 70;
const SEGMENT_NS: u64 = 20;
const STROKE_SEGMENT_NS: u64 = 200;
const DASH_NS: u64 = 200;
const DASH_BYTES: u64 = 500;
const MAX_DASHES: u64 = 1_000_000;
const STOPS_PER_PIXEL_NS: u64 = 8;
const LINEAR_STOP_NS: u64 = 20_000;
const OUTLINE_SLACK: f32 = 0.5;

pub fn covered(rect: Option<usvg::Rect>, ts: tiny_skia::Transform, target: &Surface) -> u64 {
    rect.and_then(|rect| rect.transform(ts)).map_or(0, |rect| {
        let width = rect.right().min(target.width as f32) - rect.left().max(0.0);
        let height = rect.bottom().min(target.height as f32) - rect.top().max(0.0);
        (width.max(0.0) * height.max(0.0)) as u64
    })
}

fn length(data: &tiny_skia::Path) -> f64 {
    let mut length = 0.0;
    let mut start = tiny_skia::Point::zero();
    let mut last = start;
    for segment in data.segments() {
        let points = match segment {
            PathSegment::MoveTo(point) => {
                (start, last) = (point, point);
                continue;
            }
            PathSegment::LineTo(a) => [Some(a), None, None],
            PathSegment::QuadTo(a, b) => [Some(a), Some(b), None],
            PathSegment::CubicTo(a, b, c) => [Some(a), Some(b), Some(c)],
            PathSegment::Close => [Some(start), None, None],
        };
        for point in points.into_iter().flatten() {
            length += f64::from(last.distance(point));
            last = point;
        }
    }
    length
}

fn outline(
    data: &tiny_skia::Path,
    stroke: &tiny_skia::Stroke,
    res: f32,
) -> Option<tiny_skia::Path> {
    let dashed;
    let data = match &stroke.dash {
        Some(dash) => {
            dashed = data.dash(dash, res)?;
            &dashed
        }
        None => data,
    };
    data.stroke(stroke, res)
}

pub fn render(
    path: &usvg::Path,
    blend_mode: tiny_skia::BlendMode,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    if !path.is_visible() {
        return Ok(());
    }

    if path.paint_order() == usvg::PaintOrder::FillAndStroke {
        fill_path(path, blend_mode, ctx, transform, target, meter)?;
        stroke_path(path, blend_mode, ctx, transform, target, meter)
    } else {
        stroke_path(path, blend_mode, ctx, transform, target, meter)?;
        fill_path(path, blend_mode, ctx, transform, target, meter)
    }
}

pub fn fill_path(
    path: &usvg::Path,
    blend_mode: tiny_skia::BlendMode,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let Some(fill) = path.fill() else {
        return Ok(());
    };

    let bounds = path.data().bounds();
    if bounds.width() == 0.0 || bounds.height() == 0.0 {
        return Ok(());
    }

    let rule = match fill.rule() {
        usvg::FillRule::NonZero => tiny_skia::FillRule::Winding,
        usvg::FillRule::EvenOdd => tiny_skia::FillRule::EvenOdd,
    };

    reach(bounds, transform)?;
    meter.charge(path.data().len() as u64 * SEGMENT_NS)?;
    if target.pixels.is_none() {
        edges::charge(path.data(), transform, target, meter)?;
    }

    let area = covered(Some(bounds), transform, target);
    let ink = (
        fill.paint(),
        fill.opacity(),
        blend_mode,
        path.rendering_mode(),
    );
    draw(ink, area, ctx, transform, target, meter, |pixmap, paint| {
        pixmap.fill_path(path.data(), paint, rule, transform, None);
    })
}

fn stroke_path(
    path: &usvg::Path,
    blend_mode: tiny_skia::BlendMode,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let Some(stroke) = path.stroke() else {
        return Ok(());
    };
    reach(path.data().bounds(), transform)?;
    if let Some(bounds) = path.stroke_bounding_box() {
        reach(bounds, transform)?;
    }

    let dashes = if target.pixels.is_none() {
        estimate_stroke(path, stroke, transform, target, meter)?
    } else {
        0
    };

    let area = covered(path.stroke_bounding_box(), transform, target);
    let ink = (
        stroke.paint(),
        stroke.opacity(),
        blend_mode,
        path.rendering_mode(),
    );
    let drawn = draw(ink, area, ctx, transform, target, meter, |pixmap, paint| {
        pixmap.stroke_path(path.data(), paint, &stroke.to_tiny_skia(), transform, None);
    });
    meter.release(dashes.saturating_mul(DASH_BYTES));
    drawn
}

fn estimate_stroke(
    path: &usvg::Path,
    stroke: &usvg::Stroke,
    transform: tiny_skia::Transform,
    target: &Surface,
    meter: &mut Meter,
) -> Result<u64, Stop> {
    let segments = path.data().len() as u64;
    let pattern = stroke.dasharray().map_or(0, <[f32]>::len) as u64;
    meter.charge(
        segments
            .saturating_add(pattern)
            .saturating_mul(STROKE_SEGMENT_NS),
    )?;
    let dashes = stroke.dasharray().map_or(0, |array| {
        let period: f64 = array.iter().map(|&dash| f64::from(dash)).sum();
        ((length(path.data()) / period * array.len() as f64) as u64).min(MAX_DASHES)
    });
    meter.charge(dashes.saturating_mul(DASH_NS))?;
    meter.hold(dashes.saturating_mul(DASH_BYTES));

    let (sx, sy) = transform.get_scale();
    if stroke.width().get() * sx.max(sy) <= 1.0 {
        let pixel_ns = match stroke.paint() {
            usvg::Paint::Color(_) => PIXEL_NS,
            usvg::Paint::LinearGradient(lg) => {
                PIXEL_NS + lg.stops().len() as u64 / STOPS_PER_PIXEL_NS
            }
            usvg::Paint::RadialGradient(rg) => {
                PIXEL_NS + rg.stops().len() as u64 / STOPS_PER_PIXEL_NS
            }
            usvg::Paint::Pattern(_) => PATTERN_NS_PER_PIXEL,
        };
        edges::charge_hairline(path.data(), transform, target, meter, pixel_ns)?;
    } else {
        let res = tiny_skia::PathStroker::compute_resolution_scale(&transform);
        if let Some(outline) = outline(path.data(), &stroke.to_tiny_skia(), res) {
            reach(
                outline.bounds(),
                transform.post_scale(OUTLINE_SLACK, OUTLINE_SLACK),
            )?;
            edges::charge(&outline, transform, target, meter)?;
        }
    }
    Ok(dashes)
}

type Ink<'a> = (
    &'a usvg::Paint,
    usvg::Opacity,
    tiny_skia::BlendMode,
    usvg::ShapeRendering,
);

fn draw(
    (source, opacity, blend_mode, rendering): Ink,
    area: u64,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
    shape: impl FnOnce(&mut tiny_skia::Pixmap, &tiny_skia::Paint),
) -> Result<(), Stop> {
    let tile;
    let mut paint = tiny_skia::Paint::default();
    let per_pixel = match source {
        usvg::Paint::Color(c) => {
            paint.set_color_rgba8(c.red, c.green, c.blue, opacity.to_u8());
            PIXEL_NS
        }
        usvg::Paint::LinearGradient(lg) => {
            let cost = gradient_cost(lg, meter)?;
            let Some(shader) = convert_linear_gradient(lg, opacity) else {
                return Ok(());
            };
            paint.shader = shader;
            cost
        }
        usvg::Paint::RadialGradient(rg) => {
            let cost = gradient_cost(rg, meter)?;
            let Some(shader) = convert_radial_gradient(rg, opacity) else {
                return Ok(());
            };
            paint.shader = shader;
            cost
        }
        usvg::Paint::Pattern(pattern) => {
            let Some((pixels, tile_transform)) =
                render_pattern_pixmap(pattern, ctx, transform, target, meter)?
            else {
                return Ok(());
            };
            tile = pixels;
            if let Some(pixmap) = &tile.pixels {
                paint.shader = tiny_skia::Pattern::new(
                    pixmap.as_ref(),
                    tiny_skia::SpreadMode::Repeat,
                    tiny_skia::FilterQuality::Bicubic,
                    opacity.get(),
                    tile_transform,
                );
            }
            meter.release(tile.bytes());
            PATTERN_NS_PER_PIXEL
        }
    };
    meter.charge(area.saturating_mul(per_pixel))?;
    paint.anti_alias = rendering.use_shape_antialiasing();
    paint.blend_mode = blend_mode;

    if let Some(pixmap) = &mut target.pixels {
        shape(pixmap, &paint);
    }
    Ok(())
}

fn gradient_cost(gradient: &usvg::BaseGradient, meter: &mut Meter) -> Result<u64, Stop> {
    let stops = gradient.stops().len() as u64;
    let linear = gradient.color_interpolation() == usvg::ColorInterpolation::LinearRGB;
    let prepare = if linear { LINEAR_STOP_NS } else { SEGMENT_NS };
    meter.charge(stops.saturating_mul(prepare))?;
    Ok(PIXEL_NS + stops / STOPS_PER_PIXEL_NS)
}

fn convert_linear_gradient(
    gradient: &usvg::LinearGradient,
    opacity: usvg::Opacity,
) -> Option<tiny_skia::Shader<'_>> {
    let (mode, points) = convert_base_gradient(gradient, opacity)?;

    let shader = tiny_skia::LinearGradient::new(
        (gradient.x1(), gradient.y1()).into(),
        (gradient.x2(), gradient.y2()).into(),
        points,
        mode,
        gradient.transform(),
    )?;

    Some(shader)
}

fn convert_radial_gradient(
    gradient: &usvg::RadialGradient,
    opacity: usvg::Opacity,
) -> Option<tiny_skia::Shader<'_>> {
    let (mode, points) = convert_base_gradient(gradient, opacity)?;

    let shader = tiny_skia::RadialGradient::new(
        (gradient.fx(), gradient.fy()).into(),
        gradient.fr().get(),
        (gradient.cx(), gradient.cy()).into(),
        gradient.r().get(),
        points,
        mode,
        gradient.transform(),
    )?;

    Some(shader)
}

fn convert_base_gradient(
    gradient: &usvg::BaseGradient,
    opacity: usvg::Opacity,
) -> Option<(tiny_skia::SpreadMode, Vec<tiny_skia::GradientStop>)> {
    let mode = match gradient.spread_method() {
        usvg::SpreadMethod::Pad => tiny_skia::SpreadMode::Pad,
        usvg::SpreadMethod::Reflect => tiny_skia::SpreadMode::Reflect,
        usvg::SpreadMethod::Repeat => tiny_skia::SpreadMode::Repeat,
    };

    let mut points = Vec::new();
    for stop in gradient.stops() {
        let alpha = stop.opacity() * opacity;
        let color = tiny_skia::Color::from_rgba8(
            stop.color().red,
            stop.color().green,
            stop.color().blue,
            alpha.to_u8(),
        );
        points.push((stop.offset().get(), color));
    }

    if gradient.color_interpolation() == usvg::ColorInterpolation::LinearRGB {
        points = linear_rgb_stops(&points);
    }

    let points = points
        .into_iter()
        .map(|(offset, color)| tiny_skia::GradientStop::new(offset, color))
        .collect();

    Some((mode, points))
}

fn linear_rgb_stops(stops: &[(f32, tiny_skia::Color)]) -> Vec<(f32, tiny_skia::Color)> {
    const MAX_DEPTH: u8 = 8;
    const TOLERANCE: f32 = 0.5 / 255.0;

    type Rgba = [f32; 4];

    fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    }

    fn to_linear(c: Rgba) -> Rgba {
        let f = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        [f(c[0]), f(c[1]), f(c[2]), c[3]]
    }

    fn to_srgb(c: Rgba) -> Rgba {
        let f = |v: f32| {
            if v <= 0.0031308 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            }
        };
        [f(c[0]), f(c[1]), f(c[2]), c[3]]
    }

    fn split(
        (a, b): (Rgba, Rgba),
        (pos_a, pos_b): (f32, f32),
        (t0, c0): (f32, Rgba),
        (t1, c1): (f32, Rgba),
        depth: u8,
        out: &mut Vec<(f32, tiny_skia::Color)>,
    ) {
        let t = (t0 + t1) / 2.0;
        let exact = to_srgb(mix(a, b, t));
        let approx = mix(c0, c1, 0.5);
        let close = (0..3).all(|i| (exact[i] - approx[i]).abs() <= TOLERANCE);
        if close || depth == MAX_DEPTH {
            return;
        }

        split((a, b), (pos_a, pos_b), (t0, c0), (t, exact), depth + 1, out);
        if let Some(color) = tiny_skia::Color::from_rgba(exact[0], exact[1], exact[2], exact[3]) {
            out.push((pos_a + (pos_b - pos_a) * t, color));
        }
        split((a, b), (pos_a, pos_b), (t, exact), (t1, c1), depth + 1, out);
    }

    let rgba = |c: tiny_skia::Color| [c.red(), c.green(), c.blue(), c.alpha()];

    let mut out = Vec::new();
    for pair in stops.windows(2) {
        let (c0, c1) = (rgba(pair[0].1), rgba(pair[1].1));
        let positions = (pair[0].0, pair[1].0);
        out.push(pair[0]);
        if positions.0 < positions.1 {
            let colors = (to_linear(c0), to_linear(c1));
            split(colors, positions, (0.0, c0), (1.0, c1), 0, &mut out);
        }
    }
    out.extend(stops.last());
    out
}

fn render_pattern_pixmap(
    pattern: &usvg::Pattern,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &Surface,
    meter: &mut Meter,
) -> Result<Option<(Surface, tiny_skia::Transform)>, Stop> {
    let (sx, sy) = {
        let ts2 = transform.pre_concat(pattern.transform());
        ts2.get_scale()
    };

    let rect = pattern.rect();
    let width = (rect.width() * sx).round() as u32;
    let height = (rect.height() * sy).round() as u32;
    let Some(mut tile) = target.child(meter, width, height) else {
        return Ok(None);
    };
    meter.charge(tile.area().saturating_mul(LAYER_NS_PER_PIXEL))?;

    let sx = width as f32 / rect.width();
    let sy = height as f32 / rect.height();
    let transform = tiny_skia::Transform::from_scale(sx, sy);
    let Some(needed_bbox) = tiny_skia::IntRect::from_xywh(0, 0, width, height) else {
        meter.release(tile.bytes());
        return Ok(None);
    };
    let ctx = Context {
        max_bbox: ctx.max_bbox,
        needed_bbox,
    };
    super::render_nodes(pattern.root(), &ctx, transform, &mut tile, meter)?;

    let mut ts = tiny_skia::Transform::default();
    ts = ts.pre_concat(pattern.transform());
    ts = ts.pre_translate(rect.x(), rect.y());
    ts = ts.pre_scale(1.0 / sx, 1.0 / sy);

    Ok(Some((tile, ts)))
}
