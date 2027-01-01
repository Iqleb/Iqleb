use std::collections::{BTreeMap, BTreeSet};

use super::super::{
    CanvasSize, Diagnostic, DiagnosticAction, DiagnosticLocation, EmbeddedMedia, FidelityImpact,
    MediaId, ObjectContent, Presentation, ShapeFill, SlideElement, SlideLayout, SlideObject, Theme,
};
use super::{PptxWriteError, PptxWriteLimits};

pub(super) const DEFAULT_SLIDE_SIZE: CanvasSize = CanvasSize {
    width_emu: 12_192_000,
    height_emu: 6_858_000,
};
const MIN_SLIDE_EMU: i64 = 914_400;
const MAX_SLIDE_EMU: i64 = 51_206_400;
const MAX_DIAGNOSTICS: usize = 1_024;
pub(super) const DEFAULT_THEME_COLORS: [(&str, [u8; 3]); 12] = [
    ("dk1", [0x00, 0x00, 0x00]),
    ("lt1", [0xFF, 0xFF, 0xFF]),
    ("dk2", [0x44, 0x54, 0x6A]),
    ("lt2", [0xE7, 0xE6, 0xE6]),
    ("accent1", [0x44, 0x72, 0xC4]),
    ("accent2", [0xED, 0x7D, 0x31]),
    ("accent3", [0xA5, 0xA5, 0xA5]),
    ("accent4", [0xFF, 0xC0, 0x00]),
    ("accent5", [0x5B, 0x9B, 0xD5]),
    ("accent6", [0x70, 0xAD, 0x47]),
    ("hlink", [0x05, 0x63, 0xC1]),
    ("folHlink", [0x95, 0x4F, 0x72]),
];

pub(super) struct MasterPlan {
    pub name: Option<String>,
    pub layouts: Vec<SlideLayout>,
    pub theme: Theme,
    first_layout: usize,
}

pub(super) struct MediaEntry<'a> {
    pub part: String,
    pub extension: &'static str,
    pub media: &'a EmbeddedMedia,
}

#[derive(Clone, Copy, Default)]
pub(super) struct SlideSummary {
    pub elements: usize,
    pub pictures: usize,
}

pub(super) struct Plan<'a> {
    pub presentation: &'a Presentation,
    pub slide_size: CanvasSize,
    pub masters: Vec<MasterPlan>,
    pub limits: PptxWriteLimits,
    pub objects: usize,
    pub summaries: Vec<SlideSummary>,
    media: BTreeMap<MediaId, MediaEntry<'a>>,
    seen: BTreeSet<(String, Option<u32>)>,
    notes: Vec<Diagnostic>,
    omitted: usize,
}

impl<'a> Plan<'a> {
    pub(super) fn new(
        presentation: &'a Presentation,
        limits: &PptxWriteLimits,
    ) -> Result<Self, PptxWriteError> {
        if presentation.slides.len() > limits.slides {
            return Err(PptxWriteError::refused(
                "limit-exceeded",
                "writer-plan",
                format!(
                    "the presentation has {} slides, over the limit of {}",
                    presentation.slides.len(),
                    limits.slides
                ),
            ));
        }
        presentation.validate().map_err(|error| {
            PptxWriteError::refused(
                "invalid-model",
                "writer-plan",
                format!("the presentation violates the model: {error:?}"),
            )
        })?;
        let slide_size = presentation.slide_size.unwrap_or(DEFAULT_SLIDE_SIZE);
        for (side, value) in [
            ("width", slide_size.width_emu),
            ("height", slide_size.height_emu),
        ] {
            if !(MIN_SLIDE_EMU..=MAX_SLIDE_EMU).contains(&value) {
                return Err(PptxWriteError::refused(
                    "limit-exceeded",
                    "writer-plan",
                    format!(
                        "the slide {side} of {value} EMU is outside the 1 to 56 inch range a PPTX slide can have"
                    ),
                ));
            }
        }
        let mut plan = Self {
            presentation,
            slide_size,
            masters: Vec::new(),
            limits: *limits,
            objects: 0,
            summaries: Vec::new(),
            media: BTreeMap::new(),
            seen: BTreeSet::new(),
            notes: Vec::new(),
            omitted: 0,
        };
        plan.plan_masters();
        plan.plan_media();
        Ok(plan)
    }

