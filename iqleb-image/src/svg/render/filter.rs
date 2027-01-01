// Copyright 2018 the Resvg Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use usvg::filtra_types::{Primitive, TransferFunction};

use super::meter::{Meter, Stop, Surface, NODE_NS};

const BLUR_NS_PER_PIXEL: u64 = 200;
const OTHER_PRIMITIVE_NS_PER_PIXEL: u64 = 60;
const TURBULENCE_NS_PER_OCTAVE_PIXEL: u64 = 80;
const CONVOLVE_NS_PER_CELL_PIXEL: u64 = 8;
const MERGE_NS_PER_INPUT_PIXEL: u64 = 1;
const MERGE_NS_PER_SPLIT: u64 = 1;
const FILTER_VALUE_NS: u64 = 20;

pub fn apply(
    filter: &usvg::filter::Filter,
    ts: tiny_skia::Transform,
    target: &mut Surface,
    meter: &mut Meter,
) -> Result<(), Stop> {
    let (sx, sy) = ts.get_scale();
    for node in filter.nodes() {
        let rate = ns_per_pixel(&node.primitive, sx.max(sy));
        meter.charge(NODE_NS.saturating_add(target.area().saturating_mul(rate)))?;
        meter.charge(extra_ns(node, target))?;
    }

    let transform = filtra::Transform::new(sx, sy, ts.tx, ts.ty);
    let (width, height) = (target.width, target.height);
    let plan = filtra::Plan::new(filter, transform, width, height);
    let buffers = (plan.buffer_count() as u64)
        .saturating_mul(plan.buffer_size())
        .saturating_mul(4);

    meter.hold(buffers);
    if let Some(pixmap) = &mut target.pixels {
        let pixmap = filtra::cpu::PixmapMut::from_data(pixmap.data_mut(), width, height);
        let mut pool = filtra::cpu::BufferPool::new(0);
        plan.apply(pixmap, &mut pool, |_, _, _, _| {});
    }
    meter.release(buffers);
    Ok(())
}

fn extra_ns(node: &usvg::filtra_types::Node<usvg::Group>, target: &Surface) -> u64 {
    let values = |function: &TransferFunction| match function {
        TransferFunction::Table(values) | TransferFunction::Discrete(values) => values.len(),
        _ => 0,
    };
    match &node.primitive {
        Primitive::Merge(_) => {
            let inputs = node.inputs.len() as u64;
            let pixels = target.area().saturating_mul(MERGE_NS_PER_INPUT_PIXEL);
            let splits = inputs.min(u64::from(target.width));
            let segments = u64::from(target.height).saturating_mul(splits);
            inputs
                .saturating_mul(pixels.saturating_add(segments.saturating_mul(MERGE_NS_PER_SPLIT)))
        }
        Primitive::ComponentTransfer(transfer) => {
            let count = [
                &transfer.red,
                &transfer.green,
                &transfer.blue,
                &transfer.alpha,
            ]
            .map(values)
            .iter()
            .sum::<usize>();
            (count as u64).saturating_mul(FILTER_VALUE_NS)
        }
        Primitive::ConvolveMatrix(convolve) => {
            (convolve.kernel.len() as u64).saturating_mul(FILTER_VALUE_NS)
        }
        _ => 0,
    }
}

fn ns_per_pixel(primitive: &Primitive<usvg::Group>, scale: f32) -> u64 {
    let span = |radius: f32| {
        let reach = (radius * scale).ceil() as u64;
        reach.saturating_mul(2).saturating_add(1)
    };
    match primitive {
        Primitive::Morphology(morphology) => {
            span(morphology.radius_x).saturating_mul(span(morphology.radius_y))
        }
        Primitive::Turbulence(turbulence) => TURBULENCE_NS_PER_OCTAVE_PIXEL.saturating_mul(
            u64::from(u32::try_from(turbulence.num_octaves).unwrap_or(1)),
        ),
        Primitive::ConvolveMatrix(convolve)
            if u64::from(convolve.order_x) * u64::from(convolve.order_y)
                == convolve.kernel.len() as u64 =>
        {
            CONVOLVE_NS_PER_CELL_PIXEL.saturating_mul(convolve.kernel.len() as u64)
        }
        Primitive::GaussianBlur(_) | Primitive::DropShadow(_) => BLUR_NS_PER_PIXEL,
        _ => OTHER_PRIMITIVE_NS_PER_PIXEL,
    }
}
