use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{
    read_pdf, read_pptx, DocumentPageContent, ObjectContent, PageElementContent, Paragraph,
    Presentation, ShapeGeometry, SlideElement, SlideObject,
};
use iqleb_core::slide_render::{layout, Op, RenderLimits, Scene};
use iqleb_core::ConversionCancellation;

use super::support::sha256_hex;

const DPI: f32 = 96.0;
const PIXEL_MAD_SHARE: f64 = 0.90;
const PIXEL_MAD_LIMIT: f64 = 0.05;
const MEDIAN_DIFFERING_SHARE: f64 = 0.08;
const LINE_SHARE: f64 = 0.88;
const LINE_TOLERANCE: f32 = 0.02;
const DIFFERING_LEVEL: f32 = 64.0 / 255.0;

type PageLines = (f32, f32, Vec<(f32, f32)>);

struct Entry {
    id: String,
    file: PathBuf,
    sha256: String,
    slides: usize,
    pixels: bool,
    lines: Vec<PageLines>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("deck-render")
}

fn corpus() -> Vec<Entry> {
    let text = std::fs::read_to_string(root().join("manifest.json")).expect("the manifest");
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    manifest
        .as_array()
        .expect("a list of decks")
        .iter()
        .map(|entry| Entry {
            id: entry["id"].as_str().unwrap().to_owned(),
            file: root()
                .parent()
                .unwrap()
                .join(entry["file"].as_str().unwrap()),
            sha256: entry["sha256"].as_str().unwrap().to_owned(),
            slides: entry["slides"].as_u64().unwrap() as usize,
            pixels: entry["pixels"].as_bool().unwrap(),
            lines: entry["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|page| {
                    (
                        page["width"].as_f64().unwrap() as f32,
                        page["height"].as_f64().unwrap() as f32,
                        page["lines"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|line| {
                                (
                                    line["x"].as_f64().unwrap() as f32,
                                    line["baseline"].as_f64().unwrap() as f32,
                                )
                            })
                            .collect(),
                    )
                })
                .collect(),
        })
        .collect()
}

fn read(entry: &Entry) -> Presentation {
    read_pptx(&entry.file)
        .unwrap_or_else(|error| panic!("{} reads: {error}", entry.id))
        .presentation
}

fn rendered<'a>(presentation: &'a Presentation, id: &str) -> Scene<'a> {
    layout(
        presentation,
        &RenderLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap_or_else(|error| panic!("{id} lays out: {error}"))
}

fn paragraph_text(paragraph: &Paragraph, out: &mut String) {
    if let Some(item) = &paragraph.list {
        out.push_str(&item.marker);
    }
    for run in &paragraph.runs {
        out.push_str(&run.text);
    }
}

fn object_text(object: &SlideObject, out: &mut String) {
    match &object.content {
        ObjectContent::Shape(shape) => {
            if matches!(shape.geometry, ShapeGeometry::Unsupported(_)) {
                out.push_str("shape");
            }
            for paragraph in shape.text.iter().flat_map(|body| &body.paragraphs) {
                paragraph_text(&paragraph.paragraph, out);
            }
        }
        ObjectContent::Table(table) => {
            for paragraph in table
                .rows
                .iter()
                .flat_map(|row| &row.cells)
                .flat_map(|cell| &cell.paragraphs)
            {
                paragraph_text(paragraph, out);
            }
        }
        ObjectContent::Group(children) => children.iter().for_each(|child| object_text(child, out)),
        ObjectContent::Unsupported(unsupported) => out.push_str(unsupported.kind.token()),
        ObjectContent::Picture(_) => {}
    }
}

