use std::cell::{Cell, RefCell};

use super::*;

const MAX_COLOR_COMPONENTS: usize = 4;
const MAX_CACHED_SPACES: usize = 4_096;
const MAX_SCANNED_SPACE_BYTES: usize = 64 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::rich_content::pdf) enum Space {
    Gray,
    Rgb,
    Cmyk,
    Other,
}

impl Space {
    const fn components(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
            Self::Other => 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::rich_content::pdf) struct Fill {
    pub(super) space: Space,
    pub(in crate::rich_content::pdf) color: Option<RgbColor>,
}

impl Default for Fill {
    fn default() -> Self {
        Self::initial(Space::Gray)
    }
}

impl Fill {
    pub(super) fn is_white(&self) -> bool {
        self.color
            .is_some_and(|color| [color.red, color.green, color.blue] == [u8::MAX; 3])
    }

    pub(super) fn initial(space: Space) -> Self {
        Self {
            space,
            color: (space != Space::Other).then_some(RgbColor {
                red: 0,
                green: 0,
                blue: 0,
            }),
        }
    }

    pub(super) fn set(space: Space, operands: &[Token]) -> Self {
        Self {
            space,
            color: components(operands)
                .filter(|values| values.len() == space.components())
                .map(|values| to_rgb(&values)),
        }
    }
}

fn components(operands: &[Token]) -> Option<Vec<f64>> {
    if operands.is_empty() || operands.len() > MAX_COLOR_COMPONENTS {
        return None;
    }
    operands
        .iter()
        .map(|token| match token {
            Token::Number(value) if value.is_finite() => Some(*value),
            _ => None,
        })
        .collect()
}

fn channel(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn to_rgb(values: &[f64]) -> RgbColor {
    match *values {
        [gray] => RgbColor {
            red: channel(gray),
            green: channel(gray),
            blue: channel(gray),
        },
        [cyan, magenta, yellow, black] => {
            let ink = |value: f64| (1.0 - value.clamp(0.0, 1.0)) * (1.0 - black.clamp(0.0, 1.0));
            RgbColor {
                red: channel(ink(cyan)),
                green: channel(ink(magenta)),
                blue: channel(ink(yellow)),
            }
        }
        _ => RgbColor {
            red: channel(values[0]),
            green: channel(values[1]),
            blue: channel(values[2]),
        },
    }
}

pub(super) fn device_space(name: &str) -> Option<Space> {
    match name {
        "DeviceGray" | "CalGray" | "G" => Some(Space::Gray),
        "DeviceRGB" | "CalRGB" | "RGB" => Some(Space::Rgb),
        "DeviceCMYK" | "CMYK" => Some(Space::Cmyk),
        "Pattern" => Some(Space::Other),
        _ => None,
    }
}

#[derive(Default)]
pub(in crate::rich_content::pdf) struct NamedSpaces {
    found: RefCell<BTreeMap<(usize, String), Space>>,
    scanned: Cell<usize>,
}

impl NamedSpaces {
    fn may_scan(&self, bytes: &[u8]) -> bool {
        let scanned = self.scanned.get().saturating_add(bytes.len());
        self.scanned.set(scanned);
        scanned <= MAX_SCANNED_SPACE_BYTES
    }

    pub(super) fn find(
        &self,
        name: &str,
        resources: Option<&[u8]>,
        objects: &BTreeMap<ObjectId, RawObject<'_>>,
        control: &WorkControl,
    ) -> Result<Space, SafetyError> {
        let Some(resources) = resources else {
            return Ok(Space::Other);
        };
        let resources = first_reference(resources)
            .and_then(|id| objects.get(&id))
            .map_or(resources, |object| object.dict);
        let key = (resources.as_ptr() as usize, name.to_owned());
        if let Some(space) = self.found.borrow().get(&key) {
            return Ok(*space);
        }
        let palette = match self.may_scan(resources) {
            true => resource_category(Some(resources), b"/ColorSpace", objects, control),
            false => Ok(None),
        };
        let space = match palette {
            Ok(Some(palette)) if self.may_scan(palette) => {
                palette_space(name, palette, objects, control).unwrap_or(Space::Other)
            }
            _ => Space::Other,
        };
        control.checkpoint()?;
        let mut found = self.found.borrow_mut();
        if found.len() < MAX_CACHED_SPACES {
            found.insert(key, space);
        }
        Ok(space)
    }
}

fn palette_space(
    name: &str,
    palette: &[u8],
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    control: &WorkControl,
) -> Result<Space, SafetyError> {
    let Some(entry) = dictionary_entry(palette, format!("/{name}").as_bytes(), control)? else {
        return Ok(Space::Other);
    };
    let array = if entry.starts_with(b"[") {
        entry
    } else {
        match first_reference(entry).and_then(|id| objects.get(&id)) {
            Some(object) => object.dict,
            None => return Ok(Space::Other),
        }
    };
    let inner = array
        .strip_prefix(b"[")
        .map(|inner| inner.trim_ascii_start())
        .unwrap_or_default();
    if let Some(rest) = inner.strip_prefix(b"/ICCBased") {
        let profile = first_reference(rest).and_then(|id| objects.get(&id));
        let components = match profile {
            Some(profile) => dictionary_integer(profile.dict, b"/N", control)?,
            None => None,
        };
        return Ok(match components {
            Some(1) => Space::Gray,
            Some(3) => Space::Rgb,
            Some(4) => Space::Cmyk,
            _ => Space::Other,
        });
    }
    let family = inner
        .strip_prefix(b"/")
        .map(|rest| {
            let end = rest
                .iter()
                .position(|byte| !byte.is_ascii_alphanumeric())
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .and_then(|family| std::str::from_utf8(family).ok());
    Ok(family.and_then(device_space).unwrap_or(Space::Other))
}