    fn plan_masters(&mut self) {
        let presentation = self.presentation;
        let mut next_layout = 0;
        for master in &presentation.masters {
            let mut layouts = master.layouts.clone();
            if layouts.is_empty() {
                layouts.push(blank_layout());
            }
            let theme = master
                .theme
                .and_then(|index| presentation.themes.get(index))
                .cloned()
                .unwrap_or_else(default_theme);
            self.masters.push(MasterPlan {
                name: master.name.clone(),
                first_layout: next_layout,
                layouts,
                theme,
            });
            next_layout += self.masters.last().map_or(0, |plan| plan.layouts.len());
        }
        if self.masters.is_empty() {
            self.masters.push(MasterPlan {
                name: Some("Iqleb".to_owned()),
                layouts: vec![blank_layout()],
                theme: default_theme(),
                first_layout: 0,
            });
        }
    }

    pub(super) fn layout_number(&self, master: usize, layout: usize) -> usize {
        self.masters[master].first_layout + layout + 1
    }

    pub(super) fn layout_count(&self) -> usize {
        self.masters.iter().map(|master| master.layouts.len()).sum()
    }

    fn plan_media(&mut self) {
        let mut referenced = BTreeSet::new();
        for slide in &self.presentation.slides {
            if let Some(ShapeFill::Bitmap(bitmap)) = &slide.background {
                referenced.insert(bitmap.media.clone());
            }
            for element in &slide.elements {
                match element {
                    SlideElement::Image { image, .. } => {
                        referenced.insert(image.media.clone());
                    }
                    SlideElement::Object(object) => collect_media(object, &mut referenced),
                    SlideElement::Paragraph { .. } | SlideElement::Table { .. } => {}
                }
            }
        }
        let mut used = BTreeSet::new();
        let mut counter = 0usize;
        for id in referenced {
            let Some(media) = self.presentation.media.get(&id) else {
                continue;
            };
            let extension = match media.media_type.as_str() {
                "image/png" if media.bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "png",
                "image/jpeg" if media.bytes.starts_with(&[0xFF, 0xD8, 0xFF]) => "jpeg",
                _ => continue,
            };
            let part = if keeps_part_name(&id.0, extension) && !used.contains(&id.0) {
                id.0.clone()
            } else {
                loop {
                    counter += 1;
                    let candidate = format!("ppt/media/image{counter}.{extension}");
                    if !used.contains(&candidate)
                        && !self.presentation.media.keys().any(|key| key.0 == candidate)
                    {
                        break candidate;
                    }
                }
            };
            used.insert(part.clone());
            let extension = part
                .rsplit_once('.')
                .map_or(extension, |(_, ext)| match ext {
                    "png" => "png",
                    "jpg" => "jpg",
                    _ => "jpeg",
                });
            self.media.insert(
                id,
                MediaEntry {
                    part,
                    extension,
                    media,
                },
            );
        }
    }

