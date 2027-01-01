use super::super::{
    CanvasRect, Image, MediaId, ObjectContent, ObjectDetail, ObjectFrame, PictureCrop,
    PresetGeometry, ShapeContent, ShapeFill, ShapeGeometry, ShapeStroke, SlideObject,
    UnsupportedKind, UnsupportedObject, FULL_CROP_THOUSANDTHS, FULL_TURN_60000THS,
};
use super::paths;
use super::pictures::{natural_size_emu, Picture};
use super::reader::{Reader, MAX_GROUP_DEPTH, MAX_SHAPES_PER_PAGE};
use super::styles::{degrees, length_emu, StyleProps};
use super::tree::Node;
use crate::document_security::SafetyError;

fn held_bytes(object: &SlideObject) -> usize {
    let content = match &object.content {
        ObjectContent::Shape(shape) => {
            let geometry = match &shape.geometry {
                ShapeGeometry::Path(path) => size_of_val(path.commands.as_slice()),
                ShapeGeometry::Unsupported(name) => name.len(),
                _ => 0,
            };
            let fill = match &shape.fill {
                ShapeFill::Unsupported(name) => name.len(),
                ShapeFill::Bitmap(bitmap) => bitmap.media.0.len(),
                _ => 0,
            };
            geometry + fill + shape.placeholder.as_ref().map_or(0, String::len)
        }
        ObjectContent::Picture(image) => {
            image.media.0.len()
                + image.alt_text.as_ref().map_or(0, String::len)
                + image.description.as_ref().map_or(0, String::len)
        }
        ObjectContent::Unsupported(object) => object.detail.as_ref().map_or(0, String::len),
        ObjectContent::Table(table) => {
            let cells = table
                .rows
                .iter()
                .map(|row| size_of_val(row) + size_of_val(row.cells.as_slice()));
            let fills = object
                .detail
                .table
                .iter()
                .flat_map(|detail| &detail.cell_fills);
            cells.sum::<usize>() + fills.map(|row| size_of_val(row.as_slice())).sum::<usize>()
        }
        ObjectContent::Group(_) => 0,
    };
    size_of::<SlideObject>() + object.name.as_ref().map_or(0, String::len) + content
}

const PRIMITIVES: [&str; 7] = [
    "draw:polygon",
    "draw:polyline",
    "draw:path",
    "draw:regular-polygon",
    "draw:caption",
    "draw:measure",
    "draw:control",
];

fn geometry(kind: &str) -> Option<ShapeGeometry> {
    if let Some(token) = kind.strip_prefix("ooxml-") {
        return match token {
            "line" | "straightConnector1" => Some(ShapeGeometry::Line),
            _ => PresetGeometry::from_token(token).map(ShapeGeometry::Preset),
        };
    }
    Some(ShapeGeometry::Preset(match kind {
        "rectangle" => PresetGeometry::Rectangle,
        "round-rectangle" => PresetGeometry::RoundedRectangle,
        "ellipse" => PresetGeometry::Ellipse,
        "isosceles-triangle" => PresetGeometry::Triangle,
        "right-triangle" => PresetGeometry::RightTriangle,
        "diamond" => PresetGeometry::Diamond,
        "parallelogram" => PresetGeometry::Parallelogram,
        "trapezoid" => PresetGeometry::Trapezoid,
        "regular-pentagon" => PresetGeometry::Pentagon,
        "hexagon" => PresetGeometry::Hexagon,
        "octagon" => PresetGeometry::Octagon,
        "star5" => PresetGeometry::Star5,
        "right-arrow" => PresetGeometry::RightArrow,
        "left-arrow" => PresetGeometry::LeftArrow,
        "up-arrow" => PresetGeometry::UpArrow,
        "down-arrow" => PresetGeometry::DownArrow,
        "chevron" => PresetGeometry::Chevron,
        _ => return None,
    }))
}

const MAX_PLACED_EMU: f64 = 1.0e12;
const MIN_SHEAR: f64 = 1.0e-3;
const MAX_NAMED_CHARACTERS: usize = 40;
const UNUSABLE_TRANSFORM: &str = "a transform that gives no usable size or position is not applied";

