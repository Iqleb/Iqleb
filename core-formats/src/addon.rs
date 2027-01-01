use std::fmt;
use std::path::Path;

use crate::{Family, InputFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddonFormat {
    pub token: &'static str,
    pub name: &'static str,
    pub family: Family,
    pub input_extensions: &'static [&'static str],
    pub output_extension: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonValidator {
    Reader(InputFormat),
    AacInMp4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddonRoute {
    pub input: &'static str,
    pub output: &'static str,
    pub family: Family,
    pub options: &'static [&'static str],
    pub validator: AddonValidator,
}

pub const ADDON_FORMATS: &[AddonFormat] = &[
    AddonFormat {
        token: "heic",
        name: "HEIC",
        family: Family::Image,
        input_extensions: &["heic", "heif"],
        output_extension: None,
    },
    AddonFormat {
        token: "aac",
        name: "AAC",
        family: Family::Audio,
        input_extensions: &["aac"],
        output_extension: Some("m4a"),
    },
    AddonFormat {
        token: "mp3",
        name: "MP3",
        family: Family::Audio,
        input_extensions: &[],
        output_extension: Some("mp3"),
    },
];

const fn image(
    input: &'static str,
    output: &'static str,
    options: &'static [&'static str],
    reader: InputFormat,
) -> AddonRoute {
    AddonRoute {
        input,
        output,
        family: Family::Image,
        options,
        validator: AddonValidator::Reader(reader),
    }
}

const fn audio(input: &'static str, output: &'static str, validator: AddonValidator) -> AddonRoute {
    AddonRoute {
        input,
        output,
        family: Family::Audio,
        options: &[],
        validator,
    }
}

const WAV: AddonValidator = AddonValidator::Reader(InputFormat::Wav);
const AIFF: AddonValidator = AddonValidator::Reader(InputFormat::Aiff);
const FLAC: AddonValidator = AddonValidator::Reader(InputFormat::Flac);
const MP3: AddonValidator = AddonValidator::Reader(InputFormat::Mp3);
const AAC: AddonValidator = AddonValidator::AacInMp4;

pub const ADDON_ROUTES: &[AddonRoute] = &[
    image("heic", "png", &[], InputFormat::Png),
    image("heic", "jpg", &["quality"], InputFormat::Jpeg),
    image("heic", "bmp", &[], InputFormat::Bmp),
    image("heic", "tiff", &[], InputFormat::Tiff),
    image("heic", "webp", &["quality"], InputFormat::Webp),
    audio("aac", "wav", WAV),
    audio("aac", "aiff", AIFF),
    audio("aac", "flac", FLAC),
    audio("aac", "mp3", MP3),
    audio("wav", "aac", AAC),
    audio("aiff", "aac", AAC),
    audio("flac", "aac", AAC),
    audio("m4a", "aac", AAC),
    audio("mp3", "aac", AAC),
    audio("ogg", "aac", AAC),
    audio("wav", "mp3", MP3),
    audio("aiff", "mp3", MP3),
    audio("flac", "mp3", MP3),
    audio("m4a", "mp3", MP3),
    audio("ogg", "mp3", MP3),
];

pub fn addon_format(token: &str) -> Option<&'static AddonFormat> {
    ADDON_FORMATS.iter().find(|format| format.token == token)
}

pub fn addon_input(extension: &str) -> Option<&'static AddonFormat> {
    ADDON_FORMATS.iter().find(|format| {
        format
            .input_extensions
            .iter()
            .any(|known| known.eq_ignore_ascii_case(extension))
    })
}

pub fn addon_route(input: &str, output: &str) -> Option<&'static AddonRoute> {
    ADDON_ROUTES
        .iter()
        .find(|route| route.input == input && route.output == output)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingAddon {
    pub path: String,
    pub format: &'static AddonFormat,
}

impl MissingAddon {
    pub(crate) fn for_path(path: &Path) -> Option<Self> {
        let format = addon_input(path.extension()?.to_str()?)?;
        if path.is_dir() {
            return None;
        }
        Some(MissingAddon {
            path: path.display().to_string(),
            format,
        })
    }
}

impl MissingAddon {
    fn sentence(&self, macos: bool) -> String {
        let name = self.format.name;
        let path = &self.path;
        let read = Path::new(path)
            .extension()
            .and_then(|extension| addon_input(extension.to_str()?));
        if read != Some(self.format) {
            let remedy = if macos {
                "Add-ons are not available on macOS."
            } else {
                "An add-on that you install yourself can write it on Linux (see 'iqleb addons' on the command line)."
            };
            return format!("Iqleb does not write {name} itself, so '{path}' was not converted, because {name} isn't confirmed free of patent claims. {remedy}");
        }
        let remedy = match (macos, self.format.token) {
            (false, _) => "An add-on that you install yourself can convert it on Linux (see 'iqleb addons' on the command line).",
            (true, "heic") => "Add-ons are not available on macOS. Open the photo in Preview, choose File > Export, pick JPEG, then convert that file.",
            (true, _) => "Add-ons are not available on macOS.",
        };
        format!("'{path}' is a file in {name} format. Iqleb does not convert {name} itself, because {name} isn't confirmed free of patent claims. {remedy}")
    }
}

impl fmt::Display for MissingAddon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.sentence(cfg!(target_os = "macos")))
    }
}

impl std::error::Error for MissingAddon {}

#[cfg(test)]
mod tests;
