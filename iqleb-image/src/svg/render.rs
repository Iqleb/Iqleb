// Copyright 2017 the Resvg Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

mod edges;
mod filter;
mod mask;
mod meter;
mod path;
mod strokes;
#[cfg(test)]
mod tests;

use meter::{reach, LAYER_NS_PER_PIXEL, NODE_NS};
pub(super) use meter::{Meter, Stop, Surface};

const PICTURE_SOURCE_NS_PER_PIXEL: u64 = 20;
const PICTURE_DRAW_NS_PER_PIXEL: u64 = 20;

struct Context {
    max_bbox: tiny_skia::IntRect,
    needed_bbox: tiny_skia::IntRect,
}

impl Context {
    fn of(target: &Surface) -> Option<Context> {
        let (width, height) = (target.width, target.height);
        let max_bbox = tiny_skia::IntRect::from_xywh(
            i32::try_from(width).unwrap_or(i32::MAX).saturating_mul(-2),
            i32::try_from(height).unwrap_or(i32::MAX).saturating_mul(-2),
            width.saturating_mul(5),
            height.saturating_mul(5),
        )
        .or_else(|| {
            tiny_skia::IntRect::from_ltrb(i32::MIN / 2, i32::MIN / 2, i32::MAX / 2, i32::MAX / 2)
        })?;
        Some(Context {
            max_bbox,
            needed_bbox: tiny_skia::IntRect::from_xywh(0, 0, width, height)?,
        })
    }
}

pub(super) fn tree(
    tree: &usvg::Tree,
    scale: f32,
    canvas: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    strokes::check(tree)?;
    let Some(ctx) = Context::of(canvas) else {
        return Ok(());
    };
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    render_nodes(tree.root(), &ctx, transform, canvas, meter)
}

pub(super) fn node(
    node: &usvg::Node,
    transform: tiny_skia::Transform,
    canvas: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let (Some(bbox), Some(ctx)) = (node.abs_layer_bounding_box(), Context::of(canvas)) else {
        return Ok(());
    };
    let transform = transform.pre_translate(-bbox.x(), -bbox.y());
    render_node(node, &ctx, transform, canvas, meter)
}

fn render_nodes(
    parent: &usvg::Group,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    for node in parent.children() {
        render_node(node, ctx, transform, target, meter)?;
    }
    Ok(())
}

fn render_node(
    node: &usvg::Node,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    meter.charge(NODE_NS)?;
    match node {
        usvg::Node::Group(group) => render_group(group, ctx, transform, target, meter),
        usvg::Node::Path(path) => {
            let mode = tiny_skia::BlendMode::SourceOver;
            path::render(path, mode, ctx, transform, target, meter)
        }
        usvg::Node::Image(image) => render_image(image, transform, target, meter),
        usvg::Node::Text(text) => render_group(text.flattened(), ctx, transform, target, meter),
    }
}

fn render_image(
    image: &usvg::Image,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let usvg::ImageKind::PNG(data) = image.kind() else {
        return Ok(());
    };
    let size = image.size();
    let Some(rect) = size.to_rect(0.0, 0.0).filter(|_| image.is_visible()) else {
        return Ok(());
    };
    reach(rect, transform)?;
    let source = (size.width() as u64).saturating_mul(size.height() as u64);
    let drawn = path::covered(Some(rect), transform, target);
    meter.charge(
        source
            .saturating_mul(PICTURE_SOURCE_NS_PER_PIXEL)
            .saturating_add(drawn.saturating_mul(PICTURE_DRAW_NS_PER_PIXEL)),
    )?;
    meter.hold(source.saturating_mul(4));
    if let Some(pixmap) = &mut target.pixels {
        if let Ok(raster) = tiny_skia::Pixmap::decode_png(data) {
            let quality = match image.rendering_mode() {
                usvg::ImageRendering::OptimizeQuality | usvg::ImageRendering::HighQuality => {
                    tiny_skia::FilterQuality::Bicubic
                }
                usvg::ImageRendering::Smooth => tiny_skia::FilterQuality::Bilinear,
                usvg::ImageRendering::OptimizeSpeed
                | usvg::ImageRendering::CrispEdges
                | usvg::ImageRendering::Pixelated => tiny_skia::FilterQuality::Nearest,
            };
            let paint = tiny_skia::Paint {
                shader: tiny_skia::Pattern::new(
                    raster.as_ref(),
                    tiny_skia::SpreadMode::Pad,
                    quality,
                    1.0,
                    tiny_skia::Transform::default(),
                ),
                ..tiny_skia::Paint::default()
            };
            pixmap.fill_rect(rect, &paint, transform, None);
        }
    }
    meter.release(source.saturating_mul(4));
    Ok(())
}

