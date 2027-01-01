use std::collections::BTreeMap;
use std::rc::Rc;

use super::super::pptx::Diagnostics;
use super::super::table_copies::TableCopies;
use super::super::{
    AutoFit, CanvasRect, CanvasSize, DiagnosticAction, EmbeddedMedia, FidelityImpact, HatchFill,
    MediaId, Metadata, Presentation, ShapeFill, Slide, SlideElement, SlideLayout, SlideLayoutRef,
    SlideMaster, SlideParagraph, TextAnchor, TextBody, TextInsets, UnsupportedKind,
    MAX_TEXT_INSET_EMU,
};
use super::package::Package;
use super::styles::{StyleProps, Styles};
use super::tree::Node;
use crate::document_security::{SafetyCode, SafetyError, WorkControl};

pub(super) const MAX_SLIDES: usize = 10_000;
pub(super) const MAX_SHAPES_PER_PAGE: usize = 5_000;
pub(super) const MAX_GROUP_DEPTH: usize = 16;
const DEFAULT_PAGE: (i64, i64) = (10_080_000, 5_670_000);

pub(super) struct Reader<'a> {
    pub(super) package: &'a mut Package,
    pub(super) control: WorkControl,
    pub(super) styles: Styles,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) retained: u64,
    pub(super) copies: TableCopies,
    pub(super) diagnostics: Diagnostics,
    pub(super) part: &'static str,
    pub(super) slide: u32,
    pub(super) shapes: usize,
    pub(super) header: Option<Rc<str>>,
    pub(super) footer: Option<Rc<str>>,
    pub(super) date_time: Option<Rc<str>>,
    headers: BTreeMap<String, Rc<str>>,
    footers: BTreeMap<String, Rc<str>>,
    date_times: BTreeMap<String, Rc<str>>,
    pub(super) placeholder_frames: BTreeMap<String, CanvasRect>,
    pub(super) placeholder_props: BTreeMap<String, StyleProps>,
}

pub(super) fn read_presentation(
    package: &mut Package,
    content: &Node,
    styles_root: Option<&Node>,
    meta: Option<&Node>,
    part: &'static str,
) -> Result<Presentation, SafetyError> {
    let presentation = content
        .child("office:body")
        .and_then(|body| body.child("office:presentation"))
        .ok_or_else(|| {
            SafetyError::target(
                SafetyCode::Malformed,
                "odp-package",
                part,
                "the document has no presentation body",
            )
        })?;
    let control = package.control().clone();
    let mut styles = Styles::default();
    for root in styles_root.into_iter().chain([content]) {
        styles.read_fonts(root);
    }
    if let Some(root) = styles_root {
        styles.read(root);
    }
    styles.read(content);
    let pages: Vec<&Node> = presentation.all("draw:page").collect();
    if pages.len() > MAX_SLIDES {
        return Err(SafetyError::limit(
            "odp-model",
            "slides",
            pages.len() as u64,
            MAX_SLIDES as u64,
        ));
    }
    let master_root = styles_root.unwrap_or(content);
    let masters: Vec<&Node> = master_root
        .child("office:master-styles")
        .into_iter()
        .flat_map(|section| section.all("style:master-page"))
        .collect();
    let mut reader = Reader {
        package,
        control,
        styles,
        media: BTreeMap::new(),
        retained: 0,
        copies: TableCopies::default(),
        diagnostics: Diagnostics::default(),
        part,
        slide: 0,
        shapes: 0,
        header: None,
        footer: None,
        date_time: None,
        headers: declarations(presentation, "presentation:header-decl", |_| true),
        footers: declarations(presentation, "presentation:footer-decl", |_| true),
        date_times: declarations(presentation, "presentation:date-time-decl", |declaration| {
            declaration.attr("presentation:source") == Some("fixed")
        }),
        placeholder_frames: BTreeMap::new(),
        placeholder_props: BTreeMap::new(),
    };
    let mut slides = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        reader.control.checkpoint()?;
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let slide = reader.read_slide(page, number, &masters)?;
        slides.push(slide);
    }
    let slide_size = slides.first().and_then(|slide| slide.canvas);
    Ok(Presentation {
        metadata: meta.map(metadata).unwrap_or_default(),
        media: std::mem::take(&mut reader.media),
        slides,
        diagnostics: reader.diagnostics.finish(),
        slide_size,
        masters: masters
            .iter()
            .map(|master| SlideMaster {
                name: master.attr("style:name").map(ToOwned::to_owned),
                theme: None,
                layouts: vec![SlideLayout {
                    name: master.attr("style:name").map(ToOwned::to_owned),
                    kind: None,
                }],
            })
            .collect(),
        themes: Vec::new(),
    })
}

fn declarations(
    presentation: &Node,
    element: &str,
    kept: impl Fn(&Node) -> bool,
) -> BTreeMap<String, Rc<str>> {
    let mut first = BTreeMap::new();
    for declaration in presentation.all(element) {
        if let Some(name) = declaration.attr("presentation:name") {
            first.entry(name).or_insert(declaration);
        }
    }
    first
        .into_iter()
        .filter(|(_, declaration)| kept(declaration))
        .map(|(name, declaration)| (name.to_owned(), declaration.text().trim().into()))
        .collect()
}

