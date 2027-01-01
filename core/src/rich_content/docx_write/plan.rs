use super::blocks::{push_image, push_paragraph, push_table};
use super::numbering::{ListRef, Numbering, NUMBERING_CONTENT_TYPE};
use super::styles::StyleCatalog;
use super::usage::{body_hyperlinks, header_footer_usage, media_usage};
use super::validate::{validate_document_strings, validate_header_footer, validate_media};
use super::*;

#[derive(Clone, Debug)]
pub(super) struct MediaPart<'a> {
    pub(super) part: String,
    pub(super) relationship_id: String,
    pub(super) media: &'a EmbeddedMedia,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum HeaderFooterRole {
    Header,
    Footer,
}

#[derive(Clone, Debug)]
pub(super) struct HeaderFooterPart {
    pub(super) id: HeaderFooterId,
    pub(super) part: String,
    relationship_id: String,
    role: HeaderFooterRole,
}

pub(super) struct DocxWritePlan<'a> {
    document: &'a Document,
    pub(super) media_parts: BTreeMap<MediaId, MediaPart<'a>>,
    pub(super) header_footer_parts: BTreeMap<HeaderFooterId, HeaderFooterPart>,
    hyperlinks: BTreeMap<String, String>,
    pub(super) styles: StyleCatalog,
    pub(super) numbering: Numbering,
    numbering_relationship_id: String,
    page: Page,
}

impl<'a> DocxWritePlan<'a> {
    pub(super) fn new(document: &'a Document, page: Page) -> Result<Self, DocxWriteError> {
        document.validate().map_err(|error| {
            DocxWriteError::refused(
                "invalid-model",
                "model-validation",
                format!("the canonical document violates its invariant: {error:?}"),
            )
        })?;
        if !document.pages.is_empty() {
            return Err(unsupported(
                "fixed-page document source",
                "the DOCX writer does not accept fixed-page source geometry; PDF-2 owns the explicit reflow mapping",
            ));
        }
        if document.sections.is_empty() {
            return Err(unsupported(
                "document sections",
                "the DOCX writer requires at least one semantic document section",
            ));
        }
        validate_document_strings(document)?;

        let media_usage = media_usage(document)?;
        let header_footer_usage = header_footer_usage(document)?;
        let styles = StyleCatalog::from_document(document)?;
        let numbering = Numbering::from_document(document)?;

        let mut media_parts = BTreeMap::new();
        let mut total_media_bytes = 0usize;
        for (index, id) in media_usage.iter().enumerate() {
            let media = document
                .media
                .get(id)
                .expect("Document::validate checked media links");
            let extension = validate_media(id, media)?;
            total_media_bytes = total_media_bytes
                .checked_add(media.bytes.len())
                .ok_or_else(|| {
                    unsupported(
                        "embedded media size",
                        "embedded media byte accounting overflowed before DOCX output",
                    )
                })?;
            if total_media_bytes > MAX_MEDIA_BYTES {
                return Err(unsupported(
                    "embedded media size",
                    format!(
                        "embedded media totals {total_media_bytes} bytes, above the {MAX_MEDIA_BYTES}-byte DOCX writer limit"
                    ),
                ));
            }
            let sequence = index + 1;
            media_parts.insert(
                id.clone(),
                MediaPart {
                    part: format!("word/media/image{sequence}.{extension}"),
                    relationship_id: String::new(),
                    media,
                },
            );
        }
        if media_parts.len() != document.media.len() {
            return Err(unsupported(
                "unreferenced embedded media",
                "every embedded media payload must be referenced by an image block before DOCX output",
            ));
        }

        let mut header_footer_parts = BTreeMap::new();
        let mut header_index = 0usize;
        let mut footer_index = 0usize;
        for (id, role) in &header_footer_usage {
            let content = document
                .header_footers
                .get(id)
                .expect("Document::validate checked header/footer links");
            validate_header_footer(content)?;
            let part = match role {
                HeaderFooterRole::Header => {
                    header_index += 1;
                    format!("word/header{header_index}.xml")
                }
                HeaderFooterRole::Footer => {
                    footer_index += 1;
                    format!("word/footer{footer_index}.xml")
                }
            };
            header_footer_parts.insert(
                id.clone(),
                HeaderFooterPart {
                    id: id.clone(),
                    part,
                    relationship_id: String::new(),
                    role: role.clone(),
                },
            );
        }
        if header_footer_parts.len() != document.header_footers.len() {
            return Err(unsupported(
                "unreferenced header or footer",
                "every header/footer catalog entry must be used by a document section before DOCX output",
            ));
        }

        let links = body_hyperlinks(document)?;
        let mut plan = Self {
            document,
            media_parts,
            header_footer_parts,
            hyperlinks: links
                .into_iter()
                .map(|target| (target, String::new()))
                .collect(),
            styles,
            numbering,
            numbering_relationship_id: String::new(),
            page,
        };
        plan.assign_relationship_ids();
        Ok(plan)
    }

