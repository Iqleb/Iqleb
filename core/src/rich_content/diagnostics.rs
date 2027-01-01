// Rich content conversion diagnostics.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use super::reasons::TextReason;
use crate::note::construct_name;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub enum DiagnosticCode {
    UnsupportedContent,
    ExternalResource,
    MissingBackend,
    UnsafeContent,
    FidelityLoss,
}

impl DiagnosticCode {
    pub fn as_str(&self) -> &str {
        match self {
            Self::UnsupportedContent => "unsupported-content",
            Self::ExternalResource => "external-resource",
            Self::MissingBackend => "missing-backend",
            Self::UnsafeContent => "unsafe-content",
            Self::FidelityLoss => "fidelity-loss",
        }
    }
}

pub(crate) fn loss_kinds(diagnostics: &[Diagnostic]) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    for diagnostic in diagnostics {
        let kind = match diagnostic.code {
            DiagnosticCode::FidelityLoss => "fidelity-loss",
            DiagnosticCode::UnsupportedContent => "unsupported-content",
            _ => continue,
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticValidationError {
    WarningCannotRefuse,
    ErrorMustRefuse,
    RefusalActionAndImpactMustMatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub enum DiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub enum DiagnosticAction {
    Normalized,
    Omitted,
    Substituted,
    Flattened,
    Rasterized,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub enum FidelityImpact {
    None,
    Minor,
    PartialContent,
    NonEditableFallback,
    Refused,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct DiagnosticLocation {
    pub package_part: Option<String>,
    pub page: Option<u32>,
    pub slide: Option<u32>,
    pub object: Option<String>,
}

static EMIT_REASONS: AtomicBool = AtomicBool::new(false);

pub fn emit_diagnostic_reasons() {
    EMIT_REASONS.store(true, Ordering::Relaxed);
}

fn hide_reason(_: &Option<DiagnosticReason>) -> bool {
    !EMIT_REASONS.load(Ordering::Relaxed)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum ReasonParam {
    Number(u64),
    Text(String),
}

impl From<u64> for ReasonParam {
    fn from(value: u64) -> Self {
        Self::Number(value)
    }
}

impl From<u32> for ReasonParam {
    fn from(value: u32) -> Self {
        Self::Number(value.into())
    }
}

impl From<usize> for ReasonParam {
    fn from(value: usize) -> Self {
        Self::Number(value as u64)
    }
}

impl From<&str> for ReasonParam {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for ReasonParam {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct DiagnosticReason {
    pub id: String,
    pub params: BTreeMap<String, ReasonParam>,
}

impl DiagnosticReason {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            params: BTreeMap::new(),
        }
    }

    pub fn with(mut self, name: &str, value: impl Into<ReasonParam>) -> Self {
        self.params.insert(name.to_owned(), value.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub severity: DiagnosticSeverity,
    pub location: DiagnosticLocation,
    pub construct: String,
    pub action: DiagnosticAction,
    pub fidelity_impact: FidelityImpact,
    pub message: String,
    #[serde(skip_serializing_if = "hide_reason")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub reason: Option<DiagnosticReason>,
}

impl Diagnostic {
    pub fn unsupported(
        location: DiagnosticLocation,
        construct: impl Into<String>,
        action: DiagnosticAction,
        fidelity_impact: FidelityImpact,
        message: impl Into<String>,
    ) -> Result<Self, DiagnosticValidationError> {
        let diagnostic = Self {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location,
            construct: construct.into(),
            action,
            fidelity_impact,
            message: message.into(),
            reason: None,
        };
        diagnostic.validate()?;
        Ok(diagnostic)
    }

    pub fn content_left_out(construct: &str, count: u64) -> Self {
        let construct = construct_name(construct);
        Self {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            message: format!("Content that Iqleb does not read was left out: {count}."),
            reason: Some(
                TextReason::ContentLeftOut
                    .reason()
                    .with("name", construct.as_str())
                    .with("count", count),
            ),
            construct,
            action: DiagnosticAction::Omitted,
            fidelity_impact: FidelityImpact::PartialContent,
        }
    }

    pub fn with_reason(mut self, reason: DiagnosticReason) -> Self {
        self.reason = Some(reason);
        self
    }

    pub fn refusal(
        code: DiagnosticCode,
        location: DiagnosticLocation,
        construct: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            severity: DiagnosticSeverity::Error,
            location,
            construct: construct.into(),
            action: DiagnosticAction::Refused,
            fidelity_impact: FidelityImpact::Refused,
            message: message.into(),
            reason: None,
        }
    }

    pub fn validate(&self) -> Result<(), DiagnosticValidationError> {
        let refusal_action = self.action == DiagnosticAction::Refused;
        let refusal_impact = self.fidelity_impact == FidelityImpact::Refused;
        if refusal_action != refusal_impact {
            return Err(DiagnosticValidationError::RefusalActionAndImpactMustMatch);
        }
        match (self.severity, refusal_action) {
            (DiagnosticSeverity::Warning, true) => {
                Err(DiagnosticValidationError::WarningCannotRefuse)
            }
            (DiagnosticSeverity::Error, false) => Err(DiagnosticValidationError::ErrorMustRefuse),
            _ => Ok(()),
        }
    }
}

pub(crate) enum DroppedPosition {
    Unlocated,
    Line { line: usize, column: usize },
    ThisPage,
    Pages { pages: u64, page: u32 },
}

impl DroppedPosition {
    fn text(&self) -> String {
        match self {
            Self::Unlocated => String::new(),
            Self::Line { line, column } => {
                format!("; the first is at line {line}, column {column}")
            }
            Self::ThisPage => " from the text of this page".to_owned(),
            Self::Pages { pages, page } => {
                format!(" from the text of {pages} pages, the first on page {page}")
            }
        }
    }
}

pub(crate) struct DroppedCharacter {
    pub character: char,
    pub count: usize,
    pub first_offset: usize,
}

impl DroppedCharacter {
    pub fn construct(&self) -> String {
        format!("control character U+{:04X}", self.character as u32)
    }

    pub fn reason(&self, position: &DroppedPosition) -> DiagnosticReason {
        let carriage_return = self.character == '\r';
        let id = match (carriage_return, position) {
            (false, DroppedPosition::Unlocated) => TextReason::ControlRemoved,
            (false, DroppedPosition::Line { .. }) => TextReason::ControlRemovedAtLine,
            (false, DroppedPosition::ThisPage) => TextReason::ControlRemovedOnPage,
            (false, DroppedPosition::Pages { .. }) => TextReason::ControlRemovedOnPages,
            (true, DroppedPosition::Unlocated) => TextReason::CarriageReturnReplaced,
            (true, DroppedPosition::Line { .. }) => TextReason::CarriageReturnReplacedAtLine,
            (true, DroppedPosition::ThisPage) => TextReason::CarriageReturnReplacedOnPage,
            (true, DroppedPosition::Pages { .. }) => TextReason::CarriageReturnReplacedOnPages,
        };
        let reason = id
            .reason()
            .with("codePoint", format!("U+{:04X}", self.character as u32))
            .with("count", self.count);
        match position {
            DroppedPosition::Line { line, column } => {
                reason.with("line", *line).with("column", *column)
            }
            DroppedPosition::Pages { pages, page } => {
                reason.with("pages", *pages).with("page", *page)
            }
            DroppedPosition::Unlocated | DroppedPosition::ThisPage => reason,
        }
    }

    pub fn action(&self) -> DiagnosticAction {
        if self.character == '\r' {
            DiagnosticAction::Normalized
        } else {
            DiagnosticAction::Omitted
        }
    }

    pub fn fidelity_impact(&self) -> FidelityImpact {
        if self.character == '\r' {
            FidelityImpact::Minor
        } else {
            FidelityImpact::PartialContent
        }
    }

    pub fn message(&self, position: &DroppedPosition) -> String {
        let position = position.text();
        let (noun, verb) = if self.count == 1 {
            ("occurrence", "was")
        } else {
            ("occurrences", "were")
        };
        let outcome = if self.character == '\r' {
            "replaced with a line break"
        } else {
            "removed because XML 1.0 cannot carry it"
        };
        format!(
            "{} {noun} of U+{:04X} {verb} {outcome}{position}.",
            self.count, self.character as u32,
        )
    }
}

pub(crate) fn is_xml_character(character: char) -> bool {
    matches!(
        character as u32,
        0x9 | 0xa | 0xd | 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff
    )
}

pub(crate) fn drop_xml_invalid(text: &str) -> (Cow<'_, str>, Vec<DroppedCharacter>) {
    let Some(first) = text.find(|character| !is_xml_character(character)) else {
        return (Cow::Borrowed(text), Vec::new());
    };
    let mut dropped = BTreeMap::<char, (usize, usize)>::new();
    let mut cleaned = String::with_capacity(text.len().min(MAX_PREALLOCATED_BYTES));
    cleaned.push_str(&text[..first]);
    for (offset, character) in text[first..].char_indices() {
        if is_xml_character(character) {
            cleaned.push(character);
        } else {
            dropped.entry(character).or_insert((0, first + offset)).0 += 1;
        }
    }
    let dropped = dropped
        .into_iter()
        .map(|(character, (count, first_offset))| DroppedCharacter {
            character,
            count,
            first_offset,
        })
        .collect();
    (Cow::Owned(cleaned), dropped)
}

pub(crate) fn normalize_carriage_returns(text: &str) -> (Cow<'_, str>, Option<DroppedCharacter>) {
    let Some(first_offset) = text.find('\r') else {
        return (Cow::Borrowed(text), None);
    };
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let dropped = DroppedCharacter {
        character: '\r',
        count: text.matches('\r').count(),
        first_offset,
    };
    (Cow::Owned(normalized), Some(dropped))
}
