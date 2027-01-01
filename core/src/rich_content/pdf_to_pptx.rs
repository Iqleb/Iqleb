use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::document_security::{SafetyCode, SafetyError, WorkControl};

use super::pdf::read_pdf_positioned_with_control;
use super::pptx_write::MAX_PPTX_WRITE_SLIDES;
use super::{
    AutoFit, Bullet, CanvasRect, CanvasSize, DocumentPageContent, Image, ObjectContent,
    ObjectDetail, ObjectFrame, PageElementContent, Paragraph, PdfToDocxError, PdfToDocxProgress,
    PdfToDocxStage, Presentation, PresetGeometry, RunDetail, ShapeContent, ShapeFill,
    ShapeGeometry, SimpleTable, Slide, SlideElement, SlideObject, SlideParagraph, TextBody,
    TextDirection,
};

const EMU_PER_HALF_POINT: i64 = 6_350;
const INSET_X_EMU: i64 = 91_440;
const INSET_Y_EMU: i64 = 45_720;
const WIDTH_MARGIN_PERCENT: i64 = 25;
const HEIGHT_FACTOR_PERCENT: i64 = 130;
const TABLE_TEXT_PERCENT_OF_ROW: i64 = 70;
const MAX_HALF_POINTS: i64 = 8_000;
const SIZE_TOLERANCE_EMU: i64 = 12_700;

pub(crate) struct PdfPptxImport {
    pub presentation: Presentation,
    pub input_bytes: u64,
    pub pages: usize,
    pub text_boxes: usize,
    pub pictures: usize,
    pub tables: usize,
    pub scanned_pages: usize,
    pub vector_pages: usize,
    pub vector_paints: u64,
}

fn refused(error: SafetyError) -> PdfToDocxError {
    PdfToDocxError::Refused {
        code: error.code().as_str(),
        stage: error.stage(),
        message: error.detail().to_owned(),
    }
}

fn unsupported(stage: &'static str, message: String) -> PdfToDocxError {
    PdfToDocxError::Refused {
        code: SafetyCode::UnsupportedContent.as_str(),
        stage,
        message,
    }
}

pub(crate) fn read_pdf_for_pptx(
    input: &Path,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<PdfPptxImport, PdfToDocxError> {
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    control.checkpoint().map_err(refused)?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Reading,
        completed_pages: 0,
        total_pages: None,
    });
    let mut seen = 0usize;
    let imported = read_pdf_positioned_with_control(input, &control, &mut |_| {
        seen += 1;
        if seen > MAX_PPTX_WRITE_SLIDES {
            return Err(SafetyError::limit(
                "pptx-plan",
                "slides",
                seen as u64,
                MAX_PPTX_WRITE_SLIDES as u64,
            ));
        }
        Ok(())
    })?;
    let pages = imported.pages;
    let mut document = imported.document;
    let page_contents = std::mem::take(&mut document.pages);
    let first = page_contents.first().ok_or_else(|| {
        unsupported(
            "reflow",
            "the PDF has no pages to convert into slides".into(),
        )
    })?;
    let slide_size = first.canvas;
    let mut import = PdfPptxImport {
        presentation: Presentation::default(),
        input_bytes: imported.input_bytes,
        pages,
        text_boxes: 0,
        pictures: 0,
        tables: 0,
        scanned_pages: 0,
        vector_pages: imported.vector_paints.len(),
        vector_paints: imported.vector_paints.iter().map(|(_, count)| count).sum(),
    };
    let mut slides = Vec::new();
    let page_count = page_contents.len();
    for (index, page) in page_contents.into_iter().enumerate() {
        control.checkpoint().map_err(refused)?;
        check_page(page.number, page.canvas, page.rotation_degrees, slide_size)?;
        let elements = match page.content {
            DocumentPageContent::Semantic(mut elements) => {
                elements.sort_by_key(|element| element.reading_order);
                let mut objects = Vec::new();
                for element in elements {
                    objects.push(match element.content {
                        PageElementContent::Paragraph(paragraph) => {
                            import.text_boxes += 1;
                            text_box(paragraph, element.bounds)
                        }
                        PageElementContent::Table(table) => {
                            import.tables += 1;
                            table_object(table, element.bounds)
                        }
                        PageElementContent::Image(image) => {
                            import.pictures += 1;
                            picture(image, element.bounds)
                        }
                    });
                }
                objects
            }
            DocumentPageContent::ImageFallback(image) => {
                import.scanned_pages += 1;
                import.pictures += 1;
                vec![picture(
                    image,
                    CanvasRect {
                        x_emu: 0,
                        y_emu: 0,
                        width_emu: slide_size.width_emu,
                        height_emu: slide_size.height_emu,
                    },
                )]
            }
        };
        slides.push(Slide {
            canvas: Some(slide_size),
            elements: elements
                .into_iter()
                .map(|object| SlideElement::Object(Box::new(object)))
                .collect(),
            ..Slide::default()
        });
        progress(PdfToDocxProgress {
            stage: PdfToDocxStage::Reflowing,
            completed_pages: index + 1,
            total_pages: Some(page_count),
        });
    }
    import.presentation = Presentation {
        metadata: document.metadata,
        media: document.media,
        slides,
        diagnostics: document.diagnostics,
        slide_size: Some(slide_size),
        masters: Vec::new(),
        themes: Vec::new(),
    };
    Ok(import)
}

