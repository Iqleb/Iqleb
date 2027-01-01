use iqleb_core::audio::{AuEncoding, AudioOptions, FlacLevel, Quality, QualityPreset};
use iqleb_core::video::VideoSelection;
use iqleb_core::{
    Codec, CsvOptions, FixedWidths, ImageOptions, InputEncoding, OutputFormat, PdfOrientation,
    PdfPageOptions, PdfPageSize, SheetSelector, MAX_FIXED_COLUMNS, MAX_FIXED_LINE_CHARS,
};

use crate::error::{internal_error, AppError, AppErrorKind};

pub(crate) fn parse_output_format(value: &str) -> Result<OutputFormat, AppError> {
    OutputFormat::from_token(value)
        .ok_or_else(|| internal_error(format!("unknown target format '{value}'")))
}

pub(crate) fn parse_codec(value: &str) -> Result<Codec, AppError> {
    value.parse::<Codec>().map_err(AppError::from)
}

pub(crate) fn parse_sheet(sheet: Option<String>) -> Option<SheetSelector> {
    sheet.map(SheetSelector::Name)
}

fn parse_dialect_marker(value: Option<String>, option: &str) -> Result<Option<u8>, AppError> {
    match value.filter(|value| !value.is_empty()) {
        Some(raw) => iqleb_core::parse_delimiter(&raw).map(Some).ok_or_else(|| {
            let kind = if option == "delimiter" {
                AppErrorKind::InvalidDelimiter
            } else {
                AppErrorKind::InvalidDialectMarker
            };
            AppError::new(
                kind,
                format!("The {option} must be a single ASCII character (or '\\t' for tab), got '{raw}'."),
                [("option", option.to_owned()), ("given", raw.clone())],
            )
        }),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct DialectArgs {
    #[cfg_attr(feature = "ts-export", ts(optional))]
    encoding: Option<String>,
    delimiter: Option<String>,
    quote: Option<String>,
    escape: Option<String>,
    comment: Option<String>,
    fixed_widths: Option<String>,
    no_header: bool,
    all_strings: bool,
}

fn parse_fixed_widths(
    raw: Option<String>,
    markers: bool,
) -> Result<Option<std::sync::Arc<FixedWidths>>, AppError> {
    let Some(raw) = raw.filter(|value| !value.trim().is_empty()) else {
        return Ok(None);
    };
    let refuse = |reason: &str, item: String, limit: usize, message: String| {
        AppError::new(
            AppErrorKind::InvalidFixedWidths,
            message,
            [
                ("given", raw.clone()),
                ("reason", reason.to_owned()),
                ("item", item),
                ("limit", limit.to_string()),
            ],
        )
    };
    if markers {
        return Err(refuse(
            "with-markers",
            String::new(),
            0,
            "A fixed-width layout can't be combined with the delimiter, quote, escape or comment fields.".to_owned(),
        ));
    }
    FixedWidths::parse(&raw)
        .map(|layout| Some(std::sync::Arc::new(layout)))
        .map_err(|error| {
            let limit = match error.reason() {
                "too-many-columns" => MAX_FIXED_COLUMNS,
                _ => MAX_FIXED_LINE_CHARS,
            };
            refuse(
                error.reason(),
                error.item().unwrap_or_default().to_owned(),
                limit,
                error.to_string(),
            )
        })
}

impl DialectArgs {
    pub(crate) fn into_options(self) -> Result<CsvOptions, AppError> {
        let encoding = self
            .encoding
            .filter(|value| !value.is_empty())
            .map(|value| {
                InputEncoding::parse(&value)
                    .ok_or_else(|| internal_error(format!("unknown input encoding '{value}'")))
            })
            .transpose()?;
        let delimiter = parse_dialect_marker(self.delimiter, "delimiter")?;
        let quote = parse_dialect_marker(self.quote, "quote")?;
        let escape = parse_dialect_marker(self.escape, "escape")?;
        let comment = parse_dialect_marker(self.comment, "comment")?;
        let markers = [delimiter, quote, escape, comment]
            .iter()
            .any(Option::is_some);
        Ok(CsvOptions {
            encoding,
            delimiter,
            quote,
            escape,
            comment,
            fixed_widths: parse_fixed_widths(self.fixed_widths, markers)?,
            has_header: !self.no_header,
            all_strings: self.all_strings,
            detect_delimiter: true,
            detect_encoding: true,
            ..Default::default()
        })
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct ImageArgs {
    quality: Option<u8>,
    lossless: bool,
    strip_metadata: bool,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    png_preset: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    svg_size: Option<String>,
}

impl ImageArgs {
    pub(crate) fn into_options(self) -> Result<ImageOptions, AppError> {
        let options = match self.quality {
            Some(quality) => ImageOptions::default().with_quality(quality).map_err(|_| {
                AppError::new(
                    AppErrorKind::InvalidImageQuality,
                    format!(
                        "Image quality must be between {} and {} (got {quality}).",
                        iqleb_core::MIN_IMAGE_QUALITY,
                        iqleb_core::MAX_IMAGE_QUALITY,
                    ),
                    [("given", quality.to_string())],
                )
            })?,
            None => ImageOptions::default(),
        };
        let png_preset = match self.png_preset.as_deref().filter(|s| !s.is_empty()) {
            Some(raw) => Some(raw.parse::<iqleb_core::PngPreset>().map_err(|_| {
                AppError::new(
                    AppErrorKind::InvalidPngPreset,
                    format!("PNG preset must be one of: default, fast, best (got '{raw}')."),
                    [("given", raw.to_string())],
                )
            })?),
            None => None,
        };
        let svg_size = match self.svg_size.as_deref().filter(|s| !s.is_empty()) {
            Some(raw) => Some(iqleb_core::SvgSize::parse(raw).map_err(|reason| {
                AppError::new(
                    AppErrorKind::InvalidSvgSize,
                    reason,
                    [("given", raw.to_string())],
                )
            })?),
            None => None,
        };
        Ok(options
            .with_lossless(self.lossless)
            .with_strip_metadata(self.strip_metadata)
            .with_png_preset(png_preset)
            .with_svg_size(svg_size))
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct DelimitedOutputArgs {
    pub(crate) delimiter: Option<String>,
    pub(crate) header: Option<bool>,
    pub(crate) line_ending: Option<String>,
}

impl DelimitedOutputArgs {
    pub(crate) fn into_options(self) -> Result<iqleb_core::DelimitedOutputOptions, AppError> {
        let delimiter = match self.delimiter.as_deref().filter(|d| !d.is_empty()) {
            Some(raw) => Some(iqleb_core::parse_output_delimiter(raw).map_err(AppError::from)?),
            None => None,
        };
        let line_ending = match self.line_ending.as_deref().filter(|s| !s.is_empty()) {
            Some(raw) => raw
                .parse::<iqleb_core::LineEnding>()
                .map_err(AppError::from)?,
            None => iqleb_core::LineEnding::default(),
        };
        let header = self.header.unwrap_or(true);
        Ok(iqleb_core::DelimitedOutputOptions {
            delimiter,
            header,
            line_ending,
        })
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct PdfArgs {
    page_size: Option<String>,
    margin_mm: Option<u32>,
    orientation: Option<String>,
    repeat_header: Option<bool>,
    all_frames: bool,
    all_sheets: bool,
}

impl PdfArgs {
    pub(crate) fn into_options(self) -> Result<PdfPageOptions, AppError> {
        let page_size = match self.page_size.as_deref().filter(|s| !s.is_empty()) {
            Some(raw) => raw
                .parse::<PdfPageSize>()
                .map_err(|e| internal_error(e.to_string()))?,
            None => PdfPageSize::default(),
        };
        let orientation = match self.orientation.as_deref().filter(|s| !s.is_empty()) {
            Some(raw) => raw
                .parse::<PdfOrientation>()
                .map_err(|e| internal_error(e.to_string()))?,
            None => PdfOrientation::default(),
        };
        PdfPageOptions::new(page_size, self.margin_mm.unwrap_or(0))
            .map(|options| {
                options
                    .with_orientation(orientation)
                    .with_repeat_header(self.repeat_header.unwrap_or(true))
            })
            .map_err(|e| internal_error(e.to_string()))
    }

    pub(crate) fn whole_file(&self, to: OutputFormat) -> bool {
        to == OutputFormat::Pdf && (self.all_frames || self.all_sheets)
    }

    pub(crate) fn selector(
        &self,
        to: OutputFormat,
        sheet: Option<String>,
    ) -> Option<SheetSelector> {
        if self.whole_file(to) {
            Some(SheetSelector::All)
        } else {
            parse_sheet(sheet)
        }
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct AudioArgs {
    sample_rate: Option<u32>,
    channels: Option<u16>,
    flac_level: Option<u8>,
    quality: Option<String>,
    au_encoding: Option<String>,
}

impl AudioArgs {
    pub(crate) fn into_options(self) -> Result<AudioOptions, AppError> {
        let preset = match self.quality.as_deref().filter(|s| !s.is_empty()) {
            None => None,
            Some("small") => Some(QualityPreset::Small),
            Some("balanced") => Some(QualityPreset::Balanced),
            Some("high") => Some(QualityPreset::High),
            Some(other) => return Err(internal_error(format!("unknown audio quality '{other}'"))),
        };
        let flac_level = self
            .flac_level
            .map(|level| {
                FlacLevel::new(level)
                    .ok_or_else(|| internal_error(format!("FLAC level {level} is outside 0 to 8")))
            })
            .transpose()?;
        let au_encoding = match self.au_encoding.as_deref().filter(|s| !s.is_empty()) {
            None => None,
            Some("pcm") => Some(AuEncoding::Pcm),
            Some("mulaw") => Some(AuEncoding::MuLaw),
            Some("alaw") => Some(AuEncoding::ALaw),
            Some(other) => return Err(internal_error(format!("unknown AU encoding '{other}'"))),
        };
        Ok(AudioOptions {
            quality: preset.map(Quality::Preset),
            sample_rate: self.sample_rate,
            channels: self.channels,
            flac_level,
            au_encoding,
            ..AudioOptions::default()
        })
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct VideoArgs {
    pub(crate) video_stream: Option<usize>,
    pub(crate) audio_stream: Option<usize>,
}

impl VideoArgs {
    pub(crate) fn into_selection(self) -> VideoSelection {
        VideoSelection {
            video_stream: self.video_stream,
            audio_stream: self.audio_stream,
        }
    }
}

#[cfg(test)]
mod audio_tests;
#[cfg(test)]
mod fixed_widths_tests;
#[cfg(test)]
mod pdf_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod video_tests;
