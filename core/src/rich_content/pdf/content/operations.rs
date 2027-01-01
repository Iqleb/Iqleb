use super::matrix::image_bounds;
use super::*;

#[derive(Default)]
pub(in crate::rich_content::pdf) struct Operations {
    pub(in crate::rich_content::pdf) text: Vec<TextItem>,
    pub(in crate::rich_content::pdf) images: Vec<ImageUse>,
    pub(in crate::rich_content::pdf) fonts: BTreeSet<String>,
    pub(super) run_end: Option<f64>,
    pub(super) run_tail: f64,
    pub(super) run_y: f64,
    pub(super) run_size: f64,
    pub(super) repositioned: bool,
    pub(super) suppressed: bool,
    pub(in crate::rich_content::pdf) hidden: u64,
    pub(in crate::rich_content::pdf) unresolved: u64,
    pub(in crate::rich_content::pdf) outside_text: u64,
    pub(in crate::rich_content::pdf) invisible: u64,
    pub(in crate::rich_content::pdf) vector_paints: u64,
    pub(super) keep_invisible: bool,
    pub(super) positioned: bool,
    pub(super) mcid: Option<u32>,
    pub(super) fill: Fill,
    pub(super) extent_budget: usize,
    pub(in crate::rich_content::pdf) paths: Paths,
    pub(in crate::rich_content::pdf) drawn: Drawn,
}

impl Operations {
    pub(super) fn omit_invisible(&mut self, text: &str) {
        if !text.is_empty() && !self.suppressed {
            self.invisible += 1;
        }
    }
}

#[derive(Clone)]
pub(in crate::rich_content::pdf) struct TextItem {
    pub(in crate::rich_content::pdf) text: String,
    pub(in crate::rich_content::pdf) x_emu: i64,
    pub(in crate::rich_content::pdf) y_emu: i64,
    pub(in crate::rich_content::pdf) width_emu: i64,
    pub(in crate::rich_content::pdf) height_emu: i64,
    pub(in crate::rich_content::pdf) faces: Vec<FaceSpan>,
    pub(in crate::rich_content::pdf) extents: Vec<Extent>,
    pub(in crate::rich_content::pdf) links: Vec<LinkSpan>,
    pub(in crate::rich_content::pdf) mcid: Option<u32>,
}

#[derive(Clone)]
pub(in crate::rich_content::pdf) struct Extent {
    pub(in crate::rich_content::pdf) bytes: usize,
    pub(in crate::rich_content::pdf) from_emu: i64,
    pub(in crate::rich_content::pdf) to_emu: i64,
}

#[derive(Clone)]
pub(in crate::rich_content::pdf) struct LinkSpan {
    pub(in crate::rich_content::pdf) start: usize,
    pub(in crate::rich_content::pdf) end: usize,
    pub(in crate::rich_content::pdf) link: Link,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::rich_content::pdf) struct Face {
    pub(in crate::rich_content::pdf) family: Option<Rc<str>>,
    pub(in crate::rich_content::pdf) bold: bool,
    pub(in crate::rich_content::pdf) italic: bool,
    pub(in crate::rich_content::pdf) color: Option<RgbColor>,
}

#[derive(Clone)]
pub(in crate::rich_content::pdf) struct FaceSpan {
    pub(in crate::rich_content::pdf) bytes: usize,
    pub(in crate::rich_content::pdf) face: Face,
}

#[derive(Clone, Copy)]
pub(super) struct TextSpacing {
    pub(super) character: f64,
    pub(super) word: f64,
    pub(super) scale: f64,
    pub(super) leading: f64,
}

impl Default for TextSpacing {
    fn default() -> Self {
        Self {
            character: 0.0,
            word: 0.0,
            scale: 1.0,
            leading: 0.0,
        }
    }
}

impl TextSpacing {
    pub(super) fn advance_em(self, advance: Advance, text: &str, font_size: f64) -> f64 {
        let glyph_em = advance.glyph_em;
        let words = match advance.code_len {
            1 => text.chars().filter(|&code| code == ' ').count() as f64,
            _ => 0.0,
        };
        let codes = if advance.utf8 {
            text.chars()
                .filter(|&code| (code as u32 & 0xC0) != 0x80)
                .count()
        } else {
            text.chars().count() / advance.code_len
        };
        let added = self.character * codes as f64 + self.word * words;
        let added_em = if font_size == 0.0 {
            0.0
        } else {
            added * 1_000.0 / font_size
        };
        (glyph_em + added_em) * self.scale
    }

    pub(super) fn tail_em(self, font_size: f64) -> f64 {
        self.character.max(0.0) * 1_000.0 / font_size * self.scale
    }
}

#[derive(Clone, Copy)]
pub(super) struct TextPlacement<'a> {
    pub(super) ctm: [f64; 6],
    pub(super) skewed: bool,
    pub(super) scale_x: f64,
    pub(super) scale_y: f64,
    pub(super) font_size: f64,
    pub(super) advance_em: f64,
    pub(super) tail_em: f64,
    pub(super) face: Option<&'a Face>,
}

#[derive(Clone)]
pub(in crate::rich_content::pdf) struct ImageUse {
    pub(in crate::rich_content::pdf) source: ImageSource,
    pub(in crate::rich_content::pdf) bounds: Option<CanvasRect>,
    pub(in crate::rich_content::pdf) flip_horizontal: bool,
    pub(in crate::rich_content::pdf) flip_vertical: bool,
}

impl ImageUse {
    pub(super) fn new(source: ImageSource, matrix: Option<[f64; 6]>, canvas: CanvasSize) -> Self {
        let bounds = matrix.and_then(|matrix| image_bounds(matrix, canvas).ok());
        let flipped = |index: usize| bounds.is_some() && matrix.is_some_and(|m| m[index] < 0.0);
        Self {
            source,
            bounds,
            flip_horizontal: flipped(0),
            flip_vertical: flipped(3),
        }
    }
}

#[derive(Clone)]
pub(in crate::rich_content::pdf) enum ImageSource {
    XObject(String),
    FormXObject {
        id: ObjectId,
        form: String,
    },
    InlineJpeg {
        width: i64,
        height: i64,
        bytes: Vec<u8>,
    },
    InlineOther,
    InlineDecoded,
    InlineUnreadable,
}

#[derive(Clone)]
pub(in crate::rich_content::pdf) enum Token {
    Number(f64),
    Name(String),
    Text(String, bool),
    Array(Vec<Token>),
    Properties(Option<u32>, Option<char>),
    Operator(String),
}

pub(super) struct FormScope<'a> {
    pub(super) objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    pub(super) canvas: CanvasSize,
    pub(super) page: u32,
    pub(super) page_resources: Option<&'a [u8]>,
    pub(super) resources: Option<&'a [u8]>,
    pub(super) form: String,
    pub(super) depth: usize,
    pub(super) tokens: usize,
    pub(super) font_cache: Rc<FontCache>,
    pub(super) xobject_names: Rc<XObjectNames>,
    pub(super) named_spaces: Rc<NamedSpaces>,
}
