use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use iqleb_image::FrameLayout;

use crate::cancel::ConversionCancellation;
use crate::convert::presentation::{read_deck, render_error};
use crate::document_security::WorkControl;
use crate::format::InputFormat;
use crate::rich_content::Presentation;
use crate::slide_render::{layout, RenderError, RenderLimits, DEFAULT_DPI, MAX_DPI, MIN_DPI};
use crate::{Detail, IqlebError};

pub const DEFAULT_SLIDE_DPI: u32 = DEFAULT_DPI as u32;
pub const MIN_SLIDE_DPI: u32 = MIN_DPI as u32;
pub const MAX_SLIDE_DPI: u32 = MAX_DPI as u32;

type Stamp = (PathBuf, u64, Option<SystemTime>);

static LOADED: Mutex<Option<(Stamp, Arc<Presentation>)>> = Mutex::new(None);

pub(crate) fn load(
    input: &Path,
    format: InputFormat,
    cancellation: &ConversionCancellation,
) -> Result<Arc<Presentation>, IqlebError> {
    let metadata = std::fs::metadata(input).map_err(|e| IqlebError::io(input, e))?;
    let stamp = (
        input.to_path_buf(),
        metadata.len(),
        metadata.modified().ok(),
    );
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((held, presentation)) = loaded.as_ref() {
        if *held == stamp {
            return Ok(Arc::clone(presentation));
        }
    }
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    let presentation = Arc::new(read_deck(input, format, &control)?);
    *loaded = Some((stamp, Arc::clone(&presentation)));
    Ok(presentation)
}

const MACRO_EXTENSIONS: [&str; 3] = ["pptm", "ppsm", "potm"];

pub(crate) fn refuse_macro_spelling(input: &Path) -> Result<(), IqlebError> {
    let extension = input
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension {
        Some(extension) if MACRO_EXTENSIONS.contains(&extension.as_str()) => {
            Err(IqlebError::DocumentRefused {
                path: input.display().to_string(),
                code: "active-content",
                stage: "pptx-extension",
                message: format!(
                    "macro-enabled presentations (.{extension}) are not converted to images; \
                     save the deck as .pptx, .ppsx or .potx"
                ),
            })
        }
        _ => Ok(()),
    }
}

pub(crate) fn slide_dpi_needs_deck_image(input: &Path) -> IqlebError {
    IqlebError::read_detail(
        input,
        Detail::image_refused(
            "a slide resolution applies only to a presentation converted to images",
        ),
    )
}

pub(crate) fn check_dpi(input: &Path, output: &Path, dpi: Option<u32>) -> Result<f32, IqlebError> {
    let dpi = dpi.unwrap_or(DEFAULT_SLIDE_DPI) as f32;
    if (MIN_DPI..=MAX_DPI).contains(&dpi) {
        return Ok(dpi);
    }
    Err(render_error(input, output, RenderError::Resolution(dpi)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckPlan {
    pub slides: usize,
    pub layouts: Vec<FrameLayout>,
}

pub fn plan_deck_images(
    input: &Path,
    dpi: Option<u32>,
    cancellation: &ConversionCancellation,
) -> Result<DeckPlan, IqlebError> {
    refuse_macro_spelling(input)?;
    let dpi = check_dpi(input, input, dpi)?;
    let format = InputFormat::from_path(input).unwrap_or(InputFormat::Pptx);
    let presentation = load(input, format, cancellation)?;
    let scene = layout(&presentation, &RenderLimits::default(), cancellation)
        .map_err(|error| render_error(input, input, error))?;
    let mut layouts = Vec::new();
    for page in 0..scene.pages.len() {
        let (width, height) = scene
            .raster_size(page, dpi)
            .map_err(|error| render_error(input, input, error))?;
        layouts.push(FrameLayout {
            width,
            height,
            channels: 3,
            sample_bytes: 1,
            frames: 1,
        });
    }
    Ok(DeckPlan {
        slides: layouts.len(),
        layouts,
    })
}
