use super::*;

#[derive(Default)]
pub(super) struct Warnings {
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) notes: NoteRegistry,
    pub(super) fields: FieldState,
    pub(super) symbol_field_names: BTreeSet<(String, String)>,
    pub(super) symbol_letters: BTreeMap<(String, &'static str), BTreeMap<char, char>>,
}

#[derive(Default)]
pub(super) struct FieldState {
    pub(super) open: Vec<OpenField>,
    pub(super) overflow: usize,
    pub(super) in_instruction: usize,
}

#[derive(Default)]
pub(super) struct OpenField {
    pub(super) reading_result: bool,
    pub(super) has_result: bool,
    pub(super) hidden: bool,
    pub(super) instruction: String,
}

impl FieldState {
    pub(super) fn hidden(&self) -> bool {
        self.in_instruction > 0 || self.overflow > 0
    }

    pub(super) fn apply(&mut self, kind: &str) -> Option<OpenField> {
        match kind {
            "begin" if self.open.len() < MAX_FIELD_DEPTH => {
                self.open.push(OpenField::default());
                self.in_instruction += 1;
            }
            "begin" => self.overflow += 1,
            "separate" if self.overflow == 0 => {
                if let Some(field) = self.open.last_mut().filter(|field| !field.reading_result) {
                    field.reading_result = true;
                    self.in_instruction -= 1;
                }
            }
            "end" if self.overflow > 0 => self.overflow -= 1,
            "end" => {
                let field = self.open.pop()?;
                self.in_instruction -= usize::from(!field.reading_result);
                return (!field.has_result).then_some(field);
            }
            _ => {}
        }
        None
    }

    pub(super) fn read_instruction(&mut self, text: &str) {
        let Some(field) = self.open.last_mut().filter(|field| !field.reading_result) else {
            return;
        };
        if field.instruction.len() < MAX_FIELD_INSTRUCTION_BYTES {
            field.instruction.push_str(text);
        }
    }

    pub(super) fn hide(&mut self) {
        if let Some(field) = self.open.last_mut().filter(|field| !field.reading_result) {
            field.hidden = true;
        }
    }

    pub(super) fn note_result(&mut self) {
        if !self.hidden() {
            for field in &mut self.open {
                field.has_result = true;
            }
        }
    }

    pub(super) fn end_paragraph(&mut self) {
        self.overflow = 0;
        if let Some(first) = self.open.iter().position(|field| !field.reading_result) {
            self.open.truncate(first);
            self.in_instruction = 0;
        }
        self.note_result();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum NoteKind {
    Footnote,
    Endnote,
}

impl NoteKind {
    pub(super) fn from_reference(name: &str) -> Option<Self> {
        match local_name(name) {
            "footnoteReference" => Some(Self::Footnote),
            "endnoteReference" => Some(Self::Endnote),
            _ => None,
        }
    }

    pub(super) const fn plural(self) -> &'static str {
        match self {
            Self::Footnote => "footnotes",
            Self::Endnote => "endnotes",
        }
    }

    pub(super) const fn element(self) -> &'static str {
        match self {
            Self::Footnote => "footnote",
            Self::Endnote => "endnote",
        }
    }
}

#[derive(Default)]
pub(super) struct NoteRegistry {
    pub(super) references: Vec<(NoteKind, String)>,
    pub(super) marks: HashMap<(NoteKind, String), usize>,
}

impl NoteRegistry {
    pub(super) fn mark(&mut self, kind: NoteKind, id: &str) -> Result<usize, SafetyError> {
        if let Some(mark) = self.marks.get(&(kind, id.to_owned())) {
            return Ok(*mark);
        }
        if self.references.len() >= MAX_REFERENCED_NOTES {
            return Err(SafetyError::limit(
                "docx-model",
                "distinct referenced footnotes and endnotes",
                self.references.len() as u64 + 1,
                MAX_REFERENCED_NOTES as u64,
            ));
        }
        self.references.push((kind, id.to_owned()));
        let mark = self.references.len();
        self.marks.insert((kind, id.to_owned()), mark);
        Ok(mark)
    }
}

#[derive(Default)]
pub(super) struct ModelBudget {
    pub(super) retain_media: bool,
    pub(super) retained_media_bytes: u64,
}

impl ModelBudget {
    pub(super) fn reserve_media(&mut self, bytes: u64) -> Result<(), SafetyError> {
        let total = self
            .retained_media_bytes
            .checked_add(bytes)
            .ok_or_else(|| {
                SafetyError::limit(
                    "docx-model",
                    "retained embedded media bytes",
                    u64::MAX,
                    MAX_RETAINED_MEDIA_BYTES,
                )
            })?;
        if total > MAX_RETAINED_MEDIA_BYTES {
            return Err(SafetyError::limit(
                "docx-model",
                "retained embedded media bytes",
                total,
                MAX_RETAINED_MEDIA_BYTES,
            ));
        }
        self.retained_media_bytes = total;
        Ok(())
    }
}

