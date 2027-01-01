mod agreement;
mod batch_rows;
mod chunk_extent;
mod column_charge;
mod delta;
mod footer;
mod idl;
mod levels;
mod list_elements;
mod list_rows;
mod page_charge;
mod page_header;
mod page_integrity;
mod pages;
mod protocol;
mod recovered;
mod row_groups;
mod schema_depth;
mod tolerated;

pub(crate) use agreement::check_chunk_agreement;
pub(crate) use chunk_extent::walked_extents;
pub(crate) use footer::{check_footer_metadata, walk_accepts_bytes};
pub(crate) use pages::check_page_headers;
#[cfg(feature = "fuzzing")]
pub use pages::fuzz_walk_page_header;
pub(crate) use recovered::recovered;
pub(crate) use row_groups::decode_oversized_footer;
pub(crate) use tolerated::decode_tolerated_footer;

#[cfg(test)]
mod tests;
