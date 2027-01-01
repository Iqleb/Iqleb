use super::*;

mod attachments;
mod encryption;
mod page_attrs;
mod page_tree;
mod trailer;

pub(super) use self::attachments::warn_attachments;
use self::attachments::{action_kind, attachment_slot, embedded_attachment};
use self::encryption::DictionaryFrame;
pub(super) use self::encryption::{
    reject_encrypted_xref_streams, reject_encrypted_xref_streams_and_actions,
    reject_trailer_encryption,
};
#[cfg(test)]
pub(super) use self::page_attrs::CATEGORY_BUILDS;
pub(super) use self::page_attrs::{
    decoded_name, page_geometry, page_resources, resource_category, unescaped_name,
    validate_page_parent, CategoryCache, XObjectNames,
};
use self::page_tree::page_node_kind;
pub(super) use self::page_tree::page_order_from_tree;
pub(super) use self::trailer::{find_catalog, trailer_entry};

const INHERITABLE_PAGE_KEYS: [&[u8]; 4] = [b"/CropBox", b"/MediaBox", b"/Rotate", b"/Resources"];

const MAX_TRAILER_HOPS: usize = 64;

const MAX_XREF_SUBSECTIONS: usize = 4096;
const STARTXREF_TAIL: usize = 1024;
