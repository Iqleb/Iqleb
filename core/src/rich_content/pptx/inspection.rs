use super::*;

const MAX_PREVIEW_CHARS: usize = 2_000;

#[cfg(test)]
#[path = "inspection_tests.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PresentationInspection {
    pub slides: usize,
    pub slide_width_emu: Option<i64>,
    pub slide_height_emu: Option<i64>,
    pub hidden_slides: Vec<u32>,
    pub slides_with_notes: Vec<u32>,
    pub masters: usize,
    pub layouts: usize,
    pub themes: usize,
    pub shapes: usize,
    pub pictures: usize,
    pub tables: usize,
    pub groups: usize,
    pub paragraphs: usize,
    pub right_to_left_paragraphs: usize,
    pub characters: usize,
    pub fonts: Vec<String>,
    pub unsupported: Vec<UnsupportedObjectCount>,
    pub text_preview: String,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct UnsupportedObjectCount {
    pub kind: String,
    pub count: usize,
    pub slides: Vec<u32>,
}

#[derive(Default)]
struct Tally {
    shapes: usize,
    pictures: usize,
    tables: usize,
    groups: usize,
    paragraphs: usize,
    right_to_left: usize,
    characters: usize,
    fonts: BTreeSet<String>,
    unsupported: BTreeMap<UnsupportedKind, (usize, BTreeSet<u32>)>,
    preview: String,
    preview_characters: usize,
}

impl Tally {
    fn object(&mut self, object: &SlideObject, slide: u32) {
        match &object.content {
            ObjectContent::Shape(shape) => {
                self.shapes += 1;
                for paragraph in shape.text.iter().flat_map(|body| &body.paragraphs) {
                    self.paragraph(paragraph);
                }
            }
            ObjectContent::Picture(_) => self.pictures += 1,
            ObjectContent::Table(table) => {
                self.tables += 1;
                for paragraph in table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .flat_map(|cell| &cell.paragraphs)
                {
                    self.text(paragraph);
                }
            }
            ObjectContent::Group(children) => {
                self.groups += 1;
                children.iter().for_each(|child| self.object(child, slide));
            }
            ObjectContent::Unsupported(unsupported) => self.unsupported(unsupported.kind, slide),
        }
    }

    fn unsupported(&mut self, kind: UnsupportedKind, slide: u32) {
        let entry = self.unsupported.entry(kind).or_default();
        entry.0 += 1;
        entry.1.insert(slide);
    }

    fn paragraph(&mut self, paragraph: &SlideParagraph) {
        self.fonts
            .extend(paragraph.run_details.iter().flat_map(|detail| {
                [&detail.east_asian_font, &detail.complex_script_font]
                    .into_iter()
                    .flatten()
                    .cloned()
            }));
        self.text(&paragraph.paragraph);
    }

    fn text(&mut self, paragraph: &Paragraph) {
        self.paragraphs += 1;
        if paragraph.style.direction == TextDirection::RightToLeft {
            self.right_to_left += 1;
        }
        for run in &paragraph.runs {
            self.characters += run.text.chars().count();
            self.fonts.extend(run.style.font_family.iter().cloned());
            if self.preview_characters < MAX_PREVIEW_CHARS {
                let text = run.text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    if !self.preview.is_empty() && !self.preview.ends_with(' ') {
                        self.preview.push(' ');
                        self.preview_characters += 1;
                    }
                    self.preview_characters += text.chars().count();
                    self.preview.push_str(&text);
                }
            }
        }
    }
}

pub(crate) fn summarize_presentation(presentation: &Presentation) -> PresentationInspection {
    let mut tally = Tally::default();
    let mut hidden_slides = Vec::new();
    let mut slides_with_notes = Vec::new();
    for (index, slide) in presentation.slides.iter().enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if slide.hidden {
            hidden_slides.push(number);
        }
        if !slide.notes.is_empty() {
            slides_with_notes.push(number);
        }
        for element in &slide.elements {
            if let SlideElement::Object(object) = element {
                tally.object(object, number);
            }
        }
        if slide.has_animation {
            tally.unsupported(UnsupportedKind::Animation, number);
        }
        if slide.has_transition {
            tally.unsupported(UnsupportedKind::Transition, number);
        }
    }
    let preview = tally.preview.chars().take(MAX_PREVIEW_CHARS).collect();
    PresentationInspection {
        slides: presentation.slides.len(),
        slide_width_emu: presentation.slide_size.map(|size| size.width_emu),
        slide_height_emu: presentation.slide_size.map(|size| size.height_emu),
        hidden_slides,
        slides_with_notes,
        masters: presentation.masters.len(),
        layouts: presentation
            .masters
            .iter()
            .map(|master| master.layouts.len())
            .sum(),
        themes: presentation.themes.len(),
        shapes: tally.shapes,
        pictures: tally.pictures,
        tables: tally.tables,
        groups: tally.groups,
        paragraphs: tally.paragraphs,
        right_to_left_paragraphs: tally.right_to_left,
        characters: tally.characters,
        fonts: tally.fonts.into_iter().collect(),
        unsupported: tally
            .unsupported
            .into_iter()
            .map(|(kind, (count, slides))| UnsupportedObjectCount {
                kind: kind.token().to_owned(),
                count,
                slides: slides.into_iter().collect(),
            })
            .collect(),
        text_preview: preview,
        diagnostics: presentation.diagnostics.clone(),
    }
}
