use std::io::{self, Write};

use thiserror::Error;

use crate::cancel::ConversionCancellation;
use crate::image_pdf::writer::{OutputTooLarge, MAX_PDF_BYTES};
use crate::rich_content::Presentation;

mod build;
mod fonts;
mod geometry;
pub(crate) mod pdf;
mod raster;
#[cfg(test)]
mod report_tests;
mod scene;
mod text;

pub use raster::RasterImage;
pub use scene::{
    DocumentInfo, HatchOp, ImageOp, Matrix, MissingGlyphs, Op, PathOp, PlacedGlyph, RenderReport,
    Scene, ScenePage, Segment, ShadingGeometry, ShadingOp, Stroke, Substitution, TextOp, TiledOp,
};

#[derive(Clone, Debug, PartialEq)]
pub struct RenderLimits {
    pub slides: usize,
    pub objects_per_slide: usize,
    pub text_characters: u64,
    pub paragraph_characters: u64,
    pub glyphs: u64,
    pub picture_pixels: u64,
    pub page_points: f32,
    pub raster_side: u32,
    pub raster_pixels: u64,
}

impl Default for RenderLimits {
    fn default() -> Self {
        RenderLimits {
            slides: 5_000,
            objects_per_slide: 20_000,
            text_characters: 16 * 1024 * 1024,
            paragraph_characters: 1_000_000,
            glyphs: 8_000_000,
            picture_pixels: 50_000_000,
            page_points: 14_400.0,
            raster_side: 16_384,
            raster_pixels: 100_000_000,
        }
    }
}

pub(crate) const MIN_DPI: f32 = 36.0;
pub(crate) const MAX_DPI: f32 = 600.0;
pub(crate) const DEFAULT_DPI: f32 = 96.0;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("the presentation is not valid: {0}")]
    Invalid(String),
    #[error("the deck passes the limit on {what} ({limit})")]
    Limit { what: &'static str, limit: u64 },
    #[error("the rendering was cancelled")]
    Cancelled,
    #[error("the slide number {0} does not exist")]
    NoSuchSlide(usize),
    #[error("the resolution {0} is outside {MIN_DPI} to {MAX_DPI} dots per inch")]
    Resolution(f32),
    #[error("a picture could not be drawn: {0}")]
    Picture(String),
    #[error("could not write the output: {0}")]
    Output(String),
    #[error("could not write the output: {0}")]
    OutputOwn(String),
}

impl RenderError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid",
            Self::Limit { .. } => "limit-exceeded",
            Self::Cancelled => "cancelled",
            Self::NoSuchSlide(_) => "no-such-slide",
            Self::Resolution(_) => "resolution",
            Self::Picture(_) => "picture",
            Self::Output(_) | Self::OutputOwn(_) => "output",
        }
    }
}

pub(super) fn output_error(error: io::Error) -> RenderError {
    if error.kind() == io::ErrorKind::Interrupted {
        return RenderError::Cancelled;
    }
    if error
        .get_ref()
        .is_some_and(|inner| inner.is::<OutputTooLarge>())
    {
        return RenderError::Limit {
            what: "output bytes",
            limit: MAX_PDF_BYTES,
        };
    }
    match crate::error::in_house_text(&error) {
        Some(text) => RenderError::OutputOwn(text),
        None => RenderError::Output(error.to_string()),
    }
}

pub fn layout<'a>(
    presentation: &'a Presentation,
    limits: &RenderLimits,
    cancellation: &ConversionCancellation,
) -> Result<Scene<'a>, RenderError> {
    build::build(presentation, limits, cancellation)
}

pub fn layout_slide<'a>(
    presentation: &'a Presentation,
    slide: usize,
    limits: &RenderLimits,
    cancellation: &ConversionCancellation,
) -> Result<Scene<'a>, RenderError> {
    build::build_slides(presentation, limits, cancellation, Some(slide))
}

impl Scene<'_> {
    pub fn write_pdf<W: Write>(
        &self,
        out: W,
        cancellation: &ConversionCancellation,
    ) -> Result<W, RenderError> {
        pdf::write(self, out, cancellation, &mut |_| {})
    }

    pub fn write_pdf_with_progress<W: Write>(
        &self,
        out: W,
        cancellation: &ConversionCancellation,
        progress: &mut dyn FnMut(usize),
    ) -> Result<W, RenderError> {
        pdf::write(self, out, cancellation, progress)
    }

    pub fn raster_size(&self, page: usize, dpi: f32) -> Result<(u32, u32), RenderError> {
        raster::size(self, page, dpi)
    }

    pub fn rasterise(
        &self,
        page: usize,
        dpi: f32,
        cancellation: &ConversionCancellation,
    ) -> Result<RasterImage, RenderError> {
        raster::draw(self, page, dpi, cancellation)
    }
}
