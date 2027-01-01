use image::metadata::Orientation;

use super::refusal::{unsupported, Refusal};
use super::source::Source;
use crate::jpeg_segments::{self, Marker};
use std::io::{Cursor, Read, Seek};

pub(super) const HEADER_BYTES: u64 = 256 * 1024;

#[derive(Clone, Copy)]
pub(super) struct Span {
    pub(super) offset: u64,
    pub(super) length: u64,
}

pub(super) struct Candidate {
    pub(super) span: Span,
    pub(super) size: (u32, u32),
    pub(super) components: u8,
}

#[derive(Default)]
pub(super) struct Found {
    pub(super) make: String,
    pub(super) model: String,
    pub(super) orientation: Option<Orientation>,
    pub(super) candidates: Vec<Candidate>,
    pub(super) recorded: Option<(u32, u32)>,
    pub(super) sensors: Vec<(u32, u32)>,
    pub(super) high_efficiency: bool,
    pub(super) camera_data: bool,
}

impl Found {
    pub(super) fn name(&self, fallback: &str) -> String {
        let model = self.model.trim();
        let make = self.make.trim();
        match (model.is_empty(), make.is_empty()) {
            (false, _) => model.to_string(),
            (true, false) => make.to_string(),
            (true, true) => fallback.to_string(),
        }
    }

    pub(super) fn reference(&self) -> Option<(u32, u32)> {
        self.recorded.or_else(|| {
            self.sensors
                .iter()
                .copied()
                .max_by_key(|(width, height)| u64::from(*width) * u64::from(*height))
        })
    }
}

pub(super) struct Located {
    pub(super) model: String,
    pub(super) orientation: Orientation,
    pub(super) span: Span,
    pub(super) size: (u32, u32),
    pub(super) components: u8,
    pub(super) camera_data: bool,
}

pub(super) fn jpeg_frame<R: Read + Seek>(
    source: &mut Source<R>,
    span: Span,
) -> Option<((u32, u32), u8)> {
    let head = source.read(span.offset, span.length.min(HEADER_BYTES))?;
    let mut frame = None;
    let walked = jpeg_segments::walk(&mut Cursor::new(head), |marker, data| {
        let Marker::StartOfFrame(0xC0..=0xC2) = marker else {
            return true;
        };
        if let [_, h0, h1, w0, w1, components, ..] = data[..] {
            frame = Some((
                (
                    u32::from(u16::from_be_bytes([w0, w1])),
                    u32::from(u16::from_be_bytes([h0, h1])),
                ),
                components,
            ));
        }
        false
    });
    walked.ok()?;
    frame.filter(|((width, height), _)| *width > 0 && *height > 0)
}

pub(super) fn largest(candidates: Vec<Candidate>) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    for candidate in candidates {
        let area = |c: &Candidate| u64::from(c.size.0) * u64::from(c.size.1);
        if best.as_ref().is_none_or(|b| area(&candidate) > area(b)) {
            best = Some(candidate);
        }
    }
    best
}

pub(super) fn covers(preview: (u32, u32), reference: (u32, u32)) -> bool {
    let sorted = |(a, b): (u32, u32)| (u64::from(a.min(b)), u64::from(a.max(b)));
    let (small, large) = sorted(preview);
    let (ref_small, ref_large) = sorted(reference);
    small * 100 >= ref_small * 95 && large * 100 >= ref_large * 95
}

pub(super) fn finish(found: Found, model: String) -> Result<Located, Refusal> {
    let reference = found.reference();
    let orientation = found.orientation.unwrap_or(Orientation::NoTransforms);
    let camera_data = found.camera_data;
    let Some(best) = largest(found.candidates) else {
        return Err(unsupported(&model, "carries no embedded JPEG preview"));
    };
    let Some(reference) = reference else {
        return Err(unsupported(
            &model,
            "doesn't record its picture size, so a full-size preview can't be told from a thumbnail",
        ));
    };
    if !covers(best.size, reference) {
        return Err(unsupported(
            &model,
            &format!(
                "stores a {} \u{d7} {} preview of a {} \u{d7} {} picture, and serving it would silently resize the photo",
                best.size.0, best.size.1, reference.0, reference.1
            ),
        ));
    }
    Ok(Located {
        model,
        orientation,
        span: best.span,
        size: best.size,
        components: best.components,
        camera_data,
    })
}
