use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use super::{expansion_ceiling, PdfLimits, SafetyCode, SafetyError, WorkControl, MIB};

const PDF_HEADER_SEARCH_BYTES: usize = 1024;
const PDF_TRAILER_SEARCH_BYTES: usize = MIB as usize;
const CHECK_INTERVAL_BYTES: usize = 64 * 1024;

mod action;
mod budget;
mod preflight;
mod reference;
#[cfg(test)]
mod tests;

pub(crate) use self::action::PdfActionKind;
pub(crate) use self::budget::{BudgetState, PdfBudget};
pub(crate) use self::preflight::preflight_pdf;
pub(crate) use self::reference::{PdfCacheGuard, PdfObjectRef, PdfReferenceGuard, PdfRetainGuard};
