// Copyright 2019 the Resvg Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use super::meter::{reach, Meter, Stop, Surface, STENCIL_NS_PER_PIXEL};
use super::Context;

pub fn clip(
    clip_path: &usvg::ClipPath,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let Some(mut stencil) = target.child(meter, target.width, target.height) else {
        return Ok(());
    };
    meter.charge(stencil.area().saturating_mul(STENCIL_NS_PER_PIXEL))?;
    if let Some(pixmap) = &mut stencil.pixels {
        pixmap.fill(tiny_skia::Color::BLACK);
    }

    draw_children(
        clip_path.root(),
        tiny_skia::BlendMode::Clear,
        transform.pre_concat(clip_path.transform()),
        &mut stencil,
        meter,
    )?;

    if let Some(nested) = clip_path.clip_path() {
        clip(nested, transform, target, meter)?;
    }

    meter.hold(stencil.area());
    if let (Some(stencil), Some(pixmap)) = (&stencil.pixels, &mut target.pixels) {
        let mut mask = tiny_skia::Mask::from_pixmap(stencil.as_ref(), tiny_skia::MaskType::Alpha);
        mask.invert();
        pixmap.apply_mask(&mask);
    }
    meter.release(stencil.area());
    stencil.release(meter);
    Ok(())
}

fn draw_children(
    parent: &usvg::Group,
    mode: tiny_skia::BlendMode,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    for child in parent.children() {
        meter.charge(super::meter::NODE_NS)?;
        match child {
            usvg::Node::Path(path) => {
                if !path.is_visible() {
                    continue;
                }

                let unit = tiny_skia::IntRect::from_xywh(0, 0, 1, 1);
                let Some(unit) = unit else { continue };
                let ctx = Context {
                    max_bbox: unit,
                    needed_bbox: unit,
                };

                super::path::fill_path(path, mode, &ctx, transform, target, meter)?;
            }
            usvg::Node::Text(text) => {
                draw_children(text.flattened(), mode, transform, target, meter)?;
            }
            usvg::Node::Group(group) => {
                let transform = transform.pre_concat(group.transform());

                if let Some(nested) = group.clip_path() {
                    clip_group(group, nested, transform, target, meter)?;
                } else {
                    draw_children(group, mode, transform, target, meter)?;
                }
            }
            usvg::Node::Image(_) => {}
        }
    }
    Ok(())
}

fn clip_group(
    children: &usvg::Group,
    clip_path: &usvg::ClipPath,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let Some(mut stencil) = target.child(meter, target.width, target.height) else {
        return Ok(());
    };
    meter.charge(stencil.area().saturating_mul(STENCIL_NS_PER_PIXEL))?;

    draw_children(
        children,
        tiny_skia::BlendMode::SourceOver,
        transform,
        &mut stencil,
        meter,
    )?;
    clip(clip_path, transform, &mut stencil, meter)?;

    let paint = tiny_skia::PixmapPaint {
        blend_mode: tiny_skia::BlendMode::Xor,
        ..tiny_skia::PixmapPaint::default()
    };
    if let (Some(stencil), Some(pixmap)) = (&stencil.pixels, &mut target.pixels) {
        pixmap.draw_pixmap(
            0,
            0,
            stencil.as_ref(),
            &paint,
            tiny_skia::Transform::identity(),
            None,
        );
    }
    stencil.release(meter);
    Ok(())
}

