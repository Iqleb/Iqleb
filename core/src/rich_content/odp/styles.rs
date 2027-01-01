use std::collections::BTreeMap;
use std::rc::Rc;

use super::super::symbol_fonts;
use super::super::{
    GradientFill, GradientFocus, GradientPathKind, GradientShape, GradientStop, HatchFill,
    RgbColor, Spacing, TabAlignment, TabStop, MAX_BASELINE_THOUSANDTHS, MAX_HATCH_SPACING_EMU,
    MAX_SPACING_PERCENT_THOUSANDTHS, MAX_SPACING_POINT_HUNDREDTHS, MAX_TABLE_EXTENT_EMU,
    MAX_TAB_POSITION_EMU, MAX_TAB_STOPS, MIN_HATCH_SPACING_EMU,
};
use super::tree::Node;

const MAX_PARENT_CHAIN: usize = 16;

pub(super) fn length_emu(value: &str) -> Option<i64> {
    let value = value.trim();
    let split = value.find(|character: char| character.is_ascii_alphabetic())?;
    let (number, unit) = value.split_at(split);
    let number: f64 = number.trim().parse().ok()?;
    let per_unit = match unit {
        "cm" => 360_000.0,
        "mm" => 36_000.0,
        "in" => 914_400.0,
        "pt" => 12_700.0,
        "pc" => 152_400.0,
        "px" => 9_525.0,
        _ => return None,
    };
    let emu = (number * per_unit).round();
    (emu.is_finite() && emu.abs() <= 1.0e12).then_some(emu as i64)
}

pub(super) fn color(value: &str) -> Option<RgbColor> {
    let hex = value.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |index: usize| u8::from_str_radix(hex.get(index..index + 2)?, 16).ok();
    Some(RgbColor {
        red: channel(0)?,
        green: channel(2)?,
        blue: channel(4)?,
    })
}

