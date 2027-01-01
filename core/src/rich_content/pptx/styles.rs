use super::*;

pub(super) const LEVELS: usize = 9;

#[derive(Clone, Debug, Default)]
pub(super) struct RunProps {
    pub(super) size_half_points: Option<u16>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
    pub(super) strikethrough: Option<bool>,
    pub(super) latin: Option<Arc<str>>,
    pub(super) east_asian: Option<Arc<str>>,
    pub(super) complex_script: Option<Arc<str>>,
    pub(super) color: Option<RgbColor>,
    pub(super) language: Option<Arc<str>>,
    pub(super) baseline: Option<i32>,
}

impl RunProps {
    pub(super) fn merge(&mut self, over: &Self) {
        merge(&mut self.size_half_points, &over.size_half_points);
        merge(&mut self.bold, &over.bold);
        merge(&mut self.italic, &over.italic);
        merge(&mut self.underline, &over.underline);
        merge(&mut self.strikethrough, &over.strikethrough);
        merge(&mut self.latin, &over.latin);
        merge(&mut self.east_asian, &over.east_asian);
        merge(&mut self.complex_script, &over.complex_script);
        merge(&mut self.color, &over.color);
        merge(&mut self.language, &over.language);
        merge(&mut self.baseline, &over.baseline);
    }
}

#[derive(Clone, Debug)]
pub(super) enum StyleBullet {
    None,
    Character(Arc<str>),
    AutoNumber { scheme: Arc<str>, start_at: u32 },
}

