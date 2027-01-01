use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, Write};
use std::path::Path;

use image::DynamicImage;

use crate::jpeg_colour::ColourMarkers;
use crate::jpeg_segments::{self, Marker, Stop};
use crate::{guard, DecodedImage, ImageError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfColor {
    Gray,
    Rgb,
}

impl PdfColor {
    pub fn channels(self) -> usize {
        match self {
            PdfColor::Gray => 1,
            PdfColor::Rgb => 3,
        }
    }

    fn profile_space(self) -> &'static [u8; 4] {
        match self {
            PdfColor::Gray => b"GRAY",
            PdfColor::Rgb => b"RGB ",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JpegStream {
    pub width: u32,
    pub height: u32,
    pub color: PdfColor,
    pub orientation: u8,
    pub colour_transform: Option<u8>,
    pub icc: Option<Vec<u8>>,
    pub profile_dropped: bool,
    pub camera_data: bool,
    pub end: u64,
}

pub fn jpeg_stream(path: &Path) -> Result<Option<JpegStream>, ImageError> {
    let read_error = |source| ImageError::Read {
        path: path.display().to_string(),
        source,
    };
    let mut frame = None;
    let stop = jpeg_segments::walk(
        &mut BufReader::new(File::open(path).map_err(read_error)?),
        |marker, data| {
            match marker {
                Marker::StartOfFrame(kind) if frame.is_none() => {
                    frame = Some((kind, data.to_vec()))
                }
                _ => {}
            }
            true
        },
    );
    let (Ok(Stop::StartOfScan), Some((kind, frame))) = (stop, frame) else {
        return Ok(None);
    };
    let Some(info) = embeddable_frame(kind, &frame) else {
        return Ok(None);
    };
    if info.color == PdfColor::Rgb {
        let markers = ColourMarkers::read(
            &mut BufReader::new(File::open(path).map_err(read_error)?),
            false,
        );
        if markers.ycbcr_decoded_as_rgb() || markers.lowercase_rgb_ids_without_markers() {
            return Ok(None);
        }
    }
    let mut jpeg = BufReader::new(File::open(path).map_err(read_error)?);
    crate::integrity::check_jpeg(&mut jpeg).map_err(|source| {
        crate::invalid_image(
            &path.display().to_string(),
            crate::DecodeFormat::Jpeg,
            source,
        )
    })?;
    let end = jpeg.stream_position().map_err(read_error)?;
    let (orientation, profile, camera_data) = jpeg_metadata(path)?;
    let icc = profile
        .clone()
        .filter(|profile| profile.get(16..20) == Some(info.color.profile_space()));
    Ok(Some(JpegStream {
        orientation,
        profile_dropped: profile.is_some() && icc.is_none(),
        icc,
        camera_data,
        end,
        ..info
    }))
}

fn embeddable_frame(kind: u8, frame: &[u8]) -> Option<JpegStream> {
    if !matches!(kind, 0xC0..=0xC2) || frame.first() != Some(&8) {
        return None;
    }
    let height = u32::from(u16::from_be_bytes([*frame.get(1)?, *frame.get(2)?]));
    let width = u32::from(u16::from_be_bytes([*frame.get(3)?, *frame.get(4)?]));
    let components = *frame.get(5)?;
    let ids: Vec<u8> = (0..usize::from(components))
        .map(|index| frame.get(6 + index * 3).copied())
        .collect::<Option<_>>()?;
    let color = match components {
        1 => PdfColor::Gray,
        3 => PdfColor::Rgb,
        _ => return None,
    };
    (width > 0 && height > 0).then_some(JpegStream {
        width,
        height,
        color,
        orientation: 1,
        colour_transform: (ids == b"RGB").then_some(0),
        icc: None,
        profile_dropped: false,
        camera_data: false,
        end: 0,
    })
}

fn jpeg_metadata(path: &Path) -> Result<(u8, Option<Vec<u8>>, bool), ImageError> {
    let display = path.display().to_string();
    let file = File::open(path).map_err(|source| ImageError::Read {
        path: display.clone(),
        source,
    })?;
    let refuse = |source| crate::invalid_image(&display, crate::DecodeFormat::Jpeg, source);
    let reader = image::ImageReader::with_format(BufReader::new(file), image::ImageFormat::Jpeg);
    let (reader, _) = guard::colour_corrected(reader, &display, false)?;
    let mut decoder = reader.into_decoder().map_err(refuse)?;
    let profile =
        guard::usable_icc_profile(image::ImageDecoder::icc_profile(&mut decoder).map_err(refuse)?);
    let orientation = guard::exif_orientation(&mut decoder)
        .map_err(refuse)?
        .to_exif();
    Ok((orientation, profile, guard::holds_camera_data(&mut decoder)))
}

pub fn copy_jpeg_stream(path: &Path, stream: &JpegStream, out: &mut impl Write) -> io::Result<()> {
    let mut reader = BufReader::new(File::open(path)?);
    out.write_all(&[0xFF, 0xD8])?;
    if let Some(transform) = stream.colour_transform {
        out.write_all(b"\xFF\xEE\0\x0EAdobe\0\x64\0\0\0\0")?;
        out.write_all(&[transform])?;
    }
    let mut kept = Ok(());
    let stop = jpeg_segments::walk(&mut reader, |marker, data| {
        kept = keep_segment(marker, data, stream.colour_transform.is_some(), out);
        kept.is_ok()
    });
    kept?;
    if stop? != Stop::StartOfScan {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the JPEG has no image scan",
        ));
    }
    out.write_all(&[0xFF, 0xDA])?;
    let left = stream.end.saturating_sub(reader.stream_position()?);
    io::copy(&mut reader.take(left), out).map(drop)
}

fn keeps(marker: Marker, drop_adobe: bool) -> bool {
    !matches!(marker, Marker::Comment)
        && !matches!(marker, Marker::App(n) if n != 0 && (n != 14 || drop_adobe))
}

fn keep_segment(
    marker: Marker,
    data: &[u8],
    drop_adobe: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    if !keeps(marker, drop_adobe) {
        return Ok(());
    }
    out.write_all(&[0xFF, marker.byte()])?;
    out.write_all(
        &u16::try_from(data.len() + 2)
            .map_err(io::Error::other)?
            .to_be_bytes(),
    )?;
    out.write_all(data)
}

pub struct PdfRaster<'a> {
    image: Cow<'a, DynamicImage>,
    color: PdfColor,
    bits: u8,
    alpha: bool,
    reduced: bool,
    icc: Option<&'a [u8]>,
}

