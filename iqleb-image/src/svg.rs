use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use usvg::roxmltree;

use crate::guard::{self, Decoding, ImageHeader};
use crate::resolution::Resolution;
use crate::{ColorType, DecodedImage, HeaderSummary, ImageError, ImageMemoryDetail};

mod containment;
mod pictures;
mod read_limit;
mod render;
mod scan;
mod size;
mod tree_size;
mod vector;

#[cfg(test)]
mod tests;

pub use containment::in_contained_svg_step;
pub use pictures::{MAX_SVG_PICTURES, MAX_SVG_PICTURE_HREF_BYTES, MAX_SVG_PICTURE_PIXELS};
pub use scan::SvgIgnored;
pub use size::{SvgSize, MAX_SVG_SCALE_MILLI, MIN_SVG_SCALE_MILLI};
pub use vector::{
    svg_picture, svg_picture_sized, PictureReason, RasterKind, SvgPicture, VectorObject,
    VectorPicture, MAX_RASTERISED_PARTS, MAX_VECTOR_CONTENT_BYTES, MAX_VECTOR_OBJECTS,
};

pub const MAX_SVG_BYTES: u64 = 16 * 1024 * 1024;
pub const SVG_DPI: f64 = 96.0;
const RENDER_STACK_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_SVG_WORK_SECONDS: u64 = 30;
const MAX_SVG_REACH_PIXELS: u32 = 1 << 20;
const CANCEL_POLL: Duration = Duration::from_millis(20);
const PICTURE_DECODE_NS_PER_PIXEL: u64 = 60;
const READ_BUDGET_NS: u64 = MAX_SVG_WORK_SECONDS * 1_000_000_000;

