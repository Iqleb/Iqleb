use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use iqleb_image::{DecodedImage, Resolution, SvgPicture, VectorPicture};

use crate::cancel::{self, ConversionCancellation};
use crate::convert::{
    check_output_compression, output_len, output_path_has_trailing_separator,
    preflight_output_directory, process_resources, resolves_to_same_file, validate_output_path,
    ConvertOptions, ConvertReport, DocumentConversionFidelity, DocumentConversionReport,
    OnExisting, TempOutput,
};
use crate::format::{Family, InputFormat, OutputFormat};
use crate::note::split_notes;
use crate::progress::Progress;
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind, Ours};

use layout::{MM_PER_INCH, POINTS_PER_INCH};
use plan::{Frames, Part};
use writer::{real, Filter, ObjectId, OutputTooLarge, PdfWriter, SinkFailed};
use xobject::Picture;

mod layout;
mod page_plan;
mod plan;
mod vector;
pub(crate) mod writer;
mod xobject;

pub use page_plan::{plan_pdf_pages, PdfPagePlacement, PdfPagePlan, MAX_PLANNED_PDF_PAGES};
pub use vector::SvgPdfRoute;

pub const MAX_PDF_MARGIN_MM: u32 = 50;
const MAX_PREALLOCATED_INPUTS: usize = 1_024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PdfPageSize {
    #[default]
    Original,
    A4,
    Letter,
}

impl PdfPageSize {
    pub const ALL: [PdfPageSize; 3] = [PdfPageSize::Original, PdfPageSize::A4, PdfPageSize::Letter];

    pub fn token(self) -> &'static str {
        match self {
            PdfPageSize::Original => "original",
            PdfPageSize::A4 => "a4",
            PdfPageSize::Letter => "letter",
        }
    }
}

impl FromStr for PdfPageSize {
    type Err = PdfOptionError;

    fn from_str(given: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|size| size.token().eq_ignore_ascii_case(given.trim()))
            .ok_or_else(|| PdfOptionError::PageSize {
                given: given.to_string(),
            })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PdfOrientation {
    #[default]
    Auto,
    Portrait,
    Landscape,
}

impl PdfOrientation {
    pub const ALL: [PdfOrientation; 3] = [
        PdfOrientation::Auto,
        PdfOrientation::Portrait,
        PdfOrientation::Landscape,
    ];

    pub fn token(self) -> &'static str {
        match self {
            PdfOrientation::Auto => "auto",
            PdfOrientation::Portrait => "portrait",
            PdfOrientation::Landscape => "landscape",
        }
    }
}

impl FromStr for PdfOrientation {
    type Err = PdfOptionError;

