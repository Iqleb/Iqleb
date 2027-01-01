#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetSelector {
    Name(String),
    Index(usize),
    Numeric { text: String, index: usize },
    All,
}

impl std::str::FromStr for SheetSelector {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(if s.eq_ignore_ascii_case("all") {
            SheetSelector::All
        } else {
            match s.parse::<usize>() {
                Ok(i) if i.to_string() == s => SheetSelector::Index(i),
                Ok(index) => SheetSelector::Numeric {
                    text: s.to_string(),
                    index,
                },
                Err(_) => SheetSelector::Name(s.to_string()),
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetKind {
    Worksheet,
    Chart,
    Dialog,
    Macro,
}

impl SheetKind {
    pub fn holds_cells(self) -> bool {
        self == Self::Worksheet
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Worksheet => "worksheet",
            Self::Chart => "chart",
            Self::Dialog => "dialog",
            Self::Macro => "macro",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub kind: SheetKind,
    pub hidden: bool,
}