fn render_group(
    group: &usvg::Group,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let transform = transform.pre_concat(group.transform());

    if !group.should_isolate() {
        return render_nodes(group, ctx, transform, target, meter);
    }

    let rest = if group.filters().is_empty() {
        tiny_skia::Transform::identity()
    } else {
        let sx = transform.sx.hypot(transform.ky);
        let sy = transform.kx.hypot(transform.sy);
        tiny_skia::Transform::from_row(
            transform.sx / sx,
            transform.ky / sx,
            transform.kx / sy,
            transform.sy / sy,
            0.0,
            0.0,
        )
    };
    let Some(inv_rest) = rest.invert() else {
        return Ok(());
    };

    let inverted = |rect: tiny_skia::IntRect| rect.to_rect().transform(inv_rest)?.round_out();
    let (Some(max_bbox), Some(needed_bbox)) = (inverted(ctx.max_bbox), inverted(ctx.needed_bbox))
    else {
        return Ok(());
    };
    let layer_ctx = Context {
        max_bbox,
        needed_bbox,
    };
    let inner = inv_rest.pre_concat(transform);
    let Some((layer, ibbox)) = render_layer(group, &layer_ctx, inner, target, meter)? else {
        return Ok(());
    };

    reach(ibbox.to_rect(), rest)?;
    meter.charge(layer.area().saturating_mul(LAYER_NS_PER_PIXEL))?;
    if let (Some(layer), Some(pixmap)) = (&layer.pixels, &mut target.pixels) {
        let paint = tiny_skia::Paint {
            shader: tiny_skia::Pattern::new(
                layer.as_ref(),
                tiny_skia::SpreadMode::Pad,
                tiny_skia::FilterQuality::Bilinear,
                group.opacity().get(),
                tiny_skia::Transform::from_translate(ibbox.x() as f32, ibbox.y() as f32),
            ),
            blend_mode: convert_blend_mode(group.blend_mode()),
            anti_alias: true,
            ..tiny_skia::Paint::default()
        };
        let path = tiny_skia::PathBuilder::from_rect(ibbox.to_rect());
        pixmap.fill_path(&path, &paint, tiny_skia::FillRule::Winding, rest, None);
    }
    layer.release(meter);
    Ok(())
}

fn layer_rect(group: &usvg::Group, ctx: &Context, bbox: usvg::Rect) -> Option<tiny_skia::IntRect> {
    if group.filters().is_empty() {
        let expanded = tiny_skia::IntRect::from_xywh(
            (bbox.x().floor() as i32).checked_sub(2)?,
            (bbox.y().floor() as i32).checked_sub(2)?,
            (bbox.width().ceil() as u32).checked_add(4)?,
            (bbox.height().ceil() as u32).checked_add(4)?,
        )?;
        fit_to_rect(expanded, ctx.needed_bbox)
    } else {
        let region = tiny_skia::IntRect::from_xywh(
            bbox.x().floor() as i32,
            bbox.y().floor() as i32,
            bbox.width().ceil().max(1.0) as u32,
            bbox.height().ceil().max(1.0) as u32,
        )?;
        fit_to_rect(region, ctx.max_bbox)
    }
}

fn fit_to_rect(r: tiny_skia::IntRect, bounds: tiny_skia::IntRect) -> Option<tiny_skia::IntRect> {
    tiny_skia::IntRect::from_ltrb(
        r.left().max(bounds.left()),
        r.top().max(bounds.top()),
        r.right().min(bounds.right()),
        r.bottom().min(bounds.bottom()),
    )
}

fn render_layer(
    group: &usvg::Group,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &Surface,
    meter: &mut Meter,
) -> Result<Option<(Surface, tiny_skia::IntRect)>, Stop> {
    let Some(bbox) = group
        .layer_bounding_box()
        .and_then(|bbox| bbox.transform(transform))
        .map(|bbox| bbox.to_rect())
    else {
        return Ok(None);
    };
    let Some(ibbox) = layer_rect(group, ctx, bbox) else {
        return Ok(None);
    };

    let dx = bbox.x() - (bbox.x() - ibbox.x() as f32);
    let dy = bbox.y() - (bbox.y() - ibbox.y() as f32);
    let transform = tiny_skia::Transform::from_translate(-dx, -dy).pre_concat(transform);
    let (Some(max_bbox), Some(needed_bbox)) = (
        ctx.max_bbox.translate(-ibbox.x(), -ibbox.y()),
        tiny_skia::IntRect::from_xywh(0, 0, ibbox.width(), ibbox.height()),
    ) else {
        return Ok(None);
    };
    let ctx = &Context {
        max_bbox,
        needed_bbox,
    };

    let Some(mut layer) = target.child(meter, ibbox.width(), ibbox.height()) else {
        return Ok(None);
    };

    render_nodes(group, ctx, transform, &mut layer, meter)?;

    for filter in group.filters() {
        filter::apply(filter, transform, &mut layer, meter)?;
    }

    if let Some(clip_path) = group.clip_path() {
        mask::clip(clip_path, transform, &mut layer, meter)?;
    }

    if let Some(element) = group.mask() {
        mask::mask(element, ctx, transform, &mut layer, meter)?;
    }

    Ok(Some((layer, ibbox)))
}

fn convert_blend_mode(mode: usvg::BlendMode) -> tiny_skia::BlendMode {
    match mode {
        usvg::BlendMode::Normal => tiny_skia::BlendMode::SourceOver,
        usvg::BlendMode::Multiply => tiny_skia::BlendMode::Multiply,
        usvg::BlendMode::Screen => tiny_skia::BlendMode::Screen,
        usvg::BlendMode::Overlay => tiny_skia::BlendMode::Overlay,
        usvg::BlendMode::Darken => tiny_skia::BlendMode::Darken,
        usvg::BlendMode::Lighten => tiny_skia::BlendMode::Lighten,
        usvg::BlendMode::ColorDodge => tiny_skia::BlendMode::ColorDodge,
        usvg::BlendMode::ColorBurn => tiny_skia::BlendMode::ColorBurn,
        usvg::BlendMode::HardLight => tiny_skia::BlendMode::HardLight,
        usvg::BlendMode::SoftLight => tiny_skia::BlendMode::SoftLight,
        usvg::BlendMode::Difference => tiny_skia::BlendMode::Difference,
        usvg::BlendMode::Exclusion => tiny_skia::BlendMode::Exclusion,
        usvg::BlendMode::Hue => tiny_skia::BlendMode::Hue,
        usvg::BlendMode::Saturation => tiny_skia::BlendMode::Saturation,
        usvg::BlendMode::Color => tiny_skia::BlendMode::Color,
        usvg::BlendMode::Luminosity => tiny_skia::BlendMode::Luminosity,
        usvg::BlendMode::PlusLighter => tiny_skia::BlendMode::Plus,
    }
}
