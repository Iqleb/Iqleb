use super::*;

mod decode;
mod decoder;
mod face;
mod undecoded;
mod widths;

pub(super) use self::undecoded::reject_undecoded_fonts;
use self::undecoded::{
    base_font, descendant_font, has_custom_encoding, no_encoding_message, resolve_encoding,
    symbolic_family, undecoded_error, undecoded_font,
};
pub(super) use self::widths::{Advance, FontWidths};

const MAX_FONT_WIDTHS: usize = 1_024;
const MAX_COMPOSITE_WIDTHS: usize = 16_384;

type CompositeSpans = (f64, Rc<Vec<(u16, u16, f64)>>);

type FontEntries = Rc<BTreeMap<String, (usize, usize)>>;
pub(super) type FontEntryCache = CategoryCache<BTreeMap<String, (usize, usize)>>;

#[derive(Default)]
pub(super) struct FontCache {
    entries: Rc<FontEntryCache>,
    maps: std::cell::RefCell<BTreeMap<(ObjectId, usize), Rc<ToUnicode>>>,
    widths: std::cell::RefCell<BTreeMap<usize, CompositeSpans>>,
}

impl FontCache {
    pub(super) fn new(entries: Rc<FontEntryCache>) -> Self {
        Self {
            entries,
            ..Self::default()
        }
    }

    pub(super) fn entries(&self) -> &FontEntryCache {
        &self.entries
    }
}

pub(super) struct FontDecoder<'a, 'b> {
    shared_cache: Rc<FontCache>,
    fonts: Option<&'a [u8]>,
    objects: &'a BTreeMap<ObjectId, RawObject<'b>>,
    budget: PdfBudget<'a>,
    entries: Option<FontEntries>,
    cache: BTreeMap<String, Result<(FontCoding, String), String>>,
    widths: BTreeMap<String, FontWidths>,
    faces: BTreeMap<String, Face>,
    coverage: BTreeMap<String, Coverage>,
}

#[derive(Default)]
struct Coverage {
    mapped: u64,
    unmapped: u64,
}

#[cfg(test)]
thread_local! {
    pub(super) static FONT_ENTRY_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn font_entries(
    fonts: &[u8],
    control: &WorkControl,
) -> Result<BTreeMap<String, (usize, usize)>, SafetyError> {
    #[cfg(test)]
    FONT_ENTRY_PARSES.set(FONT_ENTRY_PARSES.get() + 1);
    let mut entries = BTreeMap::new();
    let mut lexer = Lexer {
        bytes: fonts,
        position: 0,
    };
    if lexer.syntax_token(control)? != Some(b"<<") {
        return Ok(entries);
    }
    while let Some(name) = lexer.syntax_token(control)?.filter(|name| *name != b">>") {
        lexer.skip_whitespace_and_comments(control)?;
        let start = lexer.position;
        lexer.skip_value(control, 0)?;
        if let Some(name) = name
            .strip_prefix(b"/")
            .and_then(|name| std::str::from_utf8(name).ok())
        {
            entries
                .entry(unescaped_name(name))
                .or_insert((start, lexer.position));
        }
    }
    Ok(entries)
}
