use std::io::{self, Write};
use std::str::FromStr;

use iqleb_image::VectorPicture;

use super::writer::{Filter, ObjectId, PdfWriter};
use super::PdfOptionError;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SvgPdfRoute {
    #[default]
    Vector,
    Image,
}

impl SvgPdfRoute {
    pub const ALL: [SvgPdfRoute; 2] = [SvgPdfRoute::Vector, SvgPdfRoute::Image];

    pub fn token(self) -> &'static str {
        match self {
            SvgPdfRoute::Vector => "vector",
            SvgPdfRoute::Image => "image",
        }
    }
}

impl FromStr for SvgPdfRoute {
    type Err = PdfOptionError;

    fn from_str(given: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|route| route.token().eq_ignore_ascii_case(given.trim()))
            .ok_or_else(|| PdfOptionError::SvgRoute {
                given: given.to_string(),
            })
    }
}

pub(super) fn write_form<W: Write>(
    pdf: &mut PdfWriter<W>,
    picture: &VectorPicture,
) -> io::Result<ObjectId> {
    let ids: Vec<ObjectId> = picture.objects.iter().map(|_| pdf.reserve()).collect();
    let reference = |index: usize| ids.get(index).map(ToString::to_string).unwrap_or_default();
    for (object, id) in picture.objects.iter().zip(&ids) {
        let dictionary = object.dictionary_with(reference);
        match &object.data {
            Some(data) => {
                pdf.stream(*id, &dictionary, Filter::Stored, |out| out.write_all(data))?
            }
            None => pdf.object(*id, &dictionary)?,
        }
    }
    ids.get(picture.form).copied().ok_or_else(|| {
        crate::error::in_house_io(io::ErrorKind::Other, "the vector picture has no form")
    })
}
