use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::resolution::Resolution;
use crate::{DecodedImage, ImageError};

use super::{Prepared, SvgIgnored, SvgSize, SVG_DPI};

mod affine;
mod draw;
mod paint;
mod picture;
mod stream;

const REF_MARK: char = '\u{1}';
const RANGE: f32 = 1_000_000.0;
const RASTER_SCALE: f32 = 2.0;
pub const MAX_VECTOR_CONTENT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_VECTOR_OBJECTS: usize = 50_000;
pub const MAX_RASTERISED_PARTS: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RasterKind {
    Filter,
    Mask,
    Pattern,
    Gradient,
    Clip,
    Join,
    Range,
    Picture,
}

impl RasterKind {
    pub fn label(self) -> &'static str {
        match self {
            RasterKind::Filter => "filters",
            RasterKind::Mask => "masks",
            RasterKind::Pattern => "patterns",
            RasterKind::Gradient => "gradients with repeating spread or transparent stops",
            RasterKind::Clip => "clip paths of several shapes",
            RasterKind::Join => "miter-clip joins",
            RasterKind::Range => "shapes with very large coordinates",
            RasterKind::Picture => "embedded pictures",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureReason {
    BlendMode,
    TooComplex,
}

impl PictureReason {
    pub fn label(self) -> &'static str {
        match self {
            PictureReason::BlendMode => "it uses a blend mode PDF cannot apply to a picture",
            PictureReason::TooComplex => "it is too complex to keep as vector drawing",
        }
    }
}

#[derive(Debug)]
pub struct VectorObject {
    pub dictionary: String,
    pub data: Option<Vec<u8>>,
}

impl VectorObject {
    pub fn dictionary_with(&self, reference: impl Fn(usize) -> String) -> String {
        let mut text = String::new();
        for (position, part) in self.dictionary.split(REF_MARK).enumerate() {
            if position % 2 == 1 {
                text.push_str(&reference(part.parse().unwrap_or(0)));
            } else {
                text.push_str(part);
            }
        }
        text
    }
}

#[derive(Debug)]
pub struct VectorPicture {
    pub width: u32,
    pub height: u32,
    pub objects: Vec<VectorObject>,
    pub form: usize,
    pub ignored: Vec<SvgIgnored>,
    pub rasterised: Vec<RasterKind>,
    pub shapes: usize,
}

impl VectorPicture {
    pub fn is_vector(&self) -> bool {
        self.shapes > 0 || self.rasterised.is_empty()
    }
}

#[derive(Debug)]
pub enum SvgPicture {
    Vector(VectorPicture),
    Raster {
        image: DecodedImage,
        reason: PictureReason,
    },
}

struct Built {
    objects: Vec<VectorObject>,
    form: usize,
    parts: Vec<RasterKind>,
    shapes: usize,
}

pub(super) enum Abort {
    Cancelled,
    Picture(PictureReason),
    Raster(RasterKind),
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = encoder.write_all(bytes);
    encoder.finish().unwrap_or_default()
}

pub fn svg_picture(
    path: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<SvgPicture, ImageError> {
    svg_picture_sized(path, None, cancelled)
}

pub fn svg_picture_sized(
    path: &Path,
    size: Option<SvgSize>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<SvgPicture, ImageError> {
    let source = path.display().to_string();
    let Prepared {
        tree,
        width,
        height,
        ignored,
        held,
        ..
    } = super::prepare(path, None)?;
    let check = |width, height, scale| {
        super::check_cost(&source, &tree, width, height, scale, held, cancelled)
    };
    check(width, height, 1.0)?;
    let (target_width, target_height, target_scale) = match size {
        Some(size) => super::resolve(&source, &tree, Some(size))?,
        None => (width, height, 1.0),
    };
    if size.is_some() {
        check(target_width, target_height, target_scale)?;
    }
    let chosen = OnceLock::new();
    let scale = || {
        *chosen.get_or_init(|| match size {
            Some(_) => target_scale as f32,
            None => {
                let doubled = check(
                    width.saturating_mul(2),
                    height.saturating_mul(2),
                    f64::from(RASTER_SCALE),
                );
                if doubled.is_ok() {
                    RASTER_SCALE
                } else {
                    1.0
                }
            }
        })
    };
    if cancelled() {
        return Err(ImageError::DecodeCancelled);
    }
    let drawn = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(super::RENDER_STACK_BYTES)
            .spawn_scoped(scope, || {
                let _step = super::containment::enter();
                draw::Draw::new(width, height, &scale, cancelled).run(&tree)
            })
            .map_err(|error| {
                super::parse_failed(&source, format!("the renderer could not start: {error}"))
            })?
            .join()
            .map_err(|_| super::invalid(&source, "the renderer stopped unexpectedly"))
    })?;
    let reason = match drawn {
        Ok(built) => {
            return Ok(SvgPicture::Vector(VectorPicture {
                width,
                height,
                objects: built.objects,
                form: built.form,
                ignored,
                rasterised: built.parts,
                shapes: built.shapes,
            }))
        }
        Err(Abort::Cancelled) => return Err(ImageError::DecodeCancelled),
        Err(Abort::Picture(reason)) => reason,
        Err(Abort::Raster(_)) => PictureReason::TooComplex,
    };
    let pixels = super::render(
        tree,
        target_width,
        target_height,
        target_scale,
        &cancelled,
        &source,
    )?;
    let resolution = Resolution {
        x: SVG_DPI * target_scale,
        y: SVG_DPI * target_scale,
    };
    let image = DecodedImage::from_rgba8(target_width, target_height, pixels)?
        .with_resolution(Some(resolution))
        .with_svg_ignored(ignored);
    Ok(SvgPicture::Raster { image, reason })
}
