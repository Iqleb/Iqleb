use std::io::{self, Read, Seek, SeekFrom};

use super::{invalid, unsupported};
use crate::guard::{self, MAX_ICC_PROFILE_BYTES};
use crate::{DecodeFormat, ImageError};

const SIGNATURE: &[u8; 4] = b"8BPS";
const HEADER_BYTES: usize = 26;
const MAX_CHANNELS: u16 = 56;
const PALETTE_BYTES: usize = 768;
const ICC_PROFILE: u16 = 1039;
const EXIF: u16 = 1058;
const TRANSPARENCY_INDEX: u16 = 1047;
const VERSION_INFO: u16 = 1057;
const LAYER_KEYS: [&[u8; 4]; 3] = [b"Layr", b"Lr16", b"Lr32"];
const WIDE_KEYS: [&[u8; 4]; 13] = [
    b"LMsk", b"Lr16", b"Lr32", b"Layr", b"Mt16", b"Mt32", b"Mtrn", b"Alph", b"FMsk", b"lnk2",
    b"FEid", b"FXid", b"PxSD",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Grey,
    Indexed,
    Rgb,
    Cmyk,
}

impl Mode {
    pub(super) fn colours(self) -> u16 {
        match self {
            Mode::Grey | Mode::Indexed => 1,
            Mode::Rgb => 3,
            Mode::Cmyk => 4,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Mode::Grey => "greyscale",
            Mode::Indexed => "indexed",
            Mode::Rgb => "RGB",
            Mode::Cmyk => "CMYK",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Header {
    pub(super) large: bool,
    pub(super) channels: u16,
    pub(super) height: u32,
    pub(super) width: u32,
    pub(super) wide: bool,
    pub(super) mode: Mode,
}

impl Header {
    pub(super) fn sample_bytes(&self) -> u64 {
        if self.wide {
            2
        } else {
            1
        }
    }
}

pub(super) struct Layout {
    pub(super) header: Header,
    pub(super) palette: Option<Vec<u8>>,
    pub(super) icc: Option<Vec<u8>>,
    pub(super) camera_data: bool,
    pub(super) transparent_index: Option<u8>,
    pub(super) alpha: bool,
    pub(super) data_start: u64,
    pub(super) file_length: u64,
}

impl Layout {
    pub(super) fn needed_channels(&self) -> u16 {
        self.header.mode.colours() + u16::from(self.alpha)
    }

    pub(super) fn color(&self) -> image::ColorType {
        use image::ColorType;
        let alpha = self.alpha || self.transparent_index.is_some();
        match (self.header.mode, self.header.wide, alpha) {
            (Mode::Grey, false, false) => ColorType::L8,
            (Mode::Grey, false, true) => ColorType::La8,
            (Mode::Grey, true, false) => ColorType::L16,
            (Mode::Grey, true, true) => ColorType::La16,
            (_, false, false) => ColorType::Rgb8,
            (_, false, true) => ColorType::Rgba8,
            (_, true, false) => ColorType::Rgb16,
            (_, true, true) => ColorType::Rgba16,
        }
    }
}

struct Sections<'a, R> {
    reader: &'a mut R,
    length: u64,
    source: &'a str,
    large: bool,
}

impl<R: Read + Seek> Sections<'_, R> {
    fn io(&self, error: io::Error) -> ImageError {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            invalid(self.source, "it ends early")
        } else {
            ImageError::Read {
                path: self.source.to_string(),
                source: error,
            }
        }
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], ImageError> {
        let mut buffer = [0u8; N];
        self.reader
            .read_exact(&mut buffer)
            .map_err(|error| self.io(error))?;
        Ok(buffer)
    }

    fn u16(&mut self) -> Result<u16, ImageError> {
        self.bytes().map(u16::from_be_bytes)
    }

    fn u32(&mut self) -> Result<u32, ImageError> {
        self.bytes().map(u32::from_be_bytes)
    }

    fn length(&mut self, wide: bool) -> Result<u64, ImageError> {
        if wide {
            self.bytes().map(u64::from_be_bytes)
        } else {
            self.u32().map(u64::from)
        }
    }

    fn position(&mut self) -> Result<u64, ImageError> {
        self.reader
            .stream_position()
            .map_err(|error| self.io(error))
    }

