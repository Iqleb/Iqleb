use super::*;

pub(in crate::rich_content::pdf) mod entry_cache;
mod object_streams;
mod resolve;
mod scan;
mod values;
mod xref_streams;

pub(super) use self::entry_cache::{EntryCacheScope, PairState};
pub(super) use self::object_streams::{
    decode_object_streams, join_object_streams, reject_unresolvable_decode_parameters, ObjectStream,
};
pub(super) use self::resolve::{numbers_in_array, resolved_box};
pub(super) use self::scan::scan_objects;
pub(super) use self::values::{
    dictionary_after, dictionary_entry, dictionary_entry_span, dictionary_has_key,
    dictionary_integer, dictionary_key_span, dictionary_value, direct_references_in_array_after,
    first_reference, integer_value, object_ref_after, references_in_array,
};
pub(super) use self::xref_streams::check_xref_streams;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ObjectId {
    pub(super) number: u32,
    pub(super) generation: u16,
}

pub(super) struct RawObject<'a> {
    pub(super) dict: &'a [u8],
    pub(super) kind: Option<&'a [u8]>,
    pub(super) stream: Option<&'a [u8]>,
    pub(super) position: usize,
}

pub(super) type PageAttributes<'a> = [Option<&'a [u8]>; 4];

pub(super) struct PdfAssembly<'objects, 'control> {
    pub(super) objects: &'objects BTreeMap<ObjectId, RawObject<'objects>>,
    pub(super) budget: PdfBudget<'control>,
    pub(super) content_streams: BTreeMap<ObjectId, Rc<Vec<u8>>>,
    pub(super) content_stream_bytes: usize,
    pub(super) page: u32,
    pub(super) annotation_arrays: BTreeMap<ObjectId, Rc<Vec<ObjectId>>>,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) media_bytes: u64,
    pub(super) omitted_images: BTreeMap<MediaId, ImageOmission>,
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) control: &'control WorkControl,
    pub(super) inline_omitted: InlineTally,
    pub(super) inline_decoded: InlineTally,
    pub(super) inline_unreadable: InlineTally,
    pub(super) optional: OptionalContent<'objects>,
    pub(super) layers_hidden: InlineTally,
    pub(super) layers_unresolved: InlineTally,
    pub(super) invisible_text: InlineTally,
    pub(super) invisible_pages: u64,
    pub(super) kept_invisible_text: InlineTally,
    pub(super) kept_invisible_pages: u64,
    pub(super) page_warnings: BTreeMap<String, PageTally>,
    pub(super) outside: OutsideTally,
    pub(super) validated_parents: BTreeSet<ObjectId>,
    pub(super) font_entries: Rc<FontEntryCache>,
    pub(super) xobject_names: Rc<XObjectNames>,
    pub(super) named_spaces: Rc<NamedSpaces>,
    pub(super) vector_paints: Vec<(u32, u64)>,
    pub(super) drawn_pages: Vec<u32>,
    pub(super) ruled_table_pages: Vec<u32>,
    pub(super) positioned: bool,
    pub(super) page_links: Vec<PageLink>,
    pub(super) link_extents: bool,
}

#[derive(Default)]
pub(super) struct InlineScan {
    pub(super) end: Option<usize>,
    pub(super) terminator: [Option<(usize, Option<usize>)>; 2],
}

#[derive(Default)]
pub(super) struct InlineTally {
    pub(super) first_page: u32,
    pub(super) count: u64,
}

impl InlineTally {
    pub(super) fn add(&mut self, page: u32) {
        self.add_many(page, 1);
    }

    pub(super) fn add_many(&mut self, page: u32, count: u64) {
        if count == 0 {
            return;
        }
        if self.count == 0 {
            self.first_page = page;
        }
        self.count += count;
    }
}