fn slide_text(presentation: &Presentation, slide: usize) -> String {
    let mut out = String::new();
    for element in &presentation.slides[slide].elements {
        match element {
            SlideElement::Paragraph { paragraph, .. } => paragraph_text(paragraph, &mut out),
            SlideElement::Table { table, .. } => {
                for paragraph in table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .flat_map(|cell| &cell.paragraphs)
                {
                    paragraph_text(paragraph, &mut out);
                }
            }
            SlideElement::Image { .. } => {}
            SlideElement::Object(object) => object_text(object, &mut out),
        }
    }
    out
}

fn letters(text: &str) -> Vec<char> {
    let mut letters: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    letters.sort_unstable();
    letters
}

fn extracted(bytes: &[u8]) -> Option<Vec<String>> {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("deck.pdf");
    std::fs::write(&path, bytes).expect("write");
    let report = match read_pdf(&path) {
        Ok(report) => report,
        Err(error) if error.kind().starts_with("unsupported") => return None,
        Err(error) => panic!("the PDF reads back: {error}"),
    };
    Some(
        report
            .document
            .pages
            .iter()
            .map(|page| match &page.content {
                DocumentPageContent::Semantic(elements) => elements
                    .iter()
                    .filter_map(|element| match &element.content {
                        PageElementContent::Paragraph(paragraph) => Some(
                            paragraph
                                .list
                                .iter()
                                .map(|item| item.marker.as_str())
                                .chain(paragraph.runs.iter().map(|run| run.text.as_str()))
                                .collect::<String>(),
                        ),
                        PageElementContent::Table(table) => Some(
                            table
                                .rows
                                .iter()
                                .flat_map(|row| &row.cells)
                                .flat_map(|cell| &cell.paragraphs)
                                .flat_map(|paragraph| &paragraph.runs)
                                .map(|run| run.text.as_str())
                                .collect::<String>(),
                        ),
                        PageElementContent::Image(_) => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            })
            .collect(),
    )
}

fn gray(rgba: &[u8]) -> Vec<f32> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| {
            (f32::from(pixel[0]) * 299.0
                + f32::from(pixel[1]) * 587.0
                + f32::from(pixel[2]) * 114.0)
                / 255_000.0
        })
        .collect()
}

fn box_axis(source: &[f32], length: usize, lines: usize, target: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; target * lines];
    let ratio = length as f32 / target as f32;
    for line in 0..lines {
        for index in 0..target {
            let (from, to) = (index as f32 * ratio, (index + 1) as f32 * ratio);
            let mut sum = 0.0f32;
            let mut at = from.floor() as usize;
            while (at as f32) < to && at < length {
                let weight = (to.min(at as f32 + 1.0) - from.max(at as f32)).max(0.0);
                sum += weight * source[line * length + at];
                at += 1;
            }
            out[line * target + index] = sum / ratio;
        }
    }
    out
}

fn downscale(
    gray: &[f32],
    width: usize,
    height: usize,
    target_width: usize,
    target_height: usize,
) -> Vec<f32> {
    let horizontal = box_axis(gray, width, height, target_width);
    let transposed: Vec<f32> = (0..target_width)
        .flat_map(|x| {
            (0..height)
                .map(|y| horizontal[y * target_width + x])
                .collect::<Vec<_>>()
        })
        .collect();
    let vertical = box_axis(&transposed, height, target_width, target_height);
    (0..target_height)
        .flat_map(|y| {
            (0..target_width)
                .map(|x| vertical[x * target_height + y])
                .collect::<Vec<_>>()
        })
        .collect()
}

