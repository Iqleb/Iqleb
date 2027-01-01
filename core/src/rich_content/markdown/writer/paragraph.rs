use super::*;

impl<'a> MarkdownWriter<'a> {
    pub(super) fn write_paragraph(
        &mut self,
        paragraph: &Paragraph,
        location: &str,
        in_table: bool,
    ) -> String {
        if paragraph.runs.iter().any(|run| run.image.is_some()) {
            let runs = without_inline_images(&paragraph.runs);
            self.warn_location(
                location.into(),
                "image block",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Markdown image serialization is outside the declared local-media subset.",
                MarkdownReason::ImageNotWritten,
            );
            let paragraph = Paragraph {
                style: paragraph.style.clone(),
                runs,
                list: paragraph.list.clone(),
                continues_item: paragraph.continues_item,
            };
            return self.write_paragraph(&paragraph, location, in_table);
        }
        if paragraph
            .style
            .name
            .as_deref()
            .is_some_and(|name| name != TIGHT_PARAGRAPH_STYLE)
            && paragraph.style.code_block_language().is_none()
        {
            self.warn_location(
                location.into(),
                "paragraph named style",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "Named paragraph styles are not part of the Markdown subset.",
                MarkdownReason::ParagraphStyle,
            );
        }
        if !matches!(paragraph.style.alignment, super::ParagraphAlignment::Start) {
            self.warn_location(
                location.into(),
                "paragraph alignment",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "Markdown output preserves logical text but has no portable alignment property.",
                MarkdownReason::ParagraphAlignment,
            );
        }
        let inferred_direction = first_strong_direction(
            &paragraph
                .runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>(),
        );
        if paragraph.style.direction != inferred_direction {
            self.warn_location(
                location.into(),
                "explicit paragraph direction",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                "Markdown preserves Unicode text but cannot encode a direction that differs from first-strong inference.",
                MarkdownReason::ParagraphDirection,
            );
        }
        if !in_table && paragraph.style.heading.is_none() {
            if let Some(block) =
                fenced_code_block(&paragraph.runs, paragraph.style.code_block_language())
            {
                return block;
            }
        }
        let mut inline = self.write_runs(
            &paragraph.runs,
            location,
            in_table,
            paragraph.style.heading.is_some(),
        );
        inline = if !in_table && paragraph.style.heading.is_none() {
            escape_block_prefixes(&inline)
        } else {
            escape_boundary_spaces(&inline)
        };
        if let Some(item) = paragraph.list.as_ref().filter(|_| in_table) {
            inline = format!("{} {inline}", escape_text(&item.marker, in_table));
        }
        if in_table {
            if paragraph.style.heading.is_some() {
                self.warn_location(
                    location.into(),
                    "heading inside table cell",
                    DiagnosticAction::Normalized,
                    FidelityImpact::Minor,
                    "Table-cell headings are serialized as inline text because GFM tables have no heading-cell node.",
                    MarkdownReason::TableCellHeading,
                );
            }
            return inline;
        }
        let Some(heading) = paragraph.style.heading else {
            if inline.is_empty() {
                self.warn_location(
                    location.into(),
                    "empty paragraph",
                    DiagnosticAction::Omitted,
                    FidelityImpact::Minor,
                    "CommonMark has no distinct empty-paragraph node.",
                    MarkdownReason::EmptyParagraph,
                );
            }
            return inline;
        };
        format!("{} {}", heading_marker(heading), inline)
    }
}
