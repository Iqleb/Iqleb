use std::collections::BTreeMap;

use super::super::reasons::HtmlReason;
use super::super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticReason,
    DiagnosticSeverity, DroppedCharacter, DroppedPosition, FidelityImpact,
};

#[derive(Default)]
pub(super) struct Findings {
    pub scripts: usize,
    pub styles: usize,
    pub embedded: usize,
    pub templates: usize,
    pub event_attributes: usize,
    pub forms: usize,
    pub images_dropped: usize,
    pub links_dropped: usize,
    pub merged_cells: usize,
    pub nested_tables: usize,
    pub attributes_dropped: usize,
    pub equations: usize,
    pub block_quote: bool,
    pub definition_list: bool,
    pub code_block: bool,
    pub formatting_plain: bool,
    pub thematic_break: bool,
    pub list_depth: bool,
    pub encoding_assumed: Option<&'static str>,
    pub replaced: Option<(&'static str, usize)>,
    pub dropped_controls: BTreeMap<char, usize>,
}

impl Findings {
    pub(super) fn into_diagnostics(self) -> Vec<Diagnostic> {
        use DiagnosticAction::{Flattened, Normalized, Omitted, Substituted};
        use DiagnosticCode::{ExternalResource, FidelityLoss, UnsafeContent, UnsupportedContent};
        use FidelityImpact::{Minor, PartialContent};
        let counted = [
            (
                self.scripts,
                UnsafeContent,
                "scripts",
                Omitted,
                Minor,
                HtmlReason::ScriptRemoved,
                "Script elements were removed and never executed",
            ),
            (
                self.styles,
                UnsupportedContent,
                "style sheets",
                Omitted,
                Minor,
                HtmlReason::StyleRemoved,
                "Style elements were removed and CSS is not rendered",
            ),
            (
                self.embedded,
                ExternalResource,
                "embedded content",
                Omitted,
                PartialContent,
                HtmlReason::EmbeddedContentRemoved,
                "Frames, objects, embeds, applets, canvases, audio, video and vector graphics were removed and nothing was loaded",
            ),
            (
                self.templates,
                UnsafeContent,
                "templates",
                Omitted,
                Minor,
                HtmlReason::TemplateRemoved,
                "Template elements were removed without being instantiated",
            ),
            (
                self.event_attributes,
                UnsafeContent,
                "event attributes",
                Omitted,
                Minor,
                HtmlReason::EventAttributeRemoved,
                "Event handler attributes were removed and never executed",
            ),
            (
                self.forms,
                UnsupportedContent,
                "forms",
                Flattened,
                Minor,
                HtmlReason::FormFlattened,
                "Forms and form controls were removed and their text was kept",
            ),
            (
                self.images_dropped,
                ExternalResource,
                "images",
                Omitted,
                PartialContent,
                HtmlReason::ImageDropped,
                "Only embedded PNG and JPEG data images are read; other images were dropped and nothing was fetched",
            ),
            (
                self.links_dropped,
                ExternalResource,
                "unsafe hyperlink target",
                Omitted,
                PartialContent,
                HtmlReason::LinkNotInert,
                "Only absolute http, https and mailto links and links within the page are kept; other targets were dropped and the link text remains",
            ),
            (
                self.merged_cells,
                UnsupportedContent,
                "merged table cells",
                Substituted,
                Minor,
                HtmlReason::TableMergedCells,
                "Cells that span rows or columns are written with empty cells in the spanned positions",
            ),
            (
                self.nested_tables,
                UnsupportedContent,
                "nested tables",
                Flattened,
                PartialContent,
                HtmlReason::NestedTableFlattened,
                "Tables inside table cells are flattened into the text of the cell",
            ),
            (
                self.attributes_dropped,
                UnsupportedContent,
                "oversized attributes",
                Omitted,
                Minor,
                HtmlReason::AttributeDropped,
                "Attributes larger than the reader's limit were dropped",
            ),
            (
                self.equations,
                UnsupportedContent,
                "equation",
                Normalized,
                Minor,
                HtmlReason::EquationLinear,
                "Equations are read as linear text, for example a/b, x^2 and \u{221a}(x); their layout is not represented",
            ),
        ];
        let flagged = [
            (
                self.block_quote,
                UnsupportedContent,
                "block quote",
                Flattened,
                PartialContent,
                HtmlReason::BlockQuoteFlattened,
                "Block-quote structure is not represented; the quoted text is kept in reading order.",
            ),
            (
                self.definition_list,
                UnsupportedContent,
                "definition list",
                Flattened,
                PartialContent,
                HtmlReason::DefinitionListFlattened,
                "Definition-list structure is not represented; terms are bold and descriptions follow them in reading order.",
            ),
            (
                self.code_block,
                UnsupportedContent,
                "preformatted block",
                Normalized,
                PartialContent,
                HtmlReason::CodeBlockNormalized,
                "Preformatted blocks are kept as one paragraph of code-styled text because the canonical model supports code spans only.",
            ),
            (
                self.formatting_plain,
                UnsupportedContent,
                "text formatting",
                Normalized,
                Minor,
                HtmlReason::FormattingPlain,
                "Strikethrough, subscript and superscript are not represented; the text is kept plain.",
            ),
            (
                self.thematic_break,
                UnsupportedContent,
                "horizontal rule",
                Omitted,
                Minor,
                HtmlReason::ThematicBreakOmitted,
                "Horizontal rules are omitted.",
            ),
            (
                self.list_depth,
                UnsupportedContent,
                "list",
                Flattened,
                Minor,
                HtmlReason::ListDepthClamped,
                "List nesting beyond Word's 9 levels is written at level 9; item text and order are kept.",
            ),
        ];
        let mut diagnostics = Vec::new();
        for (count, code, construct, action, impact, reason, text) in counted {
            if count > 0 {
                let message = format!("{text}: {count}.");
                let reason = reason.reason().with("count", count);
                diagnostics.push(warning(code, construct, action, impact, message, reason));
            }
        }
        for (present, code, construct, action, impact, reason, text) in flagged {
            if present {
                let message = text.to_owned();
                let reason = reason.reason();
                diagnostics.push(warning(code, construct, action, impact, message, reason));
            }
        }
        if let Some(encoding) = self.encoding_assumed {
            diagnostics.push(warning(
                FidelityLoss,
                "text encoding",
                Normalized,
                Minor,
                format!("The page declares no encoding and is not valid UTF-8; it was read as {encoding}."),
                HtmlReason::EncodingAssumed.reason().with("encoding", encoding),
            ));
        }
        if let Some((encoding, count)) = self.replaced {
            diagnostics.push(warning(
                FidelityLoss,
                "invalid bytes",
                Substituted,
                PartialContent,
                format!("Bytes that are not valid {encoding} were replaced with U+FFFD: {count}."),
                HtmlReason::InvalidBytesReplaced
                    .reason()
                    .with("encoding", encoding)
                    .with("count", count),
            ));
        }
        diagnostics.extend(self.dropped_controls.into_iter().map(|(character, count)| {
            let dropped = DroppedCharacter {
                character,
                count,
                first_offset: 0,
            };
            warning(
                UnsupportedContent,
                &dropped.construct(),
                dropped.action(),
                dropped.fidelity_impact(),
                dropped.message(&DroppedPosition::Unlocated),
                dropped.reason(&DroppedPosition::Unlocated),
            )
        }));
        diagnostics
    }
}

fn warning(
    code: DiagnosticCode,
    construct: &str,
    action: DiagnosticAction,
    fidelity_impact: FidelityImpact,
    message: String,
    reason: DiagnosticReason,
) -> Diagnostic {
    Diagnostic {
        code,
        severity: DiagnosticSeverity::Warning,
        location: DiagnosticLocation::default(),
        construct: construct.into(),
        action,
        fidelity_impact,
        message,
        reason: Some(reason),
    }
}