fn reference(id: &str, slide: usize, tool: &str) -> (usize, usize, Vec<f32>) {
    let path = root()
        .join("references")
        .join(format!("{id}-{}.{tool}.png", slide + 1));
    let image = image::open(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .to_luma8();
    let (width, height) = (image.width() as usize, image.height() as usize);
    (
        width,
        height,
        image
            .into_raw()
            .into_iter()
            .map(|value| f32::from(value) / 255.0)
            .collect(),
    )
}

struct Score {
    id: String,
    slide: usize,
    difference: f64,
    differing: f64,
}

fn score(scene: &Scene, id: &str, slide: usize) -> Score {
    let image = scene
        .rasterise(slide, DPI, &ConversionCancellation::new())
        .unwrap_or_else(|error| panic!("{id} slide {} rasterises: {error}", slide + 1));
    let ours = gray(&image.rgba);
    let mut best: Option<(f64, f64)> = None;
    for tool in ["poppler", "pdfium"] {
        let (width, height, expected) = reference(id, slide, tool);
        let ours = downscale(
            &ours,
            image.width as usize,
            image.height as usize,
            width,
            height,
        );
        let count = expected.len() as f64;
        let difference = ours
            .iter()
            .zip(&expected)
            .map(|(a, b)| f64::from((a - b).abs()))
            .sum::<f64>()
            / count;
        let differing = ours
            .iter()
            .zip(&expected)
            .filter(|(a, b)| (**a - **b).abs() > DIFFERING_LEVEL)
            .count() as f64
            / count;
        if best.is_none_or(|(current, _)| difference < current) {
            best = Some((difference, differing));
        }
    }
    let (difference, differing) = best.unwrap();
    Score {
        id: id.to_owned(),
        slide: slide + 1,
        difference,
        differing,
    }
}

fn has_unsupported(scene: &Scene, slide: usize) -> bool {
    scene
        .report
        .unsupported
        .values()
        .any(|slides| slides.contains(&(slide + 1)))
}

fn our_lines(scene: &Scene, page: usize) -> Vec<(f32, f32)> {
    scene.pages[page]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text(text) => Some((text.matrix.e, text.matrix.f)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_corpus_files_match_their_pinned_hashes_and_slide_counts() {
    let entries = corpus();
    assert!(entries.len() >= 40, "{} decks", entries.len());
    for entry in &entries {
        let bytes =
            std::fs::read(&entry.file).unwrap_or_else(|error| panic!("{}: {error}", entry.id));
        assert_eq!(sha256_hex(&bytes), entry.sha256, "{}", entry.id);
        assert_eq!(read(entry).slides.len(), entry.slides, "{}", entry.id);
        for tool in ["poppler", "pdfium"] {
            for slide in 0..entry.slides {
                assert!(
                    root()
                        .join("references")
                        .join(format!("{}-{}.{tool}.png", entry.id, slide + 1))
                        .is_file(),
                    "{} slide {} has no {tool} reference",
                    entry.id,
                    slide + 1
                );
            }
        }
    }
}

#[test]
fn every_corpus_deck_renders_with_the_text_it_was_written_with() {
    for entry in corpus() {
        let presentation = read(&entry);
        let scene = rendered(&presentation, &entry.id);
        let unbundled_bullets = if entry.id == "libreoffice-export" {
            2
        } else {
            0
        };
        assert_eq!(
            scene.report.missing_glyphs.count, unbundled_bullets,
            "{}",
            entry.id
        );
        let written = scene
            .write_pdf(Vec::new(), &ConversionCancellation::new())
            .expect("PDF");
        let pages = extracted(&written).unwrap_or_else(|| {
            eprintln!("READER-REFUSED {}", entry.id);
            (0..entry.slides)
                .map(|page| {
                    scene.pages[page]
                        .ops
                        .iter()
                        .filter_map(|op| match op {
                            Op::Text(text) => Some(text.source.as_str()),
                            _ => None,
                        })
                        .collect()
                })
                .collect()
        });
        assert_eq!(pages.len(), entry.slides, "{}", entry.id);
        for (slide, page) in pages.iter().enumerate() {
            assert_eq!(
                letters(page),
                letters(&slide_text(&presentation, slide)),
                "{} slide {}: the extracted text differs from the authored text",
                entry.id,
                slide + 1
            );
        }
    }
}

#[test]
fn the_corpus_pixels_stay_within_the_beta_thresholds() {
    let mut scores = Vec::new();
    for entry in corpus().iter().filter(|entry| entry.pixels) {
        let presentation = read(entry);
        let scene = rendered(&presentation, &entry.id);
        for slide in (0..entry.slides).filter(|slide| !has_unsupported(&scene, *slide)) {
            scores.push(score(&scene, &entry.id, slide));
        }
    }
    let within = scores
        .iter()
        .filter(|score| score.difference <= PIXEL_MAD_LIMIT)
        .count();
    let share = within as f64 / scores.len() as f64;
    let mut differing: Vec<f64> = scores.iter().map(|score| score.differing).collect();
    differing.sort_by(f64::total_cmp);
    let median = differing[differing.len() / 2];
    let failures: Vec<String> = scores
        .iter()
        .filter(|score| score.difference > PIXEL_MAD_LIMIT)
        .map(|score| {
            format!(
                "{} slide {} ({:.3})",
                score.id, score.slide, score.difference
            )
        })
        .collect();
    assert!(
        share >= PIXEL_MAD_SHARE,
        "{:.1}% of slides within {PIXEL_MAD_LIMIT}; over: {failures:?}",
        share * 100.0
    );
    assert!(
        median <= MEDIAN_DIFFERING_SHARE,
        "median share of pixels off by more than 64: {median:.3}"
    );
}

#[test]
fn the_corpus_text_lines_sit_where_the_references_put_them() {
    let (mut hit, mut total) = (0usize, 0usize);
    let mut misses = Vec::new();
    for entry in corpus().iter().filter(|entry| entry.pixels) {
        let presentation = read(entry);
        let scene = rendered(&presentation, &entry.id);
        for (slide, (width, height, reference)) in entry.lines.iter().enumerate() {
            if has_unsupported(&scene, slide) {
                continue;
            }
            let ours = our_lines(&scene, slide);
            for &(x, baseline) in reference {
                total += 1;
                let near = ours.iter().any(|&(ox, oy)| {
                    (ox - x).abs() <= LINE_TOLERANCE * width
                        && (oy - baseline).abs() <= LINE_TOLERANCE * height
                });
                if near {
                    hit += 1;
                } else {
                    misses.push(format!(
                        "{} slide {} line at ({x}, {baseline})",
                        entry.id,
                        slide + 1
                    ));
                }
            }
        }
    }
    let share = hit as f64 / total as f64;
    assert!(
        share >= LINE_SHARE,
        "{:.1}% of {total} lines in place; missing {misses:?}",
        share * 100.0
    );
}

#[test]
fn unsupported_objects_in_the_corpus_always_have_a_placeholder_and_a_report_line() {
    for entry in corpus().iter().filter(|entry| !entry.pixels) {
        let presentation = read(entry);
        let scene = rendered(&presentation, &entry.id);
        assert!(!scene.report.unsupported.is_empty(), "{}", entry.id);
        for (kind, slides) in &scene.report.unsupported {
            for slide in slides {
                let drawn: String = scene.pages[slide - 1]
                    .ops
                    .iter()
                    .filter_map(|op| match op {
                        Op::Text(text) => Some(text.source.as_str()),
                        _ => None,
                    })
                    .collect();
                let label = kind.split(' ').next().unwrap();
                assert!(
                    drawn.contains(label),
                    "{}: no {kind} placeholder on slide {slide}",
                    entry.id
                );
            }
        }
    }
}

#[test]
fn every_corpus_deck_writes_identical_bytes_on_repeated_runs() {
    let counts: BTreeMap<String, usize> = corpus()
        .iter()
        .map(|entry| {
            let presentation = read(entry);
            let write = || {
                rendered(&presentation, &entry.id)
                    .write_pdf(Vec::new(), &ConversionCancellation::new())
                    .expect("PDF")
            };
            let first = write();
            assert_eq!(write(), first, "{}", entry.id);
            (entry.id.clone(), first.len())
        })
        .collect();
    assert_eq!(counts.len(), corpus().len());
}