fn check_page(
    number: u32,
    canvas: CanvasSize,
    rotation: u16,
    slide_size: CanvasSize,
) -> Result<(), PdfToDocxError> {
    if rotation != 0 {
        return Err(unsupported(
            "slide-size",
            format!(
                "page {number} is rotated by {rotation} degrees; a rotated page is not placed on a slide and nothing is rotated"
            ),
        ));
    }
    if (canvas.width_emu - slide_size.width_emu).abs() > SIZE_TOLERANCE_EMU
        || (canvas.height_emu - slide_size.height_emu).abs() > SIZE_TOLERANCE_EMU
    {
        return Err(unsupported(
            "slide-size",
            format!(
                "page {number} is {} by {} points but page 1 is {} by {}; a deck has one slide size and nothing is rescaled",
                canvas.width_emu / 12_700,
                canvas.height_emu / 12_700,
                slide_size.width_emu / 12_700,
                slide_size.height_emu / 12_700
            ),
        ));
    }
    Ok(())
}

fn half_points(emu: i64) -> u16 {
    u16::try_from(((emu + EMU_PER_HALF_POINT / 2) / EMU_PER_HALF_POINT).clamp(2, MAX_HALF_POINTS))
        .unwrap_or(24)
}

fn shape_object(frame: CanvasRect, paragraphs: Vec<SlideParagraph>) -> SlideObject {
    SlideObject {
        id: None,
        name: None,
        frame: ObjectFrame {
            bounds: Some(frame),
            ..ObjectFrame::default()
        },
        content: ObjectContent::Shape(ShapeContent {
            geometry: ShapeGeometry::Preset(PresetGeometry::Rectangle),
            fill: ShapeFill::None,
            stroke: None,
            text: Some(TextBody {
                paragraphs,
                autofit: AutoFit::None,
                ..TextBody::default()
            }),
            placeholder: None,
        }),
        detail: ObjectDetail::default(),
    }
}

fn text_box(mut paragraph: Paragraph, bounds: CanvasRect) -> SlideObject {
    let size = half_points(bounds.height_emu);
    for run in &mut paragraph.runs {
        run.style.font_size_half_points = Some(size);
    }
    let width = bounds.width_emu + bounds.width_emu * WIDTH_MARGIN_PERCENT / 100 + 2 * INSET_X_EMU;
    let height = bounds.height_emu * HEIGHT_FACTOR_PERCENT / 100 + 2 * INSET_Y_EMU;
    let right_to_left = paragraph.style.direction == TextDirection::RightToLeft;
    let x_emu = if right_to_left {
        bounds.x_emu + bounds.width_emu + INSET_X_EMU - width
    } else {
        bounds.x_emu - INSET_X_EMU
    };
    let run_details = paragraph
        .runs
        .iter()
        .map(|_| RunDetail::default())
        .collect();
    shape_object(
        CanvasRect {
            x_emu,
            y_emu: bounds.y_emu - INSET_Y_EMU,
            width_emu: width,
            height_emu: height,
        },
        vec![SlideParagraph {
            paragraph,
            bullet: Bullet::None,
            run_details,
            ..SlideParagraph::default()
        }],
    )
}

fn table_object(mut table: SimpleTable, bounds: CanvasRect) -> SlideObject {
    let rows = i64::try_from(table.rows.len().max(1)).unwrap_or(1);
    let size = half_points(bounds.height_emu / rows * TABLE_TEXT_PERCENT_OF_ROW / 100);
    for run in table
        .rows
        .iter_mut()
        .flat_map(|row| &mut row.cells)
        .flat_map(|cell| &mut cell.paragraphs)
        .flat_map(|paragraph| &mut paragraph.runs)
    {
        run.style.font_size_half_points = Some(size);
    }
    SlideObject {
        id: None,
        name: None,
        frame: ObjectFrame {
            bounds: Some(bounds),
            ..ObjectFrame::default()
        },
        content: ObjectContent::Table(table),
        detail: ObjectDetail::default(),
    }
}

fn picture(image: Image, bounds: CanvasRect) -> SlideObject {
    SlideObject {
        id: None,
        name: None,
        frame: ObjectFrame {
            bounds: Some(bounds),
            flip_horizontal: image.flip_horizontal,
            flip_vertical: image.flip_vertical,
            ..ObjectFrame::default()
        },
        content: ObjectContent::Picture(image),
        detail: ObjectDetail::default(),
    }
}