pub(super) fn percent(value: &str) -> Option<f64> {
    value.trim().strip_suffix('%')?.trim().parse().ok()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FontSize {
    Points(f64),
    Percent(f64),
}

#[derive(Clone, Debug, Default)]
pub(super) struct StyleProps {
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
    pub(super) strikethrough: Option<bool>,
    pub(super) font: Option<Rc<str>>,
    pub(super) asian_font: Option<Rc<str>>,
    pub(super) complex_font: Option<Rc<str>>,
    pub(super) size: Option<FontSize>,
    pub(super) color: Option<RgbColor>,
    pub(super) language: Option<Rc<str>>,
    pub(super) baseline: Option<i32>,
    pub(super) right_to_left: Option<bool>,
    pub(super) align: Option<Rc<str>>,
    pub(super) margin_left: Option<i64>,
    pub(super) indent: Option<i64>,
    pub(super) before: Option<Spacing>,
    pub(super) after: Option<Spacing>,
    pub(super) line: Option<Spacing>,
    pub(super) tabs: Option<Vec<TabStop>>,
    pub(super) fill: Option<Rc<str>>,
    pub(super) fill_color: Option<RgbColor>,
    pub(super) gradient: Option<Rc<str>>,
    pub(super) hatch: Option<Rc<str>>,
    pub(super) fill_image: Option<Rc<str>>,
    pub(super) repeat: Option<Rc<str>>,
    pub(super) tile: [Option<Rc<str>>; 6],
    pub(super) rotation_angle: Option<f64>,
    pub(super) hatch_solid: Option<bool>,
    pub(super) stroke: Option<Rc<str>>,
    pub(super) stroke_color: Option<RgbColor>,
    pub(super) stroke_width: Option<i64>,
    pub(super) anchor: Option<Rc<str>>,
    pub(super) padding: [Option<i64>; 4],
    pub(super) auto_grow: Option<bool>,
    pub(super) shrink: Option<bool>,
    pub(super) hidden: Option<bool>,
    pub(super) transition: Option<bool>,
    pub(super) column_width: Option<i64>,
    pub(super) row_height: Option<i64>,
    pub(super) list_style: Option<Rc<str>>,
    pub(super) clip: Option<[i64; 4]>,
}

macro_rules! overlay {
    ($self:ident, $other:ident, $($field:ident),+) => {
        $(if $other.$field.is_some() {
            $self.$field = $other.$field.clone();
        })+
    };
}

impl StyleProps {
    pub(super) fn merge(&mut self, other: &StyleProps) {
        if let Some(FontSize::Percent(factor)) = other.size {
            if let Some(FontSize::Points(points)) = self.size {
                self.size = Some(FontSize::Points(points * factor / 100.0));
            } else {
                self.size = other.size;
            }
        } else if other.size.is_some() {
            self.size = other.size;
        }
        overlay!(
            self,
            other,
            bold,
            italic,
            underline,
            strikethrough,
            font,
            asian_font,
            complex_font,
            color,
            language,
            baseline,
            right_to_left,
            align,
            margin_left,
            indent,
            before,
            after,
            line,
            tabs,
            fill,
            fill_color,
            gradient,
            hatch,
            fill_image,
            repeat,
            rotation_angle,
            hatch_solid,
            stroke,
            stroke_color,
            stroke_width,
            anchor,
            auto_grow,
            shrink,
            hidden,
            transition,
            column_width,
            row_height,
            list_style,
            clip
        );
        if other.tile.iter().any(Option::is_some) {
            self.tile.clone_from(&other.tile);
        }
        for (own, theirs) in self.padding.iter_mut().zip(other.padding) {
            if theirs.is_some() {
                *own = theirs;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
struct StyleDef {
    parent: Option<String>,
    props: StyleProps,
}

#[derive(Clone, Debug)]
pub(super) enum Marker {
    Bullet(String),
    Number {
        format: String,
        prefix: String,
        suffix: String,
        start: u32,
    },
}

#[derive(Clone, Debug)]
pub(super) struct ListLevel {
    pub(super) marker: Marker,
    pub(super) margin_left: Option<i64>,
    pub(super) indent: Option<i64>,
}

pub(super) type ListStyle = BTreeMap<u8, ListLevel>;

#[derive(Default)]
pub(super) struct Styles {
    named: BTreeMap<String, BTreeMap<String, StyleDef>>,
    defaults: BTreeMap<String, StyleProps>,
    fonts: BTreeMap<String, Rc<str>>,
    pub(super) gradients: BTreeMap<String, GradientFill>,
    pub(super) hatches: BTreeMap<String, HatchFill>,
    pub(super) fill_images: BTreeMap<String, String>,
    pub(super) lists: BTreeMap<String, Rc<ListStyle>>,
    pub(super) layouts: BTreeMap<String, (i64, i64)>,
}

fn flag_style(value: Option<&str>) -> Option<bool> {
    value.map(|value| value != "none")
}

fn spacing(value: &str, allow_percent: bool) -> Option<Spacing> {
    let value = value.trim();
    if allow_percent {
        if let Some(percent) = percent(value) {
            let thousandths = (percent * 1000.0).round();
            return (0.0..=f64::from(MAX_SPACING_PERCENT_THOUSANDTHS))
                .contains(&thousandths)
                .then_some(Spacing::Percent {
                    thousandths: thousandths as u32,
                });
        }
    }
    let hundredths = (length_emu(value)? as f64 / 127.0).round();
    (0.0..=f64::from(MAX_SPACING_POINT_HUNDREDTHS))
        .contains(&hundredths)
        .then_some(Spacing::Points {
            hundredths: hundredths as u32,
        })
}

fn clip(value: &str) -> Option<[i64; 4]> {
    let inner = value.trim().strip_prefix("rect(")?.strip_suffix(')')?;
    let sides: Vec<i64> = inner
        .split(|character: char| character == ',' || character.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| {
            if part == "auto" {
                Some(0)
            } else {
                length_emu(part)
            }
        })
        .collect::<Option<_>>()?;
    <[i64; 4]>::try_from(sides).ok()
}

fn baseline(value: &str) -> Option<i32> {
    let mut parts = value.split_whitespace();
    let head = parts.next()?;
    let thousandths = match head {
        "super" => 33_000.0,
        "sub" => -33_000.0,
        other => percent(other)? * 1000.0,
    };
    let limit = f64::from(MAX_BASELINE_THOUSANDTHS);
    Some(thousandths.clamp(-limit, limit) as i32)
}

fn font_size(value: &str) -> Option<FontSize> {
    if let Some(factor) = percent(value) {
        return (factor > 0.0).then_some(FontSize::Percent(factor));
    }
    let points = length_emu(value)? as f64 / 12_700.0;
    (points > 0.0 && points <= 1000.0).then_some(FontSize::Points(points))
}

fn tab_stops(node: &Node) -> Vec<TabStop> {
    node.all("style:tab-stop")
        .filter_map(|stop| {
            let position_emu = length_emu(stop.attr("style:position")?)?;
            (0..=MAX_TAB_POSITION_EMU)
                .contains(&position_emu)
                .then_some(TabStop {
                    position_emu,
                    alignment: match stop.attr("style:type") {
                        Some("center") => TabAlignment::Center,
                        Some("right") => TabAlignment::Right,
                        Some("char") => TabAlignment::Decimal,
                        _ => TabAlignment::Left,
                    },
                })
        })
        .take(MAX_TAB_STOPS)
        .collect()
}

fn extent(value: Option<&str>) -> Option<i64> {
    let emu = length_emu(value?)?;
    (0..=MAX_TABLE_EXTENT_EMU).contains(&emu).then_some(emu)
}

fn properties(style: &Node, fonts: &BTreeMap<String, Rc<str>>) -> StyleProps {
    let mut props = StyleProps {
        list_style: style.attr("style:list-style-name").map(Rc::from),
        ..StyleProps::default()
    };
    let font = |name: Option<&str>, fallback: Option<&str>| {
        name.and_then(|name| fonts.get(name).cloned())
            .or_else(|| name.map(Rc::from))
            .or_else(|| fallback.map(|family| family.trim_matches('\'').into()))
    };
    for node in style.elements() {
        let attr = |name: &str| node.attr(name);
        match node.name.as_str() {
            "style:text-properties" => {
                props.bold = attr("fo:font-weight").map(|weight| {
                    weight == "bold" || weight.parse::<u32>().is_ok_and(|w| w >= 600)
                });
                props.italic = attr("fo:font-style").map(|style| style != "normal");
                props.underline = flag_style(attr("style:text-underline-style"));
                props.strikethrough = flag_style(attr("style:text-line-through-style"));
                props.font = font(attr("style:font-name"), attr("fo:font-family"));
                props.asian_font = font(
                    attr("style:font-name-asian"),
                    attr("style:font-family-asian"),
                );
                props.complex_font = font(
                    attr("style:font-name-complex"),
                    attr("style:font-family-complex"),
                );
                props.size = attr("fo:font-size").and_then(font_size);
                props.color = attr("fo:color").and_then(color);
                props.language = attr("fo:language").map(|language| match attr("fo:country") {
                    Some(country) if country != "none" => format!("{language}-{country}").into(),
                    _ => language.into(),
                });
                props.baseline = attr("style:text-position").and_then(baseline);
            }
            "style:paragraph-properties" => {
                props.right_to_left = attr("style:writing-mode")
                    .map(|mode| mode.starts_with("rl") || mode == "tb-rl");
                props.align = attr("fo:text-align").map(Rc::from);
                props.margin_left = attr("fo:margin-left").and_then(length_emu);
                props.indent = attr("fo:text-indent").and_then(length_emu);
                props.before = attr("fo:margin-top").and_then(|value| spacing(value, false));
                props.after = attr("fo:margin-bottom").and_then(|value| spacing(value, false));
                props.line = attr("fo:line-height").and_then(|value| spacing(value, true));
                let stops = node
                    .child("style:tab-stops")
                    .map(tab_stops)
                    .filter(|stops| !stops.is_empty());
                props.tabs = stops;
            }
            "style:graphic-properties"
            | "style:drawing-page-properties"
            | "loext:graphic-properties" => {
                props.fill = attr("draw:fill").map(Rc::from).or(props.fill.take());
                props.fill_color = attr("draw:fill-color").and_then(color).or(props.fill_color);
                props.gradient = attr("draw:fill-gradient-name").map(Rc::from);
                props.hatch = attr("draw:fill-hatch-name").map(Rc::from);
                props.fill_image = attr("draw:fill-image-name").map(Rc::from);
                props.repeat = attr("style:repeat").map(Rc::from);
                props.tile = [
                    "draw:fill-image-width",
                    "draw:fill-image-height",
                    "draw:fill-image-ref-point-x",
                    "draw:fill-image-ref-point-y",
                    "draw:fill-image-ref-point",
                    "draw:tile-repeat-offset",
                ]
                .map(|name| attr(name).map(Rc::from));
                props.rotation_angle = attr("style:rotation-angle").and_then(degrees);
                props.hatch_solid = attr("draw:fill-hatch-solid").map(|value| value == "true");
                props.stroke = attr("draw:stroke").map(Rc::from);
                props.stroke_color = attr("svg:stroke-color").and_then(color);
                props.stroke_width = attr("svg:stroke-width").and_then(length_emu);
                props.anchor = attr("draw:textarea-vertical-align").map(Rc::from);
                let all = attr("fo:padding").and_then(length_emu);
                props.padding = [
                    attr("fo:padding-left").and_then(length_emu).or(all),
                    attr("fo:padding-top").and_then(length_emu).or(all),
                    attr("fo:padding-right").and_then(length_emu).or(all),
                    attr("fo:padding-bottom").and_then(length_emu).or(all),
                ];
                props.clip = attr("fo:clip").and_then(clip);
                props.auto_grow = node.flag("draw:auto-grow-height");
                props.shrink = node
                    .flag("style:shrink-to-fit")
                    .or_else(|| attr("draw:fit-to-size").map(|fit| fit == "true" || fit == "all"));
                props.hidden = attr("presentation:visibility").map(|value| value == "hidden");
                props.transition = Some(
                    attr("smil:type").is_some()
                        || attr("presentation:transition-style")
                            .is_some_and(|style| style != "none"),
                );
            }
            "style:table-cell-properties" => {
                if let Some(background) = attr("fo:background-color") {
                    props.fill = Some(
                        if background == "transparent" {
                            "none"
                        } else {
                            "solid"
                        }
                        .into(),
                    );
                    props.fill_color = color(background);
                }
            }
            "style:table-column-properties" => {
                props.column_width = extent(attr("style:column-width"))
            }
            "style:table-row-properties" => {
                props.row_height =
                    extent(attr("style:row-height").or(attr("style:min-row-height")));
            }
            _ => {}
        }
    }
    props
}

fn intensity(node: &Node, name: &str, color: RgbColor) -> RgbColor {
    let share = node
        .attr(name)
        .and_then(percent)
        .map_or(1.0, |value| value.clamp(0.0, 100.0) / 100.0);
    let scale = |channel: u8| (f64::from(channel) * share).round() as u8;
    RgbColor {
        red: scale(color.red),
        green: scale(color.green),
        blue: scale(color.blue),
    }
}

pub(super) fn degrees(value: &str) -> Option<f64> {
    let degrees: f64 = value.trim().trim_end_matches("deg").trim().parse().ok()?;
    degrees.is_finite().then_some(degrees)
}

fn hatch(node: &Node) -> Option<HatchFill> {
    let angle = node
        .attr("draw:rotation")
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0);
    Some(HatchFill {
        color: node.attr("draw:color").and_then(color)?,
        background: None,
        angle_tenths: u16::try_from(angle.rem_euclid(1800)).unwrap_or(0),
        spacing_emu: node
            .attr("draw:distance")
            .and_then(length_emu)
            .unwrap_or(MIN_HATCH_SPACING_EMU)
            .clamp(MIN_HATCH_SPACING_EMU, MAX_HATCH_SPACING_EMU),
        crossed: node
            .attr("draw:style")
            .is_some_and(|style| style != "single"),
    })
}

fn gradient(node: &Node) -> Option<GradientFill> {
    let start = intensity(
        node,
        "draw:start-intensity",
        node.attr("draw:start-color").and_then(color)?,
    );
    let end = intensity(
        node,
        "draw:end-intensity",
        node.attr("draw:end-color").and_then(color)?,
    );
    let border = node
        .attr("draw:border")
        .and_then(percent)
        .map_or(0, |value| (value.clamp(0.0, 100.0) * 1000.0).round() as u32);
    let angle = node
        .attr("draw:angle")
        .and_then(|value| value.trim().trim_end_matches("deg").parse::<f64>().ok())
        .unwrap_or(0.0)
        / 10.0;
    let linear = |angle_degrees: f64| GradientShape::Linear {
        angle_60000ths: ((90.0 - angle_degrees).rem_euclid(360.0) * 60_000.0) as u32 % 21_600_000,
    };
    let stop = |position_thousandths, color| GradientStop {
        position_thousandths,
        color,
    };
    let centred = GradientFocus {
        left_thousandths: 50_000,
        top_thousandths: 50_000,
        right_thousandths: 50_000,
        bottom_thousandths: 50_000,
    };
    let rim = |kind| {
        let mut stops = vec![stop(0, end), stop(100_000 - border, start)];
        if border > 0 {
            stops.push(stop(100_000, start));
        }
        (
            stops,
            GradientShape::Path {
                kind,
                focus: centred,
            },
        )
    };
    let (stops, shape) = match node.attr("draw:style") {
        Some("axial") => {
            let mut stops = vec![stop(0, start)];
            if border > 0 {
                stops.push(stop(border / 2, start));
            }
            stops.push(stop(50_000, end));
            if border > 0 {
                stops.push(stop(100_000 - border / 2, start));
            }
            stops.push(stop(100_000, start));
            (stops, linear(angle))
        }
        Some("radial" | "ellipsoid") => rim(GradientPathKind::Circle),
        Some("square" | "rectangular") => rim(GradientPathKind::Rectangle),
        _ => {
            let mut stops = vec![stop(0, start)];
            if border > 0 {
                stops.push(stop(border, start));
            }
            stops.push(stop(100_000, end));
            (stops, linear(angle))
        }
    };
    Some(GradientFill { stops, shape })
}

fn list_style(node: &Node, fonts: &BTreeMap<String, Rc<str>>) -> ListStyle {
    let mut levels = ListStyle::new();
    for level in node.elements() {
        let Some(number) = level
            .attr("text:level")
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|number| (1..=10).contains(number))
        else {
            continue;
        };
        let marker = match level.name.as_str() {
            "text:list-level-style-bullet" => {
                let marker = level.attr("text:bullet-char").unwrap_or("•");
                let font = properties(level, fonts).font.unwrap_or_default();
                Marker::Bullet(symbol_fonts::marker_in_font(&font, marker))
            }
            "text:list-level-style-image" => Marker::Bullet("•".to_owned()),
            "text:list-level-style-number" => Marker::Number {
                format: level.attr("style:num-format").unwrap_or("1").to_owned(),
                prefix: level
                    .attr("style:num-prefix")
                    .unwrap_or_default()
                    .to_owned(),
                suffix: level
                    .attr("style:num-suffix")
                    .unwrap_or_default()
                    .to_owned(),
                start: level
                    .attr("text:start-value")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(1),
            },
            _ => continue,
        };
        let (mut margin_left, mut indent) = (None, None);
        if let Some(properties) = level.child("style:list-level-properties") {
            if let Some(alignment) = properties.child("style:list-level-label-alignment") {
                margin_left = alignment.attr("fo:margin-left").and_then(length_emu);
                indent = alignment.attr("fo:text-indent").and_then(length_emu);
            } else {
                let space = properties.attr("text:space-before").and_then(length_emu);
                let width = properties.attr("text:min-label-width").and_then(length_emu);
                margin_left = Some(space.unwrap_or(0) + width.unwrap_or(0));
                indent = width.map(|width| -width);
            }
        }
        levels.insert(
            number,
            ListLevel {
                marker,
                margin_left,
                indent,
            },
        );
    }
    levels
}

impl Styles {
    pub(super) fn read_fonts(&mut self, root: &Node) {
        for font in root
            .child("office:font-face-decls")
            .into_iter()
            .flat_map(|declarations| declarations.all("style:font-face"))
        {
            if let (Some(name), Some(family)) =
                (font.attr("style:name"), font.attr("svg:font-family"))
            {
                self.fonts
                    .entry(name.to_owned())
                    .or_insert_with(|| family.trim_matches('\'').into());
            }
        }
    }

    pub(super) fn read(&mut self, root: &Node) {
        for section in [
            "office:styles",
            "office:automatic-styles",
            "office:master-styles",
        ] {
            let Some(section) = root.child(section) else {
                continue;
            };
            for node in section.elements() {
                self.read_style(node);
            }
        }
    }

    fn read_style(&mut self, node: &Node) {
        match node.name.as_str() {
            "style:style" => {
                if let (Some(name), Some(family)) =
                    (node.attr("style:name"), node.attr("style:family"))
                {
                    self.named.entry(family.to_owned()).or_default().insert(
                        name.to_owned(),
                        StyleDef {
                            parent: node.attr("style:parent-style-name").map(ToOwned::to_owned),
                            props: properties(node, &self.fonts),
                        },
                    );
                }
            }
            "style:default-style" => {
                if let Some(family) = node.attr("style:family") {
                    self.defaults
                        .entry(family.to_owned())
                        .or_default()
                        .merge(&properties(node, &self.fonts));
                }
            }
            "draw:gradient" => {
                if let (Some(name), Some(fill)) = (node.attr("draw:name"), gradient(node)) {
                    self.gradients.insert(name.to_owned(), fill);
                }
            }
            "draw:hatch" => {
                if let (Some(name), Some(fill)) = (node.attr("draw:name"), hatch(node)) {
                    self.hatches.insert(name.to_owned(), fill);
                }
            }
            "draw:fill-image" => {
                if let (Some(name), Some(href)) = (node.attr("draw:name"), node.attr("xlink:href"))
                {
                    self.fill_images.insert(name.to_owned(), href.to_owned());
                }
            }
            "text:list-style" => {
                if let Some(name) = node.attr("style:name") {
                    self.lists
                        .insert(name.to_owned(), Rc::new(list_style(node, &self.fonts)));
                }
            }
            "style:page-layout" => {
                let size = node
                    .child("style:page-layout-properties")
                    .and_then(|layout| {
                        Some((
                            length_emu(layout.attr("fo:page-width")?)?,
                            length_emu(layout.attr("fo:page-height")?)?,
                        ))
                    });
                if let (Some(name), Some(size)) = (node.attr("style:name"), size) {
                    self.layouts.insert(name.to_owned(), size);
                }
            }
            _ => {}
        }
    }

    pub(super) fn resolve(&self, family: &str, name: Option<&str>) -> StyleProps {
        let mut chain = Vec::new();
        let named = self.named.get(family);
        let mut next = name;
        while let Some(current) = next.take() {
            if chain.len() >= MAX_PARENT_CHAIN {
                break;
            }
            let Some(style) = named.and_then(|styles| styles.get(current)) else {
                break;
            };
            next = style.parent.as_deref();
            chain.push(style);
        }
        let mut props = StyleProps::default();
        if let Some(defaults) = self.defaults.get(family) {
            props.merge(defaults);
        }
        for style in chain.iter().rev() {
            props.merge(&style.props);
        }
        props
    }

    pub(super) fn defaults(&self, family: &str) -> StyleProps {
        self.defaults.get(family).cloned().unwrap_or_default()
    }
}
