use super::*;
use crate::rich_content::model::TIGHT_PARAGRAPH_STYLE;

const DOCUMENT_DEFAULTS: &str = "<w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:after=\"160\"/></w:pPr></w:pPrDefault></w:docDefaults>";
const HEADING_SIZES_HALF_POINTS: [u32; 6] = [32, 28, 26, 24, 22, 22];
const CODE_RUN_PROPERTIES: &str = "<w:rPr><w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\" w:cs=\"Courier New\"/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/></w:rPr>";
const HYPERLINK_AND_TABLE_STYLES: &str = "<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style><w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:tblPr><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/></w:tblBorders></w:tblPr><w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/><w:bCs/></w:rPr></w:tblStylePr></w:style>";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ParagraphStyleKey {
    name: String,
    heading: u8,
}

#[derive(Clone, Debug, Default)]
pub(super) struct StyleCatalog {
    paragraphs: BTreeMap<ParagraphStyleKey, String>,
    characters: BTreeMap<String, String>,
}

impl StyleCatalog {
    pub(super) fn from_document(document: &Document) -> Result<Self, DocxWriteError> {
        let mut paragraph_keys = BTreeSet::new();
        let mut character_names = BTreeSet::new();
        collect_styles_document(document, &mut paragraph_keys, &mut character_names);
        let paragraphs = paragraph_keys
            .into_iter()
            .enumerate()
            .map(|(index, key)| (key, format!("IqlebParagraphStyle{}", index + 1)))
            .collect();
        let characters = character_names
            .into_iter()
            .enumerate()
            .map(|(index, name)| (name, format!("IqlebCharacterStyle{}", index + 1)))
            .collect();
        Ok(Self {
            paragraphs,
            characters,
        })
    }

    pub(super) fn paragraph_id(
        &self,
        style: &ParagraphStyle,
    ) -> Result<Option<&str>, DocxWriteError> {
        if let Some(name) = &style.name {
            let key = ParagraphStyleKey {
                name: name.clone(),
                heading: style.heading.map_or(0, HeadingLevel::number),
            };
            return self
                .paragraphs
                .get(&key)
                .map(|id| Some(id.as_str()))
                .ok_or_else(|| internal_error("paragraph style catalog entry is missing"));
        }
        Ok(style.heading.map(iqleb_heading_id))
    }

    pub(super) fn character_id(&self, style: &TextStyle) -> Result<Option<&str>, DocxWriteError> {
        match &style.name {
            None => Ok(None),
            Some(name) => self
                .characters
                .get(name)
                .map(|id| Some(id.as_str()))
                .ok_or_else(|| internal_error("character style catalog entry is missing")),
        }
    }

    pub(super) fn xml(&self) -> Result<Vec<u8>, DocxWriteError> {
        let mut xml =
            format!("{XML_DECLARATION}<w:styles xmlns:w=\"{WORDPROCESSING}\">{DOCUMENT_DEFAULTS}");
        xml.push_str("<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>");
        for (heading, size) in (1..=6).zip(HEADING_SIZES_HALF_POINTS) {
            let name = format!("Heading {heading}");
            push!(&mut xml, "<w:style w:type=\"paragraph\" w:styleId=\"Heading{heading}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr></w:style>", heading - 1);
            push!(&mut xml, "<w:style w:type=\"paragraph\" w:styleId=\"IqlebHeading{heading}\"><w:name w:val=\"Iqleb semantic heading {heading}\"/><w:basedOn w:val=\"Heading{heading}\"/><w:pPr><w:outlineLvl w:val=\"{}\"/></w:pPr></w:style>", heading - 1);
        }
        for (key, id) in &self.paragraphs {
            push!(
                &mut xml,
                "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{}\"/>",
                xml_escape(&key.name)
            );
            if key.heading > 0 {
                push!(
                    &mut xml,
                    "<w:basedOn w:val=\"Heading{}\"/><w:pPr><w:outlineLvl w:val=\"{}\"/></w:pPr>",
                    key.heading,
                    key.heading - 1
                );
            } else {
                xml.push_str("<w:basedOn w:val=\"Normal\"/>");
                if key.name == TIGHT_PARAGRAPH_STYLE {
                    xml.push_str("<w:pPr><w:spacing w:after=\"0\"/></w:pPr>");
                }
            }
            xml.push_str("</w:style>");
        }
        for (name, id) in &self.characters {
            push!(
                &mut xml,
                "<w:style w:type=\"character\" w:styleId=\"{id}\"><w:name w:val=\"{}\"/>",
                xml_escape(name)
            );
            if name == "code" {
                xml.push_str(CODE_RUN_PROPERTIES);
            }
            xml.push_str("</w:style>");
        }
        xml.push_str(HYPERLINK_AND_TABLE_STYLES);
        xml.push_str("</w:styles>");
        Ok(xml.into_bytes())
    }
}

fn collect_styles_document(
    document: &Document,
    paragraphs: &mut BTreeSet<ParagraphStyleKey>,
    characters: &mut BTreeSet<String>,
) {
    for section in &document.sections {
        for block in &section.blocks {
            match block {
                DocumentBlock::Paragraph(paragraph) => {
                    collect_styles_paragraph(paragraph, paragraphs, characters)
                }
                DocumentBlock::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            for paragraph in &cell.paragraphs {
                                collect_styles_paragraph(paragraph, paragraphs, characters);
                            }
                        }
                    }
                }
                DocumentBlock::Image(_) | DocumentBlock::PageBreak => {}
            }
        }
    }
    for header_footer in document.header_footers.values() {
        for paragraph in &header_footer.paragraphs {
            collect_styles_paragraph(paragraph, paragraphs, characters);
        }
    }
}

fn collect_styles_paragraph(
    paragraph: &Paragraph,
    paragraphs: &mut BTreeSet<ParagraphStyleKey>,
    characters: &mut BTreeSet<String>,
) {
    if let Some(name) = &paragraph.style.name {
        paragraphs.insert(ParagraphStyleKey {
            name: name.clone(),
            heading: paragraph.style.heading.map_or(0, HeadingLevel::number),
        });
    }
    for run in &paragraph.runs {
        if let Some(name) = &run.style.name {
            characters.insert(name.clone());
        }
    }
}

fn iqleb_heading_id(heading: HeadingLevel) -> &'static str {
    match heading {
        HeadingLevel::Level1 => "IqlebHeading1",
        HeadingLevel::Level2 => "IqlebHeading2",
        HeadingLevel::Level3 => "IqlebHeading3",
        HeadingLevel::Level4 => "IqlebHeading4",
        HeadingLevel::Level5 => "IqlebHeading5",
        HeadingLevel::Level6 => "IqlebHeading6",
    }
}