    fn seek(&mut self, to: u64) -> Result<(), ImageError> {
        self.reader
            .seek(SeekFrom::Start(to))
            .map(|_| ())
            .map_err(|error| self.io(error))
    }

    fn section(&mut self, wide: bool, within: u64, what: &str) -> Result<(u64, u64), ImageError> {
        let length = self.length(wide)?;
        let start = self.position()?;
        match start.checked_add(length) {
            Some(end) if end <= within => Ok((start, end)),
            _ => Err(invalid(
                self.source,
                format!("its {what} runs past the end of what holds it"),
            )),
        }
    }

    fn header(&mut self) -> Result<Header, ImageError> {
        let head: [u8; HEADER_BYTES] = self.bytes()?;
        if &head[..4] != SIGNATURE {
            if let Some(actual) = DecodeFormat::from_signature(&head) {
                return Err(ImageError::WrongExtension {
                    path: self.source.to_string(),
                    expected: "PSD",
                    actual: actual.label(),
                    extension: actual.extension(),
                });
            }
            return Err(invalid(
                self.source,
                "it does not start with the 8BPS signature",
            ));
        }
        let word = |at: usize| u16::from_be_bytes([head[at], head[at + 1]]);
        let long =
            |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let large = match word(4) {
            1 => false,
            2 => true,
            other => {
                return Err(invalid(
                    self.source,
                    format!("its version is {other}, neither 1 (PSD) nor 2 (PSB)"),
                ))
            }
        };
        let channels = word(12);
        if !(1..=MAX_CHANNELS).contains(&channels) {
            return Err(invalid(
                self.source,
                format!(
                    "it declares {channels} channels; a Photoshop file has 1 to {MAX_CHANNELS}"
                ),
            ));
        }
        let depth = word(22);
        let mode = match word(24) {
            0 => return Err(unsupported(self.source, "it is a bitmap (1-bit) image")),
            1 => Mode::Grey,
            2 => Mode::Indexed,
            3 => Mode::Rgb,
            4 => Mode::Cmyk,
            7 => return Err(unconvertible(self.source, "multichannel")),
            8 => return Err(unconvertible(self.source, "duotone")),
            9 => return Err(unconvertible(self.source, "Lab")),
            other => {
                return Err(invalid(
                    self.source,
                    format!("its colour mode {other} is not one Photoshop defines"),
                ))
            }
        };
        let wide = match (depth, mode) {
            (8, _) => false,
            (16, Mode::Indexed) => {
                return Err(invalid(self.source, "it is an indexed image deeper than 8 bits"))
            }
            (16, _) => true,
            (32, _) => {
                return Err(unsupported(
                    self.source,
                    "it holds 32-bit floating-point samples, which Iqleb does not read from a Photoshop file",
                ))
            }
            (other, _) => {
                return Err(invalid(
                    self.source,
                    format!("its bit depth {other} is not 8, 16 or 32"),
                ))
            }
        };
        if channels < mode.colours() {
            return Err(invalid(
                self.source,
                format!(
                    "it declares {channels} channels, fewer than its {} colour mode needs",
                    mode.label()
                ),
            ));
        }
        Ok(Header {
            large,
            channels,
            height: long(14),
            width: long(18),
            wide,
            mode,
        })
    }

    fn palette(&mut self, mode: Mode) -> Result<Option<Vec<u8>>, ImageError> {
        let (start, end) = self.section(false, self.length, "colour mode data")?;
        if mode != Mode::Indexed {
            self.seek(end)?;
            return Ok(None);
        }
        if end - start < PALETTE_BYTES as u64 {
            return Err(invalid(
                self.source,
                "it is an indexed image without a 256-colour palette",
            ));
        }
        let palette: [u8; PALETTE_BYTES] = self.bytes()?;
        self.seek(end)?;
        Ok(Some(palette.to_vec()))
    }