impl DecodedImage {
    pub fn pdf_raster(&self) -> PdfRaster<'_> {
        use DynamicImage as D;
        let (image, reduced) = match self.inner() {
            D::ImageRgb32F(_) | D::ImageRgba32F(_) => {
                let source = self.without_nan();
                let source = source.as_ref().map_or(self.inner(), DecodedImage::inner);
                let widened = if source.color().has_alpha() {
                    D::ImageRgba16(source.to_rgba16())
                } else {
                    D::ImageRgb16(source.to_rgb16())
                };
                (Cow::Owned(widened), true)
            }
            D::ImageLuma8(_)
            | D::ImageLumaA8(_)
            | D::ImageRgb8(_)
            | D::ImageRgba8(_)
            | D::ImageLuma16(_)
            | D::ImageLumaA16(_)
            | D::ImageRgb16(_)
            | D::ImageRgba16(_) => (Cow::Borrowed(self.inner()), false),
            other => (Cow::Owned(D::ImageRgba8(other.to_rgba8())), true),
        };
        let layout = image.color();
        let color = if layout.has_color() {
            PdfColor::Rgb
        } else {
            PdfColor::Gray
        };
        let icc = self
            .icc_profile()
            .filter(|profile| profile.get(16..20) == Some(color.profile_space()));
        let mut raster = PdfRaster {
            bits: if layout.bytes_per_pixel() / layout.channel_count() == 2 {
                16
            } else {
                8
            },
            image,
            color,
            alpha: false,
            reduced,
            icc,
        };
        raster.alpha = layout.has_alpha() && raster.has_transparent_sample();
        raster
    }
}

enum Samples<'a> {
    Eight(&'a [u8]),
    Sixteen(&'a [u16]),
}

const MAX_PREALLOCATED_ROW: usize = 1 << 20;

impl<'a> PdfRaster<'a> {
    pub fn width(&self) -> u32 {
        self.image.width()
    }

    pub fn height(&self) -> u32 {
        self.image.height()
    }

    pub fn color(&self) -> PdfColor {
        self.color
    }

    pub fn bits(&self) -> u8 {
        self.bits
    }

    pub fn has_alpha(&self) -> bool {
        self.alpha
    }

    pub fn reduced(&self) -> bool {
        self.reduced
    }

    pub fn icc_profile(&self) -> Option<&'a [u8]> {
        self.icc
    }

    pub fn write_color(
        &self,
        out: &mut impl Write,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<()> {
        self.write_channels(0..self.color.channels(), out, cancelled)
    }

    pub fn write_alpha(
        &self,
        out: &mut impl Write,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<()> {
        let alpha = self.color.channels();
        self.write_channels(alpha..alpha + 1, out, cancelled)
    }

    fn stride(&self) -> usize {
        usize::from(self.image.color().channel_count())
    }

    fn samples(&self) -> Samples<'_> {
        use DynamicImage as D;
        match self.image.as_ref() {
            D::ImageLuma16(p) => Samples::Sixteen(p.as_raw()),
            D::ImageLumaA16(p) => Samples::Sixteen(p.as_raw()),
            D::ImageRgb16(p) => Samples::Sixteen(p.as_raw()),
            D::ImageRgba16(p) => Samples::Sixteen(p.as_raw()),
            other => Samples::Eight(other.as_bytes()),
        }
    }

    fn has_transparent_sample(&self) -> bool {
        let stride = self.stride();
        match self.samples() {
            Samples::Eight(s) => s
                .iter()
                .skip(stride - 1)
                .step_by(stride)
                .any(|&a| a < u8::MAX),
            Samples::Sixteen(s) => s
                .iter()
                .skip(stride - 1)
                .step_by(stride)
                .any(|&a| a < u16::MAX),
        }
    }

    fn write_channels(
        &self,
        channels: std::ops::Range<usize>,
        out: &mut impl Write,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<()> {
        let stride = self.stride();
        let row_pixels = self.width() as usize;
        let mut row = Vec::with_capacity(
            (row_pixels * channels.len() * usize::from(self.bits / 8)).min(MAX_PREALLOCATED_ROW),
        );
        let samples = self.samples();
        for y in 0..self.height() as usize {
            if cancelled() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            row.clear();
            let start = y * row_pixels * stride;
            let pixels = start..start + row_pixels * stride;
            match &samples {
                Samples::Eight(s) => s[pixels]
                    .chunks_exact(stride)
                    .for_each(|pixel| row.extend_from_slice(&pixel[channels.clone()])),
                Samples::Sixteen(s) => s[pixels].chunks_exact(stride).for_each(|pixel| {
                    pixel[channels.clone()]
                        .iter()
                        .for_each(|sample| row.extend_from_slice(&sample.to_be_bytes()))
                }),
            }
            out.write_all(&row)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
