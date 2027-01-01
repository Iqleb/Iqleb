mod bytes;
mod collection;
mod eot;
mod error;
mod format;
mod glyf;
mod hmtx;
mod inspect;
mod limits;
mod names;
mod notes;
mod sfnt;
mod woff;
mod woff2;

unstable_use!(collection::{read_collection, read_member, Collection});
unstable_use!(eot::read_eot);
unstable_use!(error::{FontError, Refusal});
pub use inspect::{FontInspection, FontMemberInfo, FontTableInfo};
unstable_use!(inspect::{inspect_font, MAX_MEMBER_FONTS});
unstable_use!(limits::{FontLimits, MAX_TABLES});
unstable_use!(notes::FontNote);
unstable_use!(sfnt::{Font, Table, Wrapper});
pub(crate) use format::holds_single_font;
unstable_use!(format::{
    detect, dropped_notes, member_count, read_font, write_font, FontFormat,
});