impl StyleBullet {
    pub(super) fn model(self) -> Bullet {
        match self {
            Self::None => Bullet::None,
            Self::Character(marker) => Bullet::Character(marker.to_string()),
            Self::AutoNumber { scheme, start_at } => Bullet::AutoNumber {
                scheme: scheme.to_string(),
                start_at,
            },
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct LevelProps {
    pub(super) align: Option<Arc<str>>,
    pub(super) right_to_left: Option<bool>,
    pub(super) margin_left_emu: Option<i64>,
    pub(super) indent_emu: Option<i64>,
    pub(super) bullet: Option<StyleBullet>,
    pub(super) bullet_font: Option<Option<Arc<str>>>,
    pub(super) spacing: ParagraphSpacing,
    pub(super) tabs: Option<Vec<TabStop>>,
    pub(super) run: RunProps,
}

impl LevelProps {
    pub(super) fn merge(&mut self, over: &Self) {
        merge(&mut self.align, &over.align);
        merge(&mut self.right_to_left, &over.right_to_left);
        merge(&mut self.margin_left_emu, &over.margin_left_emu);
        merge(&mut self.indent_emu, &over.indent_emu);
        merge(&mut self.bullet, &over.bullet);
        merge(&mut self.bullet_font, &over.bullet_font);
        merge(&mut self.spacing.before, &over.spacing.before);
        merge(&mut self.spacing.after, &over.spacing.after);
        merge(&mut self.spacing.line, &over.spacing.line);
        merge(&mut self.tabs, &over.tabs);
        self.run.merge(&over.run);
    }
}

fn merge<T: Clone>(base: &mut Option<T>, over: &Option<T>) {
    if over.is_some() {
        base.clone_from(over);
    }
}

pub(super) type LevelStyles = Vec<LevelProps>;

#[derive(Clone, Debug, Default)]
pub(super) struct Colors {
    theme: Arc<BTreeMap<String, RgbColor>>,
    map: BTreeMap<String, Arc<str>>,
    major_font: Option<Arc<str>>,
    minor_font: Option<Arc<str>>,
    background_styles: Arc<Vec<(String, Option<Node>)>>,
}

impl Colors {
    pub(super) fn fill(&self, properties: &Node) -> Option<ShapeFill> {
        properties
            .elements()
            .find_map(|child| match child.name.as_str() {
                "noFill" => Some(ShapeFill::None),
                "solidFill" => Some(self.color(child).map_or(ShapeFill::None, ShapeFill::Solid)),
                "gradFill" => Some(self.gradient(child, None)),
                "pattFill" => Some(self.pattern(child)),
                "blipFill" | "grpFill" => Some(unsupported_fill(&child.name)),
                _ => None,
            })
    }

    fn pattern(&self, node: &Node) -> ShapeFill {
        let name = node.attr("prst").unwrap_or_default();
        let (angle_tenths, crossed) = match name {
            "cross" => (0, true),
            "diagCross" => (450, true),
            _ if name.ends_with("Horz") || name == "horz" => (0, false),
            _ if name.ends_with("UpDiag") || name == "upDiag" => (450, false),
            _ if name.ends_with("Vert") || name == "vert" => (900, false),
            _ if name.ends_with("DnDiag") || name == "dnDiag" => (1350, false),
            _ => return unsupported_fill("pattFill"),
        };
        let Some(color) = node.child("fgClr").and_then(|clr| self.color(clr)) else {
            return unsupported_fill("pattFill");
        };
        let background = node.child("bgClr").and_then(|clr| {
            let transparent = clr
                .elements()
                .any(|inner| inner.child("alpha").and_then(|alpha| alpha.int("val")) == Some(0));
            self.color(clr).filter(|_| !transparent)
        });
        ShapeFill::Hatch(HatchFill {
            color,
            background,
            angle_tenths,
            spacing_emu: DEFAULT_PATTERN_SPACING_EMU,
            crossed,
        })
    }

    pub(super) fn background(&self, tree: &Node) -> Option<ShapeFill> {
        let background = tree.path(&["cSld", "bg"])?;
        if let Some(properties) = background.child("bgPr") {
            return self.fill(properties);
        }
        let reference = background.child("bgRef")?;
        let (style, template) = usize::try_from(reference.int("idx")? - 1001)
            .ok()
            .and_then(|index| self.background_styles.get(index))
            .map_or(("solidFill", None), |(name, node)| {
                (name.as_str(), node.as_ref())
            });
        match (style, template) {
            ("solidFill", _) => self.color(reference).map(ShapeFill::Solid),
            ("noFill", _) => Some(ShapeFill::None),
            ("gradFill", Some(template)) => Some(self.gradient(template, self.color(reference))),
            (other, _) => Some(unsupported_fill(other)),
        }
    }

    fn gradient(&self, node: &Node, placeholder: Option<RgbColor>) -> ShapeFill {
        let unit = |value: Option<i64>, default: u32| {
            value.map_or(default, |value| {
                value.clamp(0, i64::from(FULL_GRADIENT_THOUSANDTHS)) as u32
            })
        };
        let mut stops: Vec<GradientStop> = node
            .child("gsLst")
            .into_iter()
            .flat_map(|list| list.all("gs"))
            .filter_map(|stop| {
                let references_placeholder = stop
                    .elements()
                    .any(|child| child.name == "schemeClr" && child.attr("val") == Some("phClr"));
                let color = match placeholder {
                    Some(color) if references_placeholder => color,
                    _ => self.color(stop)?,
                };
                Some(GradientStop {
                    position_thousandths: unit(Some(stop.int("pos")?), 0),
                    color,
                })
            })
            .take(MAX_GRADIENT_STOPS)
            .collect();
        stops.sort_by_key(|stop| stop.position_thousandths);
        let shape = match node.child("path") {
            Some(path) => {
                let rectangle = path.child("fillToRect");
                let side = |name: &str| unit(rectangle.and_then(|rect| rect.int(name)), 50_000);
                GradientShape::Path {
                    kind: match path.attr("path") {
                        Some("rect") => GradientPathKind::Rectangle,
                        Some("shape") => GradientPathKind::Shape,
                        _ => GradientPathKind::Circle,
                    },
                    focus: GradientFocus {
                        left_thousandths: side("l"),
                        top_thousandths: side("t"),
                        right_thousandths: side("r"),
                        bottom_thousandths: side("b"),
                    },
                }
            }
            None => GradientShape::Linear {
                angle_60000ths: node
                    .child("lin")
                    .and_then(|line| line.int("ang"))
                    .map_or(0, |angle| {
                        angle.rem_euclid(i64::from(FULL_TURN_60000THS)) as u32
                    }),
            },
        };
        match stops.as_slice() {
            [] => ShapeFill::None,
            [only] => ShapeFill::Solid(only.color),
            _ => ShapeFill::Gradient(GradientFill { stops, shape }),
        }
    }

    pub(super) fn color(&self, container: &Node) -> Option<RgbColor> {
        container
            .elements()
            .find_map(|node| match node.name.as_str() {
                "srgbClr" => node.attr("val").and_then(parse_rgb),
                "sysClr" => node.attr("lastClr").and_then(parse_rgb),
                "schemeClr" => {
                    let name = node.attr("val")?;
                    let mapped = self.map.get(name).map_or(name, AsRef::as_ref);
                    let mapped = match mapped {
                        "bg1" => "lt1",
                        "tx1" => "dk1",
                        "bg2" => "lt2",
                        "tx2" => "dk2",
                        other => other,
                    };
                    self.theme.get(mapped).copied()
                }
                "prstClr" => match node.attr("val")? {
                    "black" => Some(RgbColor {
                        red: 0,
                        green: 0,
                        blue: 0,
                    }),
                    "white" => Some(RgbColor {
                        red: 255,
                        green: 255,
                        blue: 255,
                    }),
                    _ => None,
                },
                _ => None,
            })
    }

    pub(super) fn accent(&self, name: &str) -> Option<RgbColor> {
        self.theme.get(name).copied()
    }

    pub(super) fn font(&self, typeface: Option<Arc<str>>) -> Option<Arc<str>> {
        let typeface = typeface?;
        match &*typeface {
            "" => None,
            "+mj-lt" | "+mj-ea" | "+mj-cs" => self.major_font.clone(),
            "+mn-lt" | "+mn-ea" | "+mn-cs" => self.minor_font.clone(),
            _ => Some(typeface),
        }
    }
}

const DEFAULT_PATTERN_SPACING_EMU: i64 = 76_200;

fn unsupported_fill(element: &str) -> ShapeFill {
    ShapeFill::Unsupported(
        match element {
            "gradFill" => "gradient",
            "pattFill" => "pattern",
            "blipFill" => "picture",
            _ => "group",
        }
        .to_owned(),
    )
}

fn parse_rgb(value: &str) -> Option<RgbColor> {
    if value.len() != 6 || !value.is_ascii() {
        return None;
    }
    let channel = |index: usize| u8::from_str_radix(&value[index..index + 2], 16).ok();
    Some(RgbColor {
        red: channel(0)?,
        green: channel(2)?,
        blue: channel(4)?,
    })
}

pub(super) fn list_styles(node: Option<&Node>, colors: &Colors) -> LevelStyles {
    let mut levels = vec![LevelProps::default(); LEVELS];
    let Some(node) = node else {
        return levels;
    };
    if let Some(default) = node.child("defPPr") {
        let default = level_props(default, colors);
        levels.iter_mut().for_each(|level| level.merge(&default));
    }
    for (index, level) in levels.iter_mut().enumerate() {
        if let Some(props) = node.child(&format!("lvl{}pPr", index + 1)) {
            level.merge(&level_props(props, colors));
        }
    }
    levels
}

pub(super) fn level_props(node: &Node, colors: &Colors) -> LevelProps {
    let bullet_font = node.elements().find_map(|child| match child.name.as_str() {
        "buFont" => Some(child.attr_shared("typeface")),
        "buFontTx" => Some(None),
        _ => None,
    });
    let bullet = node.elements().find_map(|child| match child.name.as_str() {
        "buNone" => Some(StyleBullet::None),
        "buChar" => Some(StyleBullet::Character(
            child.attr_shared("char").unwrap_or_else(|| "".into()),
        )),
        "buAutoNum" => Some(StyleBullet::AutoNumber {
            scheme: child
                .attr_shared("type")
                .unwrap_or_else(|| "arabicPeriod".into()),
            start_at: child
                .int("startAt")
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(1),
        }),
        _ => None,
    });
    LevelProps {
        align: node.attr_shared("algn"),
        right_to_left: node.flag("rtl"),
        margin_left_emu: node.int("marL"),
        indent_emu: node.int("indent"),
        bullet,
        bullet_font,
        spacing: ParagraphSpacing {
            before: spacing(node.child("spcBef")),
            after: spacing(node.child("spcAft")),
            line: spacing(node.child("lnSpc")),
        },
        tabs: node.child("tabLst").map(tab_stops),
        run: node
            .child("defRPr")
            .map(|props| run_props(props, colors))
            .unwrap_or_default(),
    }
}

fn tab_stops(list: &Node) -> Vec<TabStop> {
    let mut stops: Vec<TabStop> = list
        .all("tab")
        .filter_map(|tab| {
            let position = tab.int("pos").filter(|position| *position >= 0)?;
            Some(TabStop {
                position_emu: position.min(MAX_TAB_POSITION_EMU),
                alignment: match tab.attr("algn") {
                    Some("ctr") => TabAlignment::Center,
                    Some("r") => TabAlignment::Right,
                    Some("dec") => TabAlignment::Decimal,
                    _ => TabAlignment::Left,
                },
            })
        })
        .collect();
    stops.sort_by_key(|stop| stop.position_emu);
    stops.dedup_by_key(|stop| stop.position_emu);
    stops.truncate(MAX_TAB_STOPS);
    stops
}

fn spacing(node: Option<&Node>) -> Option<Spacing> {
    let node = node?;
    let bounded =
        |value: i64, maximum: u32| u32::try_from(value).ok().map(|value| value.min(maximum));
    node.elements().find_map(|child| match child.name.as_str() {
        "spcPct" => Some(Spacing::Percent {
            thousandths: bounded(child.int("val")?, MAX_SPACING_PERCENT_THOUSANDTHS)?,
        }),
        "spcPts" => Some(Spacing::Points {
            hundredths: bounded(child.int("val")?, MAX_SPACING_POINT_HUNDREDTHS)?,
        }),
        _ => None,
    })
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BodyProps {
    insets: TextInsets,
    anchor: Option<TextAnchor>,
}

impl BodyProps {
    pub(super) fn of(node: Option<&Node>) -> Self {
        let Some(node) = node else {
            return Self::default();
        };
        let inset = |name: &str| {
            node.int(name)
                .filter(|inset| *inset >= 0)
                .map(|inset| inset.min(MAX_TEXT_INSET_EMU))
        };
        Self {
            insets: TextInsets {
                left_emu: inset("lIns"),
                top_emu: inset("tIns"),
                right_emu: inset("rIns"),
                bottom_emu: inset("bIns"),
            },
            anchor: match node.attr("anchor") {
                Some("t") => Some(TextAnchor::Top),
                Some("ctr") => Some(TextAnchor::Middle),
                Some("b") => Some(TextAnchor::Bottom),
                _ => None,
            },
        }
    }

    pub(super) fn merge(&mut self, over: &Self) {
        merge(&mut self.insets.left_emu, &over.insets.left_emu);
        merge(&mut self.insets.top_emu, &over.insets.top_emu);
        merge(&mut self.insets.right_emu, &over.insets.right_emu);
        merge(&mut self.insets.bottom_emu, &over.insets.bottom_emu);
        merge(&mut self.anchor, &over.anchor);
    }

    pub(super) fn insets(&self) -> TextInsets {
        self.insets
    }

    pub(super) fn anchor(&self) -> Option<TextAnchor> {
        self.anchor
    }
}

pub(super) fn run_props(node: &Node, colors: &Colors) -> RunProps {
    let typeface = |name: &str| {
        colors.font(
            node.child(name)
                .and_then(|font| font.attr_shared("typeface")),
        )
    };
    RunProps {
        size_half_points: node
            .int("sz")
            .and_then(|size| u16::try_from(size / 50).ok())
            .filter(|size| *size > 0),
        bold: node.flag("b"),
        italic: node.flag("i"),
        underline: node.attr("u").map(|value| value != "none"),
        strikethrough: node.attr("strike").map(|value| value != "noStrike"),
        latin: typeface("latin"),
        east_asian: typeface("ea"),
        complex_script: typeface("cs"),
        color: node.child("solidFill").and_then(|fill| colors.color(fill)),
        language: node.attr_shared("lang"),
        baseline: node.int("baseline").map(|baseline| {
            baseline.clamp(
                -i64::from(MAX_BASELINE_THOUSANDTHS),
                i64::from(MAX_BASELINE_THOUSANDTHS),
            ) as i32
        }),
    }
}

#[derive(Clone, Debug)]
pub(super) struct Placeholder {
    kind: String,
    index: Option<String>,
    pub(super) frame: Option<ObjectFrame>,
    pub(super) styles: LevelStyles,
    body: BodyProps,
}

impl Placeholder {
    pub(super) fn of(shape: &Node) -> Option<(String, Option<String>)> {
        let placeholder = shape
            .elements()
            .find(|child| child.name.starts_with("nv"))?
            .path(&["nvPr", "ph"])?;
        Some((
            placeholder.attr("type").unwrap_or("obj").to_owned(),
            placeholder.attr("idx").map(ToOwned::to_owned),
        ))
    }

    fn class(kind: &str) -> &str {
        match kind {
            "title" | "ctrTitle" => "title",
            "body" | "obj" | "subTitle" => "body",
            other => other,
        }
    }

    fn read(tree: &Node, colors: &Colors) -> Vec<Self> {
        tree.path(&["cSld", "spTree"])
            .into_iter()
            .flat_map(|shapes| shapes.all("sp"))
            .filter_map(|shape| {
                let (kind, index) = Self::of(shape)?;
                Some(Self {
                    kind,
                    index,
                    frame: shape
                        .child("spPr")
                        .and_then(|props| frame(props.child("xfrm")?)),
                    styles: list_styles(shape.path(&["txBody", "lstStyle"]), colors),
                    body: BodyProps::of(shape.path(&["txBody", "bodyPr"])),
                })
            })
            .collect()
    }

    pub(super) fn find<'a>(
        placeholders: &'a [Self],
        kind: &str,
        index: Option<&str>,
        by_index: bool,
    ) -> Option<&'a Self> {
        by_index
            .then(|| {
                index.and_then(|index| {
                    placeholders
                        .iter()
                        .find(|placeholder| placeholder.index.as_deref() == Some(index))
                })
            })
            .flatten()
            .or_else(|| {
                placeholders
                    .iter()
                    .find(|placeholder| Self::class(&placeholder.kind) == Self::class(kind))
            })
    }
}

pub(super) fn frame(transform: &Node) -> Option<ObjectFrame> {
    let offset = transform.child("off")?;
    let extent = transform.child("ext")?;
    Some(ObjectFrame {
        bounds: Some(CanvasRect {
            x_emu: offset.int("x")?,
            y_emu: offset.int("y")?,
            width_emu: extent.int("cx")?,
            height_emu: extent.int("cy")?,
        }),
        rotation_60000ths: transform
            .int("rot")
            .and_then(|rotation| i32::try_from(rotation).ok())
            .unwrap_or(0),
        flip_horizontal: transform.flag("flipH").unwrap_or(false),
        flip_vertical: transform.flag("flipV").unwrap_or(false),
    })
}

#[derive(Clone, Debug)]
pub(super) struct Scope {
    pub(super) colors: Colors,
    title: LevelStyles,
    body: LevelStyles,
    other: LevelStyles,
    master_placeholders: Vec<Placeholder>,
    layout_placeholders: Vec<Placeholder>,
    master_background: Option<ShapeFill>,
    layout_background: Option<ShapeFill>,
    pub(super) decorations: Vec<Decoration>,
    pub(super) table_styles: Arc<BTreeMap<String, Node>>,
}

impl Scope {
    pub(super) fn bare(colors: Colors, other: LevelStyles) -> Self {
        Self {
            colors,
            title: other.clone(),
            body: other.clone(),
            other,
            master_placeholders: Vec::new(),
            layout_placeholders: Vec::new(),
            master_background: None,
            layout_background: None,
            decorations: Vec::new(),
            table_styles: Arc::default(),
        }
    }

    pub(super) fn background(&self, slide: &Node) -> Option<ShapeFill> {
        self.colors
            .background(slide)
            .or_else(|| self.layout_background.clone())
            .or_else(|| self.master_background.clone())
    }

    pub(super) fn other_styles(&self) -> &LevelStyles {
        &self.other
    }

    pub(super) fn inherited(
        &self,
        placeholder: Option<(&str, Option<&str>)>,
    ) -> (Option<ObjectFrame>, Vec<&LevelStyles>, BodyProps) {
        let Some((kind, index)) = placeholder else {
            return (None, vec![&self.other], BodyProps::default());
        };
        let layout = Placeholder::find(&self.layout_placeholders, kind, index, true);
        let master = Placeholder::find(&self.master_placeholders, kind, index, false);
        let base = match Placeholder::class(kind) {
            "title" => &self.title,
            "body" => &self.body,
            _ => &self.other,
        };
        let frame = layout
            .and_then(|placeholder| placeholder.frame)
            .or_else(|| master.and_then(|placeholder| placeholder.frame));
        let mut chain = vec![base];
        chain.extend(master.map(|placeholder| &placeholder.styles));
        chain.extend(layout.map(|placeholder| &placeholder.styles));
        let mut body = BodyProps::default();
        body.merge(&master.map_or_else(BodyProps::default, |placeholder| placeholder.body));
        body.merge(&layout.map_or_else(BodyProps::default, |placeholder| placeholder.body));
        (frame, chain, body)
    }
}

pub(super) struct MasterInfo {
    pub(super) model: SlideMaster,
    scope: Scope,
}

struct LayoutInfo {
    reference: SlideLayoutRef,
    placeholders: Vec<Placeholder>,
    background: Option<ShapeFill>,
    decoration: Option<Decoration>,
    shows_master_shapes: bool,
}

pub(super) struct Deck {
    pub(super) slide_size: Option<CanvasSize>,
    default_text: Option<Node>,
    pub(super) masters: Vec<MasterInfo>,
    master_parts: BTreeMap<String, usize>,
    layouts: BTreeMap<String, LayoutInfo>,
    pub(super) themes: Vec<Theme>,
    theme_parts: BTreeMap<String, (usize, Colors)>,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) diagnostics: Diagnostics,
    pub(super) table_styles: Arc<BTreeMap<String, Node>>,
    pub(super) first_slide_number: i64,
    pub(super) inherited_weight: u64,
}

impl Deck {
    pub(super) fn new(slide_size: Option<CanvasSize>, default_text: Option<&Node>) -> Self {
        Self {
            slide_size,
            default_text: default_text.cloned(),
            masters: Vec::new(),
            master_parts: BTreeMap::new(),
            layouts: BTreeMap::new(),
            themes: Vec::new(),
            theme_parts: BTreeMap::new(),
            media: BTreeMap::new(),
            diagnostics: Diagnostics::default(),
            table_styles: Arc::default(),
            first_slide_number: 1,
            inherited_weight: 0,
        }
    }