    fn assign_relationship_ids(&mut self) {
        let mut next = 2usize; // rId1 is always the styles relationship.
        for part in self.header_footer_parts.values_mut() {
            part.relationship_id = format!("rId{next}");
            next += 1;
        }
        for part in self.media_parts.values_mut() {
            part.relationship_id = format!("rId{next}");
            next += 1;
        }
        for relationship_id in self.hyperlinks.values_mut() {
            *relationship_id = format!("rId{next}");
            next += 1;
        }
        self.numbering_relationship_id = format!("rId{next}");
    }

    pub(super) fn content_types_xml(&self) -> Result<Vec<u8>, DocxWriteError> {
        let mut xml = String::from(XML_DECLARATION);
        push!(&mut xml, "<Types xmlns=\"{CONTENT_TYPES}\">");
        xml.push_str("<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>");
        xml.push_str("<Default Extension=\"xml\" ContentType=\"application/xml\"/>");
        if !self.media_parts.is_empty() {
            if self
                .media_parts
                .values()
                .any(|part| part.part.ends_with(".png"))
            {
                xml.push_str("<Default Extension=\"png\" ContentType=\"image/png\"/>");
            }
            if self
                .media_parts
                .values()
                .any(|part| part.part.ends_with(".jpg"))
            {
                xml.push_str("<Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>");
            }
        }
        push!(
            &mut xml,
            "<Override PartName=\"/word/document.xml\" ContentType=\"{DOCX_MAIN_CONTENT_TYPE}\"/>"
        );
        xml.push_str("<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>");
        xml.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>");
        xml.push_str("<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>");
        if !self.numbering.is_empty() {
            push!(
                &mut xml,
                "<Override PartName=\"/word/numbering.xml\" ContentType=\"{NUMBERING_CONTENT_TYPE}\"/>"
            );
        }
        for part in self.header_footer_parts.values() {
            let content_type = match part.role {
                HeaderFooterRole::Header => {
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"
                }
                HeaderFooterRole::Footer => {
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"
                }
            };
            push!(
                &mut xml,
                "<Override PartName=\"/{}\" ContentType=\"{content_type}\"/>",
                part.part
            );
        }
        xml.push_str("</Types>");
        Ok(xml.into_bytes())
    }

    pub(super) fn root_relationships_xml(&self) -> Vec<u8> {
        format!(
            "{XML_DECLARATION}<Relationships xmlns=\"{PACKAGE_RELATIONSHIPS}\"><Relationship Id=\"rId1\" Type=\"{RELATIONSHIPS}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"{PACKAGE_RELATIONSHIPS}/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"{RELATIONSHIPS}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
        )
        .into_bytes()
    }

    pub(super) fn document_relationships_xml(&self) -> Vec<u8> {
        let mut xml = format!("{XML_DECLARATION}<Relationships xmlns=\"{PACKAGE_RELATIONSHIPS}\">");
        push!(
            &mut xml,
            "<Relationship Id=\"rId1\" Type=\"{RELATIONSHIPS}/styles\" Target=\"styles.xml\"/>"
        );
        for part in self.header_footer_parts.values() {
            let relation = match part.role {
                HeaderFooterRole::Header => "header",
                HeaderFooterRole::Footer => "footer",
            };
            let target = part
                .part
                .strip_prefix("word/")
                .expect("generated Word part");
            push!(
                &mut xml,
                "<Relationship Id=\"{}\" Type=\"{RELATIONSHIPS}/{relation}\" Target=\"{target}\"/>",
                part.relationship_id
            );
        }
        for part in self.media_parts.values() {
            let target = part
                .part
                .strip_prefix("word/")
                .expect("generated Word part");
            push!(
                &mut xml,
                "<Relationship Id=\"{}\" Type=\"{RELATIONSHIPS}/image\" Target=\"{target}\"/>",
                part.relationship_id
            );
        }
        if !self.numbering.is_empty() {
            push!(
                &mut xml,
                "<Relationship Id=\"{}\" Type=\"{RELATIONSHIPS}/numbering\" Target=\"numbering.xml\"/>",
                self.numbering_relationship_id
            );
        }
        for (target, relationship_id) in &self.hyperlinks {
            push!(&mut xml, "<Relationship Id=\"{relationship_id}\" Type=\"{RELATIONSHIPS}/hyperlink\" TargetMode=\"External\" Target=\"{}\"/>", xml_escape(target));
        }
        xml.push_str("</Relationships>");
        xml.into_bytes()
    }

