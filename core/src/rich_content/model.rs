use std::collections::BTreeMap;

use super::diagnostics::{self, Diagnostic, DiagnosticSeverity, DiagnosticValidationError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelValidationError {
    InvalidDiagnostic(DiagnosticValidationError),
    RefusedDiagnostic {
        construct: String,
    },
    DanglingMedia {
        id: MediaId,
    },
    DanglingHeaderFooter {
        id: HeaderFooterId,
    },
    RaggedTable {
        row: usize,
        expected_cells: usize,
        actual_cells: usize,
    },
    DanglingSlideLayout {
        slide: usize,
    },
    DanglingTheme {
        master: usize,
    },
    MisalignedRunDetails {
        slide: usize,
    },
    InsetOutOfRange {
        slide: usize,
    },
    SpacingOutOfRange {
        slide: usize,
    },
    BaselineOutOfRange {
        slide: usize,
    },
    TabStopOutOfRange {
        slide: usize,
    },
    CropOutOfRange {
        slide: usize,
    },
    TableLayoutInvalid {
        slide: usize,
    },
    GradientOutOfRange {
        slide: usize,
    },
    PathOutOfRange {
        slide: usize,
    },
    BitmapOutOfRange {
        slide: usize,
    },
    UndecodableMedia {
        id: MediaId,
    },
    InvalidPageNumber {
        expected: u32,
        actual: u32,
    },
    InvalidPageCanvas {
        page: u32,
    },
    InvalidPageRotation {
        page: u32,
        rotation_degrees: u16,
    },
    DuplicatePageReadingOrder {
        page: u32,
        reading_order: u32,
    },
    InvalidPageElementBounds {
        page: u32,
        reading_order: u32,
    },
    MissingPageFallbackDiagnostic {
        page: u32,
    },
}

mod document;
mod links;
mod media;
mod paragraph;
mod presentation;
mod tables;
mod validate;

pub use self::document::*;
pub(crate) use self::links::*;
pub use self::media::*;
pub use self::paragraph::*;
pub use self::presentation::*;
pub use self::tables::*;
use self::validate::*;