fn operation(name: &str, arguments: &str) -> Option<[f64; 6]> {
    let mut parts = arguments
        .split(|character: char| character.is_whitespace() || character == ',')
        .filter(|part| !part.is_empty());
    let number = |text: &str| text.parse::<f64>().ok();
    let length = |text: &str| match number(text) {
        Some(0.0) => Some(0.0),
        _ => length_emu(text).map(|emu| emu as f64),
    };
    let first = parts.next()?;
    Some(match name {
        "matrix" => [
            number(first)?,
            number(parts.next()?)?,
            number(parts.next()?)?,
            number(parts.next()?)?,
            length(parts.next()?)?,
            length(parts.next()?)?,
        ],
        "rotate" => {
            let (sin, cos) = number(first)?.sin_cos();
            [cos, -sin, sin, cos, 0.0, 0.0]
        }
        "scale" => {
            let vertical = parts.next().map_or(Some(1.0), number)?;
            [number(first)?, 0.0, 0.0, vertical, 0.0, 0.0]
        }
        "skewX" => [1.0, 0.0, -number(first)?.tan(), 1.0, 0.0, 0.0],
        "skewY" => [1.0, -number(first)?.tan(), 0.0, 1.0, 0.0, 0.0],
        "translate" => {
            let down = parts.next().map_or(Some(0.0), length)?;
            [1.0, 0.0, 0.0, 1.0, length(first)?, down]
        }
        _ => return None,
    })
}

