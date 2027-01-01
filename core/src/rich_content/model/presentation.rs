use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Presentation {
    pub metadata: Metadata,
    pub media: BTreeMap<MediaId, EmbeddedMedia>,
    pub slides: Vec<Slide>,
    pub diagnostics: Vec<Diagnostic>,
    pub slide_size: Option<CanvasSize>,
    pub masters: Vec<SlideMaster>,
    pub themes: Vec<Theme>,
}

impl Presentation {
    pub fn validate(&self) -> Result<(), ModelValidationError> {
        validate_diagnostics(&self.diagnostics)?;
        for (master_index, master) in self.masters.iter().enumerate() {
            if master.theme.is_some_and(|theme| theme >= self.themes.len()) {
                return Err(ModelValidationError::DanglingTheme {
                    master: master_index,
                });
            }
        }
        for (slide_index, slide) in self.slides.iter().enumerate() {
            if slide.layout.is_some_and(|layout| {
                self.masters
                    .get(layout.master)
                    .is_none_or(|master| layout.layout >= master.layouts.len())
            }) {
                return Err(ModelValidationError::DanglingSlideLayout { slide: slide_index });
            }
            if let Some(background) = &slide.background {
                validate_fill(background, &self.media, slide_index)?;
            }
            for element in &slide.elements {
                match element {
                    SlideElement::Paragraph { .. } => {}
                    SlideElement::Table { table, .. } => validate_table(table)?,
                    SlideElement::Image { image, .. } => validate_image(image, &self.media)?,
                    SlideElement::Object(object) => {
                        validate_object(object, &self.media, slide_index)?
                    }
                }
            }
            for paragraph in &slide.notes {
                validate_slide_paragraph(paragraph, slide_index)?;
            }
        }
        Ok(())
    }
}

fn validate_object(
    object: &SlideObject,
    media: &BTreeMap<MediaId, EmbeddedMedia>,
    slide: usize,
) -> Result<(), ModelValidationError> {
    if object.detail.crop.is_some_and(|crop| !crop.in_range()) {
        return Err(ModelValidationError::CropOutOfRange { slide });
    }
    if let (ObjectContent::Table(table), Some(detail)) = (&object.content, &object.detail.table) {
        if !detail.is_valid_for(table) {
            return Err(ModelValidationError::TableLayoutInvalid { slide });
        }
        if detail
            .cell_gradients
            .iter()
            .flatten()
            .flatten()
            .any(|gradient| !gradient.in_range())
        {
            return Err(ModelValidationError::GradientOutOfRange { slide });
        }
    }
    match &object.content {
        ObjectContent::Shape(shape) => {
            validate_fill(&shape.fill, media, slide)?;
            if matches!(&shape.geometry, ShapeGeometry::Path(path) if !path.in_range()) {
                return Err(ModelValidationError::PathOutOfRange { slide });
            }
            if shape
                .text
                .iter()
                .any(|body| !body.insets.in_range() || body.rotation_60000ths >= FULL_TURN_60000THS)
            {
                return Err(ModelValidationError::InsetOutOfRange { slide });
            }
            shape
                .text
                .iter()
                .flat_map(|body| &body.paragraphs)
                .try_for_each(|paragraph| validate_slide_paragraph(paragraph, slide))
        }
        ObjectContent::Picture(image) => validate_image(image, media),
        ObjectContent::Table(table) => validate_table(table),
        ObjectContent::Group(children) => children
            .iter()
            .try_for_each(|child| validate_object(child, media, slide)),
        ObjectContent::Unsupported(_) => Ok(()),
    }
}

fn validate_fill(
    fill: &ShapeFill,
    media: &BTreeMap<MediaId, EmbeddedMedia>,
    slide: usize,
) -> Result<(), ModelValidationError> {
    let in_range = match fill {
        ShapeFill::Gradient(gradient) => gradient.in_range(),
        ShapeFill::Hatch(hatch) => hatch.in_range(),
        ShapeFill::Bitmap(bitmap) => {
            if !bitmap.mode.in_range() {
                return Err(ModelValidationError::BitmapOutOfRange { slide });
            }
            return validate_bitmap_media(&bitmap.media, media);
        }
        _ => true,
    };
    if in_range {
        Ok(())
    } else {
        Err(ModelValidationError::GradientOutOfRange { slide })
    }
}

