use super::*;

#[derive(Default)]
pub(super) struct ParsedDrawing {
    pub(super) images: Vec<ImageReference>,
    pub(super) omitted: bool,
    pub(super) grouped: bool,
}

#[derive(Clone, Copy)]
struct GroupScale {
    width: f64,
    height: f64,
}

impl GroupScale {
    const UNSCALED: Self = Self {
        width: 1.0,
        height: 1.0,
    };

    fn between(size: Option<CanvasSize>, children: Option<CanvasSize>) -> Self {
        match (size, children) {
            (Some(size), Some(children)) => Self {
                width: size.width_emu as f64 / children.width_emu as f64,
                height: size.height_emu as f64 / children.height_emu as f64,
            },
            _ => Self::UNSCALED,
        }
    }
}

#[derive(Default)]
struct DrawingState {
    parsed: ParsedDrawing,
    alt_text: Option<String>,
    description: Option<String>,
    size: Option<CanvasSize>,
    inline_layout: bool,
    groups: Vec<GroupScale>,
    in_group_properties: bool,
    group_size: Option<CanvasSize>,
    child_size: Option<CanvasSize>,
    picture_alt_text: Option<String>,
    picture_description: Option<String>,
    picture_size: Option<CanvasSize>,
    unsized_picture: bool,
}

impl DrawingState {
    fn scaled(&self, size: CanvasSize) -> Option<CanvasSize> {
        let (width, height) = self
            .groups
            .iter()
            .fold((1.0, 1.0), |(width, height), group| {
                (width * group.width, height * group.height)
            });
        let size = CanvasSize {
            width_emu: (size.width_emu as f64 * width).round() as i64,
            height_emu: (size.height_emu as f64 * height).round() as i64,
        };
        (size.width_emu > 0 && size.height_emu > 0).then_some(size)
    }

    fn open(&mut self, element: &BytesStart<'_>, part: &str) -> Result<(), SafetyError> {
        let grouped = !self.groups.is_empty();
        match local_name(element.name().as_ref()) {
            "inline" => self.inline_layout = true,
            "extent" => self.size = canvas_size(&attributes(element)?),
            "docPr" => {
                let attributes = attributes(element)?;
                self.alt_text = attributes.get("descr").cloned();
                self.description = attributes.get("title").cloned();
            }
            "wgp" | "grpSp" | "wpc" => {
                self.parsed.grouped = true;
                self.groups.push(GroupScale::UNSCALED);
            }
            "grpSpPr" => {
                self.in_group_properties = true;
                (self.group_size, self.child_size) = (None, None);
            }
            "chExt" if self.in_group_properties => {
                self.child_size = canvas_size(&attributes(element)?);
            }
            "ext" if self.in_group_properties => {
                self.group_size = canvas_size(&attributes(element)?).or(self.group_size);
            }
            "ext" if grouped => self.size_picture(canvas_size(&attributes(element)?)),
            "pic" | "wsp" | "graphicFrame" if grouped => {
                self.parsed.omitted |= local_name(element.name().as_ref()) != "pic";
                (self.picture_alt_text, self.picture_description) = (None, None);
                (self.picture_size, self.unsized_picture) = (None, false);
            }
            "cNvPr" if grouped => {
                let mut attributes = attributes(element)?;
                let mut text = |name| attributes.remove(name).filter(|text| !text.is_empty());
                (self.picture_alt_text, self.picture_description) = (text("descr"), text("title"));
            }
            "blip" => match attributes(element)?.remove("embed") {
                Some(relationship_id) => self.keep_picture(relationship_id, part),
                None => self.parsed.omitted = true,
            },
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self, name: &str) {
        match name {
            "grpSpPr" => {
                self.in_group_properties = false;
                if let Some(group) = self.groups.last_mut() {
                    *group = GroupScale::between(self.group_size, self.child_size);
                }
            }
            "wgp" | "grpSp" | "wpc" => {
                self.groups.pop();
            }
            _ => {}
        }
    }

    fn size_picture(&mut self, size: Option<CanvasSize>) {
        self.picture_size = size
            .and_then(|size| self.scaled(size))
            .or(self.picture_size);
        if let (true, Some(size)) = (self.unsized_picture, self.picture_size) {
            if let Some(image) = self.parsed.images.last_mut() {
                image.size = Some(size);
            }
            self.unsized_picture = false;
        }
    }

    fn keep_picture(&mut self, relationship_id: String, part: &str) {
        let grouped = !self.groups.is_empty();
        self.unsized_picture = self.picture_size.is_none();
        self.parsed.images.push(ImageReference {
            part: part.to_owned(),
            relationship_id,
            alt_text: self
                .picture_alt_text
                .take()
                .or_else(|| self.alt_text.take()),
            description: self
                .picture_description
                .take()
                .or_else(|| self.description.take()),
            size: if grouped {
                self.picture_size
            } else {
                self.size
            },
            inline_layout: self.inline_layout,
        });
    }
}

pub(super) fn parse_drawing(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
) -> Result<ParsedDrawing, SafetyError> {
    let mut state = DrawingState::default();
    let mut depth = 1usize;
    let mut alternates = Vec::new();
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "drawing") => {
                let nested = parse_drawing(reader, part)?;
                state.parsed.images.extend(nested.images);
                state.parsed.omitted |= nested.omitted;
            }
            Event::Start(element)
                if named(element.name().as_ref(), "Fallback")
                    && alternates
                        .last()
                        .is_some_and(|kept| *kept < state.parsed.images.len()) =>
            {
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) => {
                depth += 1;
                if named(element.name().as_ref(), "AlternateContent") {
                    alternates.push(state.parsed.images.len());
                }
                state.open(&element, part)?;
            }
            Event::Empty(element) => {
                state.open(&element, part)?;
                state.close(local_name(element.name().as_ref()));
            }
            Event::End(element) => {
                if named(element.name().as_ref(), "AlternateContent") {
                    alternates.pop();
                }
                state.close(local_name(element.name().as_ref()));
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| unclosed(part, "drawing"))?;
                if depth == 0 {
                    break;
                }
            }
            Event::Eof => return Err(unclosed(part, "drawing")),
            _ => {}
        }
        buffer.clear();
    }
    state.parsed.omitted |= state.parsed.images.is_empty();
    Ok(state.parsed)
}

pub(super) fn relationship_for_image(
    reference: &ImageReference,
    relationships: &RelationshipIndex,
) -> Result<RelationshipTarget, SafetyError> {
    let relationship = relationships
        .get(&reference.part, &reference.relationship_id)
        .ok_or_else(|| {
            SafetyError::new(
                SafetyCode::Malformed,
                "docx-images",
                "image references an absent relationship",
            )
        })?;
    require_relationship_type(relationship, "image", "docx-images")?;
    Ok(relationship.clone())
}

pub(super) fn canvas_size(attributes: &BTreeMap<String, String>) -> Option<CanvasSize> {
    let width_emu = attributes.get("cx")?.parse::<i64>().ok()?;
    let height_emu = attributes.get("cy")?.parse::<i64>().ok()?;
    (width_emu > 0 && height_emu > 0).then_some(CanvasSize {
        width_emu,
        height_emu,
    })
}

pub(super) fn media_type(path: &str) -> String {
    match path
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("tif" | "tiff") => "image/tiff",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    }
    .to_owned()
}