    pub(super) fn core_properties_xml(&self) -> Result<Vec<u8>, DocxWriteError> {
        let metadata = &self.document.metadata;
        let mut xml = String::from(XML_DECLARATION);
        xml.push_str("<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">");
        optional_text(&mut xml, "dc:title", metadata.title.as_deref());
        optional_text(&mut xml, "dc:subject", metadata.subject.as_deref());
        optional_text(&mut xml, "dc:creator", Some(&metadata.authors.join("; ")));
        if !metadata.keywords.is_empty() {
            optional_text(&mut xml, "cp:keywords", Some(&metadata.keywords.join(", ")));
        }
        optional_text(&mut xml, "dc:description", metadata.description.as_deref());
        optional_text(&mut xml, "dc:language", metadata.language.as_deref());
        xml.push_str("</cp:coreProperties>");
        Ok(xml.into_bytes())
    }

    pub(super) fn document_xml(&self, control: &WorkControl) -> Result<Vec<u8>, DocxWriteError> {
        let mut xml = String::from(XML_DECLARATION);
        push!(&mut xml, "<w:document xmlns:w=\"{WORDPROCESSING}\" xmlns:r=\"{RELATIONSHIPS}\" xmlns:a=\"{DRAWING}\" xmlns:wp=\"{WORDPROCESSING_DRAWING}\" xmlns:pic=\"{PICTURE}\"><w:body>");
        let mut image_number = 1usize;
        for (index, section) in self.document.sections.iter().enumerate() {
            let mut after_table = false;
            for (block_index, block) in section.blocks.iter().enumerate() {
                control.checkpoint().map_err(map_safety)?;
                let is_table = matches!(block, DocumentBlock::Table(_));
                if after_table && is_table {
                    xml.push_str("<w:p/>");
                }
                after_table = is_table;
                let list = self.numbering.reference(index, block_index);
                self.push_block(&mut xml, block, list, &mut image_number, control)?;
            }
            if index + 1 == self.document.sections.len() {
                self.push_section_properties(&mut xml, section)?;
            } else {
                xml.push_str("<w:p><w:pPr>");
                self.push_section_properties(&mut xml, section)?;
                xml.push_str("</w:pPr></w:p>");
            }
        }
        xml.push_str("</w:body></w:document>");
        Ok(xml.into_bytes())
    }

    pub(super) fn header_footer_xml(
        &self,
        id: &HeaderFooterId,
        control: &WorkControl,
    ) -> Result<Vec<u8>, DocxWriteError> {
        let part = self
            .header_footer_parts
            .get(id)
            .ok_or_else(|| internal_error("header/footer part assignment is missing"))?;
        let content = self
            .document
            .header_footers
            .get(id)
            .ok_or_else(|| internal_error("header/footer catalog assignment is missing"))?;
        let root = match part.role {
            HeaderFooterRole::Header => "hdr",
            HeaderFooterRole::Footer => "ftr",
        };
        let mut xml = format!("{XML_DECLARATION}<w:{root} xmlns:w=\"{WORDPROCESSING}\">");
        let empty_links = BTreeMap::new();
        for paragraph in &content.paragraphs {
            control.checkpoint().map_err(map_safety)?;
            push_paragraph(
                &mut xml,
                paragraph,
                None,
                &self.styles,
                &empty_links,
                control,
            )?;
        }
        push!(&mut xml, "</w:{root}>");
        Ok(xml.into_bytes())
    }

    fn push_block(
        &self,
        xml: &mut String,
        block: &DocumentBlock,
        list: Option<ListRef>,
        image_number: &mut usize,
        control: &WorkControl,
    ) -> Result<(), DocxWriteError> {
        match block {
            DocumentBlock::Paragraph(paragraph) => push_paragraph(
                xml,
                paragraph,
                list,
                &self.styles,
                &self.hyperlinks,
                control,
            ),
            DocumentBlock::Table(table) => push_table(
                xml,
                table,
                self.page,
                &self.styles,
                &self.hyperlinks,
                control,
            ),
            DocumentBlock::Image(image) => {
                let part = self
                    .media_parts
                    .get(&image.media)
                    .ok_or_else(|| internal_error("image part assignment is missing"))?;
                push_image(xml, image, part, *image_number, self.page)?;
                *image_number += 1;
                Ok(())
            }
            DocumentBlock::PageBreak => {
                xml.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
                Ok(())
            }
        }
    }

    fn push_section_properties(
        &self,
        xml: &mut String,
        section: &DocumentSection,
    ) -> Result<(), DocxWriteError> {
        xml.push_str("<w:sectPr>");
        self.push_header_footer_references(xml, "headerReference", &section.headers)?;
        self.push_header_footer_references(xml, "footerReference", &section.footers)?;
        push!(xml, "<w:pgSz w:w=\"{}\" w:h=\"{}\"/><w:pgMar w:top=\"{PAGE_MARGIN_TWIPS}\" w:right=\"{PAGE_MARGIN_TWIPS}\" w:bottom=\"{PAGE_MARGIN_TWIPS}\" w:left=\"{PAGE_MARGIN_TWIPS}\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>", self.page.width, self.page.height);
        xml.push_str("</w:sectPr>");
        Ok(())
    }

    fn push_header_footer_references(
        &self,
        xml: &mut String,
        element: &str,
        references: &HeaderFooterSet,
    ) -> Result<(), DocxWriteError> {
        for (kind, id) in [
            ("default", references.default.as_ref()),
            ("first", references.first_page.as_ref()),
            ("even", references.even_page.as_ref()),
        ] {
            let Some(id) = id else { continue };
            let part = self.header_footer_parts.get(id).ok_or_else(|| {
                internal_error("header/footer relationship assignment is missing")
            })?;
            push!(
                xml,
                "<w:{element} w:type=\"{kind}\" r:id=\"{}\"/>",
                part.relationship_id
            );
        }
        Ok(())
    }
}
