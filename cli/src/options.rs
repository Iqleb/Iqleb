use iqleb_cli::values;
use iqleb_cli::{
    CliAuEncoding, CliAudioQuality, CliInputEncoding, CliLineEnding, CliOrientation, CliPageSize,
    CliSvgPdf,
};
use iqleb_core::audio::{AudioOptions, FlacLevel, Quality};
use iqleb_core::{
    CsvOptions, DelimitedOutputOptions, ImageOptions, LineEnding, PdfPageOptions,
    MAX_IMAGE_QUALITY, MIN_IMAGE_QUALITY,
};

pub(crate) fn csv_options(
    delimiter: Option<String>,
    quote: Option<String>,
    escape: Option<String>,
    comment: Option<String>,
    no_header: bool,
    all_strings: bool,
    input_encoding: Option<CliInputEncoding>,
) -> Result<CsvOptions, String> {
    Ok(CsvOptions {
        encoding: input_encoding.map(Into::into),
        delimiter: delimiter
            .as_deref()
            .map(|value| values::marker("--delimiter", value))
            .transpose()?,
        quote: quote
            .as_deref()
            .map(|value| values::marker("--quote", value))
            .transpose()?,
        escape: escape
            .as_deref()
            .map(|value| values::marker("--escape", value))
            .transpose()?,
        comment: comment
            .as_deref()
            .map(|value| values::marker("--comment", value))
            .transpose()?,
        has_header: !no_header,
        all_strings,
        detect_delimiter: true,
        detect_encoding: true,
        ..Default::default()
    })
}

pub(crate) fn delimited_output_options(
    output_delimiter: Option<String>,
    output_no_header: bool,
    line_ending: Option<CliLineEnding>,
) -> Result<DelimitedOutputOptions, String> {
    Ok(DelimitedOutputOptions {
        delimiter: output_delimiter
            .as_deref()
            .map(iqleb_core::parse_output_delimiter)
            .transpose()
            .map_err(|e| e.to_string())?,
        header: !output_no_header,
        line_ending: line_ending.map(Into::into).unwrap_or(LineEnding::Lf),
    })
}

pub(crate) fn image_options(
    quality: u8,
    lossless: bool,
    strip_metadata: bool,
    png_preset: Option<String>,
    max_size: Option<String>,
) -> Result<ImageOptions, String> {
    let mut options = ImageOptions::default()
        .with_quality(quality)
        .map_err(|_| {
            format!(
                "--quality must be between {MIN_IMAGE_QUALITY} and {MAX_IMAGE_QUALITY} (got {quality})."
            )
        })?
        .with_lossless(lossless)
        .with_strip_metadata(strip_metadata);
    if let Some(raw) = png_preset.as_deref().filter(|s| !s.is_empty()) {
        let preset = values::png_preset(raw)?;
        options = options.with_png_preset(Some(preset));
    }
    if let Some(raw) = max_size.as_deref() {
        options = options
            .with_max_bytes(Some(values::max_size(raw)?))
            .map_err(|error| error.to_string())?;
    }
    Ok(options)
}

pub(crate) fn pdf_options(
    page_size: Option<CliPageSize>,
    margin: Option<u32>,
    orientation: Option<CliOrientation>,
    no_repeat_header: bool,
    svg_pdf: Option<CliSvgPdf>,
) -> Result<PdfPageOptions, String> {
    PdfPageOptions::new(
        page_size.map(Into::into).unwrap_or_default(),
        margin.unwrap_or(0),
    )
    .map(|options| {
        options
            .with_orientation(orientation.map(Into::into).unwrap_or_default())
            .with_repeat_header(!no_repeat_header)
            .with_svg_route(svg_pdf.map(Into::into).unwrap_or_default())
    })
    .map_err(|error| error.to_string())
}

pub(crate) fn audio_options(
    flac_level: Option<u8>,
    sample_rate: Option<u32>,
    channels: Option<u16>,
    quality: Option<CliAudioQuality>,
    bitrate: Option<u32>,
    au_encoding: Option<CliAuEncoding>,
) -> AudioOptions {
    AudioOptions {
        quality: quality
            .map(|preset| Quality::Preset(preset.into()))
            .or(bitrate.map(Quality::Bitrate)),
        sample_rate,
        channels,
        flac_level: flac_level.and_then(FlacLevel::new),
        au_encoding: au_encoding.map(Into::into),
        ..AudioOptions::default()
    }
}

#[cfg(test)]
mod tests;