    fn resources(&mut self) -> Result<Resources, ImageError> {
        let (mut at, end) = self.section(false, self.length, "image resource section")?;
        let mut found = Resources::default();
        while at + 12 <= end {
            let signature: [u8; 4] = self.bytes()?;
            if &signature != b"8BIM" {
                break;
            }
            let id = self.u16()?;
            let [name] = self.bytes()?;
            let after_name = at + 6 + (u64::from(name) + 1).next_multiple_of(2);
            self.seek(after_name)?;
            let (data, data_end) = self.section(false, end, "image resource")?;
            let size = data_end - data;
            match id {
                ICC_PROFILE | EXIF if size <= MAX_ICC_PROFILE_BYTES as u64 => {
                    let mut data = vec![0u8; (size as usize).min(MAX_ICC_PROFILE_BYTES)];
                    self.reader
                        .read_exact(&mut data)
                        .map_err(|error| self.io(error))?;
                    if id == EXIF {
                        found.camera_data = crate::raw_preview::holds_camera_data(&data);
                    } else {
                        found.icc = guard::usable_icc_profile(Some(data));
                    }
                }
                TRANSPARENCY_INDEX if size >= 2 => {
                    found.transparent_index = u8::try_from(self.u16()?).ok();
                }
                VERSION_INFO if size >= 5 => {
                    let [_, _, _, _, merged] = self.bytes()?;
                    found.merged = Some(merged != 0);
                }
                _ => {}
            }
            at = data_end.next_multiple_of(2);
            self.seek(at.min(end))?;
        }
        self.seek(end)?;
        Ok(found)
    }

    fn layers_hold_transparency(&mut self) -> Result<(bool, u64), ImageError> {
        let (start, end) = self.section(self.large, self.length, "layer and mask section")?;
        let mut transparency = false;
        if end == start {
            return Ok((false, end));
        }
        let (layers, layers_end) = self.section(self.large, end, "layer information")?;
        if layers_end - layers >= 2 {
            transparency = (self.u16()? as i16) < 0;
        }
        self.seek(layers_end)?;
        if layers_end + 4 > end {
            return Ok((transparency, end));
        }
        let (_, masks_end) = self.section(false, end, "global layer mask")?;
        let mut at = masks_end;
        self.seek(at)?;
        while at + 12 <= end {
            let signature: [u8; 4] = self.bytes()?;
            if &signature != b"8BIM" && &signature != b"8B64" {
                break;
            }
            let key: [u8; 4] = self.bytes()?;
            let wide = self.large && WIDE_KEYS.contains(&&key);
            let (data, data_end) = self.section(wide, end, "layer information block")?;
            if LAYER_KEYS.contains(&&key) && data_end - data >= 2 {
                transparency |= (self.u16()? as i16) < 0;
            }
            at = data_end.next_multiple_of(2);
            self.seek(at.min(end))?;
        }
        Ok((transparency, end))
    }
}

#[derive(Default)]
struct Resources {
    icc: Option<Vec<u8>>,
    transparent_index: Option<u8>,
    merged: Option<bool>,
    camera_data: bool,
}

fn unconvertible(source: &str, mode: &str) -> ImageError {
    unsupported(
        source,
        format!(
            "it is in {mode} colour mode, which Iqleb cannot convert to RGB without a colour engine; save a copy in RGB mode"
        ),
    )
}

fn without_composite(source: &str) -> ImageError {
    unsupported(
        source,
        "it holds no flattened composite image; re-save it in Photoshop with Maximize Compatibility on",
    )
}

pub(super) fn read<R: Read + Seek>(
    reader: &mut R,
    length: u64,
    source: &str,
) -> Result<Layout, ImageError> {
    let mut sections = Sections {
        reader,
        length,
        source,
        large: false,
    };
    let header = sections.header()?;
    sections.large = header.large;
    let palette = sections.palette(header.mode)?;
    let resources = sections.resources()?;
    let (transparency, data_start) = sections.layers_hold_transparency()?;
    if resources.merged == Some(false) || data_start + 2 > length {
        return Err(without_composite(source));
    }
    let alpha =
        transparency && header.mode != Mode::Indexed && header.channels > header.mode.colours();
    Ok(Layout {
        header,
        palette,
        icc: resources.icc,
        camera_data: resources.camera_data,
        transparent_index: resources
            .transparent_index
            .filter(|_| header.mode == Mode::Indexed),
        alpha,
        data_start,
        file_length: length,
    })
}
