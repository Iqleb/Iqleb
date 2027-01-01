use std::fmt::Write;

use tiny_skia::Transform;
use usvg::Node;

use super::super::render::{self, Meter, Surface};
use super::affine::Affine;
use super::draw::{Draw, Drawn};
use super::stream::Stream;
use super::{
    deflate, Abort, PictureReason, RasterKind, VectorObject, MAX_RASTERISED_PARTS, REF_MARK,
};

const PICTURE_BYTES_PER_PIXEL: u64 = 12;

impl Draw<'_> {
    pub(super) fn picture(
        &mut self,
        stream: &mut Stream,
        node: &Node,
        parent_abs: Transform,
        kind: RasterKind,
    ) -> Drawn {
        self.poll()?;
        let reference = node.abs_layer_bounding_box();
        let extent = match (node, reference) {
            (Node::Path(path), reference) => reference
                .and(path.abs_stroke_bounding_box())
                .ok_or(Abort::Picture(PictureReason::TooComplex))?,
            (_, Some(layer)) => layer.to_rect(),
            (_, None) => return Ok(()),
        };
        let Some(reference) = reference else {
            return Ok(());
        };
        let (canvas_width, canvas_height) = (self.canvas.0 as f32, self.canvas.1 as f32);
        let left = extent.left().max(0.0);
        let top = extent.top().max(0.0);
        let right = extent.right().min(canvas_width);
        let bottom = extent.bottom().min(canvas_height);
        let Some(to_page) = Affine::from(parent_abs).invert() else {
            return Ok(());
        };
        if right <= left || bottom <= top {
            return Ok(());
        }
        let scale = (self.scale)();
        let width = ((right - left) * scale).ceil().max(1.0) as u32;
        let height = ((bottom - top) * scale).ceil().max(1.0) as u32;
        let bytes = u64::from(width) * u64::from(height) * PICTURE_BYTES_PER_PIXEL;
        if bytes > self.raster_bytes_left || self.parts.len() >= MAX_RASTERISED_PARTS {
            return Err(Abort::Picture(PictureReason::TooComplex));
        }
        self.raster_bytes_left -= bytes;
        let transform = Transform::from_scale(scale, scale)
            .pre_translate(-left, -top)
            .pre_concat(parent_abs)
            .pre_translate(reference.x(), reference.y());
        let Some(mut counted) = Surface::new(&mut self.meter, width, height, false) else {
            return Ok(());
        };
        let fits = render::node(node, transform, &mut counted, &mut self.meter).is_ok()
            && self.meter.peak_bytes <= self.raster_limit;
        counted.release(&mut self.meter);
        self.poll()?;
        if !fits {
            return Err(Abort::Picture(PictureReason::TooComplex));
        }
        let mut meter = Meter::new(self.cancelled);
        let Some(mut canvas) = Surface::new(&mut meter, width, height, true) else {
            return Ok(());
        };
        render::node(node, transform, &mut canvas, &mut meter).map_err(|_| Abort::Cancelled)?;
        let Some(pixmap) = canvas.release(&mut meter) else {
            return Ok(());
        };
        let straight = pixmap.take_demultiplied();
        let mut colour = Vec::new();
        let mut alpha = Vec::new();
        for pixel in straight.as_chunks::<4>().0 {
            colour.extend_from_slice(&pixel[..3]);
            alpha.push(pixel[3]);
        }
        if alpha.iter().all(|&value| value == 0) {
            return Ok(());
        }
        let header = format!(
            "/Type /XObject /Subtype /Image /Width {width} /Height {height} /BitsPerComponent 8"
        );
        let mask = if alpha.iter().all(|&value| value == 255) {
            String::new()
        } else {
            let object = self.add(VectorObject {
                dictionary: format!("{header} /ColorSpace /DeviceGray /Filter /FlateDecode"),
                data: Some(deflate(&alpha)),
            })?;
            format!(" /SMask {REF_MARK}{object}{REF_MARK}")
        };
        let object = self.add(VectorObject {
            dictionary: format!(
                "{header} /ColorSpace /DeviceRGB /Interpolate true{mask} /Filter /FlateDecode"
            ),
            data: Some(deflate(&colour)),
        })?;
        let name = stream.xobject(object);
        let (unit_width, unit_height) = (
            f64::from(width) / f64::from(scale),
            f64::from(height) / f64::from(scale),
        );
        let placement = Affine::new(
            unit_width,
            0.0,
            0.0,
            -unit_height,
            f64::from(left),
            f64::from(top) + unit_height,
        )
        .then(to_page);
        let _ = writeln!(
            stream.content,
            "q\n{} cm\n/{name} Do\nQ",
            placement.operands()
        );
        self.parts.push(kind);
        Ok(())
    }
}
