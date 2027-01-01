use super::*;

const MEDIUM_STYLE_2_ACCENT_1: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";
const DEFAULT_BORDER_EMU: i64 = 12_700;
const HEADER_BORDER_EMU: i64 = 38_100;
pub(super) const MAX_TABLE_STYLES: usize = 256;
pub(super) const MAX_TABLE_STYLE_NODES: u64 = 2_000;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Edge {
    #[default]
    Unset,
    Clear,
    Line(ShapeStroke),
}

impl Edge {
    pub(super) fn of_line(colors: &Colors, line: &Node) -> Self {
        if line.child("noFill").is_some() {
            return Self::Clear;
        }
        let Some(color) = line.child("solidFill").and_then(|fill| colors.color(fill)) else {
            return Self::Unset;
        };
        let width = line.int("w").map_or(DEFAULT_BORDER_EMU, |width| {
            width.clamp(0, MAX_TABLE_BORDER_EMU)
        });
        Self::Line(ShapeStroke {
            color: Some(color),
            width_emu: Some(width),
        })
    }

    fn of_side(colors: &Colors, side: &Node) -> Self {
        if let Some(line) = side.child("ln") {
            return Self::of_line(colors, line);
        }
        let Some(reference) = side.child("lnRef") else {
            return Self::Unset;
        };
        match (reference.int("idx").unwrap_or(0), colors.color(reference)) {
            (0, _) => Self::Clear,
            (_, Some(color)) => Self::Line(ShapeStroke {
                color: Some(color),
                width_emu: Some(DEFAULT_BORDER_EMU),
            }),
            _ => Self::Unset,
        }
    }

    pub(super) fn shared(self, other: Self) -> Self {
        match (self, other) {
            (Self::Line(a), Self::Line(b)) => {
                if b.width_emu > a.width_emu {
                    Self::Line(b)
                } else {
                    Self::Line(a)
                }
            }
            (Self::Line(line), _) | (_, Self::Line(line)) => Self::Line(line),
            (Self::Clear, _) | (_, Self::Clear) => Self::Clear,
            _ => Self::Unset,
        }
    }

