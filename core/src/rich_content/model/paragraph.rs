#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    pub style: ParagraphStyle,
    pub runs: Vec<Run>,
    pub list: Option<ListItem>,
    pub continues_item: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub level: u8,
    pub number: Option<u32>,
    pub marker: String,
}

pub(crate) const TIGHT_PARAGRAPH_STYLE: &str = "Iqleb tight";
pub(crate) const CODE_BLOCK_STYLE: &str = "Iqleb code";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParagraphStyle {
    pub name: Option<String>,
    pub heading: Option<HeadingLevel>,
    pub alignment: ParagraphAlignment,
    pub direction: TextDirection,
}

impl ParagraphStyle {
    pub(crate) fn code_block_language(&self) -> Option<&str> {
        let rest = self.name.as_deref()?.strip_prefix(CODE_BLOCK_STYLE)?;
        match rest.strip_prefix(' ') {
            Some(language) => Some(language),
            None if rest.is_empty() => Some(""),
            None => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadingLevel {
    Level1,
    Level2,
    Level3,
    Level4,
    Level5,
    Level6,
}

impl HeadingLevel {
    pub(crate) fn number(self) -> u8 {
        self as u8 + 1
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParagraphAlignment {
    #[default]
    Start,
    Center,
    End,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDirection {
    #[default]
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: TextStyle,
    pub link: Option<Link>,
    pub image: Option<InlineImage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImage {
    pub alt_text: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextStyle {
    pub name: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub font_family: Option<String>,
    pub font_size_half_points: Option<u16>,
    pub color: Option<RgbColor>,
    pub direction: Option<TextDirection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RgbColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub title: Option<String>,
}