    pub(super) fn media_entry(&self, id: &MediaId) -> Option<&MediaEntry<'a>> {
        self.media.get(id)
    }

    pub(super) fn media_parts(&self) -> impl Iterator<Item = (&str, &EmbeddedMedia)> {
        self.media
            .values()
            .map(|entry| (entry.part.as_str(), entry.media))
    }

    pub(super) fn media_extensions(&self) -> BTreeSet<&'static str> {
        self.media.values().map(|entry| entry.extension).collect()
    }

    pub(super) fn record(
        &mut self,
        slide: Option<u32>,
        construct: &str,
        action: DiagnosticAction,
        impact: FidelityImpact,
        message: &str,
    ) {
        if !self.seen.insert((construct.to_owned(), slide)) {
            return;
        }
        if self.notes.len() >= MAX_DIAGNOSTICS {
            self.omitted += 1;
            return;
        }
        let location = DiagnosticLocation {
            slide,
            ..DiagnosticLocation::default()
        };
        if let Ok(diagnostic) =
            Diagnostic::unsupported(location, construct, action, impact, message)
        {
            self.notes.push(diagnostic);
        }
    }

    pub(super) fn into_diagnostics(mut self, presentation: &Presentation) -> Vec<Diagnostic> {
        if self.omitted > 0 {
            let message = format!("{} further writer notes were not listed", self.omitted);
            if let Ok(diagnostic) = Diagnostic::unsupported(
                DiagnosticLocation::default(),
                "writer notes",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                message,
            ) {
                self.notes.push(diagnostic);
            }
        }
        let mut diagnostics = presentation.diagnostics.clone();
        diagnostics.append(&mut self.notes);
        diagnostics
    }

    pub(super) fn check_reopened(&self, reopened: &Presentation) -> Result<(), PptxWriteError> {
        let invalid = |message: String| PptxWriteError::refused("validation", "reopen", message);
        if reopened.slides.len() != self.presentation.slides.len() {
            return Err(invalid(format!(
                "the generated package reopens with {} slides instead of {}",
                reopened.slides.len(),
                self.presentation.slides.len()
            )));
        }
        for (index, (slide, expected)) in reopened.slides.iter().zip(&self.summaries).enumerate() {
            let mut pictures = 0;
            let mut unsupported = 0;
            for element in &slide.elements {
                if let SlideElement::Object(object) = element {
                    count_reopened(object, &mut pictures, &mut unsupported);
                }
            }
            if slide.elements.len() != expected.elements
                || pictures != expected.pictures
                || unsupported != 0
            {
                return Err(invalid(format!(
                    "slide {} reopens with {} objects, {pictures} pictures and {unsupported} unreadable objects instead of {} objects and {} pictures",
                    index + 1,
                    slide.elements.len(),
                    expected.elements,
                    expected.pictures
                )));
            }
        }
        if reopened.masters.len() != self.masters.len() {
            return Err(invalid(format!(
                "the generated package reopens with {} masters instead of {}",
                reopened.masters.len(),
                self.masters.len()
            )));
        }
        Ok(())
    }
}

fn count_reopened(object: &SlideObject, pictures: &mut usize, unsupported: &mut usize) {
    match &object.content {
        ObjectContent::Picture(_) => *pictures += 1,
        ObjectContent::Unsupported(_) => *unsupported += 1,
        ObjectContent::Group(children) => {
            for child in children {
                count_reopened(child, pictures, unsupported);
            }
        }
        ObjectContent::Shape(_) | ObjectContent::Table(_) => {}
    }
}

fn collect_media(object: &SlideObject, referenced: &mut BTreeSet<MediaId>) {
    match &object.content {
        ObjectContent::Picture(image) => {
            referenced.insert(image.media.clone());
        }
        ObjectContent::Group(children) => {
            for child in children {
                collect_media(child, referenced);
            }
        }
        ObjectContent::Shape(shape) => {
            if let ShapeFill::Bitmap(bitmap) = &shape.fill {
                referenced.insert(bitmap.media.clone());
            }
        }
        ObjectContent::Table(_) | ObjectContent::Unsupported(_) => {}
    }
}

fn keeps_part_name(name: &str, extension: &str) -> bool {
    let Some(file) = name.strip_prefix("ppt/media/") else {
        return false;
    };
    let Some((stem, found)) = file.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
        && match extension {
            "png" => found == "png",
            _ => found == "jpg" || found == "jpeg",
        }
}

fn blank_layout() -> SlideLayout {
    SlideLayout {
        name: Some("Blank".to_owned()),
        kind: Some("blank".to_owned()),
    }
}

fn default_theme() -> Theme {
    Theme {
        name: Some("Iqleb".to_owned()),
        colors: DEFAULT_THEME_COLORS
            .iter()
            .map(|(name, [red, green, blue])| {
                (
                    (*name).to_owned(),
                    super::super::RgbColor {
                        red: *red,
                        green: *green,
                        blue: *blue,
                    },
                )
            })
            .collect(),
        major_font: Some("Arial".to_owned()),
        minor_font: Some("Arial".to_owned()),
    }
}