fn moved([a, b, c, d, e, f]: [f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (a * x + c * y + e, b * x + d * y + f)
}

fn transform(value: &str) -> ([f64; 6], String) {
    let mut total = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut unread = String::new();
    let mut name_unread = |name: &str| {
        if unread.len() < MAX_NAMED_CHARACTERS {
            unread.push_str(if unread.is_empty() { "" } else { ", " });
            let name = if name.is_empty() { "?" } else { name };
            unread.extend(name.chars().take(MAX_NAMED_CHARACTERS));
        }
    };
    let separator = |character: char| character.is_whitespace() || character == ',';
    let mut rest = value.trim_matches(separator);
    while !rest.is_empty() {
        let Some(((name, arguments), tail)) = rest
            .split_once(')')
            .and_then(|(call, tail)| Some((call.split_once('(')?, tail)))
        else {
            name_unread(rest);
            break;
        };
        match operation(name.trim(), arguments) {
            Some(step) => {
                let [a, b, c, d, ..] = step;
                let turn = [a, b, c, d, 0.0, 0.0];
                let across = moved(turn, (total[0], total[1]));
                let down = moved(turn, (total[2], total[3]));
                let origin = moved(step, (total[4], total[5]));
                total = [across.0, across.1, down.0, down.1, origin.0, origin.1];
            }
            None => name_unread(name.trim()),
        }
        rest = tail.trim_start_matches(separator);
    }
    (total, unread)
}

fn placed(rect: CanvasRect, matrix: [f64; 6]) -> Option<(ObjectFrame, bool)> {
    let [a, b, c, d, ..] = matrix;
    let (width, height) = (rect.width_emu as f64, rect.height_emu as f64);
    let middle = (
        rect.x_emu as f64 + width / 2.0,
        rect.y_emu as f64 + height / 2.0,
    );
    let centre = moved(matrix, middle);
    let determinant = a * d - b * c;
    let stretch = a.hypot(b);
    let mirrored = determinant < 0.0;
    let (across, down) = if mirrored { (-a, -b) } else { (a, b) };
    let (new_width, new_height) = (width * stretch, height * determinant.abs() / stretch);
    let left = centre.0 - new_width / 2.0;
    let top = centre.1 - new_height / 2.0;
    let usable = determinant != 0.0
        && [left, top, new_width, new_height]
            .iter()
            .all(|value| value.abs() <= MAX_PLACED_EMU);
    let shear = (a * c + b * d) / determinant;
    let degrees = down.atan2(across).to_degrees().rem_euclid(360.0);
    usable.then(|| {
        (
            ObjectFrame {
                bounds: Some(CanvasRect {
                    x_emu: left.round() as i64,
                    y_emu: top.round() as i64,
                    width_emu: new_width.round() as i64,
                    height_emu: new_height.round() as i64,
                }),
                rotation_60000ths: (degrees * 60_000.0).round() as i32 % 21_600_000,
                flip_horizontal: mirrored,
                ..ObjectFrame::default()
            },
            shear.abs() >= MIN_SHEAR,
        )
    })
}

impl Reader<'_> {
    pub(super) fn objects(
        &mut self,
        parent: &Node,
        depth: usize,
        decorations_only: bool,
    ) -> Result<Vec<SlideObject>, SafetyError> {
        if depth > MAX_GROUP_DEPTH {
            return Err(SafetyError::limit(
                "odp-model",
                "group nesting depth",
                depth as u64,
                MAX_GROUP_DEPTH as u64,
            ));
        }
        let mut objects = Vec::new();
        for node in parent.elements() {
            self.control.checkpoint()?;
            if decorations_only && node.attr("presentation:class").is_some() {
                continue;
            }
            if node.name == "draw:a" {
                objects.extend(self.objects(node, depth, decorations_only)?);
                continue;
            }
            if let Some(object) = self.object(node, depth, decorations_only)? {
                self.shapes += 1;
                if self.shapes > MAX_SHAPES_PER_PAGE {
                    return Err(SafetyError::limit(
                        "odp-model",
                        "shapes per page",
                        self.shapes as u64,
                        MAX_SHAPES_PER_PAGE as u64,
                    ));
                }
                self.hold(held_bytes(&object))?;
                objects.push(object);
            }
        }
        Ok(objects)
    }

    fn frame_of(&mut self, node: &Node, inherited: Option<CanvasRect>) -> ObjectFrame {
        let length = |name: &str| node.attr(name).and_then(length_emu);
        let (Some(width), Some(height)) = (length("svg:width"), length("svg:height")) else {
            return ObjectFrame {
                bounds: inherited,
                ..ObjectFrame::default()
            };
        };
        let (x, y) = (length("svg:x").unwrap_or(0), length("svg:y").unwrap_or(0));
        let rect = CanvasRect {
            x_emu: x,
            y_emu: y,
            width_emu: width,
            height_emu: height,
        };
        let matrix = self.matrix_of(node);
        let Some((frame, skewed)) = placed(rect, matrix) else {
            self.note("shape transform", UNUSABLE_TRANSFORM);
            return ObjectFrame {
                bounds: Some(rect),
                ..ObjectFrame::default()
            };
        };
        if skewed {
            self.note(
                "shape skew",
                "the skew of a shape (skewX, skewY or matrix) is not applied",
            );
        }
        frame
    }

    fn matrix_of(&mut self, node: &Node) -> [f64; 6] {
        let (matrix, unread) = transform(node.attr("draw:transform").unwrap_or(""));
        if !unread.is_empty() {
            self.note(
                &format!("shape transform '{unread}'"),
                &format!(
                    "the transform function '{unread}' is unknown or damaged and is not applied"
                ),
            );
        }
        matrix
    }

    fn line_frame(&mut self, node: &Node) -> ObjectFrame {
        let length = |name: &str| node.attr(name).and_then(length_emu).unwrap_or(0);
        let mut ends = [
            (length("svg:x1"), length("svg:y1")),
            (length("svg:x2"), length("svg:y2")),
        ];
        let matrix = self.matrix_of(node);
        let placed = ends.map(|(x, y)| moved(matrix, (x as f64, y as f64)));
        if placed
            .iter()
            .all(|(x, y)| x.abs() <= MAX_PLACED_EMU && y.abs() <= MAX_PLACED_EMU)
        {
            ends = placed.map(|(x, y)| (x.round() as i64, y.round() as i64));
        } else {
            self.note("shape transform", UNUSABLE_TRANSFORM);
        }
        let [(x1, y1), (x2, y2)] = ends;
        ObjectFrame {
            bounds: Some(CanvasRect {
                x_emu: x1.min(x2),
                y_emu: y1.min(y2),
                width_emu: (x2 - x1).abs(),
                height_emu: (y2 - y1).abs(),
            }),
            flip_horizontal: x2 < x1,
            flip_vertical: y2 < y1,
            ..ObjectFrame::default()
        }
    }

    fn make(&self, node: &Node, frame: ObjectFrame, content: ObjectContent) -> SlideObject {
        SlideObject {
            id: None,
            name: node
                .attr("draw:name")
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned),
            frame,
            content,
            detail: ObjectDetail::default(),
        }
    }

    fn unsupported(
        &mut self,
        node: &Node,
        frame: ObjectFrame,
        kind: UnsupportedKind,
        detail: Option<String>,
    ) -> SlideObject {
        self.omitted(
            kind,
            "the object is kept as a typed placeholder at its frame",
        );
        self.make(
            node,
            frame,
            ObjectContent::Unsupported(UnsupportedObject { kind, detail }),
        )
    }

    fn shape_content(
        &mut self,
        node: &Node,
        text_container: Option<&Node>,
        props: &StyleProps,
        geometry: ShapeGeometry,
        always_text: bool,
    ) -> Result<ShapeContent, SafetyError> {
        let fill = self.fill(props)?.unwrap_or(ShapeFill::None);
        let stroke = match props.stroke.as_deref() {
            Some("none") | None => None,
            Some(_) => Some(ShapeStroke {
                color: props.stroke_color,
                width_emu: props.stroke_width.filter(|width| *width > 0),
            }),
        };
        let mut text = match text_container {
            Some(container) => self.text_body(container, props, always_text)?,
            None => None,
        };
        let rotation = node
            .child("draw:enhanced-geometry")
            .and_then(|geometry| geometry.attr("draw:text-rotate-angle"))
            .and_then(degrees)
            .or(props.rotation_angle);
        if let (Some(body), Some(rotation)) = (text.as_mut(), rotation) {
            body.rotation_60000ths =
                ((-rotation).rem_euclid(360.0) * 60_000.0) as u32 % FULL_TURN_60000THS;
        }
        Ok(ShapeContent {
            geometry,
            fill,
            stroke,
            text,
            placeholder: node.attr("presentation:class").map(ToOwned::to_owned),
        })
    }

    fn object(
        &mut self,
        node: &Node,
        depth: usize,
        decorations_only: bool,
    ) -> Result<Option<SlideObject>, SafetyError> {
        let props = self.shape_props(node);
        Ok(Some(match node.name.as_str() {
            "draw:frame" => return self.frame_object(node, &props),
            "draw:g" => {
                let children = self.objects(node, depth + 1, decorations_only)?;
                let bounds = children
                    .iter()
                    .filter_map(|child| child.frame.bounds)
                    .reduce(|a, b| {
                        let (left, top) = (a.x_emu.min(b.x_emu), a.y_emu.min(b.y_emu));
                        let right = (a.x_emu + a.width_emu).max(b.x_emu + b.width_emu);
                        let bottom = (a.y_emu + a.height_emu).max(b.y_emu + b.height_emu);
                        CanvasRect {
                            x_emu: left,
                            y_emu: top,
                            width_emu: right - left,
                            height_emu: bottom - top,
                        }
                    });
                let frame = ObjectFrame {
                    bounds,
                    ..ObjectFrame::default()
                };
                self.make(node, frame, ObjectContent::Group(children))
            }
            "draw:custom-shape" => {
                let enhanced = node.child("draw:enhanced-geometry");
                let kind = enhanced
                    .and_then(|geometry| geometry.attr("draw:type"))
                    .unwrap_or("rectangle");
                let shape_geometry = geometry(kind)
                    .or_else(|| enhanced.and_then(paths::enhanced).map(ShapeGeometry::Path))
                    .unwrap_or_else(|| {
                        self.note(
                            "preset geometry",
                            "preset geometry outside the supported subset is recorded by name only",
                        );
                        ShapeGeometry::Unsupported(kind.to_owned())
                    });
                let mut frame = self.frame_of(node, None);
                frame.flip_horizontal ^= enhanced
                    .and_then(|geometry| geometry.flag("draw:mirror-horizontal"))
                    .unwrap_or(false);
                frame.flip_vertical = enhanced
                    .and_then(|geometry| geometry.flag("draw:mirror-vertical"))
                    .unwrap_or(false);
                let content =
                    self.shape_content(node, Some(node), &props, shape_geometry, false)?;
                self.make(node, frame, ObjectContent::Shape(content))
            }
            "draw:rect" | "draw:ellipse" | "draw:circle" => {
                let rounded = node
                    .attr("draw:corner-radius")
                    .is_some_and(|value| length_emu(value).is_some_and(|radius| radius > 0));
                let shape_geometry = ShapeGeometry::Preset(match node.name.as_str() {
                    "draw:rect" if rounded => PresetGeometry::RoundedRectangle,
                    "draw:rect" => PresetGeometry::Rectangle,
                    _ => PresetGeometry::Ellipse,
                });
                let frame = self.frame_of(node, None);
                let content =
                    self.shape_content(node, Some(node), &props, shape_geometry, false)?;
                self.make(node, frame, ObjectContent::Shape(content))
            }
            "draw:line" | "draw:connector" => {
                let frame = self.line_frame(node);
                let content =
                    self.shape_content(node, Some(node), &props, ShapeGeometry::Line, false)?;
                self.make(node, frame, ObjectContent::Shape(content))
            }
            name if PRIMITIVES.contains(&name) => {
                let shape_geometry = match paths::primitive(node) {
                    Some(path) => ShapeGeometry::Path(path),
                    None => {
                        self.note(
                            "custom geometry",
                            "a path outside the supported subset or the path limits is recorded by name only",
                        );
                        ShapeGeometry::Unsupported(name.trim_start_matches("draw:").to_owned())
                    }
                };
                let frame = self.frame_of(node, None);
                let content =
                    self.shape_content(node, Some(node), &props, shape_geometry, false)?;
                self.make(node, frame, ObjectContent::Shape(content))
            }
            "table:table" => {
                let frame = ObjectFrame::default();
                let (table, detail) = self.table(node, 0, 0)?;
                let mut object = self.make(node, frame, ObjectContent::Table(table));
                object.detail.table = Some(detail);
                object
            }
            _ => return Ok(None),
        }))
    }

    fn frame_object(
        &mut self,
        node: &Node,
        props: &StyleProps,
    ) -> Result<Option<SlideObject>, SafetyError> {
        let inherited = node
            .attr("presentation:class")
            .and_then(|class| self.placeholder_frames.get(class))
            .copied();
        let frame = self.frame_of(node, inherited);
        let recognised = |child: &&Node| {
            matches!(
                child.name.as_str(),
                "draw:text-box"
                    | "draw:object"
                    | "draw:object-ole"
                    | "draw:plugin"
                    | "draw:applet"
                    | "draw:floating-frame"
                    | "table:table"
            )
        };
        let Some(content) = node
            .elements()
            .find(recognised)
            .or_else(|| node.child("draw:image"))
        else {
            return Ok(None);
        };
        Ok(Some(match content.name.as_str() {
            "draw:text-box" => {
                let shape = self.shape_content(
                    node,
                    Some(content),
                    props,
                    ShapeGeometry::Preset(PresetGeometry::Rectangle),
                    true,
                )?;
                self.make(node, frame, ObjectContent::Shape(shape))
            }
            "draw:image" => self.image_object(node, content, frame, props)?,
            "table:table" => {
                let bounds = frame.bounds.unwrap_or(CanvasRect {
                    x_emu: 0,
                    y_emu: 0,
                    width_emu: 0,
                    height_emu: 0,
                });
                let (table, detail) = self.table(content, bounds.width_emu, bounds.height_emu)?;
                let mut object = self.make(node, frame, ObjectContent::Table(table));
                object.detail.table = Some(detail);
                object
            }
            "draw:object" => {
                let path = content.attr("xlink:href").map(|href| {
                    href.trim_start_matches("./")
                        .trim_end_matches('/')
                        .to_owned()
                });
                let media_type = path
                    .as_deref()
                    .and_then(|path| self.package.media_type(path))
                    .map(ToOwned::to_owned);
                let kind = match media_type.as_deref() {
                    Some(kind) if kind.contains("chart") => UnsupportedKind::Chart,
                    _ => UnsupportedKind::OleObject,
                };
                self.unsupported(node, frame, kind, media_type)
            }
            "draw:object-ole" => self.unsupported(node, frame, UnsupportedKind::OleObject, None),
            "draw:plugin" => self.unsupported(
                node,
                frame,
                UnsupportedKind::Media,
                content.attr("draw:mime-type").map(ToOwned::to_owned),
            ),
            other => self.unsupported(
                node,
                frame,
                UnsupportedKind::Other,
                Some(other.trim_start_matches("draw:").to_owned()),
            ),
        }))
    }

    fn image_object(
        &mut self,
        node: &Node,
        image: &Node,
        frame: ObjectFrame,
        props: &StyleProps,
    ) -> Result<SlideObject, SafetyError> {
        let picture = match (image.attr("xlink:href"), image.child("office:binary-data")) {
            (Some(href), _) if !href.trim().is_empty() => self.picture_from_href(href)?,
            (_, Some(data)) => {
                let compact: String = data
                    .text()
                    .chars()
                    .filter(|character| !character.is_ascii_whitespace())
                    .collect();
                match crate::binary::decode(&compact) {
                    Some(bytes) => self.picture_inline(bytes)?,
                    None => Picture::Unsupported(UnsupportedKind::PictureFormat, "missing image"),
                }
            }
            _ => Picture::Unsupported(UnsupportedKind::PictureFormat, "missing image"),
        };
        match picture {
            Picture::Unsupported(kind, detail) => {
                Ok(self.unsupported(node, frame, kind, Some(detail.to_owned())))
            }
            Picture::Media(media) => {
                let text = |name: &str| {
                    node.child(name)
                        .map(|child| child.text().trim().to_owned())
                        .filter(|text| !text.is_empty())
                };
                let picture = Image {
                    media,
                    alt_text: text("svg:title"),
                    description: text("svg:desc"),
                    size: frame.bounds.map(|rect| super::super::CanvasSize {
                        width_emu: rect.width_emu,
                        height_emu: rect.height_emu,
                    }),
                    flip_horizontal: frame.flip_horizontal,
                    flip_vertical: frame.flip_vertical,
                    rotation_degrees: u16::try_from(
                        (frame.rotation_60000ths / 60_000).rem_euclid(360),
                    )
                    .unwrap_or(0),
                };
                let crop = self.crop(&picture.media, props);
                let mut object = self.make(node, frame, ObjectContent::Picture(picture));
                object.detail.crop = crop;
                Ok(object)
            }
        }
    }

    fn crop(&mut self, media: &MediaId, props: &StyleProps) -> Option<PictureCrop> {
        let [top, right, bottom, left] = props.clip?;
        let (width, height) = self
            .media
            .get(media)
            .and_then(|media| natural_size_emu(&media.bytes))?;
        let share = |length: i64, extent: f64| {
            (length.max(0) as f64 / extent * f64::from(FULL_CROP_THOUSANDTHS))
                .round()
                .min(f64::from(FULL_CROP_THOUSANDTHS)) as u32
        };
        let crop = PictureCrop {
            left_thousandths: share(left, width),
            top_thousandths: share(top, height),
            right_thousandths: share(right, width),
            bottom_thousandths: share(bottom, height),
        };
        if crop == PictureCrop::default() {
            return None;
        }
        if !crop.in_range() {
            self.note(
                "picture crop",
                "a crop that leaves no picture is ignored and the whole picture is placed",
            );
            return None;
        }
        Some(crop)
    }
}