impl Warnings {
    pub(super) fn unsupported(
        &mut self,
        part: &str,
        construct: &str,
        action: DiagnosticAction,
        impact: FidelityImpact,
        message: &str,
        reason: DiagnosticReason,
    ) -> Result<(), SafetyError> {
        self.warn(
            DiagnosticCode::UnsupportedContent,
            part,
            construct,
            action,
            impact,
            message,
            reason,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn warn(
        &mut self,
        code: DiagnosticCode,
        part: &str,
        construct: &str,
        action: DiagnosticAction,
        impact: FidelityImpact,
        message: &str,
        reason: DiagnosticReason,
    ) -> Result<(), SafetyError> {
        let mut diagnostic = Diagnostic::unsupported(
            DiagnosticLocation {
                package_part: Some(part.to_owned()),
                ..DiagnosticLocation::default()
            },
            construct,
            action,
            impact,
            message,
        )
        .map(|diagnostic| diagnostic.with_reason(reason))
        .map_err(|error| {
            SafetyError::new(
                SafetyCode::Malformed,
                "docx-diagnostics",
                format!("adapter constructed an invalid warning: {error:?}"),
            )
        })?;
        diagnostic.code = code;
        let Err(index) = self
            .diagnostics
            .binary_search_by_key(&diagnostic_order(&diagnostic), diagnostic_order)
        else {
            return Ok(());
        };
        if self.diagnostics.len() >= MAX_DIAGNOSTICS {
            return Err(SafetyError::limit(
                "docx-model",
                "DOCX structured diagnostics",
                (self.diagnostics.len() + 1) as u64,
                MAX_DIAGNOSTICS as u64,
            ));
        }
        self.diagnostics.insert(index, diagnostic);
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.diagnostics)
    }
}

pub(super) fn diagnostic_order(
    diagnostic: &Diagnostic,
) -> (Option<&str>, Option<&str>, &str, &str, &str) {
    (
        diagnostic.location.package_part.as_deref(),
        diagnostic.location.object.as_deref(),
        diagnostic.code.as_str(),
        diagnostic.construct.as_str(),
        diagnostic.message.as_str(),
    )
}

pub(super) fn enforce_document_model_budget(document: &Document) -> Result<(), SafetyError> {
    let mut nodes = 0u64;
    charge_nodes(&mut nodes, document.media.len() as u64)?;
    charge_nodes(&mut nodes, document.diagnostics.len() as u64)?;
    for content in document.header_footers.values() {
        charge_nodes(&mut nodes, 1)?;
        charge_paragraph_nodes(&mut nodes, &content.paragraphs)?;
    }
    for section in &document.sections {
        charge_nodes(&mut nodes, 1)?;
        for block in &section.blocks {
            charge_nodes(&mut nodes, 1)?;
            match block {
                DocumentBlock::Paragraph(paragraph) => {
                    charge_paragraph_nodes(&mut nodes, std::slice::from_ref(paragraph))?;
                }
                DocumentBlock::Table(table) => {
                    for row in &table.rows {
                        charge_nodes(&mut nodes, 1)?;
                        for cell in &row.cells {
                            charge_nodes(&mut nodes, 1)?;
                            charge_paragraph_nodes(&mut nodes, &cell.paragraphs)?;
                        }
                    }
                }
                DocumentBlock::Image(_) | DocumentBlock::PageBreak => {}
            }
        }
    }
    Ok(())
}

pub(super) fn charge_paragraph_nodes(
    nodes: &mut u64,
    paragraphs: &[Paragraph],
) -> Result<(), SafetyError> {
    for paragraph in paragraphs {
        charge_nodes(nodes, 1)?;
        charge_nodes(nodes, paragraph.runs.len() as u64)?;
    }
    Ok(())
}

pub(super) fn charge_nodes(nodes: &mut u64, additional: u64) -> Result<(), SafetyError> {
    let total = nodes.checked_add(additional).unwrap_or(u64::MAX);
    if total > MAX_MODEL_NODES {
        return Err(SafetyError::limit(
            "docx-model",
            "DOCX model nodes",
            total,
            MAX_MODEL_NODES,
        ));
    }
    *nodes = total;
    Ok(())
}

pub(super) fn count_node<T>(nodes: &[T]) -> Result<(), SafetyError> {
    if nodes.len() as u64 >= MAX_MODEL_NODES {
        Err(SafetyError::limit(
            "docx-model",
            "DOCX model nodes",
            nodes.len() as u64 + 1,
            MAX_MODEL_NODES,
        ))
    } else {
        Ok(())
    }
}

pub(super) fn note_tracked_changes(
    warnings: &mut Warnings,
    part: &str,
    name: &str,
) -> Result<(), SafetyError> {
    if matches!(local_name(name), "bdo" | "dir") {
        return warnings.unsupported(
            part,
            "bidirectional override",
            DiagnosticAction::Normalized,
            FidelityImpact::Minor,
            "A bidirectional override or embedding (w:bdo, w:dir) was ignored; its text was kept.",
            DocxReason::BidiOverride.reason(),
        );
    }
    if matches!(local_name(name), "ins" | "moveTo" | "del" | "moveFrom") {
        warnings.unsupported(
            part,
            "tracked changes",
            DiagnosticAction::Normalized,
            FidelityImpact::Minor,
            "Tracked changes are shown as accepted: insertions and moves are kept, and deletions and moved-from text are omitted.",
            DocxReason::TrackedChanges.reason(),
        )?;
    }
    Ok(())
}

pub(super) fn warn_empty_element(
    warnings: &mut Warnings,
    part: &str,
    name: &str,
) -> Result<(), SafetyError> {
    if matches!(
        local_name(name),
        "p" | "r" | "hyperlink" | "oMath" | "oMathPara"
    ) || is_transparent(name)
    {
        return note_tracked_changes(warnings, part, name);
    }
    warn_unsupported_element(warnings, part, name)
}

pub(super) fn warn_unsupported_element(
    warnings: &mut Warnings,
    part: &str,
    name: &str,
) -> Result<(), SafetyError> {
    if is_content_free_marker(name) {
        return Ok(());
    }
    if matches!(local_name(name), "del" | "moveFrom") {
        return note_tracked_changes(warnings, part, name);
    }
    let construct = local_name(name);
    warnings.unsupported(
        part,
        construct,
        DiagnosticAction::Omitted,
        FidelityImpact::PartialContent,
        "This OOXML construct is outside Iqleb's declared semantic DOCX subset and was omitted.",
        DocxReason::ElementUnsupported
            .reason()
            .with("element", construct),
    )
}