#[cfg(test)]
thread_local! {
    static LOWERED_READ_BUDGET: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

fn read_budget_ns() -> u64 {
    #[cfg(test)]
    if let Some(lowered) = LOWERED_READ_BUDGET.get() {
        return lowered;
    }
    READ_BUDGET_NS
}

const TOO_MANY_ELEMENTS: &str = "it has more than 1,000,000 elements once <use> references are resolved, or is nested more than 1,024 levels deep";

#[cfg(test)]
thread_local! {
    static LOWERED_DRAWING_BYTES: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

fn drawing_bytes_limit() -> u64 {
    #[cfg(test)]
    if let Some(lowered) = LOWERED_DRAWING_BYTES.get() {
        return lowered;
    }
    guard::decode_alloc_bytes(Decoding::Still(Some(image::ImageFormat::Png)))
}

struct Prepared {
    tree: usvg::Tree,
    width: u32,
    height: u32,
    scale: f64,
    ignored: Vec<SvgIgnored>,
    held: pictures::Held,
}

pub(crate) fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

fn invalid(source: &str, reason: impl Into<String>) -> ImageError {
    ImageError::InvalidSvg {
        path: source.to_string(),
        reason: reason.into(),
    }
}

fn parse_failed(source: &str, reason: impl Into<String>) -> ImageError {
    ImageError::InvalidSvgParse {
        path: source.to_string(),
        reason: reason.into(),
    }
}

fn read_text(path: &Path, source: &str) -> Result<String, ImageError> {
    let read_error = |error| ImageError::Read {
        path: source.to_string(),
        source: error,
    };
    let file = std::fs::File::open(path).map_err(read_error)?;
    let mut bytes = Vec::new();
    file.take(MAX_SVG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    if bytes.len() as u64 > MAX_SVG_BYTES {
        return Err(ImageError::UnsupportedSvg {
            path: source.to_string(),
            reason: format!(
                "it is larger than the {} Iqleb reads for an SVG",
                guard::human_bytes(MAX_SVG_BYTES)
            ),
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| invalid(source, "it is not UTF-8 text"))?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

fn resolve(
    source: &str,
    tree: &usvg::Tree,
    size: Option<SvgSize>,
) -> Result<(u32, u32, f64), ImageError> {
    let base = tree.size();
    let resolved = size
        .unwrap_or(SvgSize::Scale { milli: 1000 })
        .apply(f64::from(base.width()), f64::from(base.height()));
    let milli = resolved.factor * 1000.0;
    if !(f64::from(MIN_SVG_SCALE_MILLI)..=f64::from(MAX_SVG_SCALE_MILLI)).contains(&milli.round()) {
        return Err(ImageError::UnsupportedSvg {
            path: source.to_string(),
            reason: format!(
                "the raster size scales the drawing by {:.3}x, outside the 0.125x to 64x Iqleb draws",
                resolved.factor
            ),
        });
    }
    let (width, height) = (resolved.width.ceil() as u32, resolved.height.ceil() as u32);
    guard::check_dimensions(source, width, height)?;
    Ok((width, height, resolved.factor))
}

fn prepare(path: &Path, size: Option<SvgSize>) -> Result<Prepared, ImageError> {
    let source = path.display().to_string();
    let text = read_text(path, &source)?;
    let document = containment::contained(&source, || {
        roxmltree::Document::parse_with_options(
            &text,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: scan::MAX_XML_NODES,
                ..roxmltree::ParsingOptions::default()
            },
        )
    })?
    .map_err(|error| match error {
        roxmltree::Error::DtdDetected => ImageError::UnsupportedSvg {
            path: source.clone(),
            reason: "it declares a DOCTYPE or entities; remove the <!DOCTYPE> block".to_string(),
        },
        roxmltree::Error::NodesLimitReached => ImageError::UnsupportedSvg {
            path: source.clone(),
            reason: format!(
                "it has more than {} XML nodes",
                crate::grouped(scan::MAX_XML_NODES)
            ),
        },
        other => parse_failed(&source, other.to_string()),
    })?;
    let ignored = scan::check(&document, &source)?;
    read_limit::check(&document, &source, read_budget_ns())?;
    tree_size::check(&document, &source, drawing_bytes_limit())?;
    let pictures = pictures::Pictures::new(&source);
    let tree = containment::contained(&source, || {
        usvg::Tree::from_xmltree(&document, &usvg::Options::default(), &pictures.resolvers())
    })?
    .map_err(|error| match error {
        usvg::Error::ElementsLimitReached => read_limit::too_much_work(&source),
        usvg::Error::ParsingFailed(roxmltree::Error::NodesLimitReached) => {
            ImageError::UnsupportedSvg {
                path: source.clone(),
                reason: TOO_MANY_ELEMENTS.to_string(),
            }
        }
        other => parse_failed(&source, other.to_string()),
    });
    let held = pictures.finish()?;
    let tree = tree?;
    drop(document);
    let (width, height, scale) = resolve(&source, &tree, size)?;
    Ok(Prepared {
        tree,
        width,
        height,
        scale,
        ignored,
        held,
    })
}

pub(crate) fn header_path(path: &Path) -> Result<ImageHeader, ImageError> {
    let prepared = prepare(path, None)?;
    Ok(ImageHeader {
        width: prepared.width,
        height: prepared.height,
        reoriented: false,
    })
}

pub(crate) fn summary_path(path: &Path, frame: Option<usize>) -> Result<HeaderSummary, ImageError> {
    if let Some(index) = frame.filter(|&index| index != 0) {
        return Err(ImageError::FrameOutOfRange {
            path: path.display().to_string(),
            index,
            count: 1,
        });
    }
    let header = header_path(path)?;
    Ok(HeaderSummary {
        width: header.width,
        height: header.height,
        color_type: ColorType::Rgba8,
    })
}

pub(crate) fn decode_path(path: &Path) -> Result<DecodedImage, ImageError> {
    decode_path_cancellable(path, None, || false)
}

pub fn decode_svg_cancellable(
    path: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<DecodedImage, ImageError> {
    decode_svg_sized_cancellable(path, None, cancelled)
}

pub fn decode_svg_sized_cancellable(
    path: &Path,
    size: Option<SvgSize>,
    cancelled: impl Fn() -> bool,
) -> Result<DecodedImage, ImageError> {
    crate::guard::forget_decode_charge();
    if !is_svg(path) {
        return crate::decode_from_path(path);
    }
    decode_path_cancellable(path, size, cancelled)
}

fn decode_path_cancellable(
    path: &Path,
    size: Option<SvgSize>,
    cancelled: impl Fn() -> bool,
) -> Result<DecodedImage, ImageError> {
    let source = path.display().to_string();
    let Prepared {
        tree,
        width,
        height,
        scale,
        ignored,
        held,
    } = prepare(path, size)?;
    check_cost(&source, &tree, width, height, scale, held, &cancelled)?;
    let pixels = render(tree, width, height, scale, &cancelled, &source)?;
    let resolution = Resolution {
        x: SVG_DPI * scale,
        y: SVG_DPI * scale,
    };
    Ok(DecodedImage::from_rgba8(width, height, pixels)?
        .with_resolution(Some(resolution))
        .with_svg_ignored(ignored))
}

fn check_cost(
    source: &str,
    tree: &usvg::Tree,
    width: u32,
    height: u32,
    scale: f64,
    held: pictures::Held,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), ImageError> {
    let (work_ns, peak_bytes, stopped) = count(tree, width, height, scale as f32, held, cancelled)
        .map_err(|error| invalid(source, format!("the renderer could not start: {error}")))?;
    if cancelled() {
        return Err(ImageError::DecodeCancelled);
    }
    if stopped == Some(render::Stop::Reach) {
        return Err(ImageError::UnsupportedSvg {
            path: source.to_string(),
            reason: format!(
                "a shape reaches further than {} pixels from the picture's origin; \
                 make it smaller or move it closer",
                crate::grouped(MAX_SVG_REACH_PIXELS)
            ),
        });
    }
    let canvas = guard::estimated_decode_bytes(width, height);
    let needed = peak_bytes.saturating_add(held.encoded_bytes);
    let limit = guard::decode_alloc_bytes(Decoding::Still(Some(image::ImageFormat::Png)));
    if needed > limit {
        return Err(ImageError::NeedsMemory {
            path: source.to_string(),
            detail: ImageMemoryDetail::SvgLayersTooBig {
                width,
                height,
                layers: peak_bytes.div_ceil(canvas.max(1)),
                size: guard::human_bytes(needed),
                limit: guard::human_bytes(limit),
            },
        });
    }
    let seconds = work_ns / 1_000_000_000;
    if seconds > MAX_SVG_WORK_SECONDS {
        return Err(ImageError::UnsupportedSvg {
            path: source.to_string(),
            reason: format!(
                "drawing it would take an estimated {} seconds, above the {MAX_SVG_WORK_SECONDS} second limit; \
                 reduce filter radii, octaves, blur and stacked transparency",
                crate::grouped(u32::try_from(seconds).unwrap_or(u32::MAX))
            ),
        });
    }
    Ok(())
}

fn count(
    tree: &usvg::Tree,
    width: u32,
    height: u32,
    scale: f32,
    held: pictures::Held,
    cancelled: &dyn Fn() -> bool,
) -> std::io::Result<(u64, u64, Option<render::Stop>)> {
    let stop = AtomicBool::new(cancelled());
    let stopped = &stop;
    let (done, walking) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let counted = std::thread::Builder::new()
            .stack_size(RENDER_STACK_BYTES)
            .spawn_scoped(scope, move || {
                let _done = done;
                let _step = containment::enter();
                let cancelled = || stopped.load(Ordering::Relaxed);
                let mut meter = render::Meter::new(&cancelled);
                let decoding = held.pixels.saturating_mul(PICTURE_DECODE_NS_PER_PIXEL);
                let mut walked = meter.charge(decoding);
                if walked.is_ok() {
                    if let Some(mut canvas) = render::Surface::new(&mut meter, width, height, false)
                    {
                        walked = render::tree(tree, scale, &mut canvas, &mut meter);
                    }
                }
                (meter.work_ns, meter.peak_bytes, walked.err())
            })?;
        while walking.recv_timeout(CANCEL_POLL) == Err(RecvTimeoutError::Timeout) {
            if cancelled() {
                stopped.store(true, Ordering::Relaxed);
            }
        }
        counted
            .join()
            .map_err(|_| std::io::Error::other("the count stopped unexpectedly"))
    })
}

fn paint(
    tree: &usvg::Tree,
    width: u32,
    height: u32,
    scale: f32,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    let mut meter = render::Meter::new(cancelled);
    let mut canvas = render::Surface::new(&mut meter, width, height, true)?;
    render::tree(tree, scale, &mut canvas, &mut meter).ok()?;
    canvas
        .release(&mut meter)
        .map(|pixmap| pixmap.take_demultiplied())
}

fn render(
    tree: usvg::Tree,
    width: u32,
    height: u32,
    scale: f64,
    cancelled: &impl Fn() -> bool,
    source: &str,
) -> Result<Vec<u8>, ImageError> {
    if cancelled() {
        return Err(ImageError::DecodeCancelled);
    }
    let (sender, receiver) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    std::thread::Builder::new()
        .stack_size(RENDER_STACK_BYTES)
        .spawn(move || {
            let _step = containment::enter();
            let cancelled = || stopped.load(Ordering::Relaxed);
            let rendered = paint(&tree, width, height, scale as f32, &cancelled);
            let _ = sender.send(rendered);
        })
        .map_err(|error| invalid(source, format!("the renderer could not start: {error}")))?;
    loop {
        if cancelled() {
            stop.store(true, Ordering::Relaxed);
            return Err(ImageError::DecodeCancelled);
        }
        match receiver.recv_timeout(CANCEL_POLL) {
            Ok(Some(pixels)) => return Ok(pixels),
            Ok(None) => return Err(invalid(source, "its size leaves no pixels to render")),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(invalid(source, "the renderer stopped unexpectedly"))
            }
        }
    }
}
