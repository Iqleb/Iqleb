use super::super::docx::numbering::format_list_number;
use super::super::drop_xml_invalid;
use super::*;

const LAST_LEVEL: u8 = 8;
const LEVELS: u8 = LAST_LEVEL + 1;
const MAX_LIST_NUMBER: u32 = i32::MAX as u32;
const INDENT_TWIPS: u32 = 720;
const HANGING_TWIPS: u32 = 360;
const FIRST_STYLE_ID: usize = 2;
const BULLET_GLYPHS: [(&str, &str); 3] = [
    ("\u{F0B7}", "Symbol"),
    ("o", "Courier New"),
    ("\u{F0A7}", "Wingdings"),
];

pub(super) const NUMBERING_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";

#[derive(Clone, Copy, Debug)]
pub(super) struct ListRef {
    pub(super) num_id: usize,
    pub(super) level: u8,
}

#[derive(Clone, Copy, Debug)]
enum Definition {
    Bullets,
    Ordered {
        level: u8,
        start: u32,
        style: Option<usize>,
    },
}

const MARKER_FORMATS: [&str; 5] = [
    "decimal",
    "lowerLetter",
    "upperLetter",
    "lowerRoman",
    "upperRoman",
];

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct MarkerStyle {
    level: u8,
    prefix: String,
    format: Option<&'static str>,
    suffix: String,
}

impl MarkerStyle {
    fn of(level: u8, number: u32, marker: &str) -> Self {
        MARKER_FORMATS
            .into_iter()
            .find_map(|format| {
                let value = format_list_number(number, format)?;
                let (prefix, suffix) = marker.rsplit_once(&value)?;
                let apart = !prefix.ends_with(char::is_alphanumeric)
                    && !suffix.starts_with(char::is_alphanumeric);
                apart.then(|| Self {
                    level,
                    prefix: prefix.to_owned(),
                    format: Some(format),
                    suffix: suffix.to_owned(),
                })
            })
            .unwrap_or_else(|| Self {
                level,
                prefix: marker.to_owned(),
                format: None,
                suffix: String::new(),
            })
    }

    fn push_xml(&self, xml: &mut String, abstract_id: usize) {
        push!(
            xml,
            "<w:abstractNum w:abstractNumId=\"{abstract_id}\"><w:multiLevelType w:val=\"singleLevel\"/>"
        );
        let prefix = xml_escape(&self.prefix);
        let text = match self.format {
            Some(_) => format!("{prefix}%{}{}", self.level + 1, xml_escape(&self.suffix)),
            None => prefix,
        };
        push_level(xml, self.level, self.format.unwrap_or("decimal"), &text);
        xml.push_str("</w:lvl></w:abstractNum>");
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Numbering {
    definitions: Vec<Definition>,
    styles: BTreeMap<MarkerStyle, usize>,
    references: BTreeMap<(usize, usize), ListRef>,
}

impl Numbering {
    pub(super) fn from_document(document: &Document) -> Result<Self, DocxWriteError> {
        let mut numbering = Self::default();
        let mut bullets = None;
        let mut open = [None::<(usize, u32, Option<usize>)>; LEVELS as usize];
        for (section_index, section) in document.sections.iter().enumerate() {
            for (block_index, block) in section.blocks.iter().enumerate() {
                let DocumentBlock::Paragraph(Paragraph {
                    list: Some(item), ..
                }) = block
                else {
                    continue;
                };
                let level = item.level.min(LAST_LEVEL);
                let slot = usize::from(level);
                let num_id = match item.number {
                    None => {
                        open[slot..].fill(None);
                        *bullets.get_or_insert_with(|| numbering.define(Definition::Bullets))
                    }
                    Some(number) => {
                        if number > MAX_LIST_NUMBER {
                            return Err(unsupported(
                                "list number",
                                format!(
                                    "list number {number} is above the {MAX_LIST_NUMBER} Word accepts"
                                ),
                            ));
                        }
                        open[slot + 1..].fill(None);
                        let style = numbering.style(level, number, &item.marker);
                        let num_id = match open[slot] {
                            Some((num_id, next, held)) if next == number && held == style => num_id,
                            _ => numbering.define(Definition::Ordered {
                                level,
                                start: number,
                                style,
                            }),
                        };
                        open[slot] = Some((num_id, number + 1, style));
                        num_id
                    }
                };
                numbering
                    .references
                    .insert((section_index, block_index), ListRef { num_id, level });
            }
        }
        Ok(numbering)
    }

    fn style(&mut self, level: u8, number: u32, marker: &str) -> Option<usize> {
        if marker.contains('%') || marker == format!("{number}.") {
            return None;
        }
        let next = self.styles.len();
        let style = MarkerStyle::of(level, number, &drop_xml_invalid(marker).0);
        Some(*self.styles.entry(style).or_insert(next))
    }

    fn define(&mut self, definition: Definition) -> usize {
        self.definitions.push(definition);
        self.definitions.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.definitions.is_empty()
    }

    pub(super) fn reference(&self, section: usize, block: usize) -> Option<ListRef> {
        self.references.get(&(section, block)).copied()
    }

    pub(super) fn xml(&self) -> Vec<u8> {
        let bullets = self
            .definitions
            .iter()
            .any(|definition| matches!(definition, Definition::Bullets));
        let ordered = self
            .definitions
            .iter()
            .any(|definition| matches!(definition, Definition::Ordered { style: None, .. }));
        let ordered_abstract = usize::from(bullets);
        let mut xml = format!("{XML_DECLARATION}<w:numbering xmlns:w=\"{WORDPROCESSING}\">");
        if bullets {
            xml.push_str("<w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
            for level in 0..LEVELS {
                let (glyph, font) = BULLET_GLYPHS[usize::from(level) % BULLET_GLYPHS.len()];
                push_level(&mut xml, level, "bullet", glyph);
                push!(
                    &mut xml,
                    "<w:rPr><w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:cs=\"{font}\" w:hint=\"default\"/></w:rPr></w:lvl>"
                );
            }
            xml.push_str("</w:abstractNum>");
        }
        if ordered {
            push!(
                &mut xml,
                "<w:abstractNum w:abstractNumId=\"{ordered_abstract}\"><w:multiLevelType w:val=\"multilevel\"/>"
            );
            for level in 0..LEVELS {
                push_level(&mut xml, level, "decimal", &format!("%{}.", level + 1));
                xml.push_str("</w:lvl>");
            }
            xml.push_str("</w:abstractNum>");
        }
        for (style, index) in &self.styles {
            style.push_xml(&mut xml, FIRST_STYLE_ID + index);
        }
        for (index, definition) in self.definitions.iter().enumerate() {
            let abstract_id = match definition {
                Definition::Bullets => 0,
                Definition::Ordered { style: None, .. } => ordered_abstract,
                Definition::Ordered {
                    style: Some(style), ..
                } => FIRST_STYLE_ID + style,
            };
            push!(
                &mut xml,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{abstract_id}\"/>",
                index + 1
            );
            if let Definition::Ordered { level, start, .. } = definition {
                push!(
                    &mut xml,
                    "<w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride>"
                );
            }
            xml.push_str("</w:num>");
        }
        xml.push_str("</w:numbering>");
        xml.into_bytes()
    }
}

pub(super) fn item_text_indent(level: u8) -> u32 {
    INDENT_TWIPS * (u32::from(level.min(LAST_LEVEL)) + 1)
}

fn push_level(xml: &mut String, level: u8, format: &str, text: &str) {
    push!(
        xml,
        "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"{HANGING_TWIPS}\"/></w:pPr>",
        item_text_indent(level)
    );
}