pub fn mask(
    element: &usvg::Mask,
    ctx: &Context,
    transform: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    meter.charge(target.area().saturating_mul(STENCIL_NS_PER_PIXEL))?;
    if element.root().children().is_empty() {
        if let Some(pixmap) = &mut target.pixels {
            pixmap.fill(tiny_skia::Color::TRANSPARENT);
        }
        return Ok(());
    }

    reach(element.rect().to_rect(), transform)?;
    let Some(mut content) = target.child(meter, target.width, target.height) else {
        return Ok(());
    };
    meter.hold(content.area());
    let alpha_mask = content.pixels.as_ref().and_then(|_| {
        let mut alpha_mask = tiny_skia::Mask::new(target.width, target.height)?;
        alpha_mask.fill_path(
            &tiny_skia::PathBuilder::from_rect(element.rect().to_rect()),
            tiny_skia::FillRule::Winding,
            true,
            transform,
        );
        Some(alpha_mask)
    });

    super::render_nodes(element.root(), ctx, transform, &mut content, meter)?;

    if let (Some(pixmap), Some(alpha_mask)) = (&mut content.pixels, &alpha_mask) {
        pixmap.apply_mask(alpha_mask);
    }

    if let Some(nested) = element.mask() {
        mask(nested, ctx, transform, target, meter)?;
    }

    let mask_type = match element.kind() {
        usvg::MaskType::Luminance => tiny_skia::MaskType::Luminance,
        usvg::MaskType::Alpha => tiny_skia::MaskType::Alpha,
    };

    meter.hold(content.area());
    if let (Some(content), Some(pixmap)) = (&mut content.pixels, &mut target.pixels) {
        if element.kind() == usvg::MaskType::Luminance
            && element.color_interpolation() == usvg::ColorInterpolation::LinearRGB
        {
            into_linear_rgb(content.data_mut());
        }

        let mask = tiny_skia::Mask::from_pixmap(content.as_ref(), mask_type);
        pixmap.apply_mask(&mask);
    }
    meter.release(2 * content.area());
    content.release(meter);
    Ok(())
}

fn into_linear_rgb(data: &mut [u8]) {
    for [r, g, b, a] in data.as_chunks_mut::<4>().0 {
        let a = f32::from(*a) / 255.0;
        let convert = |c: u8| {
            let c = SRGB_TO_LINEAR_RGB_TABLE[(f32::from(c) / a + 0.5) as u8 as usize];
            (f32::from(c) * a + 0.5) as u8
        };
        (*r, *g, *b) = (convert(*r), convert(*g), convert(*b));
    }
}

#[rustfmt::skip]
const SRGB_TO_LINEAR_RGB_TABLE: &[u8; 256] = &[
    0,   0,   0,   0,   0,   0,  0,    1,   1,   1,   1,   1,   1,   1,   1,   1,
    1,   1,   2,   2,   2,   2,  2,    2,   2,   2,   3,   3,   3,   3,   3,   3,
    4,   4,   4,   4,   4,   5,  5,    5,   5,   6,   6,   6,   6,   7,   7,   7,
    8,   8,   8,   8,   9,   9,  9,   10,  10,  10,  11,  11,  12,  12,  12,  13,
    13,  13,  14,  14,  15,  15,  16,  16,  17,  17,  17,  18,  18,  19,  19,  20,
    20,  21,  22,  22,  23,  23,  24,  24,  25,  25,  26,  27,  27,  28,  29,  29,
    30,  30,  31,  32,  32,  33,  34,  35,  35,  36,  37,  37,  38,  39,  40,  41,
    41,  42,  43,  44,  45,  45,  46,  47,  48,  49,  50,  51,  51,  52,  53,  54,
    55,  56,  57,  58,  59,  60,  61,  62,  63,  64,  65,  66,  67,  68,  69,  70,
    71,  72,  73,  74,  76,  77,  78,  79,  80,  81,  82,  84,  85,  86,  87,  88,
    90,  91,  92,  93,  95,  96,  97,  99, 100, 101, 103, 104, 105, 107, 108, 109,
    111, 112, 114, 115, 116, 118, 119, 121, 122, 124, 125, 127, 128, 130, 131, 133,
    134, 136, 138, 139, 141, 142, 144, 146, 147, 149, 151, 152, 154, 156, 157, 159,
    161, 163, 164, 166, 168, 170, 171, 173, 175, 177, 179, 181, 183, 184, 186, 188,
    190, 192, 194, 196, 198, 200, 202, 204, 206, 208, 210, 212, 214, 216, 218, 220,
    222, 224, 226, 229, 231, 233, 235, 237, 239, 242, 244, 246, 248, 250, 253, 255,
];