    pub(super) fn stroke(self) -> Option<ShapeStroke> {
        match self {
            Self::Line(stroke) => Some(stroke),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Sides {
    top: Edge,
    right: Edge,
    bottom: Edge,
    left: Edge,
    inside_h: Edge,
    inside_v: Edge,
}

#[derive(Clone, Copy, Default)]
struct Part {
    fill: Option<RgbColor>,
    bold: Option<bool>,
    italic: Option<bool>,
    color: Option<RgbColor>,
    sides: Sides,
}

pub(super) enum Style<'a> {
    Defined(&'a Node),
    MediumStyle2,
}

#[derive(Default)]
pub(super) struct Resolved {
    pub(super) fill: Option<RgbColor>,
    pub(super) run: RunProps,
    pub(super) edges: [Edge; 4],
}

impl<'a> Style<'a> {
    pub(super) fn of(scope: &'a Scope, id: Option<&str>) -> Option<Self> {
        let id = id?;
        match scope.table_styles.get(id) {
            Some(style) => Some(Self::Defined(style)),
            None if id == MEDIUM_STYLE_2_ACCENT_1 => Some(Self::MediumStyle2),
            None => None,
        }
    }

    fn part(&self, colors: &Colors, name: &str) -> Part {
        match self {
            Self::Defined(style) => defined_part(colors, style, name),
            Self::MediumStyle2 => medium_style_2_part(colors, name),
        }
    }

    pub(super) fn resolve(
        &self,
        colors: &Colors,
        look: &Look,
        position: (usize, usize),
        size: (usize, usize),
    ) -> Resolved {
        let (row, column) = position;
        let (rows, columns) = size;
        let mut resolved = Resolved::default();
        for name in look.parts(row, rows, column, columns) {
            let part = self.part(colors, name);
            let whole = name == "wholeTbl";
            let pick = |at_edge: bool, outer: Edge, inside: Edge| match (whole, at_edge, outer) {
                (true, true, _) => outer,
                (true, false, _) => inside,
                (false, _, Edge::Unset) if !at_edge => inside,
                (false, _, _) => outer,
            };
            let sides = part.sides;
            let edges = [
                pick(row == 0, sides.top, sides.inside_h),
                pick(column + 1 == columns, sides.right, sides.inside_v),
                pick(row + 1 == rows, sides.bottom, sides.inside_h),
                pick(column == 0, sides.left, sides.inside_v),
            ];
            for (slot, edge) in resolved.edges.iter_mut().zip(edges) {
                if edge != Edge::Unset {
                    *slot = edge;
                }
            }
            resolved.fill = part.fill.or(resolved.fill);
            resolved.run.bold = part.bold.or(resolved.run.bold);
            resolved.run.italic = part.italic.or(resolved.run.italic);
            resolved.run.color = part.color.or(resolved.run.color);
        }
        resolved
    }
}

fn on_off(node: &Node, name: &str) -> Option<bool> {
    node.attr(name)
        .filter(|value| *value != "def")
        .and(node.flag(name))
}

fn defined_part(colors: &Colors, style: &Node, name: &str) -> Part {
    let Some(part) = style.child(name) else {
        return Part::default();
    };
    let text = part.child("tcTxStyle");
    let cell = part.child("tcStyle");
    let borders = cell.and_then(|cell| cell.child("tcBdr"));
    let side = |name: &str| {
        borders
            .and_then(|borders| borders.child(name))
            .map_or(Edge::Unset, |side| Edge::of_side(colors, side))
    };
    Part {
        fill: cell
            .and_then(|cell| cell.path(&["fill", "solidFill"]))
            .and_then(|fill| colors.color(fill)),
        bold: text.and_then(|text| on_off(text, "b")),
        italic: text.and_then(|text| on_off(text, "i")),
        color: text.and_then(|text| colors.color(text)),
        sides: Sides {
            top: side("top"),
            right: side("right"),
            bottom: side("bottom"),
            left: side("left"),
            inside_h: side("insideH"),
            inside_v: side("insideV"),
        },
    }
}

fn medium_style_2_part(colors: &Colors, name: &str) -> Part {
    let accent = colors.accent("accent1");
    let light = colors.accent("lt1");
    let tint = |share: u32| {
        accent.map(|accent| RgbColor {
            red: tint_channel(accent.red, share),
            green: tint_channel(accent.green, share),
            blue: tint_channel(accent.blue, share),
        })
    };
    let line = |width: i64| {
        light.map_or(Edge::Unset, |color| {
            Edge::Line(ShapeStroke {
                color: Some(color),
                width_emu: Some(width),
            })
        })
    };
    let emphasis = Part {
        fill: accent,
        bold: Some(true),
        color: light,
        ..Part::default()
    };
    match name {
        "wholeTbl" => Part {
            fill: tint(20),
            color: colors.accent("dk1"),
            sides: Sides {
                top: line(DEFAULT_BORDER_EMU),
                right: line(DEFAULT_BORDER_EMU),
                bottom: line(DEFAULT_BORDER_EMU),
                left: line(DEFAULT_BORDER_EMU),
                inside_h: line(DEFAULT_BORDER_EMU),
                inside_v: line(DEFAULT_BORDER_EMU),
            },
            ..Part::default()
        },
        "band1H" | "band1V" => Part {
            fill: tint(40),
            ..Part::default()
        },
        "firstRow" => Part {
            sides: Sides {
                bottom: line(HEADER_BORDER_EMU),
                ..Sides::default()
            },
            ..emphasis
        },
        "lastRow" => Part {
            sides: Sides {
                top: line(HEADER_BORDER_EMU),
                ..Sides::default()
            },
            ..emphasis
        },
        "firstCol" | "lastCol" => emphasis,
        _ => Part::default(),
    }
}

fn tint_channel(channel: u8, share: u32) -> u8 {
    ((u32::from(channel) * share + 255 * (100 - share) + 50) / 100) as u8
}