fn validate_bitmap_media(
    id: &MediaId,
    media: &BTreeMap<MediaId, EmbeddedMedia>,
) -> Result<(), ModelValidationError> {
    let embedded = media
        .get(id)
        .ok_or_else(|| ModelValidationError::DanglingMedia { id: id.clone() })?;
    if embedded.bytes.is_empty() || embedded.is_bitmap_fill_picture() {
        Ok(())
    } else {
        Err(ModelValidationError::UndecodableMedia { id: id.clone() })
    }
}

impl EmbeddedMedia {
    pub fn is_bitmap_fill_picture(&self) -> bool {
        iqleb_image::read_header_from_memory(&self.bytes).is_ok_and(|header| {
            u64::from(header.width) * u64::from(header.height) <= MAX_BITMAP_PIXELS
        })
    }
}

fn validate_slide_paragraph(
    paragraph: &SlideParagraph,
    slide: usize,
) -> Result<(), ModelValidationError> {
    if paragraph.run_details.len() != paragraph.paragraph.runs.len() {
        return Err(ModelValidationError::MisalignedRunDetails { slide });
    }
    if paragraph
        .run_details
        .iter()
        .any(|detail| detail.baseline_thousandths.abs() > MAX_BASELINE_THOUSANDTHS)
    {
        return Err(ModelValidationError::BaselineOutOfRange { slide });
    }
    if paragraph.tab_stops.len() > MAX_TAB_STOPS
        || paragraph
            .tab_stops
            .iter()
            .any(|stop| !(0..=MAX_TAB_POSITION_EMU).contains(&stop.position_emu))
    {
        return Err(ModelValidationError::TabStopOutOfRange { slide });
    }
    let spacing = paragraph.spacing;
    if [spacing.before, spacing.after, spacing.line]
        .into_iter()
        .flatten()
        .all(Spacing::in_range)
    {
        Ok(())
    } else {
        Err(ModelValidationError::SpacingOutOfRange { slide })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slide {
    pub name: Option<String>,
    pub canvas: Option<CanvasSize>,
    pub elements: Vec<SlideElement>,
    pub notes: Vec<SlideParagraph>,
    pub hidden: bool,
    pub background: Option<ShapeFill>,
    pub layout: Option<SlideLayoutRef>,
    pub has_animation: bool,
    pub has_transition: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlideLayoutRef {
    pub master: usize,
    pub layout: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlideMaster {
    pub name: Option<String>,
    pub theme: Option<usize>,
    pub layouts: Vec<SlideLayout>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlideLayout {
    pub name: Option<String>,
    pub kind: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Theme {
    pub name: Option<String>,
    pub colors: BTreeMap<String, RgbColor>,
    pub major_font: Option<String>,
    pub minor_font: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlideElement {
    Paragraph {
        paragraph: Paragraph,
        position: Option<CanvasRect>,
    },
    Table {
        table: SimpleTable,
        position: Option<CanvasRect>,
    },
    Image {
        image: Image,
        position: Option<CanvasRect>,
    },
    Object(Box<SlideObject>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlideObject {
    pub id: Option<u32>,
    pub name: Option<String>,
    pub frame: ObjectFrame,
    pub content: ObjectContent,
    pub detail: ObjectDetail,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectDetail {
    pub crop: Option<PictureCrop>,
    pub table: Option<TableDetail>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PictureCrop {
    pub left_thousandths: u32,
    pub top_thousandths: u32,
    pub right_thousandths: u32,
    pub bottom_thousandths: u32,
}

impl PictureCrop {
    pub fn in_range(&self) -> bool {
        let side = |value: u32| value <= FULL_CROP_THOUSANDTHS;
        side(self.left_thousandths)
            && side(self.top_thousandths)
            && side(self.right_thousandths)
            && side(self.bottom_thousandths)
            && self.left_thousandths + self.right_thousandths < FULL_CROP_THOUSANDTHS
            && self.top_thousandths + self.bottom_thousandths < FULL_CROP_THOUSANDTHS
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableDetail {
    pub column_widths_emu: Vec<i64>,
    pub row_heights_emu: Vec<i64>,
    pub cell_fills: Vec<Vec<Option<RgbColor>>>,
    pub cell_gradients: Vec<Vec<Option<GradientFill>>>,
    pub cell_borders: Vec<Vec<CellBorders>>,
    pub spans: Vec<CellSpan>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellBorders {
    pub top: Option<ShapeStroke>,
    pub right: Option<ShapeStroke>,
    pub bottom: Option<ShapeStroke>,
    pub left: Option<ShapeStroke>,
}

impl CellBorders {
    pub fn in_range(&self) -> bool {
        [self.top, self.right, self.bottom, self.left]
            .into_iter()
            .flatten()
            .all(|stroke| {
                stroke
                    .width_emu
                    .is_none_or(|width| (0..=MAX_TABLE_BORDER_EMU).contains(&width))
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSpan {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}

impl CellSpan {
    pub fn overlaps(&self, other: &CellSpan) -> bool {
        self.row < other.row + other.rows
            && other.row < self.row + self.rows
            && self.column < other.column + other.columns
            && other.column < self.column + self.columns
    }

    pub fn covers(&self, row: usize, column: usize) -> bool {
        (self.row..self.row + self.rows).contains(&row)
            && (self.column..self.column + self.columns).contains(&column)
    }
}

impl TableDetail {
    pub fn span_at(&self, row: usize, column: usize) -> Option<&CellSpan> {
        self.spans.iter().find(|span| span.covers(row, column))
    }

    fn spans_valid_for(&self, table: &SimpleTable) -> bool {
        let columns = table.rows.first().map_or(0, |row| row.cells.len());
        self.spans.len() <= MAX_TABLE_SPANS
            && self.spans.iter().enumerate().all(|(index, span)| {
                span.rows >= 1
                    && span.columns >= 1
                    && span.rows * span.columns > 1
                    && span
                        .row
                        .checked_add(span.rows)
                        .is_some_and(|end| end <= table.rows.len())
                    && span
                        .column
                        .checked_add(span.columns)
                        .is_some_and(|end| end <= columns)
                    && self.spans[..index]
                        .iter()
                        .all(|other| !span.overlaps(other))
            })
    }

    fn is_valid_for(&self, table: &SimpleTable) -> bool {
        let columns = table.rows.first().map_or(0, |row| row.cells.len());
        let extent = |value: &i64| (0..=MAX_TABLE_EXTENT_EMU).contains(value);
        self.spans_valid_for(table)
            && self.column_widths_emu.len() == columns
            && self.row_heights_emu.len() == table.rows.len()
            && self.cell_fills.len() == table.rows.len()
            && self.cell_fills.iter().all(|row| row.len() == columns)
            && (self.cell_gradients.is_empty()
                || (self.cell_gradients.len() == table.rows.len()
                    && self.cell_gradients.iter().all(|row| row.len() == columns)))
            && (self.cell_borders.is_empty()
                || (self.cell_borders.len() == table.rows.len()
                    && self
                        .cell_borders
                        .iter()
                        .all(|row| row.len() == columns && row.iter().all(CellBorders::in_range))))
            && self.column_widths_emu.iter().all(extent)
            && self.row_heights_emu.iter().all(extent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAlignment {
    Left,
    Center,
    Right,
    Decimal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStop {
    pub position_emu: i64,
    pub alignment: TabAlignment,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjectFrame {
    pub bounds: Option<CanvasRect>,
    pub rotation_60000ths: i32,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectContent {
    Shape(ShapeContent),
    Picture(Image),
    Table(SimpleTable),
    Group(Vec<SlideObject>),
    Unsupported(UnsupportedObject),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeContent {
    pub geometry: ShapeGeometry,
    pub fill: ShapeFill,
    pub stroke: Option<ShapeStroke>,
    pub text: Option<TextBody>,
    pub placeholder: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeGeometry {
    Preset(PresetGeometry),
    Line,
    Path(ShapePath),
    Unsupported(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathCommand {
    Move(PathPoint),
    Line(PathPoint),
    Cubic(PathPoint, PathPoint, PathPoint),
    Close,
}

impl PathCommand {
    fn points(self) -> impl Iterator<Item = PathPoint> {
        match self {
            Self::Move(point) | Self::Line(point) => [Some(point), None, None],
            Self::Cubic(a, b, c) => [Some(a), Some(b), Some(c)],
            Self::Close => [None; 3],
        }
        .into_iter()
        .flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapePath {
    pub width: u32,
    pub height: u32,
    pub commands: Vec<PathCommand>,
}

impl ShapePath {
    pub fn in_range(&self) -> bool {
        let coordinate = |value: i32| value.unsigned_abs() <= MAX_PATH_COORDINATE;
        let mut open = false;
        let mut points = 0usize;
        for command in &self.commands {
            match command {
                PathCommand::Move(_) => open = true,
                PathCommand::Close => open = false,
                _ if !open => return false,
                _ => {}
            }
            points += command.points().count();
            if points > MAX_PATH_POINTS
                || !command
                    .points()
                    .all(|point| coordinate(point.x) && coordinate(point.y))
            {
                return false;
            }
        }
        (1..=MAX_PATH_EXTENT).contains(&self.width)
            && (1..=MAX_PATH_EXTENT).contains(&self.height)
            && (1..=MAX_PATH_COMMANDS).contains(&self.commands.len())
            && matches!(self.commands[0], PathCommand::Move(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetGeometry {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Triangle,
    RightTriangle,
    Diamond,
    Parallelogram,
    Trapezoid,
    Pentagon,
    Hexagon,
    Octagon,
    Star5,
    RightArrow,
    LeftArrow,
    UpArrow,
    DownArrow,
    Chevron,
}

impl PresetGeometry {
    pub fn from_token(token: &str) -> Option<Self> {
        Some(match token {
            "rect" => Self::Rectangle,
            "roundRect" => Self::RoundedRectangle,
            "ellipse" => Self::Ellipse,
            "triangle" => Self::Triangle,
            "rtTriangle" => Self::RightTriangle,
            "diamond" => Self::Diamond,
            "parallelogram" => Self::Parallelogram,
            "trapezoid" => Self::Trapezoid,
            "pentagon" => Self::Pentagon,
            "hexagon" => Self::Hexagon,
            "octagon" => Self::Octagon,
            "star5" => Self::Star5,
            "rightArrow" => Self::RightArrow,
            "leftArrow" => Self::LeftArrow,
            "upArrow" => Self::UpArrow,
            "downArrow" => Self::DownArrow,
            "chevron" => Self::Chevron,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeFill {
    None,
    Solid(RgbColor),
    Gradient(GradientFill),
    Hatch(HatchFill),
    Bitmap(BitmapFill),
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitmapFill {
    pub media: MediaId,
    pub mode: BitmapMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapMode {
    Stretch,
    Tile(BitmapTile),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitmapTile {
    pub width_emu: i64,
    pub height_emu: i64,
    pub offset_x_emu: i64,
    pub offset_y_emu: i64,
}

impl BitmapMode {
    pub fn in_range(&self) -> bool {
        match self {
            Self::Stretch => true,
            Self::Tile(tile) => {
                let extent =
                    |value: i64| (MIN_TILE_EXTENT_EMU..=MAX_TILE_EXTENT_EMU).contains(&value);
                let offset = |value: i64| value.unsigned_abs() <= MAX_TILE_EXTENT_EMU as u64;
                extent(tile.width_emu)
                    && extent(tile.height_emu)
                    && offset(tile.offset_x_emu)
                    && offset(tile.offset_y_emu)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HatchFill {
    pub color: RgbColor,
    pub background: Option<RgbColor>,
    pub angle_tenths: u16,
    pub spacing_emu: i64,
    pub crossed: bool,
}

impl HatchFill {
    pub fn in_range(&self) -> bool {
        self.angle_tenths < FULL_HATCH_TENTHS
            && (MIN_HATCH_SPACING_EMU..=MAX_HATCH_SPACING_EMU).contains(&self.spacing_emu)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GradientFill {
    pub stops: Vec<GradientStop>,
    pub shape: GradientShape,
}

impl GradientFill {
    pub fn in_range(&self) -> bool {
        (2..=MAX_GRADIENT_STOPS).contains(&self.stops.len())
            && self
                .stops
                .windows(2)
                .all(|pair| pair[0].position_thousandths <= pair[1].position_thousandths)
            && self
                .stops
                .iter()
                .all(|stop| stop.position_thousandths <= FULL_GRADIENT_THOUSANDTHS)
            && self.shape.in_range()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GradientStop {
    pub position_thousandths: u32,
    pub color: RgbColor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientShape {
    Linear {
        angle_60000ths: u32,
    },
    Path {
        kind: GradientPathKind,
        focus: GradientFocus,
    },
}

impl GradientShape {
    fn in_range(&self) -> bool {
        match self {
            Self::Linear { angle_60000ths } => *angle_60000ths < FULL_TURN_60000THS,
            Self::Path { focus, .. } => [focus.left_thousandths, focus.right_thousandths]
                .into_iter()
                .chain([focus.top_thousandths, focus.bottom_thousandths])
                .all(|side| side <= FULL_GRADIENT_THOUSANDTHS),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientPathKind {
    Circle,
    Rectangle,
    Shape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GradientFocus {
    pub left_thousandths: u32,
    pub top_thousandths: u32,
    pub right_thousandths: u32,
    pub bottom_thousandths: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeStroke {
    pub color: Option<RgbColor>,
    pub width_emu: Option<i64>,
}

pub const MAX_TEXT_INSET_EMU: i64 = 182_880_000;
pub const MAX_SPACING_PERCENT_THOUSANDTHS: u32 = 13_200_000;
pub const MAX_SPACING_POINT_HUNDREDTHS: u32 = 158_400;
pub const MAX_BASELINE_THOUSANDTHS: i32 = 100_000;
pub const MAX_TAB_STOPS: usize = 32;
pub const MAX_TAB_POSITION_EMU: i64 = 182_880_000;
pub const MAX_TABLE_EXTENT_EMU: i64 = 182_880_000;
pub const MAX_TABLE_BORDER_EMU: i64 = 152_400;
pub const FULL_CROP_THOUSANDTHS: u32 = 100_000;
pub const MAX_GRADIENT_STOPS: usize = 16;
pub const MAX_TABLE_SPANS: usize = 2_048;
pub const MAX_PATH_COMMANDS: usize = 1_024;
pub const MAX_PATH_POINTS: usize = 2_048;
pub const MAX_PATH_EXTENT: u32 = 100_000_000;
pub const MAX_PATH_COORDINATE: u32 = 1_000_000_000;
pub const FULL_HATCH_TENTHS: u16 = 1_800;
pub const MIN_TILE_EXTENT_EMU: i64 = 12_700;
pub const MAX_TILE_EXTENT_EMU: i64 = 182_880_000;
pub const MAX_BITMAP_PIXELS: u64 = 50_000_000;
pub const MIN_HATCH_SPACING_EMU: i64 = 12_700;
pub const MAX_HATCH_SPACING_EMU: i64 = 3_600_000;
pub const FULL_GRADIENT_THOUSANDTHS: u32 = 100_000;
pub const FULL_TURN_60000THS: u32 = 21_600_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextBody {
    pub paragraphs: Vec<SlideParagraph>,
    pub autofit: AutoFit,
    pub insets: TextInsets,
    pub anchor: Option<TextAnchor>,
    pub rotation_60000ths: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextInsets {
    pub left_emu: Option<i64>,
    pub top_emu: Option<i64>,
    pub right_emu: Option<i64>,
    pub bottom_emu: Option<i64>,
}

impl TextInsets {
    fn in_range(&self) -> bool {
        [self.left_emu, self.top_emu, self.right_emu, self.bottom_emu]
            .into_iter()
            .flatten()
            .all(|inset| (0..=MAX_TEXT_INSET_EMU).contains(&inset))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAnchor {
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    Percent { thousandths: u32 },
    Points { hundredths: u32 },
}

impl Spacing {
    fn in_range(self) -> bool {
        match self {
            Self::Percent { thousandths } => thousandths <= MAX_SPACING_PERCENT_THOUSANDTHS,
            Self::Points { hundredths } => hundredths <= MAX_SPACING_POINT_HUNDREDTHS,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParagraphSpacing {
    pub before: Option<Spacing>,
    pub after: Option<Spacing>,
    pub line: Option<Spacing>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutoFit {
    #[default]
    Unspecified,
    None,
    ResizeShape,
    ShrinkText {
        font_scale_thousandths: Option<u32>,
        line_spacing_reduction_thousandths: Option<u32>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlideParagraph {
    pub paragraph: Paragraph,
    pub level: u8,
    pub margin_left_emu: Option<i64>,
    pub indent_emu: Option<i64>,
    pub bullet: Bullet,
    pub spacing: ParagraphSpacing,
    pub run_details: Vec<RunDetail>,
    pub tab_stops: Vec<TabStop>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunDetail {
    pub language: Option<String>,
    pub east_asian_font: Option<String>,
    pub complex_script_font: Option<String>,
    pub baseline_thousandths: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Bullet {
    #[default]
    None,
    Character(String),
    AutoNumber {
        scheme: String,
        start_at: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedObject {
    pub kind: UnsupportedKind,
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnsupportedKind {
    Chart,
    SmartArt,
    OleObject,
    Media,
    Ink,
    Model3d,
    Metafile,
    PictureFormat,
    Other,
    Animation,
    Transition,
}

impl UnsupportedKind {
    pub const fn token(self) -> &'static str {
        match self {
            Self::Chart => "chart",
            Self::SmartArt => "smartart",
            Self::OleObject => "ole-object",
            Self::Media => "media",
            Self::Ink => "ink",
            Self::Model3d => "3d-model",
            Self::Metafile => "metafile",
            Self::PictureFormat => "picture-format",
            Self::Other => "other",
            Self::Animation => "animation",
            Self::Transition => "transition",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasSize {
    pub width_emu: i64,
    pub height_emu: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasRect {
    pub x_emu: i64,
    pub y_emu: i64,
    pub width_emu: i64,
    pub height_emu: i64,
}