fn declared(
    declarations: &BTreeMap<String, Rc<str>>,
    page: &Node,
    attribute: &str,
) -> Option<Rc<str>> {
    declarations.get(page.attr(attribute)?).cloned()
}

pub(super) fn metadata(meta: &Node) -> Metadata {
    let root = meta.child("office:meta").unwrap_or(meta);
    let text = |name: &str| {
        root.child(name)
            .map(|node| node.text().trim().to_owned())
            .filter(|text| !text.is_empty())
    };
    Metadata {
        title: text("dc:title"),
        subject: text("dc:subject"),
        authors: text("meta:initial-creator")
            .or_else(|| text("dc:creator"))
            .into_iter()
            .collect(),
        keywords: root
            .all("meta:keyword")
            .map(|node| node.text().trim().to_owned())
            .filter(|keyword| !keyword.is_empty())
            .collect(),
        language: text("dc:language"),
        description: text("dc:description"),
    }
}

impl Reader<'_> {
    pub(super) fn hold(&mut self, bytes: usize) -> Result<(), SafetyError> {
        let held = self.package.held.saturating_add(bytes as u64);
        if held > self.package.hold_limit {
            return Err(SafetyError::limit(
                "odp-model",
                "bytes of slide content held in memory",
                held,
                self.package.hold_limit,
            ));
        }
        self.package.held = held;
        Ok(())
    }

    pub(super) fn note(&mut self, construct: &str, message: &str) {
        self.diagnostics.record(
            Some(self.slide),
            self.part,
            construct,
            DiagnosticAction::Substituted,
            FidelityImpact::Minor,
            message,
        );
    }

    pub(super) fn omitted(&mut self, kind: UnsupportedKind, message: &str) {
        self.diagnostics.record(
            Some(self.slide),
            self.part,
            kind.token(),
            DiagnosticAction::Omitted,
            FidelityImpact::PartialContent,
            message,
        );
    }

    pub(super) fn fill(&mut self, props: &StyleProps) -> Result<Option<ShapeFill>, SafetyError> {
        let fill = match props.fill.as_deref() {
            Some("solid") => props.fill_color.map(ShapeFill::Solid),
            Some("gradient") => Some(
                props
                    .gradient
                    .as_deref()
                    .and_then(|name| self.styles.gradients.get(name).cloned())
                    .map_or_else(
                        || ShapeFill::Unsupported("gradient".to_owned()),
                        ShapeFill::Gradient,
                    ),
            ),
            Some("hatch") => Some(
                props
                    .hatch
                    .as_deref()
                    .and_then(|name| self.styles.hatches.get(name).copied())
                    .map_or_else(
                        || ShapeFill::Unsupported("hatch".to_owned()),
                        |hatch| {
                            ShapeFill::Hatch(HatchFill {
                                background: props
                                    .fill_color
                                    .filter(|_| props.hatch_solid == Some(true)),
                                ..hatch
                            })
                        },
                    ),
            ),
            Some("bitmap") => Some(self.bitmap_fill(props)?),
            Some("none") | None => None,
            Some(other) => Some(ShapeFill::Unsupported(other.to_owned())),
        };
        if let Some(ShapeFill::Unsupported(kind)) = &fill {
            self.note(
                &format!("{kind} fill"),
                "the fill is recorded by kind only and is not reproduced",
            );
        }
        Ok(fill)
    }

    pub(super) fn text_body(
        &mut self,
        container: &Node,
        props: &StyleProps,
        always: bool,
    ) -> Result<Option<TextBody>, SafetyError> {
        let paragraphs = self.paragraphs(container, props)?;
        if paragraphs.is_empty() && !always {
            return Ok(None);
        }
        let inset =
            |value: Option<i64>| value.filter(|inset| (0..=MAX_TEXT_INSET_EMU).contains(inset));
        Ok(Some(TextBody {
            paragraphs,
            autofit: match (props.shrink, props.auto_grow) {
                (Some(true), _) => AutoFit::ShrinkText {
                    font_scale_thousandths: None,
                    line_spacing_reduction_thousandths: None,
                },
                (_, Some(true)) => AutoFit::ResizeShape,
                (_, Some(false)) => AutoFit::None,
                _ => AutoFit::Unspecified,
            },
            insets: TextInsets {
                left_emu: inset(props.padding[0]),
                top_emu: inset(props.padding[1]),
                right_emu: inset(props.padding[2]),
                bottom_emu: inset(props.padding[3]),
            },
            anchor: match props.anchor.as_deref() {
                Some("top") => Some(TextAnchor::Top),
                Some("middle") => Some(TextAnchor::Middle),
                Some("bottom") => Some(TextAnchor::Bottom),
                _ => None,
            },
            rotation_60000ths: 0,
        }))
    }

    fn read_slide(
        &mut self,
        page: &Node,
        number: u32,
        masters: &[&Node],
    ) -> Result<Slide, SafetyError> {
        self.slide = number;
        self.shapes = 0;
        let master_index = page
            .attr("draw:master-page-name")
            .and_then(|name| {
                masters
                    .iter()
                    .position(|master| master.attr("style:name") == Some(name))
            })
            .or((!masters.is_empty()).then_some(0));
        let master = master_index.map(|index| masters[index]);
        self.header = declared(&self.headers, page, "presentation:use-header-name");
        self.footer = declared(&self.footers, page, "presentation:use-footer-name");
        self.date_time = declared(&self.date_times, page, "presentation:use-date-time-name");
        self.placeholder_frames = master
            .into_iter()
            .flat_map(|master| master.all("draw:frame"))
            .filter_map(|frame| {
                Some((
                    frame.attr("presentation:class")?.to_owned(),
                    self.rect(frame)?,
                ))
            })
            .collect();
        self.placeholder_props.clear();
        self.placeholder_props = master
            .into_iter()
            .flat_map(|master| master.all("draw:frame"))
            .filter_map(|frame| {
                Some((
                    frame.attr("presentation:class")?.to_owned(),
                    self.shape_props(frame),
                ))
            })
            .collect();
        let page_props = self
            .styles
            .resolve("drawing-page", page.attr("draw:style-name"));
        let master_props = master.map_or_else(StyleProps::default, |master| {
            self.styles
                .resolve("drawing-page", master.attr("draw:style-name"))
        });
        let mut elements = Vec::new();
        if let Some(master) = master {
            elements.extend(self.objects(master, 0, true)?);
        }
        elements.extend(self.objects(page, 0, false)?);
        let background = match self.fill(&page_props)? {
            Some(fill) => Some(fill),
            None => self.fill(&master_props)?,
        };
        if let Some(ShapeFill::Unsupported(name)) = &background {
            self.hold(name.len())?;
        }
        let has_animation = page
            .elements()
            .any(|child| matches!(child.name.as_str(), "anim:par" | "anim:seq"));
        let has_transition =
            page_props.transition == Some(true) || page.child("anim:transitionFilter").is_some();
        for (present, kind, message) in [
            (
                has_animation,
                UnsupportedKind::Animation,
                "animations are not read",
            ),
            (
                has_transition,
                UnsupportedKind::Transition,
                "slide transitions are not read",
            ),
        ] {
            if present {
                self.omitted(kind, message);
            }
        }
        if ["office:annotation", "officeooo:annotation"]
            .into_iter()
            .any(|name| page.child(name).is_some())
        {
            self.diagnostics.record(
                Some(number),
                self.part,
                "comments",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "comments are not read",
            );
        }
        let size = master
            .and_then(|master| master.attr("style:page-layout-name"))
            .and_then(|name| self.styles.layouts.get(name))
            .copied()
            .unwrap_or(DEFAULT_PAGE);
        let notes = self.notes(page)?;
        Ok(Slide {
            name: page.attr("draw:name").map(ToOwned::to_owned),
            canvas: Some(CanvasSize {
                width_emu: size.0,
                height_emu: size.1,
            }),
            elements: elements
                .into_iter()
                .map(|object| SlideElement::Object(Box::new(object)))
                .collect(),
            notes,
            hidden: page_props.hidden == Some(true),
            background,
            layout: master_index.map(|master| SlideLayoutRef { master, layout: 0 }),
            has_animation,
            has_transition,
        })
    }

    fn notes(&mut self, page: &Node) -> Result<Vec<SlideParagraph>, SafetyError> {
        let Some(notes) = page.child("presentation:notes") else {
            return Ok(Vec::new());
        };
        let mut paragraphs = Vec::new();
        for frame in notes
            .all("draw:frame")
            .filter(|frame| frame.attr("presentation:class") == Some("notes"))
        {
            let props = self.shape_props(frame);
            if let Some(text) = frame.child("draw:text-box") {
                paragraphs.extend(self.paragraphs(text, &props)?);
            }
        }
        let empty = paragraphs.iter().all(|paragraph| {
            paragraph
                .paragraph
                .runs
                .iter()
                .all(|run| run.text.trim().is_empty())
        });
        Ok(if empty { Vec::new() } else { paragraphs })
    }

    pub(super) fn shape_props(&self, node: &Node) -> StyleProps {
        let mut props = self.styles.defaults("graphic");
        if let Some(inherited) = node
            .attr("presentation:class")
            .and_then(|class| self.placeholder_props.get(class))
        {
            props.merge(inherited);
        }
        props.merge(
            &self
                .styles
                .resolve("presentation", node.attr("presentation:style-name")),
        );
        props.merge(&self.styles.resolve("graphic", node.attr("draw:style-name")));
        props.merge(
            &self
                .styles
                .resolve("paragraph", node.attr("draw:text-style-name")),
        );
        props
    }

    pub(super) fn rect(&self, node: &Node) -> Option<CanvasRect> {
        let length = |name: &str| node.attr(name).and_then(super::styles::length_emu);
        Some(CanvasRect {
            x_emu: length("svg:x").unwrap_or(0),
            y_emu: length("svg:y").unwrap_or(0),
            width_emu: length("svg:width")?,
            height_emu: length("svg:height")?,
        })
    }
}