    fn read_theme(
        &mut self,
        package: &mut Package,
        part: &str,
        control: &WorkControl,
    ) -> Result<(usize, Colors), SafetyError> {
        if let Some(theme) = self.theme_parts.get(part) {
            return Ok(theme.clone());
        }
        let tree = package.tree(part, control)?;
        let elements = tree.child("themeElements");
        let mut colors = Colors::default();
        let mut theme = BTreeMap::new();
        for color in elements
            .and_then(|elements| elements.child("clrScheme"))
            .into_iter()
            .flat_map(|scheme| scheme.elements())
        {
            if let Some(value) = colors.color(color) {
                theme.insert(color.name.clone(), value);
            }
        }
        colors.theme = Arc::new(theme);
        let font = |kind: &str| {
            elements
                .and_then(|elements| elements.path(&["fontScheme", kind, "latin"]))
                .and_then(|latin| latin.attr_shared("typeface"))
                .filter(|typeface| !typeface.is_empty())
        };
        colors.background_styles = Arc::new(
            elements
                .and_then(|elements| elements.path(&["fmtScheme", "bgFillStyleLst"]))
                .map(|styles| {
                    styles
                        .elements()
                        .map(|style| {
                            (
                                style.name.clone(),
                                (style.name == "gradFill").then(|| style.clone()),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
        );
        colors.major_font = font("majorFont");
        colors.minor_font = font("minorFont");
        self.themes.push(Theme {
            name: tree.attr("name").map(ToOwned::to_owned),
            colors: BTreeMap::clone(&colors.theme),
            major_font: colors.major_font.as_deref().map(str::to_owned),
            minor_font: colors.minor_font.as_deref().map(str::to_owned),
        });
        let entry = (self.themes.len() - 1, colors);
        self.theme_parts.insert(part.to_owned(), entry.clone());
        Ok(entry)
    }

    pub(super) fn read_master(
        &mut self,
        package: &mut Package,
        part: &str,
        control: &WorkControl,
    ) -> Result<usize, SafetyError> {
        if let Some(index) = self.master_parts.get(part) {
            return Ok(*index);
        }
        let tree = package.tree(part, control)?;
        let (theme, mut colors) = match package.relationships.first_of(part, "theme") {
            Some(theme) => {
                let (index, colors) = self.read_theme(package, &theme, control)?;
                (Some(index), colors)
            }
            None => (None, Colors::default()),
        };
        if let Some(map) = tree.child("clrMap") {
            for key in [
                "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5",
                "accent6", "hlink", "folHlink",
            ] {
                if let Some(value) = map.attr_shared(key) {
                    colors.map.insert(key.to_owned(), value);
                }
            }
        }
        let styles = tree.child("txStyles");
        let style = |name: &str| list_styles(styles.and_then(|styles| styles.child(name)), &colors);
        let mut other = list_styles(self.default_text.as_ref(), &colors);
        for (level, over) in other.iter_mut().zip(style("otherStyle")) {
            level.merge(&over);
        }
        let scope = Scope {
            title: style("titleStyle"),
            body: style("bodyStyle"),
            other,
            master_placeholders: Placeholder::read(&tree, &colors),
            layout_placeholders: Vec::new(),
            master_background: colors.background(&tree),
            layout_background: None,
            decorations: Decoration::of(part, &tree).into_iter().collect(),
            table_styles: Arc::default(),
            colors,
        };
        let index = self.masters.len();
        self.master_parts.insert(part.to_owned(), index);
        self.masters.push(MasterInfo {
            model: SlideMaster {
                name: tree
                    .child("cSld")
                    .and_then(|slide| slide.attr("name"))
                    .map(ToOwned::to_owned),
                theme,
                layouts: Vec::new(),
            },
            scope,
        });
        let layout_parts = tree
            .child("sldLayoutIdLst")
            .into_iter()
            .flat_map(|list| list.all("sldLayoutId"))
            .filter_map(|entry| entry.relationship("id"))
            .map(|id| package.relationships.local_target(part, id, "slideLayout"))
            .collect::<Result<Vec<_>, _>>()?;
        for layout in layout_parts {
            self.read_layout(package, &layout, index, control)?;
        }
        Ok(index)
    }

    fn read_layout(
        &mut self,
        package: &mut Package,
        part: &str,
        master: usize,
        control: &WorkControl,
    ) -> Result<SlideLayoutRef, SafetyError> {
        if let Some(layout) = self.layouts.get(part) {
            return Ok(layout.reference);
        }
        let tree = package.tree(part, control)?;
        let layouts = &mut self.masters[master].model.layouts;
        let reference = SlideLayoutRef {
            master,
            layout: layouts.len(),
        };
        layouts.push(SlideLayout {
            name: tree
                .child("cSld")
                .and_then(|slide| slide.attr("name"))
                .map(ToOwned::to_owned),
            kind: tree.attr("type").map(ToOwned::to_owned),
        });
        let colors = &self.masters[master].scope.colors;
        let info = LayoutInfo {
            reference,
            placeholders: Placeholder::read(&tree, colors),
            background: colors.background(&tree),
            decoration: Decoration::of(part, &tree),
            shows_master_shapes: tree.flag("showMasterSp") != Some(false),
        };
        self.layouts.insert(part.to_owned(), info);
        Ok(reference)
    }

    pub(super) fn scope_for(
        &mut self,
        package: &mut Package,
        part: &str,
        control: &WorkControl,
    ) -> Result<(Option<SlideLayoutRef>, Scope), SafetyError> {
        let Some(layout) = package.relationships.first_of(part, "slideLayout") else {
            return Ok((None, self.fallback_scope()));
        };
        if !self.layouts.contains_key(&layout) {
            let Some(master) = package.relationships.first_of(&layout, "slideMaster") else {
                return Ok((None, self.fallback_scope()));
            };
            let master = self.read_master(package, &master, control)?;
            self.read_layout(package, &layout, master, control)?;
        }
        let info = &self.layouts[&layout];
        let mut scope = self.masters[info.reference.master].scope.clone();
        scope.layout_placeholders = info.placeholders.clone();
        scope.layout_background = info.background.clone();
        if !info.shows_master_shapes {
            scope.decorations.clear();
        }
        scope.decorations.extend(info.decoration.clone());
        scope.table_styles = self.table_styles.clone();
        Ok((Some(info.reference), scope))
    }

    fn fallback_scope(&self) -> Scope {
        let colors = Colors::default();
        let other = list_styles(self.default_text.as_ref(), &colors);
        let mut scope = Scope::bare(colors, other);
        scope.table_styles = self.table_styles.clone();
        scope
    }

    pub(super) fn read_slide(
        &mut self,
        package: &mut Package,
        part: &str,
        number: u32,
        control: &WorkControl,
    ) -> Result<Slide, SafetyError> {
        let tree = package.tree(part, control)?;
        if tree.name != "sld" {
            return Err(malformed(part, "slide part is not a PresentationML slide"));
        }
        let (layout, scope) = self.scope_for(package, part, control)?;
        let slide = Some(number);
        let mut elements = if tree.flag("showMasterSp") == Some(false) {
            Vec::new()
        } else {
            self.inherited_objects(package, &scope, number, control)?
        };
        let mut reader = ShapeReader {
            package,
            media: &mut self.media,
            diagnostics: &mut self.diagnostics,
            control,
            part,
            slide,
            page_number: None,
            scope: &scope,
        };
        if let Some(shapes) = tree.path(&["cSld", "spTree"]) {
            elements.extend(reader.objects(shapes, &Transform::IDENTITY, 0)?);
        }
        let blip_background = tree.path(&["cSld", "bg", "bgPr"]).and_then(blip_fill_node);
        let background = match blip_background {
            Some(blip) => Some(reader.blip_fill(blip)?),
            None => scope.background(&tree),
        };
        if let Some(ShapeFill::Unsupported(kind)) = &background {
            reader.note(
                &format!("{kind} fill"),
                "the background is recorded by kind only and is not reproduced",
            );
        }
        let has_animation = tree.child("timing").is_some();
        let has_transition = tree.child("transition").is_some();
        for (present, kind, message) in [
            (
                has_animation,
                UnsupportedKind::Animation,
                "animations are not read",
            ),
            (
                has_transition,
                UnsupportedKind::Transition,
                "slide transitions are not read",
            ),
        ] {
            if present {
                self.diagnostics.record(
                    slide,
                    part,
                    kind.token(),
                    DiagnosticAction::Omitted,
                    FidelityImpact::Minor,
                    message,
                );
            }
        }
        if package.relationships.first_of(part, "comments").is_some() {
            self.diagnostics.record(
                slide,
                part,
                "comments",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "comments are not read",
            );
        }
        let notes = match package.relationships.first_of(part, "notesSlide") {
            Some(notes) => self.read_notes(package, &notes, &scope, number, control)?,
            None => Vec::new(),
        };
        Ok(Slide {
            name: tree
                .child("cSld")
                .and_then(|slide| slide.attr("name"))
                .map(ToOwned::to_owned),
            canvas: self.slide_size,
            elements: elements
                .into_iter()
                .map(|object| SlideElement::Object(Box::new(object)))
                .collect(),
            notes,
            hidden: tree.flag("show") == Some(false),
            background,
            layout,
            has_animation,
            has_transition,
        })
    }

    fn read_notes(
        &mut self,
        package: &mut Package,
        part: &str,
        scope: &Scope,
        number: u32,
        control: &WorkControl,
    ) -> Result<Vec<SlideParagraph>, SafetyError> {
        let tree = package.tree(part, control)?;
        let notes_scope = Scope::bare(scope.colors.clone(), scope.other.clone());
        let shapes = tree
            .path(&["cSld", "spTree"])
            .into_iter()
            .flat_map(|shapes| shapes.all("sp"))
            .filter(|shape| shape.child("txBody").is_some())
            .collect::<Vec<_>>();
        let body = shapes
            .iter()
            .filter(|shape| Placeholder::of(shape).is_some_and(|(kind, _)| kind == "body"))
            .collect::<Vec<_>>();
        let chosen = if body.is_empty() {
            shapes
                .iter()
                .filter(|shape| Placeholder::of(shape).is_none())
                .collect()
        } else {
            body
        };
        let mut reader = ShapeReader {
            package,
            media: &mut self.media,
            diagnostics: &mut self.diagnostics,
            control,
            part,
            slide: Some(number),
            page_number: None,
            scope: &notes_scope,
        };
        let mut paragraphs = Vec::new();
        for text in chosen.into_iter().filter_map(|shape| shape.child("txBody")) {
            let body = reader.text_body(text, &[&notes_scope.other], BodyProps::default())?;
            paragraphs.extend(body.paragraphs);
        }
        Ok(
            if paragraphs.iter().all(|paragraph| {
                paragraph
                    .paragraph
                    .runs
                    .iter()
                    .all(|run| run.text.trim().is_empty())
            }) {
                Vec::new()
            } else {
                paragraphs
            },
        )
    }
}

#[cfg(test)]
mod tests;
