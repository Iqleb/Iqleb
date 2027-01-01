use super::*;

mod diagnostics;
mod omission;
mod page;
mod page_warning;
mod scans;
mod tally;

pub(super) use self::diagnostics::{diagnostic, push_diagnostic, warn};
pub(super) use self::omission::ImageOmission;
use self::page::collapse_page_warnings;
pub(super) use self::page::{refresh_page_summaries, warn_page};
pub(super) use self::page_warning::PageWarning;
pub(super) use self::scans::{
    warn_inline_images, warn_invisible_text, warn_optional_content, warn_outside_page,
};
pub(super) use self::tally::{OutsideTally, PageTally};

pub(super) const MAX_DIAGNOSTICS: usize = 1_024;
