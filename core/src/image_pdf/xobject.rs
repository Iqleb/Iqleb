use std::io::{self, Write};
use std::path::Path;

use iqleb_image::{JpegStream, PdfColor, PdfRaster};

use super::writer::{Filter, ObjectId, PdfWriter};

pub(crate) enum Picture<'a> {
    Jpeg { path: &'a Path, stream: JpegStream },
    Raster(PdfRaster<'a>),
}

impl Picture<'_> {
    pub(crate) fn displayed_size(&self) -> (u32, u32) {
        match self {
            Picture::Jpeg { stream, .. } if super::layout::swaps_axes(stream.orientation) => {
                (stream.height, stream.width)
            }
            Picture::Jpeg { stream, .. } => (stream.width, stream.height),
            Picture::Raster(raster) => (raster.width(), raster.height()),
        }
    }

    pub(crate) fn orientation(&self) -> u8 {
        match self {
            Picture::Jpeg { stream, .. } => stream.orientation,
            Picture::Raster(_) => 1,
        }
    }
}

fn device(color: PdfColor) -> &'static str {
    match color {
        PdfColor::Gray => "/DeviceGray",
        PdfColor::Rgb => "/DeviceRGB",
    }
}

fn color_space<W: Write>(
    pdf: &mut PdfWriter<W>,
    color: PdfColor,
    icc: Option<&[u8]>,
) -> io::Result<String> {
    let Some(profile) = icc else {
        return Ok(device(color).to_string());
    };
    let id = pdf.reserve();
    pdf.stream(
        id,
        &format!("/N {} /Alternate {}", color.channels(), device(color)),
        Filter::Flate,
        |out| out.write_all(profile),
    )?;
    Ok(format!("[/ICCBased {id}]"))
}

fn image_dictionary(width: u32, height: u32, space: &str, bits: u8) -> String {
    format!(
        "/Type /XObject /Subtype /Image /Width {width} /Height {height} \
         /ColorSpace {space} /BitsPerComponent {bits}"
    )
}

pub(crate) fn write_picture<W: Write>(
    pdf: &mut PdfWriter<W>,
    picture: &Picture,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<ObjectId> {
    match picture {
        Picture::Jpeg { path, stream } => {
            let space = color_space(pdf, stream.color, stream.icc.as_deref())?;
            let id = pdf.reserve();
            let transform = stream
                .colour_transform
                .map(|transform| format!(" /DecodeParms << /ColorTransform {transform} >>"))
                .unwrap_or_default();
            let dictionary = format!(
                "{} /Filter /DCTDecode{transform}",
                image_dictionary(stream.width, stream.height, &space, 8)
            );
            pdf.stream(id, &dictionary, Filter::Stored, |mut out| {
                iqleb_image::copy_jpeg_stream(path, stream, &mut out)
            })?;
            Ok(id)
        }
        Picture::Raster(raster) => {
            let space = color_space(pdf, raster.color(), raster.icc_profile())?;
            let mask = if raster.has_alpha() {
                let id = pdf.reserve();
                pdf.stream(
                    id,
                    &image_dictionary(
                        raster.width(),
                        raster.height(),
                        "/DeviceGray",
                        raster.bits(),
                    ),
                    Filter::Flate,
                    |mut out| raster.write_alpha(&mut out, cancelled),
                )?;
                format!(" /SMask {id}")
            } else {
                String::new()
            };
            let id = pdf.reserve();
            let dictionary = format!(
                "{}{mask}",
                image_dictionary(raster.width(), raster.height(), &space, raster.bits())
            );
            pdf.stream(id, &dictionary, Filter::Flate, |mut out| {
                raster.write_color(&mut out, cancelled)
            })?;
            Ok(id)
        }
    }
}