    fn from_str(given: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|orientation| orientation.token().eq_ignore_ascii_case(given.trim()))
            .ok_or_else(|| PdfOptionError::Orientation {
                given: given.to_string(),
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PdfOptionError {
    #[error("PDF page size must be one of: original, a4, letter (got '{given}').")]
    PageSize { given: String },
    #[error("PDF orientation must be one of: auto, portrait, landscape (got '{given}').")]
    Orientation { given: String },
    #[error("PDF margin must be between 0 and {MAX_PDF_MARGIN_MM} mm (got {given}).")]
    Margin { given: u32 },
    #[error("SVG to PDF route must be one of: vector, image (got '{given}').")]
    SvgRoute { given: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfPageOptions {
    page_size: PdfPageSize,
    margin_mm: u32,
    orientation: PdfOrientation,
    repeat_header: bool,
    svg_route: SvgPdfRoute,
}

impl Default for PdfPageOptions {
    fn default() -> Self {
        PdfPageOptions {
            page_size: PdfPageSize::default(),
            margin_mm: 0,
            orientation: PdfOrientation::default(),
            repeat_header: true,
            svg_route: SvgPdfRoute::default(),
        }
    }
}

impl PdfPageOptions {
    pub fn new(page_size: PdfPageSize, margin_mm: u32) -> Result<Self, PdfOptionError> {
        if margin_mm > MAX_PDF_MARGIN_MM {
            return Err(PdfOptionError::Margin { given: margin_mm });
        }
        Ok(PdfPageOptions {
            page_size,
            margin_mm,
            ..PdfPageOptions::default()
        })
    }

    pub fn with_orientation(self, orientation: PdfOrientation) -> Self {
        PdfPageOptions {
            orientation,
            ..self
        }
    }

    pub fn with_repeat_header(self, repeat_header: bool) -> Self {
        PdfPageOptions {
            repeat_header,
            ..self
        }
    }

    pub fn with_svg_route(self, svg_route: SvgPdfRoute) -> Self {
        PdfPageOptions { svg_route, ..self }
    }

    pub fn orientation(&self) -> PdfOrientation {
        self.orientation
    }

    pub fn repeat_header(&self) -> bool {
        self.repeat_header
    }

    pub fn svg_route(&self) -> SvgPdfRoute {
        self.svg_route
    }

    pub fn page_size(&self) -> PdfPageSize {
        self.page_size
    }

    pub fn margin_mm(&self) -> u32 {
        self.margin_mm
    }

    pub(crate) fn margin_points(&self) -> f64 {
        f64::from(self.margin_mm) / MM_PER_INCH * POINTS_PER_INCH
    }
}

pub fn convert_images_to_pdf(
    inputs: &[PathBuf],
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let inputs: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    if output_path_has_trailing_separator(output) {
        validate_output_path(output)?;
    }
    let Some(largest) = crate::convert::resources::largest_decode(&inputs, OutputFormat::Pdf)
    else {
        return Err(IqlebError::write_image_refused(
            output,
            "no images to put in the PDF",
        ));
    };
    let resources = process_resources();
    let _permit = resources.acquire(largest, OutputFormat::Pdf, cancellation)?;
    let mut progress = resources.progress(progress);
    write_pdf(
        &inputs,
        output,
        options,
        on_existing,
        cancellation,
        &mut progress,
    )
}

pub(crate) type PageName<'a> = &'a dyn Fn(usize) -> String;

pub(crate) struct PdfExtras<'a> {
    pub(crate) title: Option<String>,
    pub(crate) author: Option<String>,
    pub(crate) subject: Option<String>,
    pub(crate) right_to_left: bool,
    pub(crate) page_name: PageName<'a>,
    pub(crate) notes: Vec<Note>,
}

pub(crate) fn write_pdf(
    inputs: &[&Path],
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    write_pdf_with(
        inputs,
        output,
        options,
        on_existing,
        cancellation,
        progress,
        None,
    )
}

pub(crate) fn write_pdf_with(
    inputs: &[&Path],
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
    extras: Option<&PdfExtras>,
) -> Result<ConvertReport, IqlebError> {
    let Some(&first) = inputs.first() else {
        return Err(IqlebError::write_image_refused(
            output,
            "no images to put in the PDF",
        ));
    };
    cancellation.checkpoint(first, cancel::DISCOVERY)?;
    if options.image.max_bytes().is_some() {
        return Err(crate::image::max_bytes_needs_image(output));
    }
    if options.image.svg_size().is_some() {
        for &input in inputs {
            if InputFormat::from_path(input)? != InputFormat::Svg {
                return Err(crate::image::svg_size_needs_svg(input));
            }
        }
    }
    if options.image.verify() {
        return Err(IqlebError::write_image_refused(
            output,
            "verification is not available for PDF output",
        ));
    }
    check_output_compression(output, OutputFormat::Pdf)?;
    let mut sizes = Vec::with_capacity(inputs.len().min(MAX_PREALLOCATED_INPUTS));
    for &input in inputs {
        let format = InputFormat::from_path(input)?;
        if format.family() != Family::Image {
            return Err(IqlebError::UnsupportedConversion {
                from: format,
                to: OutputFormat::Pdf,
            });
        }
        crate::read::refuse_empty_file(input)?;
        if resolves_to_same_file(input, output) {
            return Err(IqlebError::OutputIsInput {
                path: input.display().to_string(),
            });
        }
        sizes.push(
            std::fs::metadata(input)
                .map_err(|e| IqlebError::io(input, e))?
                .len(),
        );
    }
    preflight_output_directory(output)?;
    let total_bytes: u64 = sizes.iter().sum();
    let report = |bytes_read| Progress {
        rows: 0,
        bytes_read: Some(bytes_read),
        total_bytes,
        total_rows: None,
    };
    progress(report(0));

    cancellation.checkpoint(first, cancel::PLANNING)?;
    let page_name = extras.map(|extras| extras.page_name);
    let (parts, mut notes) = plan::plan(
        inputs,
        output,
        options.sheet.as_ref(),
        page_name,
        crate::fanout::fanout_ceiling(),
        iqleb_image::frame_count,
    )?;
    notes.extend(extras.into_iter().flat_map(|extras| extras.notes.clone()));

    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    let mut document =
        Document::start(BufWriter::new(file), options.pdf).map_err(|e| map_io(first, output, e))?;
    let mut done = 0u64;
    let mut camera_data = false;
    for (index, (part, size)) in parts.iter().zip(sizes).enumerate() {
        let mut job = PartJob {
            part: *part,
            output,
            options,
            cancellation,
            profile_dropped: false,
            colour_tags_dropped: iqleb_image::png_colour_tag_changes_reading(part.input),
            svg_note: None,
            svg_picture_note: None,
            colour_note: None,
            raw_notes: Vec::new(),
            gif_note: None,
            camera_data: false,
            written: 0,
        };
        let pages = part.pages().max(1) as u64;
        job.write(&mut document, &mut |written| {
            progress(report(done + size * written / pages))
        })?;
        done += size;
        if job.profile_dropped {
            let name =
                page_name.map_or_else(|| part.input.display().to_string(), |name| name(index));
            notes.push(profile_note((inputs.len() > 1).then_some(&name)));
        }
        notes.extend(job.svg_note);
        notes.extend(job.svg_picture_note);
        notes.extend(job.colour_note);
        notes.extend(job.raw_notes);
        notes.extend(job.gif_note);
        camera_data |= job.camera_data;
    }
    notes.extend(crate::image::camera_data_note(camera_data));
    let pages = document.kids.len();
    let fidelity = document.fidelity();
    let mut writer = document
        .finish(extras)
        .map_err(|e| map_io(first, output, e))?;
    writer
        .flush()
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    drop(writer);

    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    let output_bytes = output_len(output)?;
    progress(report(total_bytes));
    let (notes, note_details) = split_notes(notes);
    Ok(ConvertReport {
        sheets: Vec::new(),
        rows: 0,
        input_bytes: total_bytes,
        output_bytes,
        notes,
        note_details,
        document: Some(DocumentConversionReport {
            pages: Some(pages),
            fallback_pages: 0,
            fidelity,
            diagnostics: Vec::new(),
        }),
        verification: None,
        image: None,
    })
}

struct PartJob<'a> {
    part: Part<'a>,
    output: &'a Path,
    options: &'a ConvertOptions,
    cancellation: &'a ConversionCancellation,
    profile_dropped: bool,
    colour_tags_dropped: bool,
    svg_note: Option<Note>,
    svg_picture_note: Option<Note>,
    colour_note: Option<Note>,
    raw_notes: Vec<Note>,
    gif_note: Option<Note>,
    camera_data: bool,
    written: u64,
}

impl<'a> PartJob<'a> {
    fn input(&self) -> &'a Path {
        self.part.input
    }

    fn write<W: Write>(
        &mut self,
        document: &mut Document<W>,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), IqlebError> {
        match self.part.frames {
            Frames::One(index) => self.one(document, index)?,
            Frames::Every(1) => self.one(document, 0)?,
            Frames::Every(_) => return self.every(document, progress),
        }
        progress(self.written);
        Ok(())
    }

    fn one<W: Write>(
        &mut self,
        document: &mut Document<W>,
        index: usize,
    ) -> Result<(), IqlebError> {
        let (input, output) = (self.input(), self.output);
        self.cancellation.checkpoint(input, cancel::DECODE)?;
        if index == 0 && InputFormat::from_path(input)? == InputFormat::Jpeg {
            let stream = iqleb_image::jpeg_stream(input)
                .map_err(|e| crate::image::map_error(input, output, e))?;
            if let Some(stream) = stream {
                self.profile_dropped |= stream.profile_dropped;
                self.camera_data |= stream.camera_data;
                let dpi = layout::trusted_dpi(iqleb_image::read_resolution(input, 0));
                let dpi = swapped(dpi, layout::swaps_axes(stream.orientation));
                let picture = Picture::Jpeg {
                    path: input,
                    stream,
                };
                return self.add(document, &picture, dpi);
            }
        }
        let svg = InputFormat::from_path(input)? == InputFormat::Svg;
        if svg && self.options.pdf.svg_route() == SvgPdfRoute::Vector {
            return self.vector(document);
        }
        let image = if svg {
            crate::image::decode_svg(
                input,
                output,
                self.options.image.svg_size(),
                self.cancellation,
            )?
        } else {
            crate::image::decode_frame(input, output, index)?
        };
        self.raster(document, &image)
    }

    fn vector<W: Write>(&mut self, document: &mut Document<W>) -> Result<(), IqlebError> {
        let (input, output) = (self.input(), self.output);
        self.cancellation.checkpoint(input, cancel::DECODE)?;
        match crate::image::svg_picture(
            input,
            output,
            self.options.image.svg_size(),
            self.cancellation,
        )? {
            SvgPicture::Raster { image, reason } => {
                self.svg_picture_note
                    .get_or_insert_with(|| crate::image::svg_whole_picture_note(reason));
                self.raster(document, &image)
            }
            SvgPicture::Vector(picture) => {
                self.svg_note = self
                    .svg_note
                    .take()
                    .or_else(|| crate::image::svg_ignored_note(&picture.ignored));
                if self.svg_picture_note.is_none() {
                    self.svg_picture_note = crate::image::svg_rasterised_note(&picture.rasterised);
                }
                document
                    .add_vector_page(&picture)
                    .map_err(|e| map_io(input, output, e))?;
                self.written += 1;
                Ok(())
            }
        }
    }

    fn every<W: Write>(
        &mut self,
        document: &mut Document<W>,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), IqlebError> {
        let (input, output) = (self.input(), self.output);
        let mut failure = None;
        iqleb_image::decode_frames(input, |frame| {
            let written = self
                .cancellation
                .checkpoint(input, cancel::DECODE)
                .and_then(|()| frame.map_err(|e| crate::image::map_error(input, output, e)))
                .and_then(|image| self.raster(document, &image));
            match written {
                Ok(()) => {
                    progress(self.written);
                    true
                }
                Err(error) => {
                    failure = Some(error);
                    false
                }
            }
        })
        .map_err(|e| crate::image::map_error(input, output, e))?;
        failure.map_or(Ok(()), Err)
    }

    fn raster<W: Write>(
        &mut self,
        document: &mut Document<W>,
        image: &DecodedImage,
    ) -> Result<(), IqlebError> {
        let input = self.input();
        self.svg_note = self
            .svg_note
            .take()
            .or_else(|| crate::image::svg_note(image));
        self.colour_note = self
            .colour_note
            .take()
            .or_else(|| crate::image::colour_mode_note(image));
        if self.raw_notes.is_empty() {
            self.raw_notes = crate::image::raw_preview_notes(image);
        }
        self.gif_note = crate::image::gif_bytes_note(image).or_else(|| self.gif_note.take());
        self.camera_data |= image.holds_camera_data();
        if let (Some(color), true) = (image.reduced_from(), self.options.image.lossless()) {
            return Err(crate::image::map_error(
                input,
                self.output,
                iqleb_image::ImageError::LosslessReducedOnRead {
                    format: "PDF",
                    color,
                },
            ));
        }
        let raster = image.pdf_raster();
        if raster.reduced() && self.options.image.lossless() {
            return Err(IqlebError::NoLosslessMode {
                format: "PDF".to_string(),
                detail: Detail::ours(Ours::LosslessImageColorUnsupported {
                    color: format!("{:?}", image.color_type()),
                }),
            });
        }
        self.profile_dropped |= if image.icc_profile().is_some() {
            raster.icc_profile().is_none()
        } else {
            self.colour_tags_dropped
        };
        let dpi = layout::trusted_dpi(image.resolution());
        self.add(document, &Picture::Raster(raster), dpi)
    }

    fn add<W: Write>(
        &mut self,
        document: &mut Document<W>,
        picture: &Picture,
        dpi: Resolution,
    ) -> Result<(), IqlebError> {
        let cancellation = self.cancellation;
        document
            .add_page(picture, dpi, &|| cancellation.is_cancelled())
            .map_err(|e| map_io(self.part.input, self.output, e))?;
        self.written += 1;
        Ok(())
    }
}

fn swapped(dpi: Resolution, swap: bool) -> Resolution {
    if swap {
        Resolution { x: dpi.y, y: dpi.x }
    } else {
        dpi
    }
}

struct Document<W: Write> {
    pdf: PdfWriter<W>,
    pages: ObjectId,
    kids: Vec<ObjectId>,
    options: PdfPageOptions,
    vector_pages: usize,
}

impl<W: Write> Document<W> {
    fn start(out: W, options: PdfPageOptions) -> io::Result<Self> {
        let mut pdf = PdfWriter::new(out)?;
        let pages = pdf.reserve();
        Ok(Document {
            pdf,
            pages,
            kids: Vec::new(),
            options,
            vector_pages: 0,
        })
    }

    fn fidelity(&self) -> DocumentConversionFidelity {
        match self.vector_pages {
            0 => DocumentConversionFidelity::ImagePages,
            pages if pages == self.kids.len() => DocumentConversionFidelity::VectorPages,
            _ => DocumentConversionFidelity::VectorAndImagePages,
        }
    }

    fn add_vector_page(&mut self, picture: &VectorPicture) -> io::Result<()> {
        let form = vector::write_form(&mut self.pdf, picture)?;
        let dpi = layout::trusted_dpi(None);
        let placement = layout::place((picture.width, picture.height), dpi, self.options);
        let scale = real(placement.image.width / f64::from(picture.width));
        let (x, y) = (real(placement.image.x), real(placement.image.y));
        let content = self.pdf.reserve();
        self.pdf.stream(content, "", Filter::Stored, |out| {
            write!(out, "q {scale} 0 0 {scale} {x} {y} cm /Pic Do Q")
        })?;
        let page = self.pdf.reserve();
        self.pdf.object(
            page,
            &format!(
                "<< /Type /Page /Parent {} /MediaBox [0 0 {} {}] \
                 /Resources << /XObject << /Pic {form} >> >> /Contents {content} >>",
                self.pages,
                real(placement.page.width),
                real(placement.page.height)
            ),
        )?;
        self.kids.push(page);
        self.vector_pages += usize::from(picture.is_vector());
        Ok(())
    }

    fn add_page(
        &mut self,
        picture: &Picture,
        dpi: Resolution,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let image = xobject::write_picture(&mut self.pdf, picture, cancelled)?;
        let placement = layout::place(picture.displayed_size(), dpi, self.options);
        let matrix = layout::image_matrix(placement.image, picture.orientation())
            .map(real)
            .join(" ");
        let content = self.pdf.reserve();
        self.pdf.stream(content, "", Filter::Stored, |out| {
            write!(out, "q {matrix} cm /Im0 Do Q")
        })?;
        let page = self.pdf.reserve();
        self.pdf.object(
            page,
            &format!(
                "<< /Type /Page /Parent {} /MediaBox [0 0 {} {}] \
                 /Resources << /XObject << /Im0 {image} >> >> /Contents {content} >>",
                self.pages,
                real(placement.page.width),
                real(placement.page.height)
            ),
        )?;
        self.kids.push(page);
        Ok(())
    }

    fn finish(mut self, extras: Option<&PdfExtras>) -> io::Result<W> {
        let kids = self
            .kids
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        self.pdf.object(
            self.pages,
            &format!(
                "<< /Type /Pages /Kids [{kids}] /Count {} >>",
                self.kids.len()
            ),
        )?;
        let preferences = if extras.is_some_and(|extras| extras.right_to_left) {
            " /ViewerPreferences << /Direction /R2L >>"
        } else {
            ""
        };
        let catalog = self.pdf.reserve();
        self.pdf.object(
            catalog,
            &format!("<< /Type /Catalog /Pages {}{preferences} >>", self.pages),
        )?;
        let info = extras.and_then(|extras| {
            let entries: String = [
                ("Title", &extras.title),
                ("Author", &extras.author),
                ("Subject", &extras.subject),
            ]
            .into_iter()
            .filter_map(|(key, value)| {
                value.as_deref().map(|value| {
                    format!(" /{key} {}", crate::slide_render::pdf::text_string(value))
                })
            })
            .collect();
            (!entries.is_empty()).then_some(entries)
        });
        let info = match info {
            Some(entries) => {
                let id = self.pdf.reserve();
                self.pdf.object(id, &format!("<<{entries} >>"))?;
                Some(id)
            }
            None => None,
        };
        self.pdf.finish_with_info(catalog, info)
    }
}

fn profile_note(name: Option<&String>) -> Note {
    let text = match name {
        Some(name) => format!("'{name}': colour profile dropped; colours may shift."),
        None => "Colour profile dropped; colours may shift.".to_string(),
    };
    Note::new(text, NoteDetail::new(NoteKind::ColorProfileDropped))
}

pub(crate) fn map_io(input: &Path, output: &Path, error: io::Error) -> IqlebError {
    if error.kind() == io::ErrorKind::Interrupted {
        return cancel::cancelled(output, cancel::ENCODE);
    }
    let inner = error.get_ref();
    if inner.is_some_and(|inner| inner.is::<OutputTooLarge>()) {
        return IqlebError::WriteFailed {
            path: output.display().to_string(),
            detail: Detail::ours(Ours::PdfOutputTooLarge),
        };
    }
    match inner.and_then(|inner| inner.downcast_ref::<SinkFailed>()) {
        Some(SinkFailed(source)) => IqlebError::write_foreign(output, source),
        None => IqlebError::io(input, error),
    }
}

#[cfg(test)]
mod tests;
