use super::*;

const CHART_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const DIAGRAM_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const TABLE_URI: &str = "http://schemas.openxmlformats.org/drawingml/2006/table";
const OLE_URI: &str = "http://schemas.openxmlformats.org/presentationml/2006/ole";

#[derive(Clone, Debug)]
pub(super) struct Transform(Vec<Step>);

#[derive(Clone, Copy, Debug)]
struct Step {
    offset_x: f64,
    offset_y: f64,
    scale_x: f64,
    scale_y: f64,
    centre_x: f64,
    centre_y: f64,
    turn_60000ths: i32,
    flip_horizontal: bool,
    flip_vertical: bool,
}

impl Transform {
    pub(super) const IDENTITY: Self = Self(Vec::new());

    fn apply(&self, mut frame: ObjectFrame) -> ObjectFrame {
        let Some(rect) = frame.bounds else {
            return frame;
        };
        let (mut width, mut height) = (rect.width_emu as f64, rect.height_emu as f64);
        let mut x = rect.x_emu as f64 + width / 2.0;
        let mut y = rect.y_emu as f64 + height / 2.0;
        for step in self.0.iter().rev() {
            x = step.offset_x + x * step.scale_x;
            y = step.offset_y + y * step.scale_y;
            let half = i64::from(FULL_TURN_60000THS) / 2;
            let turned = i64::from(frame.rotation_60000ths).rem_euclid(half);
            let (wide, tall) = if (half / 4..half * 3 / 4).contains(&turned) {
                (step.scale_y, step.scale_x)
            } else {
                (step.scale_x, step.scale_y)
            };
            width *= wide;
            height *= tall;
            (x, y) = step.turn(x, y, &mut frame);
        }
        frame.bounds = Some(CanvasRect {
            x_emu: (x - width / 2.0).round() as i64,
            y_emu: (y - height / 2.0).round() as i64,
            width_emu: width.round() as i64,
            height_emu: height.round() as i64,
        });
        frame
    }

    fn group(&self, transform: &Node) -> Self {
        let pair = |name: &str, x: &str, y: &str| {
            transform
                .child(name)
                .and_then(|node| Some((node.int(x)? as f64, node.int(y)? as f64)))
        };
        let (Some((x, y)), Some((width, height))) =
            (pair("off", "x", "y"), pair("ext", "cx", "cy"))
        else {
            return self.clone();
        };
        let (child_x, child_y) = pair("chOff", "x", "y").unwrap_or((x, y));
        let (child_width, child_height) = pair("chExt", "cx", "cy").unwrap_or((width, height));
        let ratio = |extent: f64, child: f64| if child > 0.0 { extent / child } else { 1.0 };
        let (ratio_x, ratio_y) = (ratio(width, child_width), ratio(height, child_height));
        let flag = |name: &str| transform.flag(name).unwrap_or(false);
        let (horizontal, vertical) = (flag("flipH"), flag("flipV"));
        let full = i64::from(FULL_TURN_60000THS);
        let both = if horizontal && vertical { full / 2 } else { 0 };
        let turn = transform.int("rot").unwrap_or(0).rem_euclid(full);
        let mut steps = self.0.clone();
        steps.push(Step {
            offset_x: x - child_x * ratio_x,
            offset_y: y - child_y * ratio_y,
            scale_x: ratio_x,
            scale_y: ratio_y,
            centre_x: x + width / 2.0,
            centre_y: y + height / 2.0,
            turn_60000ths: ((turn + both) % full) as i32,
            flip_horizontal: horizontal && !vertical,
            flip_vertical: vertical && !horizontal,
        });
        Self(steps)
    }
}

impl Step {
    fn turn(&self, x: f64, y: f64, frame: &mut ObjectFrame) -> (f64, f64) {
        let turn = i64::from(FULL_TURN_60000THS);
        let mut own = i64::from(frame.rotation_60000ths);
        if self.flip_horizontal != self.flip_vertical {
            own = -own;
        }
        frame.rotation_60000ths = (own + i64::from(self.turn_60000ths)).rem_euclid(turn) as i32;
        frame.flip_horizontal ^= self.flip_horizontal;
        frame.flip_vertical ^= self.flip_vertical;
        let (mut dx, mut dy) = (x - self.centre_x, y - self.centre_y);
        if self.flip_horizontal {
            dx = -dx;
        }
        if self.flip_vertical {
            dy = -dy;
        }
        let (sin, cos) = (f64::from(self.turn_60000ths) / 60_000.0)
            .to_radians()
            .sin_cos();
        (
            self.centre_x + dx * cos - dy * sin,
            self.centre_y + dx * sin + dy * cos,
        )
    }
}

pub(super) struct ShapeReader<'a> {
    pub(super) package: &'a mut Package,
    pub(super) media: &'a mut BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) diagnostics: &'a mut Diagnostics,
    pub(super) control: &'a WorkControl,
    pub(super) part: &'a str,
    pub(super) slide: Option<u32>,
    pub(super) page_number: Option<i64>,
    pub(super) scope: &'a Scope,
}

impl ShapeReader<'_> {
    pub(super) fn objects(
        &mut self,
        tree: &Node,
        transform: &Transform,
        depth: usize,
    ) -> Result<Vec<SlideObject>, SafetyError> {
        if depth > MAX_GROUP_DEPTH {
            return Err(SafetyError::limit(
                "pptx-model",
                "group nesting depth",
                depth as u64,
                MAX_GROUP_DEPTH as u64,
            ));
        }
        let mut objects = Vec::new();
        for node in &tree.children {
            self.control.checkpoint()?;
            if node.name == "AlternateContent"
                && node.all("Choice").any(|choice| choice.contains("model3d"))
            {
                if node.children.iter().flat_map(Node::elements).any(is_hidden) {
                    continue;
                }
                let frame = node
                    .elements()
                    .find_map(|fallback| self.own_frame(fallback))
                    .unwrap_or_default();
                objects.push(self.unsupported(
                    fallback_identity(node),
                    transform.apply(frame),
                    UnsupportedKind::Model3d,
                    None,
                ));
                continue;
            }
            for node in node.resolved() {
                if let Some(object) = self.object(node, transform, depth)? {
                    objects.push(object);
                }
            }
        }
        Ok(objects)
    }

    fn own_frame(&self, node: &Node) -> Option<ObjectFrame> {
        let transform = match node.name.as_str() {
            "graphicFrame" => node.child("xfrm")?,
            "grpSp" => node.path(&["grpSpPr", "xfrm"])?,
            _ => node.path(&["spPr", "xfrm"])?,
        };
        frame(transform)
    }

    fn object(
        &mut self,
        node: &Node,
        transform: &Transform,
        depth: usize,
    ) -> Result<Option<SlideObject>, SafetyError> {
        if is_hidden(node) {
            return Ok(None);
        }
        let identity = identity(node);
        let placeholder = Placeholder::of(node);
        let (inherited_frame, chain, body) = self.scope.inherited(
            placeholder
                .as_ref()
                .map(|(kind, index)| (kind.as_str(), index.as_deref())),
        );
        let frame = transform.apply(self.own_frame(node).or(inherited_frame).unwrap_or_default());
        let mut own = frame;
        let content = match node.name.as_str() {
            "sp" | "cxnSp" => ObjectContent::Shape(self.shape(
                node,
                &chain,
                body,
                placeholder.map(|(kind, _)| kind),
            )?),
            "pic" => return self.picture(node, identity, frame).map(Some),
            "graphicFrame" => return Ok(Some(self.graphic_frame(node, identity, frame)?)),
            "grpSp" => {
                let inner = match node.path(&["grpSpPr", "xfrm"]) {
                    Some(group) => transform.group(group),
                    None => transform.clone(),
                };
                own = ObjectFrame {
                    bounds: frame.bounds,
                    ..ObjectFrame::default()
                };
                ObjectContent::Group(self.objects(node, &inner, depth + 1)?)
            }
            "contentPart" => {
                return Ok(Some(self.unsupported(
                    identity,
                    frame,
                    UnsupportedKind::Ink,
                    None,
                )))
            }
            _ => return Ok(None),
        };
        Ok(Some(SlideObject {
            id: identity.0,
            name: identity.1,
            frame: own,
            content,
            detail: ObjectDetail::default(),
        }))
    }

    fn shape(
        &mut self,
        node: &Node,
        chain: &[&LevelStyles],
        inherited_body: BodyProps,
        placeholder: Option<String>,
    ) -> Result<ShapeContent, SafetyError> {
        let properties = node.child("spPr");
        let custom = properties.and_then(|props| props.child("custGeom"));
        let geometry = match properties
            .and_then(|props| props.child("prstGeom"))
            .and_then(|geometry| geometry.attr("prst"))
        {
            Some("line" | "straightConnector1") => ShapeGeometry::Line,
            Some(token) => match PresetGeometry::from_token(token) {
                Some(preset) => ShapeGeometry::Preset(preset),
                None => {
                    self.note(
                        "preset geometry",
                        "preset geometry outside the supported subset is recorded by name only",
                    );
                    ShapeGeometry::Unsupported(token.to_owned())
                }
            },
            None if custom.is_some() => match custom.and_then(custom_path) {
                Some(path) => ShapeGeometry::Path(path),
                None => {
                    self.note(
                        "custom geometry",
                        "a custom path outside the supported subset or the path limits is recorded by name only",
                    );
                    ShapeGeometry::Unsupported("custom".to_owned())
                }
            },
            None if node.name == "cxnSp" => ShapeGeometry::Line,
            None => ShapeGeometry::Preset(PresetGeometry::Rectangle),
        };
        let style = node.child("style");
        let authored_fill = match properties {
            Some(props) => self.fill(props)?,
            None => None,
        };
        let fill = authored_fill
            .or_else(|| {
                let reference = style?.child("fillRef")?;
                (reference.int("idx").unwrap_or(0) > 0)
                    .then(|| self.scope.colors.color(reference).map(ShapeFill::Solid))
                    .flatten()
            })
            .unwrap_or(ShapeFill::None);
        let stroke = match properties.and_then(|props| props.child("ln")) {
            Some(line) if line.child("noFill").is_some() => None,
            Some(line) => Some(ShapeStroke {
                color: line
                    .child("solidFill")
                    .and_then(|fill| self.scope.colors.color(fill))
                    .or_else(|| {
                        style
                            .and_then(|style| style.child("lnRef"))
                            .and_then(|reference| self.scope.colors.color(reference))
                    }),
                width_emu: line.int("w"),
            }),
            None => style
                .and_then(|style| style.child("lnRef"))
                .filter(|reference| reference.int("idx").unwrap_or(0) > 0)
                .map(|reference| ShapeStroke {
                    color: self.scope.colors.color(reference),
                    width_emu: None,
                }),
        };
        let unread_gradient = fill == ShapeFill::None
            && properties.is_some_and(|properties| properties.child("gradFill").is_some());
        let drawn = !unread_gradient
            && !matches!(fill, ShapeFill::Unsupported(_))
            && !matches!(geometry, ShapeGeometry::Unsupported(_));
        let styled = style
            .filter(|_| drawn)
            .and_then(|style| self.scope.colors.color(style.child("fontRef")?))
            .map(|color| {
                let run = RunProps {
                    color: Some(color),
                    ..RunProps::default()
                };
                vec![
                    LevelProps {
                        run,
                        ..LevelProps::default()
                    };
                    LEVELS
                ]
            });
        let chain: Vec<&LevelStyles> = chain.iter().copied().chain(styled.as_ref()).collect();
        Ok(ShapeContent {
            geometry,
            fill,
            stroke,
            text: node
                .child("txBody")
                .map(|body| self.text_body(body, &chain, inherited_body))
                .transpose()?,
            placeholder,
        })
    }

    fn fill(&mut self, properties: &Node) -> Result<Option<ShapeFill>, SafetyError> {
        let fill = match blip_fill_node(properties) {
            Some(blip) => self.blip_fill(blip)?,
            None => match self.scope.colors.fill(properties) {
                Some(fill) => fill,
                None => return Ok(None),
            },
        };
        if let ShapeFill::Unsupported(kind) = &fill {
            self.note(
                &format!("{kind} fill"),
                "the fill is recorded by kind only and is not reproduced",
            );
        }
        Ok(Some(fill))
    }

    fn picture(
        &mut self,
        node: &Node,
        identity: (Option<u32>, Option<String>),
        frame: ObjectFrame,
    ) -> Result<SlideObject, SafetyError> {
        let media_node = node.path(&["nvPicPr", "nvPr"]);
        if media_node.is_some_and(|nv| {
            [
                "videoFile",
                "audioFile",
                "quickTimeFile",
                "media",
                "wavAudioFile",
                "audioCd",
            ]
            .iter()
            .any(|name| nv.contains(name))
        }) {
            return Ok(self.unsupported(identity, frame, UnsupportedKind::Media, None));
        }
        let Some(part) = node
            .path(&["blipFill", "blip"])
            .and_then(|blip| blip.relationship("embed"))
            .and_then(|id| self.package.relationships.get(self.part, id))
            .map(|target| target.target.clone())
        else {
            return Ok(self.unsupported(
                identity,
                frame,
                UnsupportedKind::PictureFormat,
                Some("missing image".to_owned()),
            ));
        };
        let head = self.package.head(&part)?;
        let media_type = if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg"
        } else {
            let lower = part.to_ascii_lowercase();
            let metafile = lower.ends_with(".emf")
                || lower.ends_with(".wmf")
                || lower.ends_with(".emz")
                || lower.ends_with(".wmz")
                || head.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A])
                || head.get(40..44) == Some(b" EMF");
            let kind = if metafile {
                UnsupportedKind::Metafile
            } else {
                UnsupportedKind::PictureFormat
            };
            let detail = part
                .rsplit_once('.')
                .map(|(_, extension)| extension.to_ascii_lowercase());
            return Ok(self.unsupported(identity, frame, kind, detail));
        };
        let media = MediaId(part.clone());
        if !self.media.contains_key(&media) {
            let bytes = self.package.retain(&part, self.control)?;
            self.media.insert(
                media.clone(),
                EmbeddedMedia {
                    media_type: media_type.to_owned(),
                    bytes,
                },
            );
        }
        let description = node.path(&["nvPicPr", "cNvPr"]);
        let image = Image {
            media,
            alt_text: description
                .and_then(|properties| properties.attr("descr"))
                .filter(|text| !text.is_empty())
                .map(ToOwned::to_owned),
            description: description
                .and_then(|properties| properties.attr("title"))
                .filter(|text| !text.is_empty())
                .map(ToOwned::to_owned),
            size: frame.bounds.map(|rect| CanvasSize {
                width_emu: rect.width_emu,
                height_emu: rect.height_emu,
            }),
            flip_horizontal: frame.flip_horizontal,
            flip_vertical: frame.flip_vertical,
            rotation_degrees: u16::try_from((frame.rotation_60000ths / 60_000).rem_euclid(360))
                .unwrap_or(0),
        };
        Ok(SlideObject {
            id: identity.0,
            name: identity.1,
            frame,
            content: ObjectContent::Picture(image),
            detail: ObjectDetail {
                crop: self.crop(node),
                ..ObjectDetail::default()
            },
        })
    }

    fn crop(&mut self, picture: &Node) -> Option<PictureCrop> {
        let source = picture.path(&["blipFill", "srcRect"])?;
        let side = |name: &str| {
            source.int(name).map_or(0, |value| {
                value.clamp(0, i64::from(FULL_CROP_THOUSANDTHS)) as u32
            })
        };
        let crop = PictureCrop {
            left_thousandths: side("l"),
            top_thousandths: side("t"),
            right_thousandths: side("r"),
            bottom_thousandths: side("b"),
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

    fn graphic_frame(
        &mut self,
        node: &Node,
        identity: (Option<u32>, Option<String>),
        frame: ObjectFrame,
    ) -> Result<SlideObject, SafetyError> {
        let data = node.path(&["graphic", "graphicData"]);
        let kind = match data.and_then(|data| data.attr("uri")) {
            Some(TABLE_URI) => {
                if let Some(table) = data.and_then(|data| data.child("tbl")) {
                    let (table, detail) = self.table(table)?;
                    return Ok(SlideObject {
                        id: identity.0,
                        name: identity.1,
                        frame,
                        content: ObjectContent::Table(table),
                        detail: ObjectDetail {
                            table: Some(detail),
                            ..ObjectDetail::default()
                        },
                    });
                }
                UnsupportedKind::Other
            }
            Some(CHART_URI) => UnsupportedKind::Chart,
            Some(DIAGRAM_URI) => UnsupportedKind::SmartArt,
            Some(OLE_URI) => UnsupportedKind::OleObject,
            _ => UnsupportedKind::Other,
        };
        let detail = (kind == UnsupportedKind::Other).then(|| {
            data.and_then(|data| data.attr("uri"))
                .unwrap_or_default()
                .to_owned()
        });
        Ok(self.unsupported(identity, frame, kind, detail))
    }

    fn unsupported(
        &mut self,
        identity: (Option<u32>, Option<String>),
        frame: ObjectFrame,
        kind: UnsupportedKind,
        detail: Option<String>,
    ) -> SlideObject {
        self.diagnostics.record(
            self.slide,
            self.part,
            kind.token(),
            DiagnosticAction::Omitted,
            FidelityImpact::PartialContent,
            "the object is kept as a typed placeholder at its frame",
        );
        SlideObject {
            id: identity.0,
            name: identity.1,
            frame,
            content: ObjectContent::Unsupported(UnsupportedObject { kind, detail }),
            detail: ObjectDetail::default(),
        }
    }

    pub(super) fn note(&mut self, construct: &str, message: &str) {
        self.diagnostics.record(
            self.slide,
            self.part,
            construct,
            DiagnosticAction::Substituted,
            FidelityImpact::Minor,
            message,
        );
    }
}

fn non_visual(node: &Node) -> Option<&Node> {
    node.elements()
        .find(|child| child.name.starts_with("nv"))
        .and_then(|nv| nv.child("cNvPr"))
}

fn is_hidden(node: &Node) -> bool {
    non_visual(node).and_then(|properties| properties.flag("hidden")) == Some(true)
}

fn identity(node: &Node) -> (Option<u32>, Option<String>) {
    let properties = non_visual(node);
    (
        properties
            .and_then(|properties| properties.int("id"))
            .and_then(|id| u32::try_from(id).ok()),
        properties
            .and_then(|properties| properties.attr("name"))
            .filter(|name| !name.is_empty())
            .map(ToOwned::to_owned),
    )
}

fn fallback_identity(node: &Node) -> (Option<u32>, Option<String>) {
    node.elements().map(identity).next().unwrap_or_default()
}
